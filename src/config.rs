/// Common Network & Hardware Configuration for ESP32-C6 Weather Stations

// =============================================================================
// GENERIC NETWORK & CLOUD SERVICE SETTINGS
// =============================================================================

/// SoftAP Configuration & Captive Portal Settings
pub const AP_SSID: &str = "WeatherStation-C6";
/// SoftAP password length. The password itself is generated randomly per device on
/// first boot, persisted in NVS (see `ConfigStore::ap_password`) and shown on the setup screen.
pub const AP_PASS_LEN: usize = 8;
pub const AP_IP: &str = "192.168.71.1";

/// BOOT button (GPIO9 on the ESP32-C6 DevKit and C6 Supermini, active low). Holding it for
/// `SETUP_BUTTON_HOLD_SECS` while running starts the setup hotspot next to the working Wi-Fi.
pub const SETUP_BUTTON_HOLD_SECS: u64 = 3;
/// How long a button-started setup hotspot stays up.
pub const SETUP_AP_WINDOW_SECS: u64 = 600; // 10 minutes
/// After a successful save over the hotspot, the button-started hotspot closes this much later
/// (time to save the remaining sections).
pub const SETUP_AP_SAVE_GRACE_SECS: u64 = 60;

/// Weather Configuration: fetch every 15 minutes (cached in-memory at all other times)
pub const WEATHER_REFRESH_SECS: u64 = 900; // 15 minutes

/// Remote Backend Sync Settings
pub const BACKEND_DEFAULT_URL: &str = "";
pub const BACKEND_DEFAULT_API_KEY: &str = "";
pub const PRESENCE_REPORT_INTERVAL_SECS: u64 = 60;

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

/// Minimum time between animation frames sent to the panel. The station can blast a frame in
/// ~100ms, but the iPixel only displays about one PNG frame per second: at 500ms it silently drops
/// every other frame (scroll jumps 2px, 3-step rain loops play backwards). Each frame is exactly
/// one animation step / 1px of scroll, so lowering this speeds motion up if the panel keeps up.
pub const FRAME_INTERVAL_MS: u64 = 1000;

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
pub const RADAR_MAX_DISTANCE_CM: u16 = 500;

/// Minimum detection distance in centimeters (0 to disable cutoff).
/// 20cm eliminates casing/chassis touch noise.
pub const RADAR_MIN_DISTANCE_CM: u16 = 20;

/// LD2420 distance gate width in centimeters (module reports gate centre: Gate 0 = 35cm).
pub const RADAR_GATE_WIDTH_CM: u16 = 70;

/// Last in-room gate evaluated for presence (Gate 6 = 420..490cm, ~5m room boundary).
pub const RADAR_MAX_GATE: usize = 6;

/// Minimum 500ms-averaged energy for Gate 0 (0..70cm, above empty-room antenna crosstalk ~26k).
pub const RADAR_GATE0_MIN_ENERGY: u16 = 28_000;

/// Minimum 500ms-averaged energy for Gate 1 (70..140cm; allows still sitting at ~1m while rejecting weak bleed).
pub const RADAR_GATE1_MIN_ENERGY: u16 = 4_500;

/// Minimum 500ms-averaged energy for room Gates 2..=6 (140..490cm, empty-room noise floor <= 130).
pub const RADAR_MIN_ENERGY: u16 = 300;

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
