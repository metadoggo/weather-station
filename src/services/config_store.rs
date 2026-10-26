use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::*;
use serde::{Deserialize, Serialize};

use crate::config::*;
use crate::services::geo::GeoLocation;

const NVS_NAMESPACE: &str = "station_cfg";
const KEY_CONFIG: &str = "app_json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StationConfig {
    pub wifi_ssid: String,
    pub wifi_pass: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub city: Option<String>,
    pub timezone: Option<String>,
}

impl StationConfig {
    pub fn resolved_location(&self) -> GeoLocation {
        GeoLocation {
            lat: self.lat.unwrap_or(DEFAULT_LATITUDE),
            lon: self.lon.unwrap_or(DEFAULT_LONGITUDE),
            city: self.city.clone().unwrap_or_else(|| DEFAULT_CITY.to_string()),
            timezone: self
                .timezone
                .clone()
                .unwrap_or_else(|| DEFAULT_TIMEZONE.to_string()),
        }
    }
}

pub struct ConfigStore {
    nvs: EspNvs<NvsDefault>,
}

impl ConfigStore {
    pub fn new(partition: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        let nvs = EspNvs::new(partition, NVS_NAMESPACE, true)?;
        Ok(Self { nvs })
    }

    pub fn load(&self) -> Option<StationConfig> {
        let mut buf = [0u8; 1024];
        match self.nvs.get_str(KEY_CONFIG, &mut buf) {
            Ok(Some(json_str)) => match serde_json::from_str::<StationConfig>(json_str) {
                Ok(cfg) => {
                    info!("Loaded StationConfig from NVS: SSID='{}', City='{:?}'", cfg.wifi_ssid, cfg.city);
                    Some(cfg)
                }
                Err(e) => {
                    warn!("Failed to parse config JSON from NVS: {:?}. Content: {}", e, json_str);
                    None
                }
            },
            Ok(None) => {
                info!("No existing StationConfig found in NVS");
                None
            }
            Err(e) => {
                warn!("NVS read error for key '{}': {:?}", KEY_CONFIG, e);
                None
            }
        }
    }

    pub fn save(&mut self, config: &StationConfig) -> anyhow::Result<()> {
        let json_str = serde_json::to_string(config)?;
        self.nvs.set_str(KEY_CONFIG, &json_str)?;
        info!("Saved StationConfig to NVS successfully ({} bytes)", json_str.len());
        Ok(())
    }
}
