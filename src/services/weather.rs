use std::sync::Mutex;
use std::time::{Duration, Instant};
use serde::Deserialize;
use log::*;

use super::geo::GeoLocation;
use super::http::http_get;

/// 1-minute in-memory cache for weather data
static WEATHER_CACHE: Mutex<Option<(Instant, WeatherData)>> = Mutex::new(None);
pub const WEATHER_CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherCondition {
    Clear,
    PartlyCloudy,
    Overcast,
    Fog,
    Drizzle,
    Rain,
    HeavyRain,
    Thunderstorm,
    Snow,
}

#[derive(Debug, Clone)]
pub struct HourlyForecast {
    pub time_str: String,
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_day: bool,
    pub temp_c: f32,
    pub rain_prob: u8,
    pub rain_mm: f32,
    pub weather_code: u16,
    pub wind_speed_mph: f32,
    pub wind_dir_deg: f32,
}

impl HourlyForecast {
    pub fn condition(&self) -> WeatherCondition {
        match self.weather_code {
            0 => WeatherCondition::Clear,
            1 | 2 => WeatherCondition::PartlyCloudy,
            3 => WeatherCondition::Overcast,
            45 | 48 => WeatherCondition::Fog,
            51 | 53 | 55 | 56 | 57 => WeatherCondition::Drizzle,
            61 | 80 => WeatherCondition::Rain,
            63 | 65 | 81 | 82 => WeatherCondition::HeavyRain,
            71 | 73 | 75 | 77 | 85 | 86 => WeatherCondition::Snow,
            95 | 96 | 99 => WeatherCondition::Thunderstorm,
            _ => {
                if self.rain_mm >= 2.5 {
                    WeatherCondition::HeavyRain
                } else if self.rain_mm > 0.0 {
                    WeatherCondition::Rain
                } else {
                    WeatherCondition::PartlyCloudy
                }
            }
        }
    }

