use esp_idf_hal::modem::Modem;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
};
use log::*;

use crate::config::*;

#[allow(dead_code)]
pub struct WifiManager {
    pub wifi: BlockingWifi<EspWifi<'static>>,
    pub ip_address: String,
}

impl WifiManager {
    pub fn new(
        modem: Modem,
        sys_loop: EspSystemEventLoop,
        nvs: Option<EspDefaultNvsPartition>,
    ) -> anyhow::Result<Self> {
        let esp_wifi = EspWifi::new(modem, sys_loop.clone(), nvs)?;
        let mut wifi = BlockingWifi::wrap(esp_wifi, sys_loop)?;

        info!("Initializing Wi-Fi 6 on ESP32-C6...");

        // Try connecting in Station (Client) mode first
        // Use AuthMethod::None for threshold so it accepts any AP security mode (WPA2, WPA3, mixed)
        let client_config = Configuration::Client(ClientConfiguration {
            ssid: WIFI_SSID.try_into().unwrap_or_default(),
            password: WIFI_PASS.try_into().unwrap_or_default(),
            auth_method: AuthMethod::None,
            ..Default::default()
        });

        wifi.set_configuration(&client_config)?;
        wifi.start()?;

        info!("Attempting connection to Wi-Fi SSID '{}'...", WIFI_SSID);
        let mut ip_str = String::new();

        // Retry connection up to 5 times with backoff
        for attempt in 1..=5 {
            info!("Wi-Fi connection attempt {}/5...", attempt);
            let _ = wifi.disconnect();
            std::thread::sleep(std::time::Duration::from_millis(200));

            match wifi.connect() {
                Ok(_) => match wifi.wait_netif_up() {
                    Ok(_) => {
                        let ip_info = wifi.wifi().sta_netif().get_ip_info()?;
                        ip_str = ip_info.ip.to_string();
                        info!("Connected to Wi-Fi! Assigned IP: {}", ip_str);

                        // Use default stable Wi-Fi power mode (WIFI_PS_NONE) to avoid TCP stream drops alongside BLE coexistence
                        unsafe {
                            let _ = esp_idf_sys::esp_wifi_set_ps(esp_idf_sys::wifi_ps_type_t_WIFI_PS_NONE);
                        }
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
            if attempt < 5 {
                std::thread::sleep(std::time::Duration::from_millis(2500));
            }
        }

        // If station connection failed, start SoftAP fallback
        if ip_str.is_empty() {
            info!("Starting SoftAP: '{}' (Password: '{}')", AP_SSID, AP_PASS);
            let ap_config = Configuration::AccessPoint(AccessPointConfiguration {
                ssid: AP_SSID.try_into().unwrap_or_default(),
                password: AP_PASS.try_into().unwrap_or_default(),
                auth_method: AuthMethod::WPA2Personal,
                channel: 6,
                max_connections: 4,
                ..Default::default()
            });

            wifi.set_configuration(&ap_config)?;
            wifi.start()?;
            wifi.wait_netif_up()?;
            let ip_info = wifi.wifi().ap_netif().get_ip_info()?;
            ip_str = ip_info.ip.to_string();
            info!("SoftAP active! Bridge IP: {}", ip_str);
        }

        Ok(Self {
            wifi,
            ip_address: ip_str,
        })
    }
}
