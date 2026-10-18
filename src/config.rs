/// Common Network & Hardware Configuration for ESP32-C6 Weather Stations

// =============================================================================
// GENERIC NETWORK & CLOUD SERVICE SETTINGS
// =============================================================================

/// Wi-Fi Credentials
pub const WIFI_SSID: &str = "Almond 🪿";
pub const WIFI_PASS: &str = "Woofwoof245";

/// SoftAP Fallback Settings
pub const AP_SSID: &str = "WeatherStation-C6";
pub const AP_PASS: &str = "12345678";

/// Weather Configuration: fetch every 1 minute (cached in-memory at all other times)
pub const WEATHER_REFRESH_SECS: u64 = 60; // 1 minute

/// OpenWeatherMap API Key
pub const OPENWEATHERMAP_API_KEY: &str = "d0899f04c35ca313a82b36c62dcde947";

/// Fallback Geolocation: Central London
pub const DEFAULT_LATITUDE: f64 = 51.4217201;
pub const DEFAULT_LONGITUDE: f64 = -0.0344731;
pub const DEFAULT_CITY: &str = "London";
pub const DEFAULT_TIMEZONE: &str = "Europe/London";

// =============================================================================
// GENERIC BLE PERIPHERAL & GATT PROTOCOL SETTINGS
// =============================================================================

/// Target BLE peripheral device name prefix (stock iPixel controllers advertise as "LED_BLE_...")
pub const BLE_TARGET_NAME_PREFIX: &str = "LED_BLE_";

/// Specific MAC address override (leave empty "" to scan and connect to any matching prefix)
pub const BLE_TARGET_ADDR_OVERRIDE: &str = "";

/// Primary GATT characteristic UUIDs
pub const UUID_WRITE_CHAR: &str = "0000fa02-0000-1000-8000-00805f9b34fb";
pub const UUID_NOTIFY_CHAR: &str = "0000fa03-0000-1000-8000-00805f9b34fb";

/// Delay in milliseconds between consecutive BLE chunk writes to avoid controller buffer overrun
pub const BLE_CHUNK_DELAY_MS: u64 = 2;

// =============================================================================
// TARGET-SPECIFIC HARDWARE DEFINITIONS
// =============================================================================

/// Target 1: ESP32-C6 Station (96x32 Matrix)
pub mod station_96x32 {
    pub const MATRIX_WIDTH: usize = 96;
    pub const MATRIX_HEIGHT: usize = 32;
    pub const SCREEN_ROTATION_SECS: u32 = 8;
}

/// Target 2: ESP32-C6 Supermini (64x20 Matrix)
pub mod supermini_64x20 {
    pub const MATRIX_WIDTH: usize = 64;
    pub const MATRIX_HEIGHT: usize = 20;
    pub const SCREEN_ROTATION_SECS: u32 = 8;
}
