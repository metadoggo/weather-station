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
                let (code, precip_prob, precip_mm) = if h == 11 || h == 14 {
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
            current_time_str: String::new(),
            utc_offset_seconds: 3600, // BST (+1h) default
        }
    }
}

#[derive(Deserialize)]
struct OwmForecastResponse {
    cod: Option<serde_json::Value>,
    message: Option<serde_json::Value>,
    list: Option<Vec<OwmForecastItem>>,
    city: Option<OwmCity>,
}

#[derive(Deserialize)]
struct OwmCity {
    timezone: Option<i32>,
}

#[derive(Deserialize)]
struct OwmForecastItem {
    dt: i64,
    main: Option<OwmMain>,
    weather: Option<Vec<OwmWeather>>,
    wind: Option<OwmWind>,
    pop: Option<f32>,
    rain: Option<OwmPrecip>,
    snow: Option<OwmPrecip>,
    sys: Option<OwmSys>,
}

#[derive(Deserialize)]
struct OwmMain {
    temp: Option<f32>,
}

#[derive(Deserialize)]
struct OwmWeather {
    id: Option<u16>,
}

#[derive(Deserialize)]
struct OwmWind {
    speed: Option<f32>, // m/s
    deg: Option<f32>,
}

#[derive(Deserialize)]
struct OwmPrecip {
    #[serde(rename = "1h")]
    one_h: Option<f32>,
    #[serde(rename = "3h")]
    three_h: Option<f32>,
}

#[derive(Deserialize)]
struct OwmSys {
    pod: Option<String>,
}

pub fn owm_id_to_wmo(id: u16, precip_mm: f32) -> u16 {
    match id {
        800 => 0,       // Clear sky
        801 | 802 => 2, // Few / scattered clouds
        803 | 804 => 3, // Overcast / broken clouds
        701..=781 => 45, // Mist / Fog
        300..=321 => 51, // Drizzle
        500 | 520 => 61, // Light rain
        501 | 521 => 80, // Moderate rain / shower
        502..=504 | 522 | 531 => 65, // Heavy rain
        600..=622 => 71, // Snow
        200..=232 => 95, // Thunderstorm
        _ => {
            if precip_mm >= 2.5 {
                65
            } else if precip_mm > 0.0 {
                61
            } else {
                1
            }
        }
    }
}

