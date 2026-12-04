use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::*;
use serde::{Deserialize, Serialize};

use crate::config::*;
use crate::services::geo::GeoLocation;

const NVS_NAMESPACE: &str = "station_cfg";
const KEY_CONFIG: &str = "app_json";
const KEY_AP_PASS: &str = "ap_pass";
const KEY_UTC_OFFSET: &str = "utc_offset";
const KEY_BLE_PANEL: &str = "ble_panel";

/// Maximum serialized config size. NVS strings allow ~4000 bytes; `load()` reads up to this size,
/// and `save()` refuses anything larger so a saved config can always be read back.
pub const MAX_CONFIG_JSON_LEN: usize = 3072;

/// Per-field length limits (bytes) enforced by the `apply_*` validators.
pub const MAX_SSID_LEN: usize = 32;
pub const MAX_WIFI_PASS_LEN: usize = 64;
pub const MAX_CITY_LEN: usize = 64;
pub const MAX_TIMEZONE_LEN: usize = 64;
pub const MAX_BACKEND_URL_LEN: usize = 256;
pub const MAX_API_KEY_LEN: usize = 256;
pub const MAX_STATION_ID_LEN: usize = 48;

/// Unambiguous, narrow-glyph characters for the generated SoftAP password (no 0/O, 1/I/L, and
/// no 5px-wide M/W so "PW: XXXXXXXX" fits the 64px setup screen).
const AP_PASS_ALPHABET: &[u8] = b"ABCDEFGHJKNPQRSTUVXYZ23456789";

/// Why a stored config could not be loaded (as opposed to there being none).
#[derive(Debug, Clone)]
pub enum ConfigLoadError {
    /// NVS read failed; the stored data may still be intact.
    Read(String),
    /// Data was read but is not valid config JSON.
    Corrupt(String),
}

