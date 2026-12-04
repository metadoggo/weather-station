use log::*;
use serde::{Deserialize, Serialize};

use crate::config::*;
use crate::services::config_store::StationConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub fn resolve_location(config: Option<&StationConfig>) -> GeoLocation {
    if let Some(cfg) = config {
        let loc = cfg.resolved_location();
        info!(
            "Using configured location: {} ({:.4}, {:.4}), Timezone: {}",
            loc.city, loc.lat, loc.lon, loc.timezone
        );
        loc
    } else {
        let loc = GeoLocation::default();
        info!(
            "Using fallback default location: {} ({:.4}, {:.4}), Timezone: {}",
            loc.city, loc.lat, loc.lon, loc.timezone
        );
        loc
    }
}
