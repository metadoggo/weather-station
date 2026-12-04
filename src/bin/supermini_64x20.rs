use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use esp_idf_hal::gpio::{IOPin, PinDriver};
use esp_idf_hal::prelude::Peripherals;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SntpConf, SyncStatus};
use log::*;

use weather_station::ble::{run_ble_central_task, BleBridge, BleCommand};
use weather_station::config::supermini_64x20::{MATRIX_HEIGHT, MATRIX_WIDTH};
use weather_station::config::{
    FRAME_INTERVAL_MS, ONBOARD_RGB_BRIGHTNESS_PCT, RADAR_OFF_DELAY_SECS, RADAR_UART_BAUD,
    WEATHER_REFRESH_SECS,
};
use weather_station::services::{
    fallback_utc_offset, fetch_weather, get_daylight_phase, get_next_sun_event,
    local_day_for_epoch, spawn_setup_button_task, BackendSyncService, ConfigStore, DaylightPhase,
    ExponentialBackoff, NetworkActivityController, PresenceSnapshot, RadarService, RgbLedDriver,
    WeatherData,
};
use weather_station::weather::{
    render_adaptive, render_setup_screen, CurrentInfo, DisplayStyle, MatrixBuffer,
};
use weather_station::web::WebServer;
use weather_station::wifi::WifiManager;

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