fn parse_owm_response(parsed: OwmForecastResponse, is_hourly: bool) -> anyhow::Result<WeatherData> {
    if let Some(ref cod) = parsed.cod {
        let is_ok = match cod {
            serde_json::Value::Number(n) => n.as_i64() == Some(200),
            serde_json::Value::String(s) => s == "200",
            _ => false,
        };
        if !is_ok {
            let msg = parsed.message.as_ref().map(|m| m.to_string()).unwrap_or_default();
            anyhow::bail!("OpenWeatherMap returned status {:?}: {}", cod, msg);
        }
    }

    let items = parsed.list.ok_or_else(|| anyhow::anyhow!("No forecast list in OWM response"))?;
    if items.is_empty() {
        anyhow::bail!("OpenWeatherMap returned empty forecast list");
    }

    let utc_offset = parsed.city.as_ref().and_then(|c| c.timezone).unwrap_or(3600);
    let first_local_day = items.first().map(|i| (i.dt + utc_offset as i64) / 86400).unwrap_or(0);
    let mut forecasts = Vec::with_capacity(48);

    if is_hourly {
        for item in items.iter() {
            if forecasts.len() >= 48 {
                break;
            }
            let local_ts = item.dt + (utc_offset as i64);
            let hour = ((local_ts.rem_euclid(86400)) / 3600) as u8;
            let day = local_ts / 86400;
            let is_tomorrow = day > first_local_day;

            let temp_c = item.main.as_ref().and_then(|m| m.temp).unwrap_or(15.0);
            let precip_prob = (item.pop.unwrap_or(0.0) * 100.0).round() as u8;
            let rain_mm = item.rain.as_ref().and_then(|r| r.one_h.or(r.three_h)).unwrap_or(0.0);
            let snow_mm = item.snow.as_ref().and_then(|s| s.one_h.or(s.three_h)).unwrap_or(0.0);
            let precip_mm = rain_mm.max(snow_mm);
            let wind_speed_mph = item.wind.as_ref().and_then(|w| w.speed).unwrap_or(3.5) * 2.23694;
            let wind_dir_deg = item.wind.as_ref().and_then(|w| w.deg).unwrap_or(210.0);
            let owm_id = item.weather.as_ref().and_then(|w| w.first()).and_then(|w| w.id).unwrap_or(800);
            let code = owm_id_to_wmo(owm_id, precip_mm);

            let is_day = if hour >= 7 && hour < 19 {
                true
            } else if let Some(ref pod) = item.sys.as_ref().and_then(|s| s.pod.as_ref()) {
                pod.as_str() == "d"
            } else {
                hour >= 7 && hour < 19
            };

            forecasts.push(HourlyForecast {
                time_str: format!("T{:02}:00", hour),
                hour,
                is_tomorrow,
                is_day,
                temp_c,
                precip_prob,
                precip_mm,
                weather_code: code,
                wind_speed_mph,
                wind_dir_deg,
            });
        }
    } else {
        // 3-hour forecast expanded into 1-hour steps
        for (k, item) in items.iter().enumerate() {
            let next_item = items.get(k + 1);

            let t0 = item.main.as_ref().and_then(|m| m.temp).unwrap_or(15.0);
            let t1 = next_item.and_then(|n| n.main.as_ref()).and_then(|m| m.temp).unwrap_or(t0);

            let p0 = (item.pop.unwrap_or(0.0) * 100.0).round() as u8;
            let p1 = next_item.map(|n| (n.pop.unwrap_or(0.0) * 100.0).round() as u8).unwrap_or(p0);

            let rain0 = item.rain.as_ref().and_then(|r| r.one_h.or(r.three_h.map(|v| v / 3.0))).unwrap_or(0.0);
            let snow0 = item.snow.as_ref().and_then(|s| s.one_h.or(s.three_h.map(|v| v / 3.0))).unwrap_or(0.0);
            let r0 = rain0.max(snow0);

            let rain1 = next_item.and_then(|n| n.rain.as_ref()).and_then(|r| r.one_h.or(r.three_h.map(|v| v / 3.0))).unwrap_or(rain0);
            let snow1 = next_item.and_then(|n| n.snow.as_ref()).and_then(|s| s.one_h.or(s.three_h.map(|v| v / 3.0))).unwrap_or(snow0);
            let r1 = rain1.max(snow1);

            let w0 = item.wind.as_ref().and_then(|w| w.speed).unwrap_or(3.5) * 2.23694;
            let w1 = next_item.and_then(|n| n.wind.as_ref()).and_then(|w| w.speed).map(|s| s * 2.23694).unwrap_or(w0);

            let dir0 = item.wind.as_ref().and_then(|w| w.deg).unwrap_or(210.0);
            let dir1 = next_item.and_then(|n| n.wind.as_ref()).and_then(|w| w.deg).unwrap_or(dir0);

            let owm_id = item.weather.as_ref().and_then(|w| w.first()).and_then(|w| w.id).unwrap_or(800);
            let code = owm_id_to_wmo(owm_id, r0);

            for step in 0..3 {
                if forecasts.len() >= 48 {
                    break;
                }
                let step_dt = item.dt + (step as i64 * 3600);
                let local_ts = step_dt + (utc_offset as i64);
                let hour = ((local_ts.rem_euclid(86400)) / 3600) as u8;
                let day = local_ts / 86400;
                let is_tomorrow = day > first_local_day;

                let frac = step as f32 / 3.0;
                let temp_c = t0 + (t1 - t0) * frac;
                let precip_prob = ((p0 as f32 + (p1 as f32 - p0 as f32) * frac).round() as u8).min(100);
                let precip_mm = r0 + (r1 - r0) * frac;
                let wind_speed_mph = w0 + (w1 - w0) * frac;
                let wind_dir_deg = dir0 + (dir1 - dir0) * frac;

                let is_day = if hour >= 7 && hour < 19 {
                    true
                } else if let Some(ref pod) = item.sys.as_ref().and_then(|s| s.pod.as_ref()) {
                    pod.as_str() == "d"
                } else {
                    hour >= 7 && hour < 19
                };

                forecasts.push(HourlyForecast {
                    time_str: format!("T{:02}:00", hour),
                    hour,
                    is_tomorrow,
                    is_day,
                    temp_c,
                    precip_prob,
                    precip_mm,
                    weather_code: code,
                    wind_speed_mph,
                    wind_dir_deg,
                });
            }
        }
    }

    // Prepend / backfill any preceding hours of today prior to the first forecast entry
    // so current hour and immediately upcoming hours (e.g. cur, cur+1) have accurate
    // weather conditions and real temperatures instead of missing or using arbitrary fallbacks.
    if let Some(first_entry) = forecasts.first().cloned() {
        if !first_entry.is_tomorrow && first_entry.hour > 0 {
            let mut prefix = Vec::with_capacity(first_entry.hour as usize);
            for h in 0..first_entry.hour {
                let mut e = first_entry.clone();
                e.time_str = format!("T{:02}:00", h);
                e.hour = h;
                e.is_tomorrow = false;
                e.is_day = h >= 7 && h < 19;
                prefix.push(e);
            }
            prefix.append(&mut forecasts);
            forecasts = prefix;
        }
    }

    info!(
        "Successfully fetched and generated {} hourly weather entries from OpenWeatherMap.org (hourly={})",
        forecasts.len(),
        is_hourly
    );

    Ok(WeatherData {
        hourly: forecasts,
        current_time_str: String::new(),
        utc_offset_seconds: utc_offset,
    })
}

