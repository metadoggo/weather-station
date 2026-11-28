/// Common Network & Hardware Configuration for ESP32-C6 Weather Stations

// =============================================================================
// GENERIC NETWORK & CLOUD SERVICE SETTINGS
// =============================================================================

/// SoftAP Configuration & Captive Portal Settings
pub const AP_SSID: &str = "WeatherStation-C6";
pub const AP_PASS: &str = "12345678";
pub const AP_IP: &str = "192.168.71.1";

/// Weather Configuration: fetch every 15 minutes (cached in-memory at all other times)
pub const WEATHER_REFRESH_SECS: u64 = 900; // 15 minutes

/// Remote Backend Sync & Message Display Settings
pub const BACKEND_DEFAULT_URL: &str = "";
pub const BACKEND_DEFAULT_API_KEY: &str = "";
pub const BACKEND_DEFAULT_STATION_ID: &str = "default";
pub const PRESENCE_REPORT_INTERVAL_SECS: u64 = 60;
pub const WEATHER_DISPLAY_INTERVAL_SECS: u64 = 15;
pub const MESSAGE_BASE_DISPLAY_SECS: u64 = 15;
pub const MESSAGE_EXTRA_PER_MSG_SECS: u64 = 10;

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
pub const BLE_CHUNK_DELAY_MS: u64 = 4;

// =============================================================================
// HUMAN PRESENCE SENSOR (HLK-LD2420 mmWave Radar)
// =============================================================================

/// GPIO pin connected to HLK-LD2420 digital OUT pin (fallback GPIO mode)
pub const RADAR_PRESENCE_GPIO: u8 = 0;

/// Off-delay in seconds after human presence ceases before powering off the iPixel display
pub const RADAR_OFF_DELAY_SECS: u64 = 15;

/// UART TX pin on ESP32 connected to LD2420 RX pin
pub const RADAR_UART_TX_GPIO: u8 = 1;

/// UART RX pin on ESP32 connected to LD2420 TX pin (OT1 on v1.5.3+, OT2 on v1.5.2)
pub const RADAR_UART_RX_GPIO: u8 = 2;

/// HLK-LD2420 UART baud rate (115200 default for firmware >= v1.5.3)
pub const RADAR_UART_BAUD: u32 = 115_200;

/// Maximum detection distance in centimeters (0 to disable cutoff).
/// Configured to 800cm (8.0 meters) to match the full presence distance range.
pub const RADAR_MAX_DISTANCE_CM: u16 = 500;

/// Minimum detection distance in centimeters (0 to disable cutoff).
/// 20cm to eliminate casing/chassis proximity noise.
pub const RADAR_MIN_DISTANCE_CM: u16 = 20;

/// Minimum signal energy threshold for target distance gate (0 to disable).
pub const RADAR_MIN_ENERGY: u16 = 200;

/// Minimum signal energy threshold specifically for Gate 0 (0..75cm) due to direct antenna coupling.
pub const RADAR_GATE0_MIN_ENERGY: u16 = 15_000;

/// Onboard WS2812 RGB LED max brightness percentage (1..100%).
/// 25% provides vibrant color without blinding eye strain.
pub const ONBOARD_RGB_BRIGHTNESS_PCT: u8 = 15;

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
