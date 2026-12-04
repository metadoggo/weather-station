use std::rc::Rc;

use crate::services::{HourlyForecast, WeatherData};

#[derive(Debug, Clone)]
pub struct ForecastSlot {
    pub label: Rc<str>, // e.g. "NOW", "10"
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_night: bool,
    /// False when the forecast has no entries for this slot (e.g. a cached forecast that has aged
    /// past its last day). `forecast` then only holds placeholder values and must not be shown.
    pub available: bool,
    pub forecast: HourlyForecast,
}

fn is_night_hour(hour: u8, is_day: bool) -> bool {
    if (7..19).contains(&hour) {
        false
    } else {
        !is_day
    }
}

fn weather_code_severity(code: u16) -> u8 {
    match code {
        95..=99 => 8,           // Thunderstorm
        71..=77 | 85..=86 => 7, // Snow
        61..=67 | 80..=82 => 6, // Rain
        51..=57 => 5,           // Drizzle
        45..=48 => 4,           // Fog
        3 => 3,                 // Overcast
        2 => 2,                 // Partly cloudy
        1 => 1,                 // Mainly clear
        _ => 0,                 // Clear
    }
}

/// Constructs a single ForecastSlot by aggregating hours from start_abs to end_abs in WeatherData.
fn build_slot_range(
    weather: &WeatherData,
    start_abs: i32,
    end_abs: i32,
    label: Rc<str>,
) -> ForecastSlot {
    let mut entries: Vec<&HourlyForecast> = Vec::new();
    for abs_h in start_abs..=end_abs {
        let is_tomorrow = abs_h >= 24;
        let hour = abs_h.rem_euclid(24) as u8;
        if let Some(e) = weather
            .hourly
            .iter()
            .find(|entry| entry.is_tomorrow == is_tomorrow && entry.hour == hour)
        {
            entries.push(e);
        }
    }

    let is_slot_tomorrow = start_abs >= 24;
    let slot_start_hour = start_abs.rem_euclid(24) as u8;

    let available = !entries.is_empty();
    let forecast = if available {
        let count = entries.len() as f32;
        let avg_temp = entries.iter().map(|e| e.temp_c).sum::<f32>() / count;
        let max_prob = entries.iter().map(|e| e.precip_prob).max().unwrap_or(0);
        let max_precip = entries
            .iter()
            .map(|e| e.precip_mm)
            .fold(0.0f32, |a, b| a.max(b));
        let max_wind_entry = entries
            .iter()
            .max_by(|a, b| a.wind_speed_mph.total_cmp(&b.wind_speed_mph))
            .unwrap();

        // Pick most severe weather code in the window
        let code = entries
            .iter()
            .map(|e| e.weather_code)
            .max_by_key(|&c| weather_code_severity(c))
            .unwrap_or(1);

        let is_day = entries.iter().any(|e| e.is_day);

        HourlyForecast {
            hour: slot_start_hour,
            is_tomorrow: is_slot_tomorrow,
            is_day,
            temp_c: avg_temp,
            precip_prob: max_prob,
            precip_mm: max_precip,
            weather_code: code,
            wind_speed_mph: max_wind_entry.wind_speed_mph,
            wind_dir_deg: max_wind_entry.wind_dir_deg,
        }
    } else {
        // Placeholder only (never displayed: `available` is false).
        HourlyForecast {
            hour: slot_start_hour,
            is_tomorrow: is_slot_tomorrow,
            is_day: (7..19).contains(&slot_start_hour),
            temp_c: 0.0,
            precip_prob: 0,
            precip_mm: 0.0,
            weather_code: 0,
            wind_speed_mph: 0.0,
            wind_dir_deg: 0.0,
        }
    };

    ForecastSlot {
        label,
        hour: slot_start_hour,
        is_tomorrow: is_slot_tomorrow,
        is_night: is_night_hour(slot_start_hour, forecast.is_day),
        available,
        forecast,
    }
}

