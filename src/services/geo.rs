use serde::Deserialize;
use log::*;

use crate::config::*;
use super::backoff::{retry_with_backoff, ExponentialBackoff};
use super::http::http_get;

#[derive(Debug, Clone, Deserialize)]
pub struct GeoLocation {
    pub lat: f64,
    pub lon: f64,
    pub city: String,
    pub timezone: String,
}

impl Default for GeoLocation {
    fn default() -> Self {
        Self {
            lat: DEFAULT_LATITUDE,
            lon: DEFAULT_LONGITUDE,
            city: DEFAULT_CITY.to_string(),
            timezone: DEFAULT_TIMEZONE.to_string(),
        }
    }
}

pub fn resolve_location() -> GeoLocation {
    info!("Resolving approximate location from IP address with exponential backoff...");
    let backoff = ExponentialBackoff::from_secs(1, 8);
    let result = retry_with_backoff("IP-Location", backoff, 4, || {
        let json_str = http_get("http://ip-api.com/json/")?;
        #[derive(Deserialize)]
        struct IpApiResponse {
            status: Option<String>,
            lat: Option<f64>,
            lon: Option<f64>,
            city: Option<String>,
            timezone: Option<String>,
        }

        let resp: IpApiResponse = serde_json::from_str(&json_str)?;
        if resp.status.as_deref() != Some("success") {
            anyhow::bail!("IP-API returned non-success status: {:?}", resp.status);
        }

        let loc = GeoLocation {
            lat: resp.lat.unwrap_or(DEFAULT_LATITUDE),
            lon: resp.lon.unwrap_or(DEFAULT_LONGITUDE),
            city: resp.city.unwrap_or_else(|| DEFAULT_CITY.to_string()),
            timezone: resp.timezone.unwrap_or_else(|| DEFAULT_TIMEZONE.to_string()),
        };
        info!(
            "Location resolved: {} ({:.4}, {:.4}), Timezone: {}",
            loc.city, loc.lat, loc.lon, loc.timezone
        );
        Ok(loc)
    });

    match result {
        Ok(loc) => loc,
        Err(e) => {
            warn!(
                "All IP geolocation attempts failed: {:?}, falling back to Central London",
                e
            );
            GeoLocation::default()
        }
    }
}