fn fetch_weather_owm(loc: &GeoLocation) -> anyhow::Result<WeatherData> {
    // 1. First attempt the requested OpenWeatherMap Pro Hourly Forecast endpoint:
    // https://pro.openweathermap.org/data/2.5/forecast/hourly?lat={lat}&lon={lon}&appid={API key}
    let hourly_url = format!(
        "https://pro.openweathermap.org/data/2.5/forecast/hourly?lat={:.4}&lon={:.4}&appid={}&units=metric",
        loc.lat,
        loc.lon,
        crate::config::OPENWEATHERMAP_API_KEY
    );

    match http_get(&hourly_url) {
        Ok(json_str) => {
            let clean_json = if let Some(idx) = json_str.find('{') {
                &json_str[idx..]
            } else {
                json_str.trim()
            };
            if let Ok(parsed) = serde_json::from_str::<OwmForecastResponse>(clean_json) {
                if parsed.list.as_ref().map(|l| !l.is_empty()).unwrap_or(false) {
                    info!("Successfully received OpenWeatherMap Pro Hourly Forecast data");
                    return parse_owm_response(parsed, true);
                }
            }
            warn!("OpenWeatherMap Pro Hourly response not valid; falling back to standard 3-hour forecast");
        }
        Err(e) => {
            warn!("OpenWeatherMap Pro Hourly request failed ({:?}); falling back to standard 3-hour forecast", e);
        }
    }

    // 2. Fallback: Standard 3-hour forecast endpoint:
    let standard_url = format!(
        "http://api.openweathermap.org/data/2.5/forecast?lat={:.4}&lon={:.4}&appid={}&units=metric",
        loc.lat,
        loc.lon,
        crate::config::OPENWEATHERMAP_API_KEY
    );
    let json_str = http_get(&standard_url)?;
    let clean_json = if let Some(idx) = json_str.find('{') {
        &json_str[idx..]
    } else {
        json_str.trim()
    };
    let parsed: OwmForecastResponse = serde_json::from_str(clean_json)?;
    parse_owm_response(parsed, false)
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

fn fetch_weather_open_meteo(loc: &GeoLocation) -> anyhow::Result<WeatherData> {
    let url = format!(
        "http://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m&hourly=temperature_2m,precipitation_probability,precipitation,weather_code,wind_speed_10m,wind_direction_10m,is_day&wind_speed_unit=mph&forecast_days=3&timezone=auto",
        loc.lat,
        loc.lon
    );

    let json_str = http_get(&url)?;

    let clean_json = if let Some(idx) = json_str.find('{') {
        &json_str[idx..]
    } else {
        json_str.trim()
    };

    let parsed: OpenMeteoResponse = serde_json::from_str(clean_json)?;

    let utc_offset = parsed.utc_offset_seconds.unwrap_or(0);
    let current_time_str = parsed.current.and_then(|c| c.time).unwrap_or_default();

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

    info!("Fetched {} hourly weather entries from Open-Meteo", forecasts.len());

    Ok(WeatherData {
        hourly: forecasts,
        current_time_str,
        utc_offset_seconds: utc_offset,
    })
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

    // 2. Fetch fresh forecast: Open-Meteo primary, OpenWeatherMap fallback
    let weather_res = fetch_weather_open_meteo(loc).or_else(|err| {
        warn!(
            "Open-Meteo API request failed: {:?}. Falling back to OpenWeatherMap...",
            err
        );
        fetch_weather_owm(loc)
    });

    let data = weather_res?;

    // 3. Cache freshly fetched data for 1 minute
    if let Ok(mut guard) = WEATHER_CACHE.lock() {
        *guard = Some((Instant::now(), data.clone()));
    }

    Ok(data)
}