/// Builds the "NOW" slot using the current hour forecast, falling back to closest available hour
/// of today. If the forecast has no entries for today the slot is marked unavailable.
fn build_now_slot(weather: &WeatherData, current_hour: u8) -> ForecastSlot {
    let found = weather
        .hourly
        .iter()
        .find(|e| !e.is_tomorrow && e.hour == current_hour)
        .copied()
        .or_else(|| {
            weather
                .hourly
                .iter()
                .filter(|e| !e.is_tomorrow)
                .min_by_key(|e| (e.hour as i32 - current_hour as i32).abs())
                .copied()
        });
    let available = found.is_some();
    // Placeholder only (never displayed: `available` is false).
    let current_forecast = found.unwrap_or(HourlyForecast {
        hour: current_hour,
        is_tomorrow: false,
        is_day: (7..19).contains(&current_hour),
        temp_c: 0.0,
        precip_prob: 0,
        precip_mm: 0.0,
        weather_code: 0,
        wind_speed_mph: 0.0,
        wind_dir_deg: 0.0,
    });

    ForecastSlot {
        label: Rc::from("NOW"),
        hour: current_hour,
        is_tomorrow: false,
        is_night: is_night_hour(current_hour, current_forecast.is_day),
        available,
        forecast: current_forecast,
    }
}

/// Computes the start hour (absolute hour offset from today 00:00) for "the next 3 hours":
/// Starts 1 hour after the current hour rounded to the nearest hour.
/// e.g.
/// 5:01pm (17:01) -> round to 17 -> starts at 18 (6pm)
/// 5:30pm (17:30) -> round to 18 -> starts at 19 (7pm)
fn compute_forecast_start_abs(current_hour: u8, current_min: u8) -> i32 {
    let cur_h = current_hour as i32;
    let rounded_h = if current_min >= 30 { cur_h + 1 } else { cur_h };
    rounded_h + 1
}

pub fn select_timeline_slots(
    weather: &WeatherData,
    current_hour: u8,
    current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(4);
    slots.push(build_now_slot(weather, current_hour));

    let start_abs = compute_forecast_start_abs(current_hour, current_min);
    for i in 0..3 {
        let abs_h = start_abs + i;
        let h = abs_h.rem_euclid(24) as u8;
        slots.push(build_slot_range(
            weather,
            abs_h,
            abs_h,
            h.to_string().into(),
        ));
    }

    slots
}

/// Number of 1-hour forecast columns shown on the 96x32 station (after the "NOW" slot): two
/// full pages of 5.
pub const HOURLY_FORECAST_SLOTS: usize = 10;

/// First hour after the skipped night window (12am..7am) on the 96x32 station.
const NIGHT_END_HOUR: i32 = 7;

/// Moves an absolute hour inside the night window (12am..7am) forward to 7am the same day.
fn skip_night_hours(abs_h: i32) -> i32 {
    if abs_h.rem_euclid(24) < NIGHT_END_HOUR {
        abs_h.div_euclid(24) * 24 + NIGHT_END_HOUR
    } else {
        abs_h
    }
}