/// Longest the main loop waits for the previous frame to reach the panel before rendering anyway.
const FRAME_WAIT_MAX_MS: u64 = 3000;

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
    let nvs = EspDefaultNvsPartition::take()?;
    let config_store = ConfigStore::new(nvs.clone())?;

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

    // 1. Initialize Wi-Fi Manager and launch Embedded Web Server
    let wifi_mgr = Arc::new(WifiManager::new(
        peripherals.modem,
        sys_loop,
        Some(nvs),
        config_store,
    )?);
    let _web_server = WebServer::start(wifi_mgr.clone())?;
    // Long-press BOOT (GPIO9) to open the setup hotspot while Wi-Fi is working.
    if let Err(e) = spawn_setup_button_task(peripherals.pins.gpio9, wifi_mgr.clone()) {
        error!("Failed to start BOOT button watcher: {:?}", e);
    }
    let wifi_status = wifi_mgr.status();
    info!(
        "Wi-Fi Manager ready. Connected: {}, AP Active: {}",
        wifi_status.is_connected, wifi_status.is_ap_active
    );

    // 2. Initialize SNTP for live time synchronization with authoritative NTP pool servers
    let sntp_synced = Arc::new(AtomicBool::new(false));
    let sntp_synced_cb = sntp_synced.clone();
    let sntp_conf = SntpConf::default();
    let _sntp = EspSntp::new_with_callback(&sntp_conf, move |duration| {
        sntp_synced_cb.store(true, Ordering::SeqCst);
        info!(
            "🕒 Authoritative time synchronized via NTP (pool.ntp.org, epoch: {})",
            duration.as_secs()
        );
    })?;
    info!("SNTP time client initialized with global NTP pool (pool.ntp.org)");

    // Wait for SNTP initial sync (up to 10 seconds)
    for i in 0..100 {
        if sntp_synced.load(Ordering::SeqCst) || _sntp.get_sync_status() == SyncStatus::Completed {
            sntp_synced.store(true, Ordering::SeqCst);
            let mut now: libc::time_t = 0;
            unsafe {
                libc::time(&mut now);
            }
            info!(
                "SNTP time successfully synchronized from authoritative timeserver in {}ms (epoch: {})",
                i * 100,
                now
            );
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    // 3. Weather store starts empty (renderers show "--") until the first live forecast arrives;
    // wrapped in Arc to avoid deep cloning
    let weather_store = Arc::new(Mutex::new(Arc::new(WeatherData::default())));

    // 4. Initialize BLE Command Pipeline & Bridge for 64x20 Matrix
    // Starting BLE after Wi-Fi prevents 2.4GHz antenna contention during Wi-Fi association
    let (bridge, ble_rx) = BleBridge::with_dimensions(16, MATRIX_WIDTH, MATRIX_HEIGHT);
    let bridge = Arc::new(bridge);

    let ble_stats = bridge.stats.clone();
    let ble_config_store = wifi_mgr.config_store();
    std::thread::Builder::new()
        .name("ble_central".into())
        .stack_size(16384)
        .spawn(move || {
            run_ble_central_task(ble_stats, ble_rx, Some(ble_config_store));
        })?;

    // 5. Background Weather Sync Task coordinated by NetworkActivityController
    // Network activity is paused when presence is NONE, and restarted when presence is detected.
    let network_controller = NetworkActivityController::new(false);
    wifi_mgr.set_network_controller(network_controller.clone());

    let backend_sync = BackendSyncService::new();
    wifi_mgr.set_backend_sync(backend_sync.clone());
    backend_sync.start_workers(wifi_mgr.clone())?;

    let net_ctrl_bg = network_controller.clone();
    let weather_bg = weather_store.clone();
    let wifi_bg = wifi_mgr.clone();
    std::thread::Builder::new()
        .name("weather_sync".into())
        .stack_size(16384)
        .spawn(move || {
            let mut backoff = ExponentialBackoff::from_secs(5, WEATHER_REFRESH_SECS);
            loop {
                // Wait until network activity is enabled (presence != NONE)
                net_ctrl_bg.wait_until_enabled();

                // Only fetch weather if Wi-Fi STA is currently connected
                if !wifi_bg.is_connected() {
                    let _ = net_ctrl_bg.wait_timeout_or_interrupted(Duration::from_secs(3));
                    continue;
                }

                let loc_bg = wifi_bg.location();
                info!("[Supermini 64x20] Requesting live weather forecast from Open-Meteo...");
                let _ = led_gpio15.set_high();
                let fetch_result = fetch_weather(&loc_bg);
                let _ = led_gpio15.set_low();

                match fetch_result {
                    Ok(data) => {
                        if data.local_day.is_some() {
                            wifi_bg
                                .config_store()
                                .lock()
                                .unwrap()
                                .save_utc_offset(data.utc_offset_seconds);
                        }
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
    // Animation/scroll step: advances only once the previous frame has reached the panel.
    let mut anim_tick: u32 = 0;
    // When the current animation step was rendered; the next one waits `FRAME_INTERVAL_MS`.
    let mut last_anim_step: Option<std::time::Instant> = None;
    // Frame-delivery counters at the last heartbeat, and main-loop waits since then.
    let mut last_frame_stats = bridge.frame_stats();
    let mut frame_wait_timeouts: u32 = 0;
    let mut last_frame_stats_time = std::time::Instant::now();
    let mut last_minute: i32 = -1;
    let mut last_brightness: Option<u8> = None;
    let mut last_power: Option<bool> = None;
    let mut last_presence_active: Option<bool> = None;
    let mut last_presence_time: Option<std::time::Instant> = Some(std::time::Instant::now());
    let mut last_presence_log_time = std::time::Instant::now();
    let mut was_connected = false;
    let mut last_connection_epoch: u32 = 0;
    let mut last_power_off_sync = std::time::Instant::now();
    let mut power_off_sync_count: u8 = 0;
    let mut last_frame_sent_time: Option<std::time::Instant> = None;
    let mut cached_solar_key: Option<(i32, i32, i32, i32, bool)> = None;
    let mut cached_solar_val: (DaylightPhase, f64, bool, String) =
        (DaylightPhase::Day, 45.0, true, "06:00".to_string());
    // UTC offset to use until a live forecast (which carries the authoritative offset) arrives.
    let stored_utc_offset = wifi_mgr.config_store().lock().unwrap().last_utc_offset();

    loop {
        // 0. Auto-detect iPixel dimension from BLE query and adapt matrix buffer / styling
        let (detected_width, detected_height) = bridge.matrix_dimensions();
        if detected_width > 0
            && detected_height > 0
            && (detected_width != matrix_buffer.width || detected_height != matrix_buffer.height)
        {
            let style = DisplayStyle::from_dimensions(detected_width, detected_height);
            info!(
                "🎯 Auto-detected iPixel LED matrix resolution: {}x{} -> Activating display styling {:?}",
                detected_width, detected_height, style
            );
            matrix_buffer = MatrixBuffer::new(detected_width, detected_height);
            last_frame_pixels.clear();
            last_frame_sent_time = None;
            second_counter = 0;
            anim_tick = 0;
        }

        let (utc_offset, current_weather) = {
            let mut guard = weather_store.lock().unwrap();
            let mut now: libc::time_t = 0;
            unsafe {
                libc::time(&mut now);
            }
            let utc_offset = if guard.local_day.is_some() {
                guard.utc_offset_seconds
            } else {
                // No live forecast yet: use the last offset reported by the weather API (the
                // location timezone silently defaults to Europe/London when unset, so it must not
                // override a stored offset), else derive it from the timezone, else UTC.
                stored_utc_offset
                    .or_else(|| fallback_utc_offset(&wifi_mgr.location().timezone, now as i64))
                    .unwrap_or(0)
            };
            // After local midnight, re-base the cached forecast on the new date so "today" never
            // shows yesterday's hours (only once the clock is trustworthy).
            if sntp_synced.load(Ordering::Relaxed) {
                let today = local_day_for_epoch(now as i64, utc_offset);
                if let Some(rolled) = guard.rolled_to_local_day(today) {
                    info!(
                        "Local date advanced since last forecast fetch; rolling forecast over ({} hours left)",
                        rolled.hourly.len()
                    );
                    *guard = Arc::new(rolled);
                }
            }
            (utc_offset, guard.clone()) // Atomic refcount bump, zero heap allocation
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

        let is_ap_active = wifi_mgr.is_ap_active();

        // Synchronize onboard WS2812 RGB LED:
        // In Setup/AP mode: warm pulsing amber (R=255, G=120, B=0)
        // In Normal mode: radar presence responsive
        if is_ap_active {
            // `second_counter` ticks every 500ms: toggle once per second.
            let (r, g, b) = if (second_counter / 2) % 2 == 0 {
                (255, 120, 0)
            } else {
                (80, 40, 0)
            };
            rgb_led.set_rgb(r, g, b);
        } else {
            rgb_led.update_presence(
                pin_detected,
                radar.distance_cm(),
                ONBOARD_RGB_BRIGHTNESS_PCT,
            );
        }

        // Calculate solar elevation angle and daylight phase
        let mut now_epoch: libc::time_t = 0;
        unsafe {
            libc::time(&mut now_epoch);
        }

        let is_time_synced = if sntp_synced.load(Ordering::Relaxed) {
            true
        } else if _sntp.get_sync_status() == SyncStatus::Completed {
            sntp_synced.store(true, Ordering::SeqCst);
            true
        } else {
            false
        };

        let location = wifi_mgr.location();
        let current_min = time_str[3..5].parse::<i32>().unwrap_or(-1);
        let solar_key = (
            current_min,
            utc_offset,
            (location.lat * 1000.0) as i32,
            (location.lon * 1000.0) as i32,
            is_time_synced,
        );
        if cached_solar_key != Some(solar_key) {
            cached_solar_key = Some(solar_key);
            let (phase, elev) = if is_time_synced {
                get_daylight_phase(location.lat, location.lon, now_epoch as i64)
            } else {
                (DaylightPhase::Day, 45.0)
            };
            let (next_is_rise, next_time_str) =
                get_next_sun_event(location.lat, location.lon, now_epoch as i64, utc_offset);
            cached_solar_val = (phase, elev, next_is_rise, next_time_str);
        }

        let (daylight_phase, sun_elevation, next_sun_is_sunrise, ref next_sun_time_str) =
            cached_solar_val;
        let target_brightness = if is_ap_active {
            60 // Clear visibility during setup
        } else {
            daylight_phase.target_brightness_pct()
        };

        // Display power is ON if AP setup is active OR (presence active AND daylight phase > 0%)
        let desired_power = is_ap_active || (is_presence_active && target_brightness > 0);

        let is_state_transition = last_presence_active != Some(is_presence_active);

        backend_sync.update_presence(
            PresenceSnapshot {
                is_present: is_presence_active,
                distance_cm: radar.distance_cm(),
                energy: radar.energy(),
                display_power: desired_power,
                matrix_width: matrix_buffer.width,
                matrix_height: matrix_buffer.height,
            },
            is_state_transition,
        );

        // Control screen rotation and network activity on presence state transitions
        if is_state_transition {
            if is_presence_active {
                info!("🎯 Presence detected: restarting screen rotation and network activity");
                second_counter = 0;
                anim_tick = 0;
                last_frame_pixels.clear();
                last_frame_sent_time = None;
                last_anim_step = None;
                network_controller.restart_network();
            } else {
                info!("🚶 Presence is NONE: disabling screen rotation and all network activity");
                network_controller.disable_network();
            }
        }

        if is_state_transition || last_presence_log_time.elapsed() >= Duration::from_secs(2) {
            last_presence_log_time = now_instant;
            last_presence_active = Some(is_presence_active);
        }

        // Automatically sync power state and brightness with BLE matrix
        let is_connected = bridge.is_connected();
        let current_epoch = bridge.connection_epoch();
        let connection_restarted = current_epoch != last_connection_epoch;
        if connection_restarted {
            last_connection_epoch = current_epoch;
        }

        if is_connected {
            let power_changed = last_power != Some(desired_power);
            let brightness_changed = desired_power && last_brightness != Some(target_brightness);
            let needs_update =
                !was_connected || connection_restarted || power_changed || brightness_changed;

            if needs_update {
                power_off_sync_count = 0;
                if desired_power {
                    info!(
                        "💡 Human presence active! Powering display ON (brightness: {}%).",
                        target_brightness
                    );
                    let _ = bridge.send_command(BleCommand::SetPower(true));
                    let _ = bridge.send_command(BleCommand::SetBrightness(target_brightness));
                    last_frame_pixels.clear(); // Force immediate redraw on wake
                    last_frame_sent_time = None;
                    last_anim_step = None;
                } else {
                    if !is_presence_active {
                        info!("🚶 No human presence detected. Powering display OFF.");
                    } else {
                        info!("🌙 Night phase (0%). Powering display OFF.");
                    }
                    // Blast a black frame immediately so physical LED matrix turns completely dark
                    matrix_buffer.clear();
                    last_frame_pixels.clear();
                    last_frame_sent_time = None;
                    let _ = bridge.send_command(BleCommand::FrameRgb {
                        rgb: matrix_buffer.pixels.clone(),
                        width: matrix_buffer.width,
                        height: matrix_buffer.height,
                    });
                    let _ = bridge.send_command(BleCommand::SetPower(false));
                    last_power_off_sync = now_instant;
                }
                last_power = Some(desired_power);
                last_brightness = Some(target_brightness);
            } else if !desired_power
                && power_off_sync_count < 3
                && last_power_off_sync.elapsed() >= Duration::from_secs(10)
            {
                // Bounded sleep reinforcement (max 3 retries): ensures display stays off
                // without waking the BLE radio all night.
                last_power_off_sync = now_instant;
                power_off_sync_count += 1;
                let _ = bridge.send_command(BleCommand::SetPower(false));
            }
        }
        was_connected = is_connected;

        // Render and stream frames to BLE matrix using adaptive display styling
        let mut active_screen_name = "Off";
        let mut active_style =
            DisplayStyle::from_dimensions(matrix_buffer.width, matrix_buffer.height);

        // Wait (bounded) for the previous frame to finish blasting, so every animation step is
        // shown: if the BLE link is slower than the 500ms tick the frame rate drops, but frames
        // are never skipped (skipping every other frame of a 3-step loop makes rain fall upwards).
        // Pace animation steps to what the panel can display (see `FRAME_INTERVAL_MS`). The 50ms
        // slack keeps a 500ms loop landing on every second tick rather than every third.
        let mut frame_ready = last_anim_step
            .map(|t| {
                t.elapsed() + Duration::from_millis(50) >= Duration::from_millis(FRAME_INTERVAL_MS)
            })
            .unwrap_or(true);
        if frame_ready && is_connected && desired_power {
            let wait_start = std::time::Instant::now();
            while bridge.frame_in_flight() && bridge.is_connected() {
                if wait_start.elapsed() >= Duration::from_millis(FRAME_WAIT_MAX_MS) {
                    frame_ready = false;
                    frame_wait_timeouts += 1;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        if is_connected && desired_power && frame_ready {
            if is_ap_active {
                let st = wifi_mgr.status();
                render_setup_screen(
                    &mut matrix_buffer,
                    &st.ap_ssid,
                    &st.ap_pass,
                    &st.ap_ip,
                    second_counter,
                );
                active_screen_name = "WifiSetup";
            } else {
                // Blinking colon every second (toggles on every real clock second: 1s ON, 1s OFF)
                let colon_blink = (current_sec % 2) == 0;
                let minute = current_min.max(0) as u8;
                // Until SNTP has synced the clock only holds the seeded boot epoch, so show
                // placeholders instead of a made-up time and date.
                let current_info = if is_time_synced {
                    CurrentInfo {
                        day_str,
                        date_day_str,
                        date_mon_str,
                        time_str: time_str.clone(),
                        colon_blink,
                        next_sun_is_sunrise,
                        next_sun_time_str: next_sun_time_str.clone(),
                    }
                } else {
                    CurrentInfo {
                        day_str: "---",
                        date_day_str: "--".to_string(),
                        date_mon_str: "---",
                        time_str: "--:--".to_string(),
                        colon_blink: true,
                        next_sun_is_sunrise,
                        next_sun_time_str: "--:--".to_string(),
                    }
                };
                let render_result = render_adaptive(
                    &mut matrix_buffer,
                    &current_info,
                    &current_weather,
                    current_hour,
                    minute,
                    second_counter,
                    anim_tick,
                    is_presence_active,
                );
                active_screen_name = render_result.screen_or_panel_name;
                active_style = render_result.style;
            }

            // Frame deduplication with periodic keyframe refresh:
            // Only mark as sent if queued successfully so dropped frames retry on the next tick.
            let needs_keyframe = last_frame_sent_time
                .map(|t| t.elapsed() >= Duration::from_secs(10))
                .unwrap_or(true);
            if matrix_buffer.pixels != last_frame_pixels || needs_keyframe {
                if bridge
                    .send_command(BleCommand::FrameRgb {
                        rgb: matrix_buffer.pixels.clone(),
                        width: matrix_buffer.width,
                        height: matrix_buffer.height,
                    })
                    .is_ok()
                {
                    last_frame_pixels.clone_from(&matrix_buffer.pixels);
                    last_frame_sent_time = Some(now_instant);
                    anim_tick = anim_tick.wrapping_add(1);
                    last_anim_step = Some(now_instant);
                }
            } else {
                // Identical frame (nothing to send): still advance to the next step.
                anim_tick = anim_tick.wrapping_add(1);
                last_anim_step = Some(now_instant);
            }
        }

        // Minute heartbeat tracker
        if current_min != last_minute {
            last_minute = current_min;
            info!(
                "[Weather Station Heartbeat] Display: {:?} ({}x{}) | Screen: {} | Time: {} | Day: {} | Presence: {} | Power: {} | Sun: {:.1}° ({}) | Brightness: {}% | BLE: {}",
                active_style,
                matrix_buffer.width,
                matrix_buffer.height,
                active_screen_name,
                time_str,
                day_str,
                if pin_detected { "DETECTED" } else if is_presence_active { "HOLD" } else { "NONE" },
                if desired_power { "ON" } else { "OFF" },
                sun_elevation,
                daylight_phase.name(),
                target_brightness,
                if bridge.is_connected() { "CONNECTED" } else { "SCANNING" }
            );

            let fs = bridge.frame_stats();
            let blasts = fs.blasts.wrapping_sub(last_frame_stats.blasts);
            let blast_ms = fs
                .blast_ms_total
                .wrapping_sub(last_frame_stats.blast_ms_total);
            let bytes = fs.bytes_total.wrapping_sub(last_frame_stats.bytes_total);
            let superseded = fs.superseded.wrapping_sub(last_frame_stats.superseded);
            last_frame_stats = fs;
            let window_secs = last_frame_stats_time.elapsed().as_secs_f32().max(0.001);
            last_frame_stats_time = now_instant;
            if blasts > 0 {
                info!(
                    "[BLE Frames] {} sent in {:.0}s (~{:.2} fps) | avg {} ms, {} bytes ({} chunks of {}B) per frame | superseded: {} | wait timeouts: {}",
                    blasts,
                    window_secs,
                    blasts as f32 / window_secs,
                    blast_ms / blasts,
                    bytes / blasts,
                    (bytes / blasts).div_ceil(fs.chunk_size.max(1)),
                    fs.chunk_size,
                    superseded,
                    frame_wait_timeouts,
                );
            }
            frame_wait_timeouts = 0;
        }

        if desired_power {
            std::thread::sleep(Duration::from_millis(500));
            second_counter = second_counter.wrapping_add(1);
        } else {
            // High-frequency polling (every 100ms) while asleep so radar wakeups or AP mode changes are immediate
            for _ in 0..10 {
                if radar.is_present() {
                    last_presence_time = Some(std::time::Instant::now());
                    rgb_led.update_presence(true, radar.distance_cm(), ONBOARD_RGB_BRIGHTNESS_PCT);
                    break;
                }
                if wifi_mgr.is_ap_active() != is_ap_active {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            // Screen rotation is disabled when presence is NONE (do not increment second_counter)
        }
    }
}
