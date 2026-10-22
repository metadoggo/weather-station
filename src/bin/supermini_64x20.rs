use std::sync::{Arc, Mutex};
use std::time::Duration;

use esp_idf_hal::gpio::{IOPin, PinDriver};
use esp_idf_hal::prelude::Peripherals;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use log::*;

use school_weather_station::ble::{run_ble_central_task, BleBridge, BleCommand};
use school_weather_station::config::supermini_64x20::{
    MATRIX_HEIGHT, MATRIX_WIDTH, SCREEN_ROTATION_SECS,
};
use school_weather_station::config::{
    ONBOARD_RGB_BRIGHTNESS_PCT, RADAR_OFF_DELAY_SECS, RADAR_UART_BAUD, WEATHER_REFRESH_SECS,
};
use school_weather_station::services::{
    distance_to_rgb, fetch_weather, get_daylight_phase, get_next_sun_event, resolve_location,
    DaylightPhase, ExponentialBackoff, NetworkActivityController, RadarService, RgbLedDriver,
    WeatherData,
};
use school_weather_station::weather::{
    render_frame_64x20, select_timeline_slots, summarize_tomorrow_school_hours, CurrentInfo,
    MatrixBuffer,
};
use school_weather_station::wifi::WifiManager;

const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

fn get_local_time_and_date(
    utc_offset_secs: i32,
) -> (&'static str, String, &'static str, String, u8, u8) {
    let mut now: libc::time_t = 0;
    unsafe {
        libc::time(&mut now);
    }

    let adjusted_now = now + (utc_offset_secs as libc::time_t);

    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::gmtime_r(&adjusted_now, &mut tm);
    }

    let wday_idx = (tm.tm_wday as usize).min(6);
    let mon_idx = (tm.tm_mon as usize).min(11);

    let day_str = DAYS[wday_idx];
    let date_day_str = format!("{}", tm.tm_mday);
    let date_mon_str = MONTHS[mon_idx];
    let time_str = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
    let hour = tm.tm_hour as u8;
    let sec = tm.tm_sec as u8;

    (day_str, date_day_str, date_mon_str, time_str, hour, sec)
}

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    // Seed initial clock to modern baseline epoch (October 2026) so TLS certificates validate before NTP sync
    let mut current_epoch: libc::time_t = 0;
    unsafe {
        libc::time(&mut current_epoch);
    }
    if current_epoch < 1700000000 {
        let tv = esp_idf_sys::timeval {
            tv_sec: 1792598000, // October 2026 baseline epoch
            tv_usec: 0,
        };
        unsafe {
            esp_idf_sys::settimeofday(&tv, core::ptr::null());
        }
    }

    // Suppress verbose NimBLE GATT / BLE stack logs (set to WARN)
    unsafe {
        esp_idf_sys::esp_log_level_set(
            b"NimBLE\0".as_ptr() as *const _,
            esp_idf_sys::esp_log_level_t_ESP_LOG_WARN,
        );
        esp_idf_sys::esp_log_level_set(
            b"esp32_nimble\0".as_ptr() as *const _,
            esp_idf_sys::esp_log_level_t_ESP_LOG_WARN,
        );
        esp_idf_sys::esp_log_level_set(
            b"NimBLEDevice\0".as_ptr() as *const _,
            esp_idf_sys::esp_log_level_t_ESP_LOG_WARN,
        );
        esp_idf_sys::esp_log_level_set(
            b"NimBLEClient\0".as_ptr() as *const _,
            esp_idf_sys::esp_log_level_t_ESP_LOG_WARN,
        );
        esp_idf_sys::esp_log_level_set(
            b"NimBLEScan\0".as_ptr() as *const _,
            esp_idf_sys::esp_log_level_t_ESP_LOG_WARN,
        );
    }

    info!("================================================================");
    info!("  ESP32-C6 Supermini Weather Station (iPixel 64x20 LED Matrix)  ");
    info!("  Rotating 4-Screen Display: Time -> Now -> Next -> Tomorrow    ");
    info!("================================================================");

    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take().ok();

    // Initialize HLK-LD2420 mmWave Radar via UART1 (GPIO 1 TX -> Radar RX, GPIO 2 RX <- Radar TX)
    let radar = RadarService::new();
    let tx_pin = peripherals.pins.gpio1.downgrade();
    let rx_pin = peripherals.pins.gpio2.downgrade();
    if let Err(e) = radar.start_worker(peripherals.uart1, tx_pin, rx_pin, RADAR_UART_BAUD) {
        error!("Failed to start HLK-LD2420 Radar UART driver: {:?}", e);
    }

    // Initialize onboard WS2812 RGB LED on GPIO 8 (RMT channel 0) and status indicator on GPIO 15
    let mut rgb_led = RgbLedDriver::new(peripherals.rmt.channel0, peripherals.pins.gpio8)?;
    let mut led_gpio15 = PinDriver::output(peripherals.pins.gpio15)?;
    let _ = led_gpio15.set_low(); // Start with LED OFF
    info!("💡 Onboard WS2812 RGB LED (GPIO 8) & status LED (GPIO 15) initialized");

    // 1. Connect to Wi-Fi
    let wifi_mgr = WifiManager::new(peripherals.modem, sys_loop, nvs)?;
    let local_ip = wifi_mgr.ip_address.clone();
    info!("Wi-Fi connection established. Local IP: {}", local_ip);

    // 2. Initialize SNTP for live time synchronization with authoritative NTP pool servers
    let sntp_conf = SntpConf::default();
    let _sntp = EspSntp::new_with_callback(&sntp_conf, |duration| {
        info!(
            "🕒 Authoritative time synchronized via NTP (pool.ntp.org, epoch: {})",
            duration.as_secs()
        );
    })?;
    info!("SNTP time client initialized with global NTP pool (pool.ntp.org)");

    // Wait for SNTP initial sync (up to 10 seconds)
    for i in 0..100 {
        let mut now: libc::time_t = 0;
        unsafe {
            libc::time(&mut now);
        }
        if now > 1700000000 {
            info!(
                "SNTP time successfully synchronized from authoritative timeserver in {}ms (epoch: {})",
                i * 100,
                now
            );
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    // 3. Load configured default geolocation (latitude/longitude from config)
    let location = Arc::new(resolve_location());

    // 4. Initialize weather store with baseline school day data wrapped in Arc to avoid deep cloning
    let weather_store = Arc::new(Mutex::new(Arc::new(WeatherData::default_school_day())));

    // 5. Initialize BLE Command Pipeline & Bridge for 64x20 Matrix
    // Starting BLE after Wi-Fi prevents 2.4GHz antenna contention during Wi-Fi association
    let (bridge, ble_rx) = BleBridge::with_dimensions(16, MATRIX_WIDTH, MATRIX_HEIGHT);
    let bridge = Arc::new(bridge);

    let ble_stats = bridge.stats.clone();
    std::thread::Builder::new()
        .name("ble_central".into())
        .stack_size(16384)
        .spawn(move || {
            run_ble_central_task(ble_stats, ble_rx);
        })?;

    // 6. Background Weather Sync Task coordinated by NetworkActivityController
    // Network activity is paused when presence is NONE, and restarted when presence is detected.
    let network_controller = NetworkActivityController::new(false);
    let net_ctrl_bg = network_controller.clone();
    let loc_bg = location.clone();
    let weather_bg = weather_store.clone();
    std::thread::Builder::new()
        .name("weather_sync".into())
        .stack_size(16384)
        .spawn(move || {
            let mut backoff = ExponentialBackoff::from_secs(5, WEATHER_REFRESH_SECS);
            loop {
                // Wait until network activity is enabled (presence != NONE)
                net_ctrl_bg.wait_until_enabled();

                info!("[Supermini 64x20] Requesting live weather forecast from Open-Meteo...");
                let _ = led_gpio15.set_high();
                let fetch_result = fetch_weather(&loc_bg);
                let _ = led_gpio15.set_low();

                match fetch_result {
                    Ok(data) => {
                        info!(
                            "[Supermini 64x20] Live weather forecast updated ({} hours)!",
                            data.hourly.len()
                        );
                        *weather_bg.lock().unwrap() = Arc::new(data);
                        backoff.success();
                        let _ = net_ctrl_bg
                            .wait_timeout_or_interrupted(Duration::from_secs(WEATHER_REFRESH_SECS));
                    }
                    Err(e) => {
                        let delay = backoff.fail();
                        warn!(
                            "[Supermini 64x20] Weather fetch attempt failed (failure #{}): {:?}. Retrying in {:?}...",
                            backoff.failures(),
                            e,
                            delay
                        );
                        let _ = net_ctrl_bg.wait_timeout_or_interrupted(delay);
                    }
                }
            }
        })?;

    // 8. Main 64x20 Display & Rotation Loop
    info!("Entering 64x20 display rotation loop (9s cadence)...");
    let mut matrix_buffer = MatrixBuffer::new(MATRIX_WIDTH, MATRIX_HEIGHT);
    let mut last_frame_pixels = Vec::new();

    let mut second_counter: u32 = 0;
    let mut last_minute: i32 = -1;
    let mut last_brightness: Option<u8> = None;
    let mut last_power: Option<bool> = None;
    let mut last_presence_active: Option<bool> = None;
    let mut last_presence_time: Option<std::time::Instant> = Some(std::time::Instant::now());
    let mut last_presence_log_time = std::time::Instant::now();
    let mut was_connected = false;

    loop {
        let (utc_offset, current_weather) = {
            let guard = weather_store.lock().unwrap();
            (guard.utc_offset_seconds, guard.clone()) // Atomic refcount bump, zero heap allocation
        };

        let (day_str, date_day_str, date_mon_str, time_str, current_hour, current_sec) =
            get_local_time_and_date(utc_offset);

        // 1. Read HLK-LD2420 radar presence sensor via UART telemetry
        let pin_detected = radar.is_present();
        let now_instant = std::time::Instant::now();
        if pin_detected {
            last_presence_time = Some(now_instant);
        }

        let is_presence_active = match last_presence_time {
            Some(t) => now_instant.duration_since(t) < Duration::from_secs(RADAR_OFF_DELAY_SECS),
            None => false,
        };

        // Synchronize onboard WS2812 RGB LED with human presence & distance:
        // WS2812 RGB LED (GPIO 8): ranges from Red (0.2m) to Ice Blue (8.0m) when detected, immediately OFF when NONE
        rgb_led.update_presence(
            pin_detected,
            radar.distance_cm(),
            ONBOARD_RGB_BRIGHTNESS_PCT,
        );

        // Calculate solar elevation angle and daylight phase
        let mut now_epoch: libc::time_t = 0;
        unsafe {
            libc::time(&mut now_epoch);
        }

        let (daylight_phase, sun_elevation) = if now_epoch > 1700000000 {
            get_daylight_phase(location.lat, location.lon, now_epoch as i64)
        } else {
            (DaylightPhase::Day, 45.0)
        };
        let target_brightness = daylight_phase.target_brightness_pct();

        // Display power is ON only if human presence is active AND daylight phase > 0%
        let desired_power = is_presence_active && target_brightness > 0;

        // Frequent presence telemetry log (every 2s or on state transition)
        let hold_remaining = match last_presence_time {
            Some(t) => RADAR_OFF_DELAY_SECS.saturating_sub(now_instant.duration_since(t).as_secs()),
            None => 0,
        };
        let is_state_transition = last_presence_active != Some(is_presence_active);

        // Control screen rotation and network activity on presence state transitions
        if is_state_transition {
            if is_presence_active {
                info!("🎯 Presence detected: restarting screen rotation at Screen 0 and network activity");
                second_counter = 0;
                last_frame_pixels.clear();
                network_controller.restart_network();
            } else {
                info!("🚶 Presence is NONE: disabling screen rotation and all network activity");
                network_controller.disable_network();
            }
        }

        if is_state_transition || last_presence_log_time.elapsed() >= Duration::from_secs(2) {
            last_presence_log_time = now_instant;
            last_presence_active = Some(is_presence_active);
            let (r, g, b) = if pin_detected {
                distance_to_rgb(radar.distance_cm(), ONBOARD_RGB_BRIGHTNESS_PCT)
            } else {
                (0, 0, 0)
            };
            // info!(
            //     "🎯 Presence: {} | Radar: {} | Dist: {}cm | Energy: {} | LED: #{:02X}{:02X}{:02X} | Hold: {}s | Display: {}",
            //     if is_presence_active { "ACTIVE" } else { "IDLE" },
            //     if pin_detected { "DETECTED" } else { "NONE" },
            //     radar.distance_cm(),
            //     radar.energy(),
            //     r, g, b,
            //     hold_remaining,
            //     if desired_power { "ON" } else { "OFF" }
            // );
        }

        // Automatically sync power state and brightness with BLE matrix
        let is_connected = bridge.is_connected();
        if is_connected {
            let power_changed = last_power != Some(desired_power);
            let brightness_changed = desired_power && last_brightness != Some(target_brightness);
            let needs_update = !was_connected || power_changed || brightness_changed;

            if needs_update {
                if desired_power {
                    info!(
                        "💡 Human presence active! Powering display ON (brightness: {}%).",
                        target_brightness
                    );
                    let _ = bridge.send_command(BleCommand::SetPower(true));
                    let _ = bridge.send_command(BleCommand::SetBrightness(target_brightness));
                    last_frame_pixels.clear(); // Force immediate redraw on wake
                } else {
                    if !is_presence_active {
                        info!("🚶 No human presence detected. Powering display OFF.");
                    } else {
                        info!("🌙 Night phase (0%). Powering display OFF.");
                    }
                    last_frame_pixels.clear();
                    let _ = bridge.send_command(BleCommand::SetPower(false));
                }
                last_power = Some(desired_power);
                last_brightness = Some(target_brightness);
            }
        }
        was_connected = is_connected;

        // Blinking colon every second (toggles on every real clock second: 1s ON, 1s OFF)
        let colon_blink = (current_sec % 2) == 0;

        let (next_sun_is_sunrise, next_sun_time_str) =
            get_next_sun_event(location.lat, location.lon, now_epoch as i64, utc_offset);

        let current_info = CurrentInfo {
            day_str,
            date_day_str,
            date_mon_str,
            time_str: time_str.clone(),
            colon_blink,
            next_sun_is_sunrise,
            next_sun_time_str,
        };

        // Extract minute for timeline forecasting
        let minute = time_str[3..5].parse::<u8>().unwrap_or(0);

        // Select timeline slots (Slot 0 = NOW, Slot 1 = NEXT active hour)
        let slots = select_timeline_slots(&current_weather, current_hour, minute);

        // Summarize tomorrow's school day hours (8am - 5pm)
        let tomorrow_summary = summarize_tomorrow_school_hours(&current_weather);

        // Rotate screens every 8 seconds (each tick is 500ms, so 16 ticks per screen)
        // When presence is NONE, screen rotation is disabled (held at Screen 0)
        let ticks_per_screen = (SCREEN_ROTATION_SECS * 2) as u32;
        let screen_index = if !is_presence_active {
            0
        } else {
            ((second_counter / ticks_per_screen) % 4) as usize
        };

        // Render and stream frames to BLE matrix
        if is_connected && desired_power {
            // Render the active screen onto the 64x20 matrix buffer
            render_frame_64x20(
                &mut matrix_buffer,
                &current_info,
                &slots,
                &tomorrow_summary,
                screen_index,
            );

            // Frame deduplication: only clone and blast if rendered pixels actually changed!
            if matrix_buffer.pixels != last_frame_pixels {
                last_frame_pixels.clone_from(&matrix_buffer.pixels);
                let _ = bridge.send_command(BleCommand::FrameRgb {
                    rgb: matrix_buffer.pixels.clone(),
                    width: MATRIX_WIDTH,
                    height: MATRIX_HEIGHT,
                });
            }
        }

        // Log minute heartbeat
        let current_min = time_str[3..5].parse::<i32>().unwrap_or(-1);
        if current_min != last_minute {
            last_minute = current_min;
            // let screen_names = [
            //     "Date/Time",
            //     "Weather NOW",
            //     "Weather NEXT",
            //     "Weather TOMORROW",
            // ];
            // info!(
            //     "[Supermini 64x20 Heartbeat] Time: {} | Screen: {} | Presence: {} (dist: {}cm, energy: {}) | Power: {} | Sun: {:.1}° ({}) | Brightness: {}% | BLE: {}",
            //     time_str,
            //     screen_names[screen_index],
            //     if pin_detected { "DETECTED" } else if is_presence_active { "HOLD" } else { "NONE" },
            //     radar.distance_cm(),
            //     radar.energy(),
            //     if desired_power { "ON" } else { "OFF" },
            //     sun_elevation,
            //     daylight_phase.name(),
            //     target_brightness,
            //     if bridge.is_connected() { "CONNECTED" } else { "SCANNING" }
            // );
        }

        if desired_power {
            std::thread::sleep(Duration::from_millis(500));
            second_counter = second_counter.wrapping_add(1);
        } else {
            // High-frequency polling (every 100ms) while asleep so radar wakeups are immediate
            for _ in 0..10 {
                if radar.is_present() {
                    last_presence_time = Some(std::time::Instant::now());
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            // Screen rotation is disabled when presence is NONE (do not increment second_counter)
        }
    }
}