/// Selects forecast slots for the 96x32 station:
/// - Slot 0: Current timeslot ("NOW")
/// - Slot 1: the next hour (1 hour after the current hour rounded to the nearest hour), always shown
///   as-is, even at night (e.g. 12am).
/// - Slots 2..=10: the following 1-hour slots, skipping the night hours: anything from 12am up to
///   (but excluding) `NIGHT_END_HOUR` jumps to `NIGHT_END_HOUR` (7am), so 11pm is followed by 7am.
pub fn select_hourly_forecast_slots(
    weather: &WeatherData,
    current_hour: u8,
    current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(1 + HOURLY_FORECAST_SLOTS);
    slots.push(build_now_slot(weather, current_hour));

    let mut abs_h = compute_forecast_start_abs(current_hour, current_min);
    for i in 0..HOURLY_FORECAST_SLOTS {
        if i > 0 {
            abs_h = skip_night_hours(abs_h + 1);
        }
        let h = abs_h.rem_euclid(24) as u8;
        slots.push(build_slot_range(
            weather,
            abs_h,
            abs_h,
            h.to_string().into(),
        ));
    }

    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_select_hourly_forecast_slots_rules() {
        let weather = WeatherData::test_fixture();
        let labels = |s: &[ForecastSlot]| s.iter().map(|s| s.label.to_string()).collect::<Vec<_>>();

        // 5:01pm (17:01) -> nearest 5pm -> starts at 6pm; after 11pm jumps to 7am tomorrow
        let s1 = select_hourly_forecast_slots(&weather, 17, 1);
        assert_eq!(s1.len(), 1 + HOURLY_FORECAST_SLOTS);
        assert_eq!(
            labels(&s1),
            ["NOW", "18", "19", "20", "21", "22", "23", "7", "8", "9", "10"]
        );
        assert!(s1[..7].iter().all(|s| !s.is_tomorrow));
        assert!(s1[7..].iter().all(|s| s.is_tomorrow));

        // 5:30pm (17:30) -> nearest 6pm -> starts at 7pm
        let s2 = select_hourly_forecast_slots(&weather, 17, 30);
        assert_eq!(&*s2[1].label, "19");
        assert_eq!(&*s2[5].label, "23");
        assert_eq!(&*s2[6].label, "7");
        assert_eq!(&*s2[10].label, "11");

        // 10:00pm -> next is 11pm (fixed), then 7am, 8am, ... tomorrow
        let s3 = select_hourly_forecast_slots(&weather, 22, 0);
        assert_eq!(
            labels(&s3),
            ["NOW", "23", "7", "8", "9", "10", "11", "12", "13", "14", "15"]
        );
        assert!(!s3[1].is_tomorrow);
        assert!(s3[2..].iter().all(|s| s.is_tomorrow));

        // 11:00pm / 11:15pm -> next is 12am tomorrow (fixed, not skipped), then 7am, 8am, ...
        for min in [0, 15] {
            let s4 = select_hourly_forecast_slots(&weather, 23, min);
            assert_eq!(
                labels(&s4),
                ["NOW", "0", "7", "8", "9", "10", "11", "12", "13", "14", "15"]
            );
            assert!(s4[1..].iter().all(|s| s.is_tomorrow));
        }

        // 11:30pm -> rounds to 12am -> next is 1am (fixed), then 7am, ...
        let s5 = select_hourly_forecast_slots(&weather, 23, 30);
        assert_eq!(&*s5[1].label, "1");
        assert_eq!(&*s5[2].label, "7");
        assert!(s5[1..].iter().all(|s| s.is_tomorrow));

        // 2:00am -> next is 3am (fixed), then 7am the same day
        let s6 = select_hourly_forecast_slots(&weather, 2, 0);
        assert_eq!(
            labels(&s6),
            ["NOW", "3", "7", "8", "9", "10", "11", "12", "13", "14", "15"]
        );
        assert!(s6.iter().all(|s| !s.is_tomorrow));

        // 10:00am -> starts at 11am
        let s4 = select_hourly_forecast_slots(&weather, 10, 0);
        assert!(s4
            .iter()
            .skip(1)
            .enumerate()
            .all(|(i, s)| s.hour == 11 + i as u8));
        assert!(s4.iter().all(|s| s.available));
    }

    #[test]
    fn test_slots_unavailable_without_forecast_data() {
        let mut weather = WeatherData::test_fixture();
        weather.hourly.clear();
        let slots = select_hourly_forecast_slots(&weather, 10, 0);
        assert_eq!(slots.len(), 1 + HOURLY_FORECAST_SLOTS);
        assert!(slots.iter().all(|s| !s.available));

        // Only today's entries left (e.g. after a one-day rollover): tomorrow slots are unavailable.
        let mut weather = WeatherData::test_fixture();
        weather.hourly.retain(|e| !e.is_tomorrow);
        // 18:30 -> starts at 20:00; slots 5.. (7am onwards) are tomorrow.
        let slots = select_hourly_forecast_slots(&weather, 18, 30);
        assert!(slots[0].available);
        assert!(slots[1..5].iter().all(|s| s.available && !s.is_tomorrow));
        assert!(slots[5..].iter().all(|s| !s.available && s.is_tomorrow));
    }
}
