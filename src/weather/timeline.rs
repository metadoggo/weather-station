use std::rc::Rc;

use crate::services::{HourlyForecast, WeatherData};

#[derive(Debug, Clone)]
pub struct ForecastSlot {
    pub label: Rc<str>, // e.g. "NOW", "10", "7-9", "10-12"
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_night: bool,
    /// False when the forecast has no entries for this slot (e.g. a cached forecast that has aged
    /// past its last day). `forecast` then only holds placeholder values and must not be shown.
    pub available: bool,
    pub forecast: HourlyForecast,
}

fn format_hour_range_label(start_hour: u8, end_hour: u8) -> Rc<str> {
    format!("{}.{}", start_hour, end_hour).into()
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

/// Selects forecast slots for the 96x32 station:
/// - Slot 0: Current timeslot ("NOW")
/// - Slots 1..3: Next 3 individual 1-hour slots (starting 1 hour after current hour rounded to nearest hour)
/// - Slots 4..5: Next two 3-hour consolidated slots. If a slot starts in the night window (>= 11pm or < 7am),
///   it jumps to tomorrow morning (7-9am and 10-12pm).
pub fn select_8h_forecast_slots(
    weather: &WeatherData,
    current_hour: u8,
    current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(6);

    // Slot 0: Always current timeslot ("NOW")
    slots.push(build_now_slot(weather, current_hour));

    // Next 3 hours start 1 hour after current hour rounded to nearest hour:
    // e.g. 5:01pm (17:01) -> round to 17 -> start at 18 (6pm)
    // e.g. 5:30pm (17:30) -> round to 18 -> start at 19 (7pm)
    let start_abs = compute_forecast_start_abs(current_hour, current_min);

    // Slots 1..3: Next 3 consecutive 1-hour slots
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

    // Slots 4 and 5:
    // Slot 4 normally spans 3 hours starting after Slot 3 (start_abs + 3 ..= start_abs + 5)
    // Slot 5 normally spans 3 hours starting after Slot 4 (start_abs + 6 ..= start_abs + 8)
    let h4_start_abs = start_abs + 3;
    let h4_end_abs = start_abs + 5;

    let h5_start_abs = start_abs + 6;
    let h5_end_abs = start_abs + 8;

    // A slot is considered a night slot if it starts on or after 11pm (23:00)
    // or starts before 7am (0..6)
    let is_night_slot = |start: i32| -> bool {
        let h = start.rem_euclid(24);
        h >= 23 || h < 7
    };

    if is_night_slot(h4_start_abs) {
        // If 4th slot hits night, jump to morning:
        // Slot 4 forecasts 7am-9am
        // Slot 5 forecasts 10am-12pm
        let is_tom = start_abs >= 7;
        let day_offset = if is_tom { 24 } else { 0 };
        slots.push(build_slot_range(
            weather,
            day_offset + 7,
            day_offset + 9,
            format_hour_range_label(7, 9),
        ));
        slots.push(build_slot_range(
            weather,
            day_offset + 10,
            day_offset + 12,
            format_hour_range_label(10, 12),
        ));
    } else {
        // Slot 4 starts before 11pm (normal daytime/evening slot)
        let h4_s = h4_start_abs.rem_euclid(24) as u8;
        let h4_e = h4_end_abs.rem_euclid(24) as u8;
        slots.push(build_slot_range(
            weather,
            h4_start_abs,
            h4_end_abs,
            format_hour_range_label(h4_s, h4_e),
        ));

        if is_night_slot(h5_start_abs) {
            // Slot 5 hits night -> forecast 7am-9am
            let is_tom = h5_start_abs >= 7;
            let day_offset = if is_tom { 24 } else { 0 };
            slots.push(build_slot_range(
                weather,
                day_offset + 7,
                day_offset + 9,
                format_hour_range_label(7, 9),
            ));
        } else {
            let h5_s = h5_start_abs.rem_euclid(24) as u8;
            let h5_e = h5_end_abs.rem_euclid(24) as u8;
            slots.push(build_slot_range(
                weather,
                h5_start_abs,
                h5_end_abs,
                format_hour_range_label(h5_s, h5_e),
            ));
        }
    }

    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hour_conversions() {
        assert_eq!(&*format_hour_range_label(7, 9), "7.9");
        assert_eq!(&*format_hour_range_label(10, 12), "10.12");
        assert_eq!(&*format_hour_range_label(14, 16), "14.16");
        assert_eq!(&*format_hour_range_label(21, 23), "21.23");
        assert_eq!(&*format_hour_range_label(22, 0), "22.0");
    }

    #[test]
    fn test_select_8h_forecast_slots_rules() {
        let weather = WeatherData::test_fixture();

        // 5:01pm (17:01) -> nearest 5pm -> starts at 6pm
        // Col 1 = 6pm, Col 2 = 7pm, Col 3 = 8pm
        // Col 4 starts at 9pm (before 11pm) -> 9.11
        // Col 5 starts at 12am (night) -> 7.9 (tomorrow)
        let s1 = select_8h_forecast_slots(&weather, 17, 1);
        assert_eq!(s1.len(), 6);
        assert_eq!(&*s1[0].label, "NOW");
        assert_eq!(&*s1[1].label, "6");
        assert_eq!(&*s1[2].label, "7");
        assert_eq!(&*s1[3].label, "8");
        assert_eq!(&*s1[4].label, "9.11");
        assert!(!s1[4].is_tomorrow);
        assert_eq!(&*s1[5].label, "7.9");
        assert!(s1[5].is_tomorrow);

        // 5:30pm (17:30) -> nearest 6pm -> starts at 7pm
        // Col 1 = 7pm, Col 2 = 8pm, Col 3 = 9pm
        // Col 4 starts at 10pm (before 11pm) -> 10.12
        // Col 5 starts at 1am (night) -> 7.9 (tomorrow)
        let s2 = select_8h_forecast_slots(&weather, 17, 30);
        assert_eq!(&*s2[1].label, "7");
        assert_eq!(&*s2[2].label, "8");
        assert_eq!(&*s2[3].label, "9");
        assert_eq!(&*s2[4].label, "10.12");
        assert!(!s2[4].is_tomorrow);
        assert_eq!(&*s2[5].label, "7.9");
        assert!(s2[5].is_tomorrow);

        // 6:30pm (18:30) -> nearest 7pm -> starts at 8pm
        // Col 1 = 8pm, Col 2 = 9pm, Col 3 = 10pm
        // Col 4 starts at 11pm (night) -> jumps to 7.9 (tomorrow), Col 5 becomes 10.12 (tomorrow)
        let s3 = select_8h_forecast_slots(&weather, 18, 30);
        assert_eq!(&*s3[1].label, "8");
        assert_eq!(&*s3[2].label, "9");
        assert_eq!(&*s3[3].label, "10");
        assert_eq!(&*s3[4].label, "7.9");
        assert!(s3[4].is_tomorrow);
        assert_eq!(&*s3[5].label, "10.12");
        assert!(s3[5].is_tomorrow);

        // 11:15pm (23:15) -> nearest 11pm -> starts at 12am tomorrow
        // Col 1 = 12am, Col 2 = 1am, Col 3 = 2am, Col 4 = 7.9, Col 5 = 10.12
        let s4 = select_8h_forecast_slots(&weather, 23, 15);
        assert_eq!(&*s4[1].label, "12");
        assert_eq!(&*s4[2].label, "1");
        assert_eq!(&*s4[3].label, "2");
        assert_eq!(&*s4[4].label, "7.9");
        assert!(s4[4].is_tomorrow);
        assert_eq!(&*s4[5].label, "10.12");
        assert!(s4[5].is_tomorrow);

        // 10:00am -> nearest 10am -> starts at 11am
        // Col 1 = 11am, Col 2 = 12pm, Col 3 = 1pm, Col 4 = 14.16, Col 5 = 17.19
        let s5 = select_8h_forecast_slots(&weather, 10, 0);
        assert_eq!(&*s5[1].label, "11");
        assert_eq!(&*s5[2].label, "12");
        assert_eq!(&*s5[3].label, "13");
        assert_eq!(&*s5[4].label, "14.16");
        assert_eq!(&*s5[5].label, "17.19");
        assert!(!s5[5].is_tomorrow);
        assert!(s5.iter().all(|s| s.available));
    }

    #[test]
    fn test_slots_unavailable_without_forecast_data() {
        let mut weather = WeatherData::test_fixture();
        weather.hourly.clear();
        let slots = select_8h_forecast_slots(&weather, 10, 0);
        assert_eq!(slots.len(), 6);
        assert!(slots.iter().all(|s| !s.available));

        // Only today's entries left (e.g. after a one-day rollover): tomorrow slots are unavailable.
        let mut weather = WeatherData::test_fixture();
        weather.hourly.retain(|e| !e.is_tomorrow);
        let slots = select_8h_forecast_slots(&weather, 18, 30);
        assert!(slots[0].available);
        assert!(!slots[4].available && slots[4].is_tomorrow);
    }
}
