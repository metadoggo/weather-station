use std::sync::{Arc, Mutex};
use std::time::Duration;
use esp_idf_hal::modem::Modem;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration,
    EspWifi,
};
use log::*;
use serde::Serialize;

use crate::config::*;
use crate::services::backend::BackendSyncService;
use crate::services::config_store::{BackendConfig, ConfigStore, StationConfig};
use crate::services::geo::{resolve_location, GeoLocation};
use crate::services::network_controller::NetworkActivityController;
use crate::web::dns::DnsCaptiveServer;

#[derive(Debug, Clone, Serialize)]
pub struct ScannedNetwork {
    pub ssid: String,
    pub rssi: i32,
    pub auth: String,
}

#[derive(Debug, Clone)]
pub struct WifiStatus {
    pub is_connected: bool,
    pub is_ap_active: bool,
    pub sta_ip: Option<String>,
    pub ap_ssid: String,
    pub ap_pass: String,
    pub ap_ip: String,
    pub configured_ssid: Option<String>,
}

pub struct WifiManager {
    wifi: Arc<Mutex<BlockingWifi<EspWifi<'static>>>>,
    status: Arc<Mutex<WifiStatus>>,
    config_store: Arc<Mutex<ConfigStore>>,
    location: Arc<Mutex<GeoLocation>>,
    backend_config: Arc<Mutex<BackendConfig>>,
    backend_sync: Arc<Mutex<Option<BackendSyncService>>>,
    network_controller: Arc<Mutex<Option<NetworkActivityController>>>,
    dns_server: Arc<Mutex<Option<DnsCaptiveServer>>>,
    _sys_loop: EspSystemEventLoop,
}

fn is_sta_associated() -> bool {
    unsafe {
        let mut ap_info: esp_idf_sys::wifi_ap_record_t = core::mem::zeroed();
        esp_idf_sys::esp_wifi_sta_get_ap_info(&mut ap_info) == esp_idf_sys::ESP_OK
    }
}

fn set_wifi_power_save(ap_active: bool) {
    let ps = if ap_active {
        esp_idf_sys::wifi_ps_type_t_WIFI_PS_NONE
    } else {
        esp_idf_sys::wifi_ps_type_t_WIFI_PS_MIN_MODEM
    };
    unsafe {
        let _ = esp_idf_sys::esp_wifi_set_ps(ps);
    }
}

