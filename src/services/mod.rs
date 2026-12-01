pub mod backend;
pub mod backoff;
pub mod geo;
pub mod http;
pub mod network_controller;
pub mod radar;
pub mod rgb_led;
pub mod setup_button;
pub mod sun;
pub mod weather;
pub mod config_store;

pub use backend::{BackendSyncService, PresenceSnapshot};
pub use backoff::ExponentialBackoff;
pub use config_store::{BackendConfig, ConfigLoadError, ConfigStore, StationConfig};
pub use geo::{resolve_location, GeoLocation};
pub use network_controller::NetworkActivityController;
pub use radar::RadarService;
pub use rgb_led::{distance_to_rgb, RgbLedDriver};
pub use setup_button::spawn_setup_button_task;
pub use sun::{calculate_sunrise_sunset, get_daylight_phase, get_next_sun_event, DaylightPhase};
pub use weather::{
    fallback_utc_offset, fetch_weather, invalidate_weather_cache, local_day_for_epoch, HourlyForecast,
    WeatherCondition, WeatherData,
};