impl core::fmt::Display for ConfigLoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ConfigLoadError::Read(e) => write!(f, "NVS read error: {}", e),
            ConfigLoadError::Corrupt(e) => write!(f, "saved configuration is corrupt: {}", e),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BackendConfig {
    pub url: String,
    pub api_key: String,
    /// Optional: the backend derives the station from the per-station key. When set it is sent
    /// as a consistency check (mismatch -> 403); when unset it is omitted from heartbeats.
    pub station_id: Option<String>,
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

fn check_len(value: Option<&str>, max: usize, label: &str) -> Result<(), String> {
    match value {
        Some(v) if v.len() > max => Err(format!("{} must be at most {} characters.", label, max)),
        _ => Ok(()),
    }
}

/// Matches the backend's station_id rule: /^[a-zA-Z0-9_-]{1,48}$/
fn is_valid_station_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_STATION_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn normalize_url_for_compare(url: Option<&str>) -> Option<&str> {
    url.map(|u| u.trim().trim_end_matches('/'))
        .filter(|u| !u.is_empty())
}

impl StationConfig {
    /// Applies Wi-Fi credentials after validating that the SSID is non-empty.
    pub fn apply_wifi(&mut self, wifi_ssid: String, wifi_pass: String) -> Result<(), String> {
        let trimmed_ssid = wifi_ssid.trim().to_string();
        if trimmed_ssid.is_empty() {
            return Err("Wi-Fi SSID cannot be empty.".to_string());
        }
        check_len(Some(&trimmed_ssid), MAX_SSID_LEN, "Wi-Fi SSID")?;
        check_len(Some(&wifi_pass), MAX_WIFI_PASS_LEN, "Wi-Fi password")?;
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
        let city = normalize_optional_str(city);
        let timezone = normalize_optional_str(timezone);
        check_len(city.as_deref(), MAX_CITY_LEN, "City")?;
        check_len(timezone.as_deref(), MAX_TIMEZONE_LEN, "Timezone")?;
        self.city = city;
        self.lat = lat;
        self.lon = lon;
        self.timezone = timezone;
        Ok(())
    }

    /// Applies remote backend settings. A blank API key keeps the existing key only while the
    /// backend URL is unchanged; changing the URL requires re-entering the key (clearing the URL
    /// also clears the key) so the stored bearer token is never sent to a different host.
    pub fn apply_backend(
        &mut self,
        backend_url: Option<String>,
        backend_api_key: Option<String>,
        station_id: Option<String>,
    ) -> Result<(), String> {
        let normalized_url = normalize_optional_str(backend_url);
        if let Some(ref url) = normalized_url {
            let host = url
                .strip_prefix("https://")
                .ok_or_else(|| "Backend URL must start with https://.".to_string())?;
            if host.split(['/', '?', '#']).next().unwrap_or("").is_empty() {
                return Err("Backend URL must include a host name.".to_string());
            }
        }
        check_len(
            normalized_url.as_deref(),
            MAX_BACKEND_URL_LEN,
            "Backend URL",
        )?;
        let normalized_key = normalize_optional_str(backend_api_key);
        check_len(
            normalized_key.as_deref(),
            MAX_API_KEY_LEN,
            "Station API key",
        )?;
        let normalized_station_id = normalize_optional_str(station_id);
        if let Some(ref id) = normalized_station_id {
            if !is_valid_station_id(id) {
                return Err(format!(
                    "Station ID may only contain letters, digits, '-' and '_' (1-{} characters).",
                    MAX_STATION_ID_LEN
                ));
            }
        }

        let url_changed = normalize_url_for_compare(normalized_url.as_deref())
            != normalize_url_for_compare(self.backend_url.as_deref());
        if url_changed && normalized_key.is_none() {
            let had_key = self
                .backend_api_key
                .as_deref()
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false);
            if normalized_url.is_some() && had_key {
                return Err(
                    "Re-enter the station API key when changing the backend URL.".to_string(),
                );
            }
        }

        if url_changed || normalized_key.is_some() {
            self.backend_api_key = normalized_key;
        }
        self.backend_url = normalized_url;
        self.station_id = normalized_station_id;
        Ok(())
    }

    pub fn resolved_location(&self) -> GeoLocation {
        GeoLocation {
            lat: self.lat.unwrap_or(DEFAULT_LATITUDE),
            lon: self.lon.unwrap_or(DEFAULT_LONGITUDE),
            city: self
                .city
                .clone()
                .unwrap_or_else(|| DEFAULT_CITY.to_string()),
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
            .filter(|s| !s.is_empty());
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
        self.try_load().ok().flatten()
    }

    /// Like `load()`, but distinguishes "nothing saved" (`Ok(None)`) from a read/parse failure
    /// (`Err`), so update paths never overwrite a stored config they could not read.
    pub fn try_load(&self) -> Result<Option<StationConfig>, ConfigLoadError> {
        let len = match self.nvs.str_len(KEY_CONFIG) {
            Ok(Some(len)) => len,
            Ok(None) => {
                info!("No existing StationConfig found in NVS");
                return Ok(None);
            }
            Err(e) => {
                warn!("NVS read error for key '{}': {:?}", KEY_CONFIG, e);
                return Err(ConfigLoadError::Read(format!("{:?}", e)));
            }
        };
        // `len` includes the NUL terminator; allow anything NVS can hold.
        let mut buf = vec![0u8; len.max(1)];
        match self.nvs.get_str(KEY_CONFIG, &mut buf) {
            Ok(Some(json_str)) => match serde_json::from_str::<StationConfig>(json_str) {
                Ok(cfg) => {
                    info!(
                        "Loaded StationConfig from NVS: SSID='{}', City='{:?}'",
                        cfg.wifi_ssid, cfg.city
                    );
                    Ok(Some(cfg))
                }
                Err(e) => {
                    // Never log the content: it contains the Wi-Fi password and API key.
                    warn!(
                        "Failed to parse config JSON from NVS ({} bytes): {}",
                        json_str.len(),
                        e
                    );
                    Err(ConfigLoadError::Corrupt(e.to_string()))
                }
            },
            Ok(None) => {
                info!("No existing StationConfig found in NVS");
                Ok(None)
            }
            Err(e) => {
                warn!("NVS read error for key '{}': {:?}", KEY_CONFIG, e);
                Err(ConfigLoadError::Read(format!("{:?}", e)))
            }
        }
    }

    /// Returns this device's SoftAP password, generating and persisting a random one on first use.
    /// Must be called before the Wi-Fi/BT radios are started (it temporarily enables the
    /// bootloader entropy source so `esp_fill_random` yields true random numbers).
    pub fn ap_password(&mut self) -> String {
        let mut buf = [0u8; 32];
        if let Ok(Some(existing)) = self.nvs.get_str(KEY_AP_PASS, &mut buf) {
            if existing.len() >= AP_PASS_LEN && existing.len() <= 63 {
                return existing.to_string();
            }
        }

        let mut raw = [0u8; AP_PASS_LEN];
        unsafe {
            esp_idf_sys::bootloader_random_enable();
            esp_idf_sys::esp_fill_random(raw.as_mut_ptr() as *mut _, raw.len());
            esp_idf_sys::bootloader_random_disable();
        }
        let pass: String = raw
            .iter()
            .map(|b| AP_PASS_ALPHABET[(*b as usize) % AP_PASS_ALPHABET.len()] as char)
            .collect();
        match self.nvs.set_str(KEY_AP_PASS, &pass) {
            Ok(()) => info!("Generated new per-device SoftAP password"),
            Err(e) => warn!("Failed to persist SoftAP password to NVS: {:?}", e),
        }
        pass
    }

    /// Last UTC offset (seconds) reported by the weather API, so the clock shows local time
    /// after a reboot even before the first successful forecast fetch.
    pub fn last_utc_offset(&self) -> Option<i32> {
        match self.nvs.get_i32(KEY_UTC_OFFSET) {
            Ok(v) => v.filter(|o| (-14 * 3600..=14 * 3600).contains(o)),
            Err(e) => {
                warn!("NVS read error for key '{}': {:?}", KEY_UTC_OFFSET, e);
                None
            }
        }
    }

    pub fn save_utc_offset(&mut self, offset_seconds: i32) {
        if self.last_utc_offset() == Some(offset_seconds) {
            return;
        }
        match self.nvs.set_i32(KEY_UTC_OFFSET, offset_seconds) {
            Ok(()) => info!("Persisted UTC offset {}s to NVS", offset_seconds),
            Err(e) => warn!("Failed to persist UTC offset to NVS: {:?}", e),
        }
    }

    /// BLE address of the iPixel panel this station paired with (see `ble::central`).
    pub fn ble_panel_addr(&self) -> Option<String> {
        let mut buf = [0u8; 32];
        match self.nvs.get_str(KEY_BLE_PANEL, &mut buf) {
            Ok(Some(addr)) if !addr.trim().is_empty() => Some(addr.trim().to_string()),
            Ok(_) => None,
            Err(e) => {
                warn!("NVS read error for key '{}': {:?}", KEY_BLE_PANEL, e);
                None
            }
        }
    }

    pub fn save_ble_panel_addr(&mut self, addr: &str) {
        if self.ble_panel_addr().as_deref() == Some(addr) {
            return;
        }
        match self.nvs.set_str(KEY_BLE_PANEL, addr) {
            Ok(()) => info!("Pinned BLE panel address {} in NVS", addr),
            Err(e) => warn!("Failed to persist BLE panel address to NVS: {:?}", e),
        }
    }

    pub fn save(&mut self, config: &StationConfig) -> anyhow::Result<()> {
        let json_str = serde_json::to_string(config)?;
        if json_str.len() > MAX_CONFIG_JSON_LEN {
            anyhow::bail!(
                "Configuration too large to store ({} bytes, max {})",
                json_str.len(),
                MAX_CONFIG_JSON_LEN
            );
        }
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
        assert!(cfg
            .apply_wifi("   ".to_string(), "pass".to_string())
            .is_err());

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
        assert!(cfg
            .apply_backend(Some("http://api.example.com".to_string()), None, None)
            .is_err());

        // Same URL (modulo whitespace/trailing slash) + blank key keeps the existing key.
        cfg.apply_backend(
            Some(" https://api.example.com/ ".to_string()),
            Some("   ".to_string()),
            Some(" kitchen ".to_string()),
        )
        .unwrap();
        assert_eq!(cfg.wifi_ssid, "HomeNet");
        assert_eq!(cfg.city.as_deref(), Some("London"));
        assert_eq!(cfg.backend_api_key.as_deref(), Some("existing-key"));
        assert_eq!(cfg.station_id.as_deref(), Some("kitchen"));

        // Changing the URL without a new key is rejected and leaves the config untouched.
        assert!(cfg
            .apply_backend(Some("https://new.example.com".to_string()), None, None)
            .is_err());
        assert_eq!(cfg.backend_url.as_deref(), Some("https://api.example.com/"));

        cfg.apply_backend(
            Some("https://new.example.com".to_string()),
            Some("new-key".to_string()),
            None,
        )
        .unwrap();
        assert_eq!(cfg.backend_url.as_deref(), Some("https://new.example.com"));
        assert_eq!(cfg.backend_api_key.as_deref(), Some("new-key"));

        // Clearing the URL also clears the key.
        cfg.apply_backend(Some("".to_string()), None, None).unwrap();
        assert_eq!(cfg.backend_url, None);
        assert_eq!(cfg.backend_api_key, None);
    }

    #[test]
    fn test_apply_backend_validates_station_id() {
        let mut cfg = sample_config();
        for bad in ["Living Room", "kitchen.1", "b\u{fc}ro", &"a".repeat(49)] {
            assert!(cfg
                .apply_backend(cfg.backend_url.clone(), None, Some(bad.to_string()))
                .is_err());
        }
        cfg.apply_backend(cfg.backend_url.clone(), None, Some("Desk_2-a".to_string()))
            .unwrap();
        assert_eq!(cfg.station_id.as_deref(), Some("Desk_2-a"));
    }

    #[test]
    fn test_field_length_limits() {
        let mut cfg = sample_config();
        assert!(cfg.apply_wifi("a".repeat(33), String::new()).is_err());
        assert!(cfg.apply_wifi("ok".to_string(), "p".repeat(65)).is_err());
        assert!(cfg
            .apply_location(Some("c".repeat(65)), None, None, None)
            .is_err());
    }
}
