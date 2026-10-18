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

/// Fallback Geolocation: Central London
pub const DEFAULT_LATITUDE: f64 = 51.5074;
pub const DEFAULT_LONGITUDE: f64 = -0.1278;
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

/// Max GATT write chunk size in bytes (adjusted dynamically based on MTU, capped at 240)
#[allow(dead_code)]
pub const BLE_DEFAULT_CHUNK_SIZE: usize = 240;

/// Delay in milliseconds between consecutive BLE chunk writes to avoid controller buffer overrun
pub const BLE_CHUNK_DELAY_MS: u64 = 2;

// =============================================================================
// TARGET-SPECIFIC HARDWARE DEFINITIONS
// =============================================================================

/// Target 1: ESP32-C6 Station (96x32 Matrix, 16MB Flash)
pub mod station_96x32 {
    pub const MATRIX_WIDTH: usize = 96;
    pub const MATRIX_HEIGHT: usize = 32;
    pub const PIXEL_COUNT: usize = MATRIX_WIDTH * MATRIX_HEIGHT; // 3,072 pixels
    pub const RGB_FRAME_BYTES: usize = PIXEL_COUNT * 3;          // 9,216 bytes
    pub const FLASH_SIZE_MB: usize = 16;
    pub const PARTITION_TABLE: &str = "partitions_station.csv";
}

/// Target 2: ESP32-C6 Supermini (64x20 Matrix, 4MB Flash)
pub mod supermini_64x20 {
    pub const MATRIX_WIDTH: usize = 64;
    pub const MATRIX_HEIGHT: usize = 20;
    pub const PIXEL_COUNT: usize = MATRIX_WIDTH * MATRIX_HEIGHT; // 1,280 pixels
    pub const RGB_FRAME_BYTES: usize = PIXEL_COUNT * 3;          // 3,840 bytes
    pub const FLASH_SIZE_MB: usize = 4;
    pub const PARTITION_TABLE: &str = "partitions_supermini.csv";
    pub const SCREEN_ROTATION_SECS: u32 = 9;
}

// Backwards-compatible aliases for station target
pub use station_96x32::{MATRIX_HEIGHT, MATRIX_WIDTH, PIXEL_COUNT, RGB_FRAME_BYTES};
