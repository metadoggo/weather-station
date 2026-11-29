use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::*;
use serde::{Deserialize, Serialize};

use crate::config::*;
use crate::services::geo::GeoLocation;

const NVS_NAMESPACE: &str = "station_cfg";
const KEY_CONFIG: &str = "app_json";

#[derive(Debug, Clone, Default)]
pub struct BackendConfig {
    pub url: String,
    pub api_key: String,
    pub station_id: String,
}

impl BackendConfig {
    pub fn is_configured(&self) -> bool {
        !self.url.trim().is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StationConfig {
    pub wifi_ssid: String,
    pub wifi_pass: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub city: Option<String>,
    pub timezone: Option<String>,
    #[serde(default)]
    pub backend_url: Option<String>,
    #[serde(default)]
    pub backend_api_key: Option<String>,
    #[serde(default)]
    pub station_id: Option<String>,
}

fn normalize_optional_str(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

impl StationConfig {
    /// Applies Wi-Fi credentials after validating that the SSID is non-empty.
    pub fn apply_wifi(&mut self, wifi_ssid: String, wifi_pass: String) -> Result<(), String> {
        let trimmed_ssid = wifi_ssid.trim().to_string();
        if trimmed_ssid.is_empty() {
            return Err("Wi-Fi SSID cannot be empty.".to_string());
        }
        self.wifi_ssid = trimmed_ssid;
        self.wifi_pass = wifi_pass;
        Ok(())
    }

    /// Applies geolocation and timezone fields after validating coordinate bounds.
    pub fn apply_location(
        &mut self,
        city: Option<String>,
        lat: Option<f64>,
        lon: Option<f64>,
        timezone: Option<String>,
    ) -> Result<(), String> {
        if let Some(v) = lat {
            if !v.is_finite() || !(-90.0..=90.0).contains(&v) {
                return Err("Latitude must be between -90 and 90.".to_string());
            }
        }
        if let Some(v) = lon {
            if !v.is_finite() || !(-180.0..=180.0).contains(&v) {
                return Err("Longitude must be between -180 and 180.".to_string());
            }
        }
        self.city = normalize_optional_str(city);
        self.lat = lat;
        self.lon = lon;
        self.timezone = normalize_optional_str(timezone);
        Ok(())
    }

    /// Applies remote backend settings while preserving any existing API key when submitted blank.
    pub fn apply_backend(
        &mut self,
        backend_url: Option<String>,
        backend_api_key: Option<String>,
        station_id: Option<String>,
    ) -> Result<(), String> {
        let normalized_url = normalize_optional_str(backend_url);
        if let Some(ref url) = normalized_url {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err("Backend URL must start with http:// or https://.".to_string());
            }
        }
        let normalized_key = normalize_optional_str(backend_api_key);
        let normalized_station_id = normalize_optional_str(station_id);

        self.backend_url = normalized_url;
        self.station_id = normalized_station_id;
        if let Some(key) = normalized_key {
            self.backend_api_key = Some(key);
        }
        Ok(())
    }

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

    pub fn resolved_backend(&self) -> BackendConfig {
        let url = self
            .backend_url
            .as_deref()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| BACKEND_DEFAULT_URL.trim().trim_end_matches('/').to_string());
        let api_key = self
            .backend_api_key
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| BACKEND_DEFAULT_API_KEY.to_string());
        let station_id = self
            .station_id
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| BACKEND_DEFAULT_STATION_ID.to_string());
        BackendConfig {
            url,
            api_key,
            station_id,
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
        let mut buf = [0u8; 2048];
        match self.nvs.get_str(KEY_CONFIG, &mut buf) {
            Ok(Some(json_str)) => match serde_json::from_str::<StationConfig>(json_str) {
                Ok(cfg) => {
                    info!(
                        "Loaded StationConfig from NVS: SSID='{}', City='{:?}'",
                        cfg.wifi_ssid, cfg.city
                    );
                    Some(cfg)
                }
                Err(e) => {
                    warn!(
                        "Failed to parse config JSON from NVS: {:?}. Content: {}",
                        e, json_str
                    );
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
        info!(
            "Saved StationConfig to NVS successfully ({} bytes)",
            json_str.len()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> StationConfig {
        StationConfig {
            wifi_ssid: "HomeNet".to_string(),
            wifi_pass: "secret123".to_string(),
            lat: Some(51.5),
            lon: Some(-0.1),
            city: Some("London".to_string()),
            timezone: Some("Europe/London".to_string()),
            backend_url: Some("https://api.example.com".to_string()),
            backend_api_key: Some("existing-key".to_string()),
            station_id: Some("desk-1".to_string()),
        }
    }

    #[test]
    fn test_apply_wifi_preserves_other_sections_and_rejects_empty_ssid() {
        let mut cfg = sample_config();
        assert!(cfg.apply_wifi("   ".to_string(), "pass".to_string()).is_err());

        cfg.apply_wifi("  OfficeNet  ".to_string(), "  keep spaces ".to_string())
            .unwrap();
        assert_eq!(cfg.wifi_ssid, "OfficeNet");
        assert_eq!(cfg.wifi_pass, "  keep spaces ");
        assert_eq!(cfg.city.as_deref(), Some("London"));
        assert_eq!(cfg.backend_url.as_deref(), Some("https://api.example.com"));
        assert_eq!(cfg.backend_api_key.as_deref(), Some("existing-key"));
    }

    #[test]
    fn test_apply_location_preserves_other_sections_and_validates_bounds() {
        let mut cfg = sample_config();
        assert!(cfg
            .apply_location(Some("Paris".to_string()), Some(95.0), Some(2.35), None)
            .is_err());
        assert!(cfg
            .apply_location(Some("Paris".to_string()), Some(48.8), Some(-181.0), None)
            .is_err());

        cfg.apply_location(
            Some("  Paris ".to_string()),
            Some(48.8566),
            Some(2.3522),
            Some(" Europe/Paris ".to_string()),
        )
        .unwrap();
        assert_eq!(cfg.wifi_ssid, "HomeNet");
        assert_eq!(cfg.wifi_pass, "secret123");
        assert_eq!(cfg.city.as_deref(), Some("Paris"));
        assert_eq!(cfg.lat, Some(48.8566));
        assert_eq!(cfg.lon, Some(2.3522));
        assert_eq!(cfg.timezone.as_deref(), Some("Europe/Paris"));
        assert_eq!(cfg.backend_api_key.as_deref(), Some("existing-key"));
    }

    #[test]
    fn test_apply_backend_preserves_key_and_validates_url() {
        let mut cfg = sample_config();
        assert!(cfg
            .apply_backend(Some("ftp://bad.example.com".to_string()), None, None)
            .is_err());

        cfg.apply_backend(
            Some(" https://new.example.com ".to_string()),
            Some("   ".to_string()),
            Some(" kitchen ".to_string()),
        )
        .unwrap();
        assert_eq!(cfg.wifi_ssid, "HomeNet");
        assert_eq!(cfg.city.as_deref(), Some("London"));
        assert_eq!(cfg.backend_url.as_deref(), Some("https://new.example.com"));
        assert_eq!(cfg.backend_api_key.as_deref(), Some("existing-key"));
        assert_eq!(cfg.station_id.as_deref(), Some("kitchen"));

        cfg.apply_backend(Some("".to_string()), None, None).unwrap();
        assert_eq!(cfg.backend_url, None);
    }
}
