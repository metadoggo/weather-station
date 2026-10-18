use crate::services::{HourlyForecast, WeatherData};

#[derive(Debug, Clone)]
pub struct ForecastSlot {
    pub label: String,       // e.g. "NOW", "10pm", "8am", "11am"
    pub hour: u8,
    pub is_tomorrow: bool,
    pub is_night: bool,
    pub forecast: HourlyForecast,
}

pub fn format_hour_label(hour: u8) -> String {
    match hour {
        0 => "12am".to_string(),
        1..=11 => format!("{}am", hour),
        12 => "12pm".to_string(),
        13..=23 => format!("{}pm", hour - 12),
        _ => format!("{}", hour),
    }
}

pub fn select_timeline_slots(weather: &WeatherData, current_hour: u8) -> Vec<ForecastSlot> {
    let mut slots = Vec::new();

    let cur = current_hour;

    // =========================================================================
    // SLOT 1: ALWAYS THE CURRENT TIMESLOT ("NOW")
    // =========================================================================
    let current_forecast = weather
        .hourly
        .iter()
        .find(|e| !e.is_tomorrow && e.hour == cur)
        .cloned()
        .or_else(|| weather.hourly.first().cloned())
        .unwrap_or_else(|| {
            HourlyForecast {
                time_str: format!("T{:02}:00", cur),
                hour: cur,
                is_tomorrow: false,
                is_day: cur >= 7 && cur < 19,
                temp_c: 15.0,
                rain_prob: 10,
                rain_mm: 0.0,
                weather_code: 1,
                wind_speed_mph: 8.0,
                wind_dir_deg: 210.0,
            }
        });

    let is_night = !current_forecast.is_day;

    slots.push(ForecastSlot {
        label: "NOW".to_string(),
        hour: cur,
        is_tomorrow: false,
        is_night,
        forecast: current_forecast,
    });

    // =========================================================================
    // SLOTS 2..4: 3 FUTURE PREDICTIONS ACROSS THE 9-HOUR ACTIVE WINDOW (8am-10pm)
    // =========================================================================
    let start_active: u8 = 8;
    let end_active: u8 = 22;
    let window_span: u8 = 9;

    let hours_left_today = if cur < start_active {
        window_span
    } else if cur >= end_active {
        0
    } else {
        end_active.saturating_sub(cur)
    };

    // Determine how many of the 3 future columns belong to today vs tomorrow
    let (n_today, n_tomorrow) = if hours_left_today >= window_span {
        (3, 0)
    } else if hours_left_today == 0 {
        (0, 3)
    } else {
        let prop = (hours_left_today as f32) / (window_span as f32);
        let count_today = (prop * 3.0).round() as usize;
        let count_today = count_today.clamp(1, 2);
        (count_today, 3 - count_today)
    };

    // 1. Target hours for Today (future hours up to 10pm)
    let mut target_today_hours = Vec::new();
    if n_today > 0 {
        let first_h = if cur < start_active { start_active } else { cur + 1 };
        let last_h = end_active;
        if n_today == 1 {
            target_today_hours.push(last_h); // e.g. 10pm
        } else if n_today == 2 {
            let mid = ((first_h as f32 + last_h as f32) / 2.0).round() as u8;
            target_today_hours.push(mid);
            target_today_hours.push(last_h);
        } else {
            // 3 slots today
            let span = last_h.saturating_sub(first_h) as f32;
            let step = span / 2.0;
            for i in 0..3 {
                let h = ((first_h as f32) + (i as f32) * step).round() as u8;
                target_today_hours.push(h.min(end_active));
            }
        }
    }

    // 2. Target hours for Tomorrow (starting at 8am)
    let mut target_tomorrow_hours = Vec::new();
    if n_tomorrow > 0 {
        match n_tomorrow {
            1 => target_tomorrow_hours.push(8),
            2 => {
                target_tomorrow_hours.push(8);
                target_tomorrow_hours.push(11);
            }
            3 => {
                target_tomorrow_hours.push(8);
                target_tomorrow_hours.push(11);
                target_tomorrow_hours.push(14);
            }
            _ => {}
        }
    }

    // 3. Find matching forecast entries from WeatherData for each future target
    for &h in &target_today_hours {
        if let Some(entry) = weather.hourly.iter().find(|e| !e.is_tomorrow && e.hour == h) {
            slots.push(ForecastSlot {
                label: format_hour_label(h),
                hour: h,
                is_tomorrow: false,
                is_night: !entry.is_day,
                forecast: entry.clone(),
            });
        }
    }

    for &h in &target_tomorrow_hours {
        if let Some(entry) = weather.hourly.iter().find(|e| e.is_tomorrow && e.hour == h) {
            slots.push(ForecastSlot {
                label: format_hour_label(h),
                hour: h,
                is_tomorrow: true,
                is_night: !entry.is_day,
                forecast: entry.clone(),
            });
        }
    }

    // Fallback: fill any missing slots up to 4
    let mut iter = weather.hourly.iter();
    while slots.len() < 4 {
        if let Some(entry) = iter.next() {
            if !slots.iter().any(|s| s.hour == entry.hour && s.is_tomorrow == entry.is_tomorrow) {
                slots.push(ForecastSlot {
                    label: format_hour_label(entry.hour),
                    hour: entry.hour,
                    is_tomorrow: entry.is_tomorrow,
                    is_night: !entry.is_day,
                    forecast: entry.clone(),
                });
            }
        } else {
            break;
        }
    }

    slots.truncate(4);
    slots
}