impl WifiManager {
    pub fn new(
        modem: Modem,
        sys_loop: EspSystemEventLoop,
        nvs_partition: Option<EspDefaultNvsPartition>,
        config_store: ConfigStore,
    ) -> anyhow::Result<Self> {
        let esp_wifi = EspWifi::new(modem, sys_loop.clone(), nvs_partition)?;
        let mut wifi = BlockingWifi::wrap(esp_wifi, sys_loop.clone())?;

        let initial_cfg = config_store.load();
        let initial_loc = resolve_location(initial_cfg.as_ref());
        let initial_backend = initial_cfg
            .as_ref()
            .map(|c| c.resolved_backend())
            .unwrap_or_else(|| StationConfig::default().resolved_backend());
        let config_store = Arc::new(Mutex::new(config_store));
        let location = Arc::new(Mutex::new(initial_loc));
        let backend_config = Arc::new(Mutex::new(initial_backend));
        let backend_sync = Arc::new(Mutex::new(None));
        let network_controller = Arc::new(Mutex::new(None));

        let status = Arc::new(Mutex::new(WifiStatus {
            is_connected: false,
            is_ap_active: false,
            sta_ip: None,
            ap_ssid: AP_SSID.to_string(),
            ap_pass: AP_PASS.to_string(),
            ap_ip: AP_IP.to_string(),
            configured_ssid: initial_cfg.as_ref().map(|c| c.wifi_ssid.clone()),
        }));

        let dns_server = Arc::new(Mutex::new(None));

        info!("Initializing Wi-Fi subsystem on ESP32-C6...");

        let ap_config = AccessPointConfiguration {
            ssid: AP_SSID.try_into().unwrap_or_default(),
            password: AP_PASS.try_into().unwrap_or_default(),
            auth_method: AuthMethod::WPA2Personal,
            channel: 6,
            max_connections: 4,
            ..Default::default()
        };

        let mut connected = false;

        if let Some(cfg) = initial_cfg.as_ref().filter(|c| !c.wifi_ssid.is_empty()) {
            info!("Attempting station connection to saved SSID '{}'...", cfg.wifi_ssid);

            let client_config = ClientConfiguration {
                ssid: cfg.wifi_ssid.as_str().try_into().unwrap_or_default(),
                password: cfg.wifi_pass.as_str().try_into().unwrap_or_default(),
                auth_method: AuthMethod::None,
                ..Default::default()
            };

            wifi.set_configuration(&Configuration::Client(client_config.clone()))?;
            wifi.start()?;

            // Attempt connection up to 3 times
            for attempt in 1..=3 {
                info!("Wi-Fi connection attempt {}/3...", attempt);
                let _ = wifi.disconnect();
                std::thread::sleep(Duration::from_millis(200));

                match wifi.connect() {
                    Ok(_) => match wifi.wait_netif_up() {
                        Ok(_) => {
                            let ip_info = wifi.wifi().sta_netif().get_ip_info()?;
                            let ip_str = ip_info.ip.to_string();
                            info!("Connected to Wi-Fi! Assigned IP: {}", ip_str);

                            let mut st = status.lock().unwrap();
                            st.is_connected = true;
                            st.is_ap_active = false;
                            st.sta_ip = Some(ip_str);
                            connected = true;
                            break;
                        }
                        Err(e) => {
                            warn!("DHCP/Netif failed on attempt {}: {:?}", attempt, e);
                        }
                    },
                    Err(e) => {
                        warn!("Wi-Fi connect failed on attempt {}: {:?}", attempt, e);
                    }
                }

                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(2500));
                }
            }

