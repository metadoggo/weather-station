use std::sync::{Arc, Mutex};
use std::time::Duration;

use esp_idf_hal::prelude::Peripherals;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use log::*;

use school_weather_station::ble::{run_ble_central_task, BleBridge, BleCommand};
use school_weather_station::config::station_96x32::{
    MATRIX_HEIGHT, MATRIX_WIDTH, SCREEN_ROTATION_SECS,
};
use school_weather_station::config::WEATHER_REFRESH_SECS;
use school_weather_station::services::{
    fetch_weather, get_daylight_phase, get_next_sun_event, resolve_location, DaylightPhase,
    ExponentialBackoff, WeatherData,
};
use school_weather_station::weather::{
    render_frame_96x32, select_8h_forecast_slots, CurrentInfo, MatrixBuffer,
};
use school_weather_station::wifi::WifiManager;

const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

fn get_local_time_and_date(utc_offset_secs: i32) -> (&'static str, String, &'static str, String, u8, u8) {
    let mut now: libc::time_t = 0;
    unsafe {
        libc::time(&mut now);
    }

    // Apply offset if system time is in UTC and SNTP didn't set TZ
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

    info!("============================================================");
    info!("  ESP32-C6 Station Weather Station (iPixel 96x32 LED Matrix)");
    info!("============================================================");

    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take().ok();

    // 1. Connect to Wi-Fi
    let wifi_mgr = WifiManager::new(peripherals.modem, sys_loop, nvs)?;
    let local_ip = wifi_mgr.ip_address.clone();
    info!("Wi-Fi connection established. Local IP: {}", local_ip);

    // 2. Initialize SNTP for live time synchronization with authoritative timeservers (Apple stratum-1)
    let sntp_conf = SntpConf {
        servers: ["time.apple.com"],
        ..Default::default()
    };
    let _sntp = EspSntp::new_with_callback(&sntp_conf, |duration| {
        info!(
            "🕒 Authoritative time synchronized via NTP (Apple time.apple.com, epoch: {})",
            duration.as_secs()
        );
    })?;
    info!("SNTP time client initialized with authoritative server: time.apple.com");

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

    // 5. Initialize BLE Command Pipeline & Bridge for 96x32 Matrix (queue depth 1 prevents RAM bloat)
    // Starting BLE after Wi-Fi prevents 2.4GHz antenna contention during Wi-Fi association
    let (bridge, ble_rx) = BleBridge::with_dimensions(1, MATRIX_WIDTH, MATRIX_HEIGHT);
    let bridge = Arc::new(bridge);

    let ble_stats = bridge.stats.clone();
    std::thread::Builder::new()
        .name("ble_central".into())
        .stack_size(16384)
        .spawn(move || {
            run_ble_central_task(ble_stats, ble_rx);
        })?;

    // 6. Background Weather Sync Task with Exponential Backoff
    let loc_bg = location.clone();
    let weather_bg = weather_store.clone();
    std::thread::Builder::new()
        .name("weather_sync".into())
        .stack_size(16384)
        .spawn(move || {
            let mut backoff = ExponentialBackoff::from_secs(5, WEATHER_REFRESH_SECS);
            loop {
                info!("[Station 96x32] Requesting live weather forecast from Open-Meteo...");
                match fetch_weather(&loc_bg) {
                    Ok(data) => {
                        info!(
                            "[Station 96x32] Live weather forecast updated ({} hours)!",
                            data.hourly.len()
                        );
                        *weather_bg.lock().unwrap() = Arc::new(data);
                        backoff.success();
                        std::thread::sleep(Duration::from_secs(WEATHER_REFRESH_SECS));
                    }
                    Err(e) => {
                        let delay = backoff.fail();
                        warn!(
                            "[Station 96x32] Weather fetch attempt failed (failure #{}): {:?}. Retrying in {:?}...",
                            backoff.failures(),
                            e,
                            delay
                        );
                        std::thread::sleep(delay);
                    }
                }
            }
        })?;

    // 8. Main Render & Display Loop
    info!("Entering 96x32 station display loop...");
    let mut matrix_buffer = MatrixBuffer::new(MATRIX_WIDTH, MATRIX_HEIGHT);
    let mut last_frame_pixels = Vec::new();

    let mut second_counter: u32 = 0;
    let mut last_minute: i32 = -1;
    let mut last_brightness: Option<u8> = None;
    let mut was_connected = false;

    loop {
        let (utc_offset, current_weather) = {
            let guard = weather_store.lock().unwrap();
            (guard.utc_offset_seconds, guard.clone()) // Atomic refcount bump, zero heap allocation
        };

        let (day_str, date_day_str, date_mon_str, time_str, current_hour, current_sec) =
            get_local_time_and_date(utc_offset);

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

        // Automatically sync power state with BLE matrix
        let is_connected = bridge.is_connected();
        if is_connected {
            let needs_update = !was_connected || last_brightness != Some(target_brightness);
            if needs_update {
                let res = if target_brightness == 0 {
                    info!(
                        "🌙 Sun elevation {:.1}° -> Phase: {} (0% - Night). Turning matrix OFF.",
                        sun_elevation,
                        daylight_phase.name()
                    );
                    bridge.send_command(BleCommand::SetPower(false))
                } else {
                    info!(
                        "☀️ Sun elevation {:.1}° -> Phase: {} ({}%). Powering display ON.",
                        sun_elevation,
                        daylight_phase.name(),
                        target_brightness
                    );
                    bridge.send_command(BleCommand::SetPower(true))
                };
                if res.is_ok() {
                    last_brightness = Some(target_brightness);
                }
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

        // Select timeline slots: Slot 0 = NOW, Slots 1..5 = 9-hour forecast window
        let slots = select_8h_forecast_slots(&current_weather, current_hour, minute);

        // Rotate between Panel 0 (Current Info) and Panel 1 (Forecast Panel) every 8s
        let ticks_per_panel = (SCREEN_ROTATION_SECS * 2) as u32;
        let cycle_ticks = ticks_per_panel * 2;
        let cycle_tick = second_counter % cycle_ticks;
        let panel_index = if cycle_tick < ticks_per_panel { 0 } else { 1 };

        if is_connected {
            if target_brightness == 0 {
                // Night mode: clear frame buffer to black.
                if matrix_buffer.pixels.iter().any(|&p| p != 0) {
                    matrix_buffer.clear();
                }
            } else {
                // Animate weather icons at 1 fps (loop delay is 500ms -> 2 ticks/sec)
                let anim_tick = (second_counter / 2) as usize;

                // Render active panel onto the 96x32 matrix buffer
                render_frame_96x32(
                    &mut matrix_buffer,
                    &current_info,
                    &slots,
                    panel_index,
                    anim_tick,
                );

                // Apply software brightness scaling directly to pixel buffer
                matrix_buffer.apply_brightness(target_brightness);
            }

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
            let panel_names = ["Current Info", "Unified Charts"];
            info!(
                "[Station 96x32 Heartbeat] Time: {} | Day: {} | Panel: {} | Sun: {:.1}° ({}) | Brightness: {}% | BLE: {}",
                time_str,
                current_info.day_str,
                panel_names[panel_index],
                sun_elevation,
                daylight_phase.name(),
                target_brightness,
                if bridge.is_connected() { "CONNECTED" } else { "SCANNING" }
            );
        }

        std::thread::sleep(Duration::from_millis(500));
        second_counter = second_counter.wrapping_add(1);
    }
}
