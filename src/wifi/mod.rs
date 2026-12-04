use esp_idf_hal::modem::Modem;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
};
use log::*;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use crate::config::*;
use crate::services::backend::BackendSyncService;
use crate::services::config_store::{BackendConfig, ConfigLoadError, ConfigStore, StationConfig};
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

/// How long portal requests wait for the Wi-Fi driver lock before answering "busy".
const PORTAL_WIFI_LOCK_WAIT: Duration = Duration::from_secs(3);
/// Upper bound for a background (non-blocking) reconnect attempt: association + DHCP.
const BG_RECONNECT_TIMEOUT: Duration = Duration::from_secs(20);

const WIFI_BUSY_MSG: &str =
    "Wi-Fi is busy (reconnecting or applying settings). Please retry in a few seconds.";

pub struct WifiManager {
    wifi: Arc<Mutex<BlockingWifi<EspWifi<'static>>>>,
    /// Set while the portal is testing new credentials; the background watcher stays out of the way.
    credential_change_active: Arc<AtomicBool>,
    ap_pass: String,
    status: Arc<Mutex<WifiStatus>>,
    config_store: Arc<Mutex<ConfigStore>>,
    location: Arc<Mutex<GeoLocation>>,
    backend_config: Arc<Mutex<BackendConfig>>,
    backend_sync: Arc<Mutex<Option<BackendSyncService>>>,
    network_controller: Arc<Mutex<Option<NetworkActivityController>>>,
    dns_server: Arc<Mutex<Option<DnsCaptiveServer>>>,
    /// End of a button-started setup window (SoftAP enabled alongside a working STA link).
    /// `None` when the AP is off or was enabled as the automatic Wi-Fi failure fallback.
    setup_deadline: Arc<Mutex<Option<Instant>>>,
    /// Last backend heartbeat error worth showing to the user (e.g. rejected key), if any.
    last_backend_error: Arc<Mutex<Option<String>>>,
    _sys_loop: EspSystemEventLoop,
}

fn is_sta_associated() -> bool {
    unsafe {
        let mut ap_info: esp_idf_sys::wifi_ap_record_t = core::mem::zeroed();
        esp_idf_sys::esp_wifi_sta_get_ap_info(&mut ap_info) == esp_idf_sys::ESP_OK
    }
}

fn ap_configuration(ap_pass: &str) -> AccessPointConfiguration {
    AccessPointConfiguration {
        ssid: AP_SSID.try_into().unwrap_or_default(),
        password: ap_pass.try_into().unwrap_or_default(),
        auth_method: AuthMethod::WPA2Personal,
        channel: 6,
        max_connections: 4,
        ..Default::default()
    }
}

fn client_configuration(cfg: &StationConfig) -> ClientConfiguration {
    ClientConfiguration {
        ssid: cfg.wifi_ssid.as_str().try_into().unwrap_or_default(),
        password: cfg.wifi_pass.as_str().try_into().unwrap_or_default(),
        auth_method: AuthMethod::None,
        ..Default::default()
    }
}

fn captive_dns_ip() -> std::net::Ipv4Addr {
    AP_IP
        .parse()
        .unwrap_or(std::net::Ipv4Addr::new(192, 168, 71, 1))
}

fn config_has_ap(conf: &Configuration) -> bool {
    matches!(
        conf,
        Configuration::AccessPoint(_) | Configuration::Mixed(_, _)
    )
}

