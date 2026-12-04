use log::*;
use serde::Deserialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::geo::GeoLocation;
use super::http::{http_get, preview};

/// 1-minute in-memory cache for weather data (keyed by coordinates)
static WEATHER_CACHE: Mutex<Option<(Instant, f64, f64, WeatherData)>> = Mutex::new(None);
pub const WEATHER_CACHE_TTL: Duration = Duration::from_secs(60);

/// Invalidates the in-memory weather cache (e.g. when location settings change).
pub fn invalidate_weather_cache() {
    if let Ok(mut guard) = WEATHER_CACHE.lock() {
        *guard = None;
    }
}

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

#[derive(Debug, Clone, Copy, Default)]
pub struct HourlyForecast {
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_day: bool,
    pub temp_c: f32,
    pub precip_prob: u8,
    pub precip_mm: f32,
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
                if self.precip_mm >= 2.5 {
                    WeatherCondition::HeavyRain
                } else if self.precip_mm > 0.0 {
                    WeatherCondition::Rain
                } else {
                    WeatherCondition::PartlyCloudy
                }
            }
        }
    }

    #[inline]
    pub fn is_snow(&self) -> bool {
        matches!(self.condition(), WeatherCondition::Snow)
            || (71..=77).contains(&self.weather_code)
            || self.weather_code == 85
            || self.weather_code == 86
    }
}