            if !connected {
                warn!("Wi-Fi connection failed after 3 attempts. Switching to Mixed mode (SoftAP enabled)...");
                wifi.set_configuration(&Configuration::Mixed(client_config, ap_config.clone()))?;
                wifi.start()?;
                let _ = wifi.wait_netif_up();

                let mut st = status.lock().unwrap();
                st.is_connected = false;
                st.is_ap_active = true;

                // Start Captive DNS
                let target_ip: std::net::Ipv4Addr = AP_IP.parse().unwrap_or(std::net::Ipv4Addr::new(192, 168, 71, 1));
                if let Ok(dns) = DnsCaptiveServer::start(target_ip) {
                    *dns_server.lock().unwrap() = Some(dns);
                }
            }
        } else {
            info!("No saved Wi-Fi credentials in NVS. Starting standalone SoftAP setup mode...");
            wifi.set_configuration(&Configuration::AccessPoint(ap_config))?;
            wifi.start()?;
            let _ = wifi.wait_netif_up();

            let mut st = status.lock().unwrap();
            st.is_connected = false;
            st.is_ap_active = true;

            // Start Captive DNS
            let target_ip: std::net::Ipv4Addr = AP_IP.parse().unwrap_or(std::net::Ipv4Addr::new(192, 168, 71, 1));
            if let Ok(dns) = DnsCaptiveServer::start(target_ip) {
                *dns_server.lock().unwrap() = Some(dns);
            }
        }

        // Configure Wi-Fi power mode: NONE when SoftAP is active, MIN_MODEM in pure STA mode
        set_wifi_power_save(!connected);

        let wifi_arc = Arc::new(Mutex::new(wifi));

        // Spawn background Wi-Fi event watcher and reconnect task
        let wifi_bg = wifi_arc.clone();
        let status_bg = status.clone();
        let dns_bg = dns_server.clone();
        let config_store_bg = config_store.clone();

        std::thread::Builder::new()
            .name("wifi_watcher".into())
            .stack_size(8192)
            .spawn(move || {
                let mut retry_counter: u32 = 0;
                let mut disconnect_streak: u32 = 0;
                let mut failed_reconnects: u32 = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(3));

                    let (mut is_conn, has_cfg, mut is_ap) = {
                        let st = status_bg.lock().unwrap();
                        (st.is_connected, st.configured_ssid.is_some(), st.is_ap_active)
                    };

                    if is_conn {
                        if is_sta_associated() {
                            disconnect_streak = 0;
                            failed_reconnects = 0;
                        } else {
                            disconnect_streak += 1;
                            if disconnect_streak >= 2 {
                                warn!("⚠️ Wi-Fi STA association lost; marking disconnected and scheduling reconnect");
                                {
                                    let mut st = status_bg.lock().unwrap();
                                    st.is_connected = false;
                                    st.sta_ip = None;
                                }
                                is_conn = false;
                                retry_counter = 3; // Trigger reconnect on next cycle
                            }
                        }
                    }

                    if !is_conn && has_cfg {
                        retry_counter += 1;
                        // Retry STA connect every 12 seconds
                        if retry_counter % 4 == 0 {
                            info!("📡 Background reconnect attempt to configured Wi-Fi...");
                            let reconnected_ip = {
                                let mut w = wifi_bg.lock().unwrap();
                                if w.connect().is_ok() && w.wait_netif_up().is_ok() {
                                    w.wifi()
                                        .sta_netif()
                                        .get_ip_info()
                                        .ok()
                                        .map(|ip_info| ip_info.ip.to_string())
                                } else {
                                    None
                                }
                            };

                            if let Some(ip_str) = reconnected_ip {
                                info!("🎉 Reconnected to Wi-Fi! Assigned IP: {}", ip_str);

                                // Switch to pure Client mode (disable SoftAP) if AP was active
                                let cur_cfg = config_store_bg.lock().unwrap().load();
                                if let Some(c) = cur_cfg {
                                    let client_cfg = ClientConfiguration {
                                        ssid: c.wifi_ssid.as_str().try_into().unwrap_or_default(),
                                        password: c.wifi_pass.as_str().try_into().unwrap_or_default(),
                                        auth_method: AuthMethod::None,
                                        ..Default::default()
                                    };
                                    let mut w = wifi_bg.lock().unwrap();
                                    let _ = w.set_configuration(&Configuration::Client(client_cfg));
                                }

                                // Stop Captive DNS
                                if let Some(dns) = dns_bg.lock().unwrap().take() {
                                    dns.stop();
                                }

                                let mut st = status_bg.lock().unwrap();
                                st.is_connected = true;
                                st.is_ap_active = false;
                                st.sta_ip = Some(ip_str);
                                set_wifi_power_save(false);
                                retry_counter = 0;
                                disconnect_streak = 0;
                                failed_reconnects = 0;
                            } else {
                                failed_reconnects += 1;
                                if failed_reconnects >= 3 && !is_ap {
                                    warn!("Wi-Fi reconnect failed 3 times; enabling fallback SoftAP in Mixed mode");
                                    let cur_cfg = config_store_bg.lock().unwrap().load();
                                    if let Some(c) = cur_cfg {
                                        let ap_cfg = AccessPointConfiguration {
                                            ssid: AP_SSID.try_into().unwrap_or_default(),
                                            password: AP_PASS.try_into().unwrap_or_default(),
                                            auth_method: AuthMethod::WPA2Personal,
                                            channel: 6,
                                            max_connections: 4,
                                            ..Default::default()
                                        };
                                        let client_cfg = ClientConfiguration {
                                            ssid: c.wifi_ssid.as_str().try_into().unwrap_or_default(),
                                            password: c.wifi_pass.as_str().try_into().unwrap_or_default(),
                                            auth_method: AuthMethod::None,
                                            ..Default::default()
                                        };
                                        let mut w = wifi_bg.lock().unwrap();
                                        let _ = w.set_configuration(&Configuration::Mixed(client_cfg, ap_cfg));
                                    }
                                    let target_ip: std::net::Ipv4Addr = AP_IP.parse().unwrap_or(std::net::Ipv4Addr::new(192, 168, 71, 1));
                                    let mut dns_guard = dns_bg.lock().unwrap();
                                    if dns_guard.is_none() {
                                        if let Ok(dns) = DnsCaptiveServer::start(target_ip) {
                                            *dns_guard = Some(dns);
                                        }
                                    }
                                    set_wifi_power_save(true);
                                    status_bg.lock().unwrap().is_ap_active = true;
                                    is_ap = true;
                                }
                            }
                        }
                    }
                    let _ = is_ap;
                }
            })?;

        Ok(Self {
            wifi: wifi_arc,
            status,
            config_store,
            location,
            backend_config,
            backend_sync,
            network_controller,
            dns_server,
            _sys_loop: sys_loop,
        })
    }

    pub fn location(&self) -> GeoLocation {
        self.location.lock().unwrap().clone()
    }

    pub fn backend_config(&self) -> BackendConfig {
        self.backend_config.lock().unwrap().clone()
    }

    pub fn set_backend_sync(&self, sync: BackendSyncService) {
        *self.backend_sync.lock().unwrap() = Some(sync);
    }

    pub fn set_network_controller(&self, controller: NetworkActivityController) {
        *self.network_controller.lock().unwrap() = Some(controller);
    }

    pub fn status(&self) -> WifiStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn is_connected(&self) -> bool {
        self.status.lock().unwrap().is_connected
    }

    pub fn is_ap_active(&self) -> bool {
        self.status.lock().unwrap().is_ap_active
    }

    pub fn config_store(&self) -> Arc<Mutex<ConfigStore>> {
        self.config_store.clone()
    }

    pub fn scan_networks(&self) -> anyhow::Result<Vec<ScannedNetwork>> {
        let mut wifi = self.wifi.lock().unwrap();
        let scan_results = wifi.scan()?;

        let mut list = Vec::new();
        for ap in scan_results {
            let ssid = ap.ssid.as_str().to_string();
            if !ssid.is_empty() && !list.iter().any(|item: &ScannedNetwork| item.ssid == ssid) {
                let auth_str = match ap.auth_method {
                    Some(AuthMethod::None) => "Open",
                    Some(AuthMethod::WEP) => "WEP",
                    Some(AuthMethod::WPA) => "WPA",
                    Some(AuthMethod::WPA2Personal) => "WPA2",
                    Some(AuthMethod::WPAWPA2Personal) => "WPA/WPA2",
                    Some(AuthMethod::WPA3Personal) => "WPA3",
                    Some(AuthMethod::WPA2WPA3Personal) => "WPA2/WPA3",
                    _ => "Secured",
                };

                list.push(ScannedNetwork {
                    ssid,
                    rssi: ap.signal_strength as i32,
                    auth: auth_str.to_string(),
                });
            }
        }

        // Sort descending by RSSI signal strength
        list.sort_by(|a, b| b.rssi.cmp(&a.rssi));
        Ok(list)
    }

    pub fn connect_new_credentials(&self, new_cfg: &StationConfig) -> Result<String, String> {
        info!("Received new Wi-Fi credentials from Web UI: SSID='{}'", new_cfg.wifi_ssid);

        let ap_config = AccessPointConfiguration {
            ssid: AP_SSID.try_into().unwrap_or_default(),
            password: AP_PASS.try_into().unwrap_or_default(),
            auth_method: AuthMethod::WPA2Personal,
            channel: 6,
            max_connections: 4,
            ..Default::default()
        };

        let client_config = ClientConfiguration {
            ssid: new_cfg.wifi_ssid.as_str().try_into().unwrap_or_default(),
            password: new_cfg.wifi_pass.as_str().try_into().unwrap_or_default(),
            auth_method: AuthMethod::None,
            ..Default::default()
        };

        let mut wifi = self.wifi.lock().unwrap();

        // Use Mixed mode so the user's connection to SoftAP is not terminated
        set_wifi_power_save(true);
        if let Err(e) = wifi.set_configuration(&Configuration::Mixed(client_config.clone(), ap_config)) {
            return Err(format!("Failed to set Wi-Fi configuration: {:?}", e));
        }

        let _ = wifi.disconnect();
        std::thread::sleep(Duration::from_millis(300));

        if let Err(e) = wifi.connect() {
            return Err(format!("Could not connect to '{}': {:?}", new_cfg.wifi_ssid, e));
        }

        if let Err(e) = wifi.wait_netif_up() {
            return Err(format!("DHCP timeout on '{}': {:?}", new_cfg.wifi_ssid, e));
        }

        let ip_info = wifi.wifi().sta_netif().get_ip_info().map_err(|e| format!("{:?}", e))?;
        let ip_str = ip_info.ip.to_string();
        info!("Successfully connected to new Wi-Fi '{}'! Assigned IP: {}", new_cfg.wifi_ssid, ip_str);

        // Save new configuration to NVS
        if let Err(e) = self.config_store.lock().unwrap().save(new_cfg) {
            warn!("Failed to persist new config to NVS: {:?}", e);
        }

        // Apply live geolocation & invalidate weather cache immediately without requiring reboot
        let new_loc = new_cfg.resolved_location();
        info!(
            "📍 Updated live location to {} ({:.4}, {:.4}), Timezone: {}",
            new_loc.city, new_loc.lat, new_loc.lon, new_loc.timezone
        );
        *self.location.lock().unwrap() = new_loc;
        *self.backend_config.lock().unwrap() = new_cfg.resolved_backend();
        if let Some(sync) = self.backend_sync.lock().unwrap().as_ref() {
            sync.notify_config_changed();
        }
        crate::services::invalidate_weather_cache();
        if let Some(ctrl) = self.network_controller.lock().unwrap().as_ref() {
            ctrl.restart_network();
        }

        // Update status
        {
            let mut st = self.status.lock().unwrap();
            st.is_connected = true;
            st.configured_ssid = Some(new_cfg.wifi_ssid.clone());
            st.sta_ip = Some(ip_str.clone());
        }

        // Schedule graceful teardown of SoftAP after 2 seconds to allow HTTP response to flush to browser
        let wifi_clone = self.wifi.clone();
        let status_clone = self.status.clone();
        let dns_clone = self.dns_server.clone();
        let client_cfg_clone = client_config;

        std::thread::Builder::new()
            .name("ap_teardown".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                info!("Transitioning to pure Client mode (disabling SoftAP)...");
                let mut w = wifi_clone.lock().unwrap();
                let _ = w.set_configuration(&Configuration::Client(client_cfg_clone));

                if let Some(dns) = dns_clone.lock().unwrap().take() {
                    dns.stop();
                }

                let mut st = status_clone.lock().unwrap();
                st.is_ap_active = false;
                set_wifi_power_save(false);
                info!("SoftAP disabled. Pure STA mode active.");
            })
            .map_err(|e| format!("Failed to spawn teardown thread: {:?}", e))?;

        Ok(ip_str)
    }

    /// Persists and connects updated Wi-Fi credentials while preserving location and backend settings.
    pub fn update_wifi_credentials(
        &self,
        wifi_ssid: String,
        wifi_pass: String,
    ) -> Result<String, String> {
        let mut cfg = {
            self.config_store.lock().unwrap().load().unwrap_or_default()
        };
        cfg.apply_wifi(wifi_ssid, wifi_pass)?;
        self.connect_new_credentials(&cfg)
    }

    /// Persists and applies updated location and timezone settings without touching Wi-Fi state.
    pub fn update_location(
        &self,
        city: Option<String>,
        lat: Option<f64>,
        lon: Option<f64>,
        timezone: Option<String>,
    ) -> Result<GeoLocation, String> {
        let cfg = {
            let mut store = self.config_store.lock().unwrap();
            let mut cfg = store.load().unwrap_or_default();
            cfg.apply_location(city, lat, lon, timezone)?;
            store
                .save(&cfg)
                .map_err(|e| format!("Failed to save location: {:?}", e))?;
            cfg
        };

        let new_loc = cfg.resolved_location();
        info!(
            "📍 Updated live location to {} ({:.4}, {:.4}), Timezone: {}",
            new_loc.city, new_loc.lat, new_loc.lon, new_loc.timezone
        );
        *self.location.lock().unwrap() = new_loc.clone();
        crate::services::invalidate_weather_cache();
        if let Some(ctrl) = self.network_controller.lock().unwrap().as_ref() {
            ctrl.restart_network();
        }
        Ok(new_loc)
    }

    /// Persists and applies updated remote backend settings without touching Wi-Fi state.
    pub fn update_backend(
        &self,
        backend_url: Option<String>,
        backend_api_key: Option<String>,
        station_id: Option<String>,
    ) -> Result<BackendConfig, String> {
        let cfg = {
            let mut store = self.config_store.lock().unwrap();
            let mut cfg = store.load().unwrap_or_default();
            cfg.apply_backend(backend_url, backend_api_key, station_id)?;
            store
                .save(&cfg)
                .map_err(|e| format!("Failed to save backend config: {:?}", e))?;
            cfg
        };

        let new_backend = cfg.resolved_backend();
        info!(
            "☁️ Updated backend config: configured={}, station_id='{}'",
            new_backend.is_configured(),
            new_backend.station_id
        );
        *self.backend_config.lock().unwrap() = new_backend.clone();
        if let Some(sync) = self.backend_sync.lock().unwrap().as_ref() {
            sync.notify_config_changed();
        }
        Ok(new_backend)
    }

    pub fn handle_disconnect(&self) {
        let mut st = self.status.lock().unwrap();
        if !st.is_connected {
            return;
        }
        warn!("Wi-Fi connection lost! Re-enabling SoftAP in Mixed mode...");
        st.is_connected = false;
        st.is_ap_active = true;
        st.sta_ip = None;
        set_wifi_power_save(true);

        let ap_config = AccessPointConfiguration {
            ssid: AP_SSID.try_into().unwrap_or_default(),
            password: AP_PASS.try_into().unwrap_or_default(),
            auth_method: AuthMethod::WPA2Personal,
            channel: 6,
            max_connections: 4,
            ..Default::default()
        };

        let mut wifi = self.wifi.lock().unwrap();
        let cur_cfg = self.config_store.lock().unwrap().load();
        if let Some(c) = cur_cfg {
            let client_config = ClientConfiguration {
                ssid: c.wifi_ssid.as_str().try_into().unwrap_or_default(),
                password: c.wifi_pass.as_str().try_into().unwrap_or_default(),
                auth_method: AuthMethod::None,
                ..Default::default()
            };
            let _ = wifi.set_configuration(&Configuration::Mixed(client_config, ap_config));
        }

        // Restart Captive DNS
        let target_ip: std::net::Ipv4Addr = AP_IP.parse().unwrap_or(std::net::Ipv4Addr::new(192, 168, 71, 1));
        let mut dns_guard = self.dns_server.lock().unwrap();
        if dns_guard.is_none() {
            if let Ok(dns) = DnsCaptiveServer::start(target_ip) {
                *dns_guard = Some(dns);
            }
        }
    }
}