/// Waits up to `wait` for the mutex instead of blocking indefinitely (used by portal requests so the
/// single httpd task never stalls behind a long Wi-Fi operation).
fn try_lock_for<T>(m: &Mutex<T>, wait: Duration) -> Option<MutexGuard<'_, T>> {
    let deadline = Instant::now() + wait;
    loop {
        match m.try_lock() {
            Ok(g) => return Some(g),
            Err(TryLockError::Poisoned(p)) => return Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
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
        mut config_store: ConfigStore,
    ) -> anyhow::Result<Self> {
        // Must run before the radio starts (uses the bootloader entropy source on first boot).
        let ap_pass = config_store.ap_password();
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
            ap_pass: ap_pass.clone(),
            ap_ip: AP_IP.to_string(),
            configured_ssid: initial_cfg.as_ref().map(|c| c.wifi_ssid.clone()),
        }));

        let dns_server = Arc::new(Mutex::new(None));

        info!("Initializing Wi-Fi subsystem on ESP32-C6...");

        let ap_config = ap_configuration(&ap_pass);

        let mut connected = false;

        if let Some(cfg) = initial_cfg.as_ref().filter(|c| !c.wifi_ssid.is_empty()) {
            info!(
                "Attempting station connection to saved SSID '{}'...",
                cfg.wifi_ssid
            );

            let client_config = client_configuration(cfg);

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
                let target_ip = captive_dns_ip();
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
            let target_ip = captive_dns_ip();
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
        let credential_change_active = Arc::new(AtomicBool::new(false));
        let busy_bg = credential_change_active.clone();
        let ap_pass_bg = ap_pass.clone();
        let setup_deadline: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let setup_deadline_bg = setup_deadline.clone();

        std::thread::Builder::new()
            .name("wifi_watcher".into())
            .stack_size(8192)
            .spawn(move || {
                let mut retry_counter: u32 = 0;
                let mut disconnect_streak: u32 = 0;
                let mut failed_reconnects: u32 = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(3));

                    // The portal is testing new credentials; don't fight it over the driver.
                    if busy_bg.load(Ordering::SeqCst) {
                        continue;
                    }

                    let (mut is_conn, has_cfg, mut is_ap) = {
                        let st = status_bg.lock().unwrap();
                        (st.is_connected, st.configured_ssid.is_some(), st.is_ap_active)
                    };

                    // Close a button-started setup window once it expires. If the STA link was
                    // lost meanwhile, the AP stays up as the regular Wi-Fi failure fallback.
                    let window_end = *setup_deadline_bg.lock().unwrap();
                    if let Some(end) = window_end {
                        if !is_ap {
                            // AP already turned off elsewhere (e.g. after a Wi-Fi save).
                            *setup_deadline_bg.lock().unwrap() = None;
                        } else if Instant::now() >= end {
                            *setup_deadline_bg.lock().unwrap() = None;
                            if is_conn {
                                info!("Setup window closed; disabling SoftAP (STA stays connected)");
                                let cur_cfg = config_store_bg.lock().unwrap().load();
                                if let Some(c) = cur_cfg {
                                    let mut w = wifi_bg.lock().unwrap();
                                    let _ = w.set_configuration(&Configuration::Client(client_configuration(&c)));
                                }
                                if let Some(dns) = dns_bg.lock().unwrap().take() {
                                    dns.stop();
                                }
                                status_bg.lock().unwrap().is_ap_active = false;
                                set_wifi_power_save(false);
                                is_ap = false;
                            } else {
                                info!("Setup window ended while Wi-Fi is down; keeping fallback SoftAP");
                            }
                        }
                    }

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
                            // Kick off a non-blocking connect and poll for the result without
                            // holding the Wi-Fi mutex, so portal requests (scan/save) stay responsive.
                            let started = is_sta_associated() || {
                                let mut w = wifi_bg.lock().unwrap();
                                w.wifi_mut().connect().is_ok()
                            };
                            let mut reconnected_ip = None;
                            if started {
                                let deadline = Instant::now() + BG_RECONNECT_TIMEOUT;
                                while Instant::now() < deadline && !busy_bg.load(Ordering::SeqCst) {
                                    std::thread::sleep(Duration::from_millis(250));
                                    if !is_sta_associated() {
                                        continue;
                                    }
                                    let w = wifi_bg.lock().unwrap();
                                    let netif = w.wifi().sta_netif();
                                    if netif.is_up().unwrap_or(false) {
                                        reconnected_ip = netif
                                            .get_ip_info()
                                            .ok()
                                            .map(|ip_info| ip_info.ip.to_string());
                                        break;
                                    }
                                }
                                if reconnected_ip.is_none() && !busy_bg.load(Ordering::SeqCst) {
                                    // Abort the pending attempt so it doesn't linger into the next one.
                                    let mut w = wifi_bg.lock().unwrap();
                                    let _ = w.wifi_mut().disconnect();
                                }
                            }
                            if busy_bg.load(Ordering::SeqCst) {
                                continue;
                            }

                            if let Some(ip_str) = reconnected_ip {
                                info!("🎉 Reconnected to Wi-Fi! Assigned IP: {}", ip_str);

                                // Keep the AP during a button-started setup window; otherwise
                                // switch to pure Client mode (disable SoftAP) if AP was active.
                                let keep_setup_ap = setup_deadline_bg
                                    .lock()
                                    .unwrap()
                                    .is_some_and(|end| Instant::now() < end);
                                if !keep_setup_ap {
                                    let cur_cfg = config_store_bg.lock().unwrap().load();
                                    if let Some(c) = cur_cfg {
                                        let client_cfg = client_configuration(&c);
                                        let mut w = wifi_bg.lock().unwrap();
                                        let _ = w.set_configuration(&Configuration::Client(client_cfg));
                                    }

                                    // Stop Captive DNS
                                    if let Some(dns) = dns_bg.lock().unwrap().take() {
                                        dns.stop();
                                    }
                                }

                                let mut st = status_bg.lock().unwrap();
                                st.is_connected = true;
                                st.is_ap_active = keep_setup_ap;
                                st.sta_ip = Some(ip_str);
                                set_wifi_power_save(keep_setup_ap);
                                retry_counter = 0;
                                disconnect_streak = 0;
                                failed_reconnects = 0;
                            } else {
                                failed_reconnects += 1;
                                if failed_reconnects >= 3 && !is_ap {
                                    warn!("Wi-Fi reconnect failed 3 times; enabling fallback SoftAP in Mixed mode");
                                    let cur_cfg = config_store_bg.lock().unwrap().load();
                                    if let Some(c) = cur_cfg {
                                        let ap_cfg = ap_configuration(&ap_pass_bg);
                                        let client_cfg = client_configuration(&c);
                                        let mut w = wifi_bg.lock().unwrap();
                                        let _ = w.set_configuration(&Configuration::Mixed(client_cfg, ap_cfg));
                                    }
                                    let target_ip = captive_dns_ip();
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
            credential_change_active,
            ap_pass,
            status,
            config_store,
            location,
            backend_config,
            backend_sync,
            network_controller,
            dns_server,
            setup_deadline,
            last_backend_error: Arc::new(Mutex::new(None)),
            _sys_loop: sys_loop,
        })
    }

    /// Enables the setup hotspot (SoftAP + captive DNS) next to the working STA link for
    /// `SETUP_AP_WINDOW_SECS`, e.g. after a long press of the BOOT button. Settings can only be
    /// saved over this hotspot. No-op (apart from logging) if the AP is already active.
    pub fn start_setup_window(&self) -> Result<(), String> {
        if self.is_ap_active() {
            info!("Setup hotspot is already active");
            return Ok(());
        }
        let cfg = self
            .config_store
            .lock()
            .unwrap()
            .load()
            .ok_or_else(|| "No saved Wi-Fi settings".to_string())?;
        let mut wifi = try_lock_for(&self.wifi, PORTAL_WIFI_LOCK_WAIT)
            .ok_or_else(|| WIFI_BUSY_MSG.to_string())?;
        if self.credential_change_active.load(Ordering::SeqCst) {
            return Err(WIFI_BUSY_MSG.to_string());
        }
        wifi.set_configuration(&Configuration::Mixed(
            client_configuration(&cfg),
            ap_configuration(&self.ap_pass),
        ))
        .map_err(|e| format!("Failed to enable setup hotspot: {:?}", e))?;
        drop(wifi);

        {
            let mut dns_guard = self.dns_server.lock().unwrap();
            if dns_guard.is_none() {
                if let Ok(dns) = DnsCaptiveServer::start(captive_dns_ip()) {
                    *dns_guard = Some(dns);
                }
            }
        }
        // Mark the AP active before arming the deadline: the watcher reads `is_ap_active` first
        // and clears a deadline it sees without an active AP.
        self.status.lock().unwrap().is_ap_active = true;
        *self.setup_deadline.lock().unwrap() =
            Some(Instant::now() + Duration::from_secs(SETUP_AP_WINDOW_SECS));
        set_wifi_power_save(true);
        info!(
            "📶 Setup hotspot '{}' enabled for {}s (Wi-Fi stays connected)",
            AP_SSID, SETUP_AP_WINDOW_SECS
        );
        Ok(())
    }

    /// Called after a setting was saved over the hotspot: a button-started setup window then
    /// closes `SETUP_AP_SAVE_GRACE_SECS` later (time to save the remaining sections).
    pub fn note_setup_saved(&self) {
        let mut guard = self.setup_deadline.lock().unwrap();
        if let Some(end) = guard.as_mut() {
            let grace = Instant::now() + Duration::from_secs(SETUP_AP_SAVE_GRACE_SECS);
            if grace < *end {
                *end = grace;
                info!(
                    "Settings saved; setup hotspot closes in {}s",
                    SETUP_AP_SAVE_GRACE_SECS
                );
            }
        }
    }

    pub fn last_backend_error(&self) -> Option<String> {
        self.last_backend_error.lock().unwrap().clone()
    }

    pub fn set_last_backend_error(&self, err: Option<String>) {
        *self.last_backend_error.lock().unwrap() = err;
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
        let mut wifi = try_lock_for(&self.wifi, PORTAL_WIFI_LOCK_WAIT)
            .ok_or_else(|| anyhow::anyhow!(WIFI_BUSY_MSG))?;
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
        info!(
            "Received new Wi-Fi credentials from Web UI: SSID='{}'",
            new_cfg.wifi_ssid
        );

        let ap_config = ap_configuration(&self.ap_pass);
        let client_config = client_configuration(new_cfg);

        let mut wifi = try_lock_for(&self.wifi, PORTAL_WIFI_LOCK_WAIT)
            .ok_or_else(|| WIFI_BUSY_MSG.to_string())?;
        if self.credential_change_active.swap(true, Ordering::SeqCst) {
            return Err(WIFI_BUSY_MSG.to_string());
        }

        // Remember the current driver config and status so a failed test can be rolled back.
        let prev_conf = wifi.get_configuration().ok();
        let prev_status = self.status();

        let test_result = (|| -> Result<String, String> {
            // Use Mixed mode so the user's connection to SoftAP is not terminated
            set_wifi_power_save(true);
            {
                let mut st = self.status.lock().unwrap();
                st.is_ap_active = true;
                st.is_connected = false;
                st.sta_ip = None;
            }
            wifi.set_configuration(&Configuration::Mixed(client_config.clone(), ap_config))
                .map_err(|e| format!("Failed to set Wi-Fi configuration: {:?}", e))?;

            let _ = wifi.disconnect();
            std::thread::sleep(Duration::from_millis(300));

            wifi.connect()
                .map_err(|e| format!("Could not connect to '{}': {:?}", new_cfg.wifi_ssid, e))?;
            wifi.wait_netif_up()
                .map_err(|e| format!("DHCP timeout on '{}': {:?}", new_cfg.wifi_ssid, e))?;
            let ip_info = wifi
                .wifi()
                .sta_netif()
                .get_ip_info()
                .map_err(|e| format!("{:?}", e))?;
            Ok(ip_info.ip.to_string())
        })();

        let ip_str = match test_result {
            Ok(ip) => ip,
            Err(err) => {
                warn!(
                    "New Wi-Fi credentials failed ({}); restoring previous configuration",
                    err
                );
                let _ = wifi.disconnect();
                let restored_has_ap = match prev_conf.as_ref() {
                    Some(conf) => {
                        if let Err(e) = wifi.set_configuration(conf) {
                            warn!("Failed to restore previous Wi-Fi configuration: {:?}", e);
                        }
                        config_has_ap(conf)
                    }
                    None => true,
                };
                // Kick off a non-blocking reconnect to the previous network; the watcher
                // confirms it and updates status (or falls back to the AP).
                if prev_status.configured_ssid.is_some() {
                    let _ = wifi.wifi_mut().connect();
                }
                drop(wifi);
                {
                    let mut st = self.status.lock().unwrap();
                    st.is_connected = false;
                    st.sta_ip = None;
                    st.is_ap_active = restored_has_ap || prev_status.is_ap_active;
                }
                set_wifi_power_save(restored_has_ap);
                self.credential_change_active.store(false, Ordering::SeqCst);
                return Err(err);
            }
        };
        info!(
            "Successfully connected to new Wi-Fi '{}'! Assigned IP: {}",
            new_cfg.wifi_ssid, ip_str
        );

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
        drop(wifi);
        self.credential_change_active.store(false, Ordering::SeqCst);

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
        let mut cfg = self.load_base_config(true)?;
        cfg.apply_wifi(wifi_ssid, wifi_pass)?;
        self.connect_new_credentials(&cfg)
    }

    /// Loads the stored config as the base for an update. A missing config yields defaults; a read
    /// error is never treated as "empty" so stored credentials are not overwritten. A corrupt
    /// (unparseable) config is only replaced when `allow_reset_corrupt` is set (Wi-Fi setup).
    pub fn load_base_config(&self, allow_reset_corrupt: bool) -> Result<StationConfig, String> {
        match self.config_store.lock().unwrap().try_load() {
            Ok(cfg) => Ok(cfg.unwrap_or_default()),
            Err(ConfigLoadError::Corrupt(e)) if allow_reset_corrupt => {
                warn!("Stored config is corrupt ({}); starting from defaults", e);
                Ok(StationConfig::default())
            }
            Err(e) => Err(format!(
                "Could not read saved settings ({}). Save Wi-Fi settings first or retry.",
                e
            )),
        }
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
            let mut cfg = store
                .try_load()
                .map_err(|e| {
                    format!(
                        "Could not read saved settings ({}); not overwriting them.",
                        e
                    )
                })?
                .unwrap_or_default();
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
            let mut cfg = store
                .try_load()
                .map_err(|e| {
                    format!(
                        "Could not read saved settings ({}); not overwriting them.",
                        e
                    )
                })?
                .unwrap_or_default();
            cfg.apply_backend(backend_url, backend_api_key, station_id)?;
            store
                .save(&cfg)
                .map_err(|e| format!("Failed to save backend config: {:?}", e))?;
            cfg
        };

        let new_backend = cfg.resolved_backend();
        info!(
            "☁️ Updated backend config: configured={}, station_id={:?}",
            new_backend.is_configured(),
            new_backend.station_id
        );
        *self.backend_config.lock().unwrap() = new_backend.clone();
        self.set_last_backend_error(None);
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

        let ap_config = ap_configuration(&self.ap_pass);

        let mut wifi = self.wifi.lock().unwrap();
        let cur_cfg = self.config_store.lock().unwrap().load();
        if let Some(c) = cur_cfg {
            let client_config = client_configuration(&c);
            let _ = wifi.set_configuration(&Configuration::Mixed(client_config, ap_config));
        }

        // Restart Captive DNS
        let target_ip = captive_dns_ip();
        let mut dns_guard = self.dns_server.lock().unwrap();
        if dns_guard.is_none() {
            if let Ok(dns) = DnsCaptiveServer::start(target_ip) {
                *dns_guard = Some(dns);
            }
        }
    }
}