#[derive(Debug, Clone, Default)]
pub struct WeatherData {
    pub hourly: Vec<HourlyForecast>,
    pub utc_offset_seconds: i32,
    /// Local calendar day (days since 1970-01-01) that `is_tomorrow == false` entries refer to.
    /// `None` until the first live forecast arrives (empty store), which is never rolled over.
    pub local_day: Option<i64>,
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Parses an Open-Meteo "YYYY-MM-DD" date into days since 1970-01-01.
fn parse_local_day(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-');
    let y = parts.next()?.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.get(..2)?.parse::<u32>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// Best-effort UTC offset for a configured IANA timezone when no offset from the weather API is
/// known yet. Only the default timezone (Europe/London, with UK DST rules) and UTC are known;
/// anything else returns `None`.
pub fn fallback_utc_offset(timezone: &str, epoch_sec: i64) -> Option<i32> {
    match timezone.trim() {
        "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT" => Some(0),
        "Europe/London" => {
            // BST runs from 01:00 UTC on the last Sunday of March to 01:00 UTC on the last
            // Sunday of October.
            let days = epoch_sec.div_euclid(86400);
            // Year of `epoch_sec` (approximate is fine: only used to pick the DST boundaries).
            let year = 1970 + (days as f64 / 365.2425).floor() as i64;
            let last_sunday = |month: u32| -> i64 {
                let last_day = days_from_civil(year, month, 31);
                // 1970-01-01 was a Thursday (weekday 4, with Sunday = 0).
                let weekday = (last_day + 4).rem_euclid(7);
                last_day - weekday
            };
            let start = last_sunday(3) * 86400 + 3600;
            let end = last_sunday(10) * 86400 + 3600;
            Some(if epoch_sec >= start && epoch_sec < end {
                3600
            } else {
                0
            })
        }
        _ => None,
    }
}

/// Current local calendar day (days since 1970-01-01) for a UTC epoch and offset.
pub fn local_day_for_epoch(epoch_sec: i64, utc_offset_seconds: i32) -> i64 {
    (epoch_sec + utc_offset_seconds as i64).div_euclid(86400)
}

impl WeatherData {
    /// If the local date has advanced past the day this forecast was fetched for, returns a copy
    /// re-based on `current_local_day`: entries for days that have passed are dropped and the
    /// fetch's "tomorrow" entries become "today". Returns `None` when no rollover is needed.
    pub fn rolled_to_local_day(&self, current_local_day: i64) -> Option<WeatherData> {
        let base = self.local_day?;
        let shift = current_local_day - base;
        if shift <= 0 {
            return None;
        }
        let hourly = self
            .hourly
            .iter()
            .filter(|e| shift == 1 && e.is_tomorrow)
            .map(|e| HourlyForecast {
                is_tomorrow: false,
                ..*e
            })
            .collect();
        Some(WeatherData {
            hourly,
            utc_offset_seconds: self.utc_offset_seconds,
            local_day: Some(current_local_day),
        })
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
struct OpenMeteoResponse {
    utc_offset_seconds: Option<i32>,
    hourly: Option<OpenMeteoHourlyRaw>,
}

fn fetch_weather_open_meteo(loc: &GeoLocation) -> anyhow::Result<WeatherData> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&hourly=temperature_2m,precipitation_probability,precipitation,weather_code,wind_speed_10m,wind_direction_10m,is_day&wind_speed_unit=mph&forecast_days=2&timezone=auto",
        loc.lat,
        loc.lon
    );

    let json_str = http_get(&url)?;

    let clean_json = json_str.trim();

    if clean_json.starts_with('<') || !clean_json.starts_with('{') {
        anyhow::bail!(
            "Open-Meteo returned non-JSON/HTML response (len: {}): {:?}",
            clean_json.len(),
            preview(clean_json, 120)
        );
    }

    let parsed: OpenMeteoResponse = match serde_json::from_str(clean_json) {
        Ok(parsed) => parsed,
        Err(e) => {
            warn!(
                "Failed to deserialize Open-Meteo JSON (len: {}): {:?}. Preview: {:?}",
                clean_json.len(),
                e,
                preview(clean_json, 120)
            );
            return Err(e.into());
        }
    };

    let utc_offset = parsed.utc_offset_seconds.unwrap_or(0);

    let mut forecasts = Vec::new();
    let mut local_day: Option<i64> = None;

    if let Some(hourly) = parsed.hourly {
        let count = hourly.time.len();
        let temps = hourly.temperature_2m.unwrap_or_default();
        let probs = hourly.precipitation_probability.unwrap_or_default();
        let precips = hourly.precipitation.unwrap_or_default();
        let codes = hourly.weather_code.unwrap_or_default();
        let speeds = hourly.wind_speed_10m.unwrap_or_default();
        let dirs = hourly.wind_direction_10m.unwrap_or_default();
        let is_days = hourly.is_day.unwrap_or_default();

        let first_date = hourly
            .time
            .first()
            .and_then(|s| s.split('T').next())
            .unwrap_or("")
            .to_string();
        local_day = parse_local_day(&first_date);
        let mut tomorrow_date: Option<String> = None;

        for i in 0..count {
            let t_str = &hourly.time[i];
            let date_part = t_str.split('T').next().unwrap_or("");
            let is_tomorrow = if !first_date.is_empty() && !date_part.is_empty() {
                if date_part == first_date {
                    false
                } else {
                    let tom = tomorrow_date.get_or_insert_with(|| date_part.to_string());
                    if date_part == tom.as_str() {
                        true
                    } else {
                        // Ignore Day 3+ entries so they never pollute tomorrow's summary
                        continue;
                    }
                }
            } else if i < 24 {
                false
            } else if i < 48 {
                true
            } else {
                continue;
            };

            let hour = t_str
                .find('T')
                .and_then(|idx| t_str.get(idx + 1..idx + 3))
                .and_then(|h| h.parse::<u8>().ok())
                .filter(|h| *h < 24)
                .unwrap_or(0);

            let is_day_val = is_days
                .get(i)
                .copied()
                .flatten()
                .unwrap_or(if hour >= 7 && hour < 19 { 1 } else { 0 })
                == 1;

            forecasts.push(HourlyForecast {
                hour,
                is_tomorrow,
                is_day: is_day_val,
                temp_c: temps.get(i).copied().flatten().unwrap_or(15.0),
                precip_prob: probs.get(i).copied().flatten().unwrap_or(0.0).round() as u8,
                precip_mm: precips.get(i).copied().flatten().unwrap_or(0.0),
                weather_code: codes.get(i).copied().flatten().unwrap_or(0),
                wind_speed_mph: speeds.get(i).copied().flatten().unwrap_or(5.0),
                wind_dir_deg: dirs.get(i).copied().flatten().unwrap_or(0.0),
            });
        }
    }

    if forecasts.is_empty() {
        anyhow::bail!("Open-Meteo returned 0 hourly forecast entries");
    }

    info!(
        "Fetched {} hourly weather entries from Open-Meteo",
        forecasts.len()
    );

    Ok(WeatherData {
        hourly: forecasts,
        utc_offset_seconds: utc_offset,
        local_day,
    })
}

pub fn fetch_weather(loc: &GeoLocation) -> anyhow::Result<WeatherData> {
    // 1. Check in-memory cache: return cached forecast if fetched within the last 1 minute for the same coordinates
    if let Ok(guard) = WEATHER_CACHE.lock() {
        if let Some((fetched_at, cached_lat, cached_lon, ref cached)) = *guard {
            let same_loc =
                (cached_lat - loc.lat).abs() < 1e-4 && (cached_lon - loc.lon).abs() < 1e-4;
            let elapsed = fetched_at.elapsed();
            if same_loc && elapsed < WEATHER_CACHE_TTL {
                info!(
                    "Using cached weather data ({:?} old, next remote fetch in {:?})",
                    elapsed,
                    WEATHER_CACHE_TTL.saturating_sub(elapsed)
                );
                return Ok(cached.clone());
            }
        }
    }

    // 2. Ensure Wi-Fi station is associated before making HTTP request
    unsafe {
        let mut ap_info: esp_idf_sys::wifi_ap_record_t = core::mem::zeroed();
        if esp_idf_sys::esp_wifi_sta_get_ap_info(&mut ap_info) != esp_idf_sys::ESP_OK {
            warn!("⚠️ Wi-Fi station not associated before weather fetch! Triggering reconnect...");
            let _ = esp_idf_sys::esp_wifi_connect();
            for _ in 0..40 {
                esp_idf_svc::hal::delay::FreeRtos::delay_ms(100);
                if esp_idf_sys::esp_wifi_sta_get_ap_info(&mut ap_info) == esp_idf_sys::ESP_OK {
                    info!("Wi-Fi reconnected successfully before fetch!");
                    break;
                }
            }
        }
    }

    // 3. Fetch fresh forecast: Open-Meteo
    let data = fetch_weather_open_meteo(loc)?;

    // 4. Cache freshly fetched data for 1 minute
    if let Ok(mut guard) = WEATHER_CACHE.lock() {
        *guard = Some((Instant::now(), loc.lat, loc.lon, data.clone()));
    }

    Ok(data)
}

#[cfg(test)]
impl WeatherData {
    /// Synthetic two-day forecast used by unit tests only (never shown on a device).
    pub fn test_fixture() -> Self {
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
                let (code, precip_prob, precip_mm) = if h == 11 || h == 14 {
                    (2, 20, 0.0) // Partly cloudy
                } else if h == 17 {
                    (61, 40, 0.4) // Light shower
                } else {
                    (1, 10, 0.0) // Clear / Mainly clear
                };

                hourly.push(HourlyForecast {
                    hour: h as u8,
                    is_tomorrow,
                    is_day: h >= 7 && h < 19,
                    temp_c: temp,
                    precip_prob,
                    precip_mm,
                    weather_code: code,
                    wind_speed_mph: 8.0 + (h as f32 % 5.0),
                    wind_dir_deg: 215.0, // Southwest breeze
                });
            }
        }

        Self {
            hourly,
            utc_offset_seconds: 0,
            local_day: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_local_day() {
        assert_eq!(parse_local_day("1970-01-01"), Some(0));
        assert_eq!(parse_local_day("2026-10-20"), Some(1792454400 / 86400));
        assert_eq!(parse_local_day("garbage"), None);
    }

    #[test]
    fn test_rollover_after_midnight() {
        let mut data = WeatherData::test_fixture();
        data.local_day = Some(100);
        data.hourly[24].temp_c = 99.0; // tomorrow 00:00
        assert!(data.rolled_to_local_day(100).is_none());

        let rolled = data.rolled_to_local_day(101).unwrap();
        assert_eq!(rolled.hourly.len(), 24);
        assert!(rolled.hourly.iter().all(|e| !e.is_tomorrow));
        assert_eq!(rolled.hourly[0].temp_c, 99.0);

        assert!(data.rolled_to_local_day(102).unwrap().hourly.is_empty());
        assert!(WeatherData::default().rolled_to_local_day(1).is_none());
    }

    #[test]
    fn test_london_fallback_offset() {
        // 2026-07-01 12:00 UTC -> BST
        assert_eq!(fallback_utc_offset("Europe/London", 1782907200), Some(3600));
        // 2026-12-01 12:00 UTC -> GMT
        assert_eq!(fallback_utc_offset("Europe/London", 1796126400), Some(0));
        // 2026-10-25 00:59 UTC (last Sunday of October) -> still BST; 01:00 -> GMT
        assert_eq!(fallback_utc_offset("Europe/London", 1792889940), Some(3600));
        assert_eq!(fallback_utc_offset("Europe/London", 1792890000), Some(0));
        assert_eq!(fallback_utc_offset("America/New_York", 1782907200), None);
    }
}