    pub fn rain_rating(&self) -> &'static str {
        match self.weather_code {
            51 | 53 | 55 => "DRIZ",
            61 => "LGHT",
            63 | 65 => "HVY",
            80 | 81 => "SHWR",
            82 => "HVY",
            71..=77 | 85 | 86 => "SNOW",
            95..=99 => "STRM",
            _ => {
                if self.rain_mm >= 2.5 {
                    "HVY"
                } else if self.rain_mm >= 1.0 {
                    "SHWR"
                } else if self.rain_mm > 0.0 {
                    "LGHT"
                } else {
                    "DRY"
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WeatherData {
    pub hourly: Vec<HourlyForecast>,
    pub current_time_str: String,
    pub utc_offset_seconds: i32,
}

impl WeatherData {
    pub fn default_school_day() -> Self {
        let mut hourly = Vec::with_capacity(48);
        for day in 0..2 {
            let is_tomorrow = day == 1;
            for h in 0..24 {
                // Realistic daylight temperature curve: cooler morning, peak at 2pm
                let temp = if h < 6 {
                    11.0
                } else if h < 9 {
                    13.0
                } else if h < 14 {
                    16.0 + (h as f32 - 9.0) * 0.8
                } else if h < 18 {
                    19.0 - (h as f32 - 14.0) * 0.5
                } else {
                    14.0 - (h as f32 - 18.0) * 0.6
                };

                // Moderate school day breeze & partly cloudy skies
                let (code, rain_prob, rain_mm) = if h == 11 || h == 14 {
                    (2, 20, 0.0) // Partly cloudy
                } else if h == 17 {
                    (61, 40, 0.4) // Light shower
                } else {
                    (1, 10, 0.0) // Clear / Mainly clear
                };

                hourly.push(HourlyForecast {
                    time_str: format!("T{:02}:00", h),
                    hour: h as u8,
                    is_tomorrow,
                    is_day: h >= 7 && h < 19,
                    temp_c: temp,
                    rain_prob,
                    rain_mm,
                    weather_code: code,
                    wind_speed_mph: 8.0 + (h as f32 % 5.0),
                    wind_dir_deg: 215.0, // Southwest breeze
                });
            }
        }

        Self {
            hourly,
            current_time_str: String::new(),
            utc_offset_seconds: 3600, // BST (+1h) default
        }
    }
}

#[derive(Deserialize)]
struct OpenMeteoHourlyRaw {
    time: Vec<String>,
    temperature_2m: Option<Vec<Option<f32>>>,
    precipitation_probability: Option<Vec<Option<f32>>>,
    precipitation: Option<Vec<Option<f32>>>,
    weather_code: Option<Vec<Option<u16>>>,
    wind_speed_10m: Option<Vec<Option<f32>>>,
    wind_direction_10m: Option<Vec<Option<f32>>>,
    is_day: Option<Vec<Option<u8>>>,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    time: Option<String>,
}

#[derive(Deserialize)]
struct OpenMeteoResponse {
    utc_offset_seconds: Option<i32>,
    current: Option<OpenMeteoCurrent>,
    hourly: Option<OpenMeteoHourlyRaw>,
}

fn sync_clock_from_iso(iso_str: &str, utc_offset_secs: i32) {
    // Expected: "2026-10-15T18:45"
    if let Some(t_idx) = iso_str.find('T') {
        let date_part = &iso_str[..t_idx];
        let time_part = &iso_str[t_idx + 1..];

        let d_parts: Vec<&str> = date_part.split('-').collect();
        let t_parts: Vec<&str> = time_part.split(':').collect();

        if d_parts.len() == 3 && t_parts.len() >= 2 {
            if let (Ok(y), Ok(m), Ok(d), Ok(h), Ok(min)) = (
                d_parts[0].parse::<i32>(),
                d_parts[1].parse::<u32>(),
                d_parts[2].parse::<u32>(),
                t_parts[0].parse::<i64>(),
                t_parts[1].parse::<i64>(),
            ) {
                let sec: i64 = t_parts.get(2).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);

                let y_adj = y - if m <= 2 { 1 } else { 0 };
                let era = (if y_adj >= 0 { y_adj } else { y_adj - 399 }) / 400;
                let yoe = (y_adj - era * 400) as u32;
                let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
                let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
                let days = era as i64 * 146097 + doe as i64 - 719468;
                let local_epoch = days * 86400 + h * 3600 + min * 60 + sec;
                let utc_epoch = local_epoch - (utc_offset_secs as i64);

                if utc_epoch > 1700000000 {
                    let tv = esp_idf_svc::sys::timeval {
                        tv_sec: utc_epoch as _,
                        tv_usec: 0,
                    };
                    unsafe {
                        esp_idf_svc::sys::settimeofday(&tv, std::ptr::null());
                    }
                    info!("System clock synced via Open-Meteo current.time: {} (UTC epoch {})", iso_str, utc_epoch);
                }
            }
        }
    }
}

pub fn fetch_weather(loc: &GeoLocation) -> anyhow::Result<WeatherData> {
    // 1. Check in-memory cache: return cached forecast if fetched within the last 1 minute
    if let Ok(guard) = WEATHER_CACHE.lock() {
        if let Some((fetched_at, ref cached)) = *guard {
            let elapsed = fetched_at.elapsed();
            if elapsed < WEATHER_CACHE_TTL {
                info!(
                    "Using cached weather data ({:?} old, next remote fetch in {:?})",
                    elapsed,
                    WEATHER_CACHE_TTL.saturating_sub(elapsed)
                );
                return Ok(cached.clone());
            }
        }
    }

    // 2. Fetch fresh forecast from Open-Meteo
    // Request current time & 2 days of hourly data with timezone=auto
    let url = format!(
        "http://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m&hourly=temperature_2m,precipitation_probability,precipitation,weather_code,wind_speed_10m,wind_direction_10m,is_day&wind_speed_unit=mph&forecast_days=2&timezone=auto",
        loc.lat,
        loc.lon
    );

    let json_str = http_get(&url)?;

    // Trim any BOM or leading non-JSON characters
    let clean_json = if let Some(idx) = json_str.find('{') {
        &json_str[idx..]
    } else {
        json_str.trim()
    };

    let parsed: OpenMeteoResponse = serde_json::from_str(clean_json)?;

    let utc_offset = parsed.utc_offset_seconds.unwrap_or(0);

    // Sync clock if Open-Meteo returned current time
    if let Some(ref cur) = parsed.current {
        if let Some(ref t_str) = cur.time {
            sync_clock_from_iso(t_str, utc_offset);
        }
    }
    let mut forecasts = Vec::new();

    if let Some(hourly) = parsed.hourly {
        let count = hourly.time.len();
        let temps = hourly.temperature_2m.unwrap_or_default();
        let probs = hourly.precipitation_probability.unwrap_or_default();
        let precips = hourly.precipitation.unwrap_or_default();
        let codes = hourly.weather_code.unwrap_or_default();
        let speeds = hourly.wind_speed_10m.unwrap_or_default();
        let dirs = hourly.wind_direction_10m.unwrap_or_default();
        let is_days = hourly.is_day.unwrap_or_default();

        let first_date = hourly.time.first().and_then(|s| s.split('T').next()).unwrap_or("").to_string();

        for i in 0..count {
            let t_str = &hourly.time[i];
            let is_tomorrow = if !first_date.is_empty() {
                !t_str.starts_with(&first_date)
            } else {
                i >= 24
            };

            // Parse hour e.g. "2026-10-15T14:00" -> 14
            let hour = if let Some(idx) = t_str.find('T') {
                t_str[idx + 1..idx + 3].parse::<u8>().unwrap_or(0)
            } else {
                0
            };

            let is_day_val = is_days.get(i).copied().flatten().unwrap_or(if hour >= 7 && hour < 19 { 1 } else { 0 }) == 1;

            forecasts.push(HourlyForecast {
                time_str: t_str.clone(),
                hour,
                is_tomorrow,
                is_day: is_day_val,
                temp_c: temps.get(i).copied().flatten().unwrap_or(15.0),
                rain_prob: probs.get(i).copied().flatten().unwrap_or(0.0).round() as u8,
                rain_mm: precips.get(i).copied().flatten().unwrap_or(0.0),
                weather_code: codes.get(i).copied().flatten().unwrap_or(0),
                wind_speed_mph: speeds.get(i).copied().flatten().unwrap_or(5.0),
                wind_dir_deg: dirs.get(i).copied().flatten().unwrap_or(0.0),
            });
        }
    }

    if forecasts.is_empty() {
        anyhow::bail!("Open-Meteo returned 0 hourly forecast entries");
    }

    info!("Fetched {} hourly weather entries from Open-Meteo", forecasts.len());

    let data = WeatherData {
        hourly: forecasts,
        current_time_str: String::new(),
        utc_offset_seconds: utc_offset,
    };

    // 3. Cache freshly fetched data for 1 minute
    if let Ok(mut guard) = WEATHER_CACHE.lock() {
        *guard = Some((Instant::now(), data.clone()));
    }

    Ok(data)
}

/// Returns the currently cached weather data if available, regardless of TTL
pub fn get_cached_weather() -> Option<WeatherData> {
    WEATHER_CACHE.lock().ok().and_then(|g| g.as_ref().map(|(_, d)| d.clone()))
}
