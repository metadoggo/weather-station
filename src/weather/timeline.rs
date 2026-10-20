use crate::services::{HourlyForecast, WeatherData};

#[derive(Debug, Clone, Copy)]
pub struct ForecastSlot {
    pub label: &'static str, // e.g. "NOW", "10pm", "8am", "11am"
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_night: bool,
    pub forecast: HourlyForecast,
}

pub fn format_hour_label(hour: u8) -> &'static str {
    match hour {
        0 => "12am",
        1 => "1am",
        2 => "2am",
        3 => "3am",
        4 => "4am",
        5 => "5am",
        6 => "6am",
        7 => "7am",
        8 => "8am",
        9 => "9am",
        10 => "10am",
        11 => "11am",
        12 => "12pm",
        13 => "1pm",
        14 => "2pm",
        15 => "3pm",
        16 => "4pm",
        17 => "5pm",
        18 => "6pm",
        19 => "7pm",
        20 => "8pm",
        21 => "9pm",
        22 => "10pm",
        23 => "11pm",
        _ => "--",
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

/// Helper to construct a single ForecastSlot by aggregating 1 or more hours in WeatherData.
fn build_slot_range(
    weather: &WeatherData,
    is_tomorrow: bool,
    start_hour: u8,
    end_hour: u8,
    label: &'static str,
) -> ForecastSlot {
    let entries: Vec<&HourlyForecast> = weather
        .hourly
        .iter()
        .filter(|e| e.is_tomorrow == is_tomorrow && e.hour >= start_hour && e.hour <= end_hour)
        .collect();

    let forecast = if !entries.is_empty() {
        let count = entries.len() as f32;
        let avg_temp = entries.iter().map(|e| e.temp_c).sum::<f32>() / count;
        let max_prob = entries.iter().map(|e| e.precip_prob).max().unwrap_or(0);
        let max_precip = entries
            .iter()
            .map(|e| e.precip_mm)
            .fold(0.0f32, |a, b| a.max(b));
        let max_wind_entry = entries
            .iter()
            .max_by(|a, b| a.wind_speed_mph.partial_cmp(&b.wind_speed_mph).unwrap())
            .unwrap();

        // Pick most severe weather code in the window
        let code = entries
            .iter()
            .map(|e| e.weather_code)
            .max_by_key(|&c| weather_code_severity(c))
            .unwrap_or(1);

        let is_day = entries.iter().any(|e| e.is_day);

        HourlyForecast {
            hour: start_hour,
            is_tomorrow,
            is_day,
            temp_c: avg_temp,
            precip_prob: max_prob,
            precip_mm: max_precip,
            weather_code: code,
            wind_speed_mph: max_wind_entry.wind_speed_mph,
            wind_dir_deg: max_wind_entry.wind_dir_deg,
        }
    } else {
        HourlyForecast {
            hour: start_hour,
            is_tomorrow,
            is_day: start_hour >= 7 && start_hour < 19,
            temp_c: 15.0,
            precip_prob: 0,
            precip_mm: 0.0,
            weather_code: 1,
            wind_speed_mph: 5.0,
            wind_dir_deg: 210.0,
        }
    };

    let is_night = if start_hour >= 7 && start_hour < 19 {
        false
    } else {
        !forecast.is_day
    };

    ForecastSlot {
        label,
        hour: start_hour,
        is_tomorrow,
        is_night,
        forecast,
    }
}

/// Computes the start hour (absolute hour offset from today 00:00) for "the next 3 hours":
/// Starts 1 hour after the current hour rounded to the nearest hour.
/// e.g.
/// 5:01pm (17:01) -> round to 17 -> starts at 18 (6pm)
/// 5:30pm (17:30) -> round to 18 -> starts at 19 (7pm)
fn compute_forecast_start_abs(current_hour: u8, current_min: u8) -> i32 {
    let cur_h = current_hour as i32;
    let rounded_h = if current_min >= 30 {
        cur_h + 1
    } else {
        cur_h
    };
    rounded_h + 1
}

pub fn select_timeline_slots(
    weather: &WeatherData,
    current_hour: u8,
    current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(4);

    let cur = current_hour;

    // Slot 0: NOW
    let current_forecast = weather
        .hourly
        .iter()
        .find(|e| !e.is_tomorrow && e.hour == cur)
        .copied()
        .or_else(|| weather.hourly.first().copied())
        .unwrap_or_else(|| HourlyForecast {
            hour: cur,
            is_tomorrow: false,
            is_day: cur >= 7 && cur < 19,
            temp_c: 15.0,
            precip_prob: 10,
            precip_mm: 0.0,
            weather_code: 1,
            wind_speed_mph: 8.0,
            wind_dir_deg: 210.0,
        });

    let is_night = if cur >= 7 && cur < 19 {
        false
    } else {
        !current_forecast.is_day
    };

    slots.push(ForecastSlot {
        label: "NOW",
        hour: cur,
        is_tomorrow: false,
        is_night,
        forecast: current_forecast,
    });

    // Slots 1..3: Always the next 3 hour slots
    let start_abs = compute_forecast_start_abs(current_hour, current_min);
    for i in 0..3 {
        let abs_h = start_abs + i;
        let is_tomorrow = abs_h >= 24;
        let h = (abs_h.rem_euclid(24)) as u8;
        slots.push(build_slot_range(
            weather,
            is_tomorrow,
            h,
            h,
            format_hour_label(h),
        ));
    }

    slots
}

/// Selects forecast slots for the 96x32 station:
/// - Slot 0: Current timeslot ("NOW")
/// - Slots 1..3: Always the next 3 hour slots (starting 1 hour after current hour rounded to nearest hour)
/// - Slots 4..5: If the 4th or 5th column starts on or after 11pm or ends at/before 6am the next day,
///   forecast 7am-9am for that slot. If slot is 4, then slot 5 is the following 4 hours (10am-12pm).
pub fn select_8h_forecast_slots(
    weather: &WeatherData,
    current_hour: u8,
    current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(6);

    // 1. Slot 0: Always current timeslot ("NOW")
    let cur = current_hour;
    let current_forecast = weather
        .hourly
        .iter()
        .find(|e| !e.is_tomorrow && e.hour == cur)
        .copied()
        .or_else(|| {
            weather
                .hourly
                .iter()
                .filter(|e| !e.is_tomorrow)
                .min_by_key(|e| (e.hour as i32 - cur as i32).abs())
                .copied()
        })
        .or_else(|| weather.hourly.first().copied())
        .unwrap_or_else(|| HourlyForecast {
            hour: cur,
            is_tomorrow: false,
            is_day: cur >= 7 && cur < 19,
            temp_c: 15.0,
            precip_prob: 10,
            precip_mm: 0.0,
            weather_code: 1,
            wind_speed_mph: 8.0,
            wind_dir_deg: 210.0,
        });

    let is_night = if cur >= 7 && cur < 19 {
        false
    } else {
        !current_forecast.is_day
    };

    slots.push(ForecastSlot {
        label: "NOW",
        hour: cur,
        is_tomorrow: false,
        is_night,
        forecast: current_forecast,
    });

    // 2. "The next 3 hours" starts 1 hour after current hour rounded to nearest hour:
    // e.g. 5:01pm (17:01) -> round to 17 -> start at 18 (6pm)
    // e.g. 5:30pm (17:30) -> round to 18 -> start at 19 (7pm)
    let start_abs = compute_forecast_start_abs(current_hour, current_min);

    // Columns 1..3: Next 3 consecutive 1-hour slots
    for i in 0..3 {
        let abs_h = start_abs + i;
        let is_tomorrow = abs_h >= 24;
        let h = (abs_h.rem_euclid(24)) as u8;
        slots.push(build_slot_range(
            weather,
            is_tomorrow,
            h,
            h,
            format_hour_label(h),
        ));
    }

    // Columns 4 and 5:
    // Column 4 normally spans 3 hours starting after Column 3 (start_abs + 3 ..= start_abs + 5)
    // Column 5 normally spans 3 hours starting after Column 4 (start_abs + 6 ..= start_abs + 8)
    let h4_start_abs = start_abs + 3;
    let h4_end_abs = start_abs + 5;

    let h5_start_abs = start_abs + 6;
    let h5_end_abs = start_abs + 8;

    // A slot touches the night if it starts on or after 11pm (23:00)
    // or ends at/before 6am (30:00 relative to today, i.e. 24 + 6)
    let is_night_slot = |start: i32, end: i32| -> bool {
        // Night window is 23:00 tonight (23) through 06:00 tomorrow (30), or early morning before 7am (0..6)
        start >= 23 || start < 7 || (end >= 23 && end <= 30)
    };

    let col4_is_night = is_night_slot(h4_start_abs, h4_end_abs);

    if col4_is_night {
        // If 4th column hits night:
        // Column 4 forecasts 7am-9am
        // Column 5 forecasts the following 4 hours: 10am-12pm
        // If current time is afternoon/night (start_abs >= 7), these belong to tomorrow;
        // if early morning before 7am today, these belong to today.
        let is_tom = start_abs >= 7;
        slots.push(build_slot_range(weather, is_tom, 7, 9, format_hour_label(7)));
        slots.push(build_slot_range(weather, is_tom, 10, 12, format_hour_label(10)));
    } else {
        // Column 4 is normal daytime slot
        let is_tom_4 = h4_start_abs >= 24;
        let h4_s = (h4_start_abs.rem_euclid(24)) as u8;
        let h4_e = (h4_end_abs.rem_euclid(24)) as u8;
        slots.push(build_slot_range(
            weather,
            is_tom_4,
            h4_s,
            h4_e,
            format_hour_label(h4_s),
        ));

        let col5_is_night = is_night_slot(h5_start_abs, h5_end_abs);
        if col5_is_night {
            // Column 5 hits night -> forecast 7am-9am
            let is_tom = h5_start_abs >= 7;
            slots.push(build_slot_range(weather, is_tom, 7, 9, format_hour_label(7)));
        } else {
            let is_tom_5 = h5_start_abs >= 24;
            let h5_s = (h5_start_abs.rem_euclid(24)) as u8;
            let h5_e = (h5_end_abs.rem_euclid(24)) as u8;
            slots.push(build_slot_range(
                weather,
                is_tom_5,
                h5_s,
                h5_e,
                format_hour_label(h5_s),
            ));
        }
    }

    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_select_8h_forecast_slots_rules() {
        let weather = WeatherData::default_school_day();

        // 5:01pm (17:01) -> nearest 5pm -> starts at 6pm
        // Col 1 = 6pm, Col 2 = 7pm, Col 3 = 8pm, Col 4 = 9pm, Col 5 = 7am (tomorrow)
        let s1 = select_8h_forecast_slots(&weather, 17, 1);
        assert_eq!(s1.len(), 6);
        assert_eq!(s1[0].label, "NOW");
        assert_eq!(s1[1].label, "6pm");
        assert_eq!(s1[2].label, "7pm");
        assert_eq!(s1[3].label, "8pm");
        assert_eq!(s1[4].label, "9pm");
        assert_eq!(s1[5].label, "7am");
        assert!(s1[5].is_tomorrow);

        // 5:30pm (17:30) -> nearest 6pm -> starts at 7pm
        // Col 1 = 7pm, Col 2 = 8pm, Col 3 = 9pm
        // Col 4 would end at midnight (night) -> Col 4 becomes 7am, Col 5 becomes 10am
        let s2 = select_8h_forecast_slots(&weather, 17, 30);
        assert_eq!(s2[1].label, "7pm");
        assert_eq!(s2[2].label, "8pm");
        assert_eq!(s2[3].label, "9pm");
        assert_eq!(s2[4].label, "7am");
        assert!(s2[4].is_tomorrow);
        assert_eq!(s2[5].label, "10am");
        assert!(s2[5].is_tomorrow);

        // 6:30pm (18:30) -> nearest 7pm -> starts at 8pm
        // Col 1 = 8pm, Col 2 = 9pm, Col 3 = 10pm, Col 4 = 7am, Col 5 = 10am
        let s3 = select_8h_forecast_slots(&weather, 18, 30);
        assert_eq!(s3[1].label, "8pm");
        assert_eq!(s3[2].label, "9pm");
        assert_eq!(s3[3].label, "10pm");
        assert_eq!(s3[4].label, "7am");
        assert!(s3[4].is_tomorrow);
        assert_eq!(s3[5].label, "10am");
        assert!(s3[5].is_tomorrow);

        // 11:15pm (23:15) -> nearest 11pm -> starts at 12am tomorrow
        // Col 1 = 12am, Col 2 = 1am, Col 3 = 2am, Col 4 = 7am, Col 5 = 10am
        let s4 = select_8h_forecast_slots(&weather, 23, 15);
        assert_eq!(s4[1].label, "12am");
        assert_eq!(s4[2].label, "1am");
        assert_eq!(s4[3].label, "2am");
        assert_eq!(s4[4].label, "7am");
        assert!(s4[4].is_tomorrow);
        assert_eq!(s4[5].label, "10am");
        assert!(s4[5].is_tomorrow);

        // 10:00am -> nearest 10am -> starts at 11am
        // Col 1 = 11am, Col 2 = 12pm, Col 3 = 1pm, Col 4 = 2pm, Col 5 = 5pm (daytime)
        let s5 = select_8h_forecast_slots(&weather, 10, 0);
        assert_eq!(s5[1].label, "11am");
        assert_eq!(s5[2].label, "12pm");
        assert_eq!(s5[3].label, "1pm");
        assert_eq!(s5[4].label, "2pm");
        assert_eq!(s5[5].label, "5pm");
        assert!(!s5[5].is_tomorrow);
    }
}
