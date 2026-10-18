use serde::Deserialize;
use log::*;

use crate::config::*;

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
    let loc = GeoLocation::default();
    info!(
        "Using configured default location: {} ({:.4}, {:.4}), Timezone: {}",
        loc.city, loc.lat, loc.lon, loc.timezone
    );
    loc
}

