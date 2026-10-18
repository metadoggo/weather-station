use crate::services::{HourlyForecast, WeatherData};

#[derive(Debug, Clone)]
pub struct ForecastSlot {
    pub label: String, // e.g. "NOW", "10pm", "8am", "11am"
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
        .unwrap_or_else(|| HourlyForecast {
            time_str: format!("T{:02}:00", cur),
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
        let first_h = if cur < start_active {
            start_active
        } else {
            cur + 1
        };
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
        if let Some(entry) = weather
            .hourly
            .iter()
            .find(|e| !e.is_tomorrow && e.hour == h)
        {
            let is_night = if h >= 7 && h < 19 {
                false
            } else {
                !entry.is_day
            };
            slots.push(ForecastSlot {
                label: format_hour_label(h),
                hour: h,
                is_tomorrow: false,
                is_night,
                forecast: entry.clone(),
            });
        }
    }

    for &h in &target_tomorrow_hours {
        if let Some(entry) = weather.hourly.iter().find(|e| e.is_tomorrow && e.hour == h) {
            let is_night = if h >= 7 && h < 19 {
                false
            } else {
                !entry.is_day
            };
            slots.push(ForecastSlot {
                label: format_hour_label(h),
                hour: h,
                is_tomorrow: true,
                is_night,
                forecast: entry.clone(),
            });
        }
    }

    // Fallback: fill any missing slots up to 4
    let mut iter = weather.hourly.iter();
    while slots.len() < 4 {
        if let Some(entry) = iter.next() {
            if !slots
                .iter()
                .any(|s| s.hour == entry.hour && s.is_tomorrow == entry.is_tomorrow)
            {
                let is_night = if entry.hour >= 7 && entry.hour < 19 {
                    false
                } else {
                    !entry.is_day
                };
                slots.push(ForecastSlot {
                    label: format_hour_label(entry.hour),
                    hour: entry.hour,
                    is_tomorrow: entry.is_tomorrow,
                    is_night,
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

/// Selects forecast slots for the 96x32 station:
/// - Slot 0: Current timeslot ("NOW")
/// - Slots 1..5: 5 forecast columns starting from next hour rounded up to nearest hour.
///   After 10pm (22:00), skips all night time hours (23:00..=06:00) and resumes at 7am the next day!
pub fn select_8h_forecast_slots(
    weather: &WeatherData,
    current_hour: u8,
    _current_min: u8,
) -> Vec<ForecastSlot> {
    let mut slots = Vec::with_capacity(6);

    // 1. Slot 0: Always current timeslot ("NOW")
    let cur = current_hour;
    let current_forecast = weather
        .hourly
        .iter()
        .find(|e| !e.is_tomorrow && e.hour == cur)
        .cloned()
        .or_else(|| {
            weather
                .hourly
                .iter()
                .filter(|e| !e.is_tomorrow)
                .min_by_key(|e| (e.hour as i32 - cur as i32).abs())
                .cloned()
        })
        .or_else(|| weather.hourly.first().cloned())
        .unwrap_or_else(|| HourlyForecast {
            time_str: format!("T{:02}:00", cur),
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
        label: "NOW".to_string(),
        hour: cur,
        is_tomorrow: false,
        is_night,
        forecast: current_forecast.clone(),
    });

    // 2. Select 5 forecast slots:
    // First 3 columns are hourly forecasts (+1h steps).
    // Remaining 2 columns are 3-hour forecasts (+3h steps).
    // Totals: +1h, +1h, +1h, +3h, +3h = 9 hours of forecast!
    // After 11pm (hour 23), skip all night hours and resume at 7am next day!
    let raw_next = cur + 1;

    let (mut is_tomorrow, mut target_h) = if cur >= 23 {
        (true, 7)
    } else if cur < 7 {
        (false, 7)
    } else if raw_next > 23 {
        (true, 7)
    } else {
        (false, raw_next)
    };

    let mut target_slots = Vec::with_capacity(5);
    target_slots.push((is_tomorrow, target_h));

    for i in 1..5 {
        let step = if i < 3 { 1 } else { 3 };
        if target_h + step > 23 {
            is_tomorrow = true;
            target_h = 7;
        } else {
            target_h += step;
        }
        target_slots.push((is_tomorrow, target_h));
    }

    for (is_tom, h) in target_slots {
        let entry = weather
            .hourly
            .iter()
            .find(|e| e.is_tomorrow == is_tom && e.hour == h)
            .cloned()
            .or_else(|| {
                weather
                    .hourly
                    .iter()
                    .filter(|e| e.is_tomorrow == is_tom)
                    .min_by_key(|e| (e.hour as i32 - h as i32).abs())
                    .cloned()
            })
            .or_else(|| weather.hourly.first().cloned())
            .unwrap_or_else(|| HourlyForecast {
                time_str: format!("T{:02}:00", h),
                hour: h,
                is_tomorrow: is_tom,
                is_day: h >= 7 && h < 19,
                temp_c: current_forecast.temp_c,
                precip_prob: 0,
                precip_mm: 0.0,
                weather_code: current_forecast.weather_code,
                wind_speed_mph: current_forecast.wind_speed_mph,
                wind_dir_deg: current_forecast.wind_dir_deg,
            });

        let is_night = if h >= 7 && h < 19 {
            false
        } else {
            !entry.is_day
        };

        slots.push(ForecastSlot {
            label: format_hour_label(h),
            hour: h,
            is_tomorrow: is_tom,
            is_night,
            forecast: entry,
        });
    }

    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_select_8h_forecast_slots_skips_night() {
        let weather = WeatherData::default_school_day();

        // 14:30 -> 3pm (+1h), 4pm (+1h), 5pm (+1h), 8pm (+3h), 11pm (+3h) - total 9h forecast
        let s1 = select_8h_forecast_slots(&weather, 14, 30);
        assert_eq!(s1.len(), 6);
        assert_eq!(s1[0].label, "NOW");
        assert_eq!(s1[1].label, "3pm");
        assert_eq!(s1[2].label, "4pm");
        assert_eq!(s1[3].label, "5pm");
        assert_eq!(s1[4].label, "8pm");
        assert_eq!(s1[5].label, "11pm");
        assert!(!s1[5].is_tomorrow);

        // 18:30 -> 7pm (+1h), 8pm (+1h), 9pm (+1h), 7am (tom, skips night), 10am (tom, +3h)
        let s2 = select_8h_forecast_slots(&weather, 18, 30);
        assert_eq!(s2[1].label, "7pm");
        assert_eq!(s2[2].label, "8pm");
        assert_eq!(s2[3].label, "9pm");
        assert_eq!(s2[4].label, "7am");
        assert!(s2[4].is_tomorrow);
        assert_eq!(s2[5].label, "10am");
        assert!(s2[5].is_tomorrow);

        // 23:15 (after 11pm) -> starts at 7am tomorrow: 7am, 8am, 9am, 12pm, 3pm
        let s3 = select_8h_forecast_slots(&weather, 23, 15);
        assert_eq!(s3[1].label, "7am");
        assert!(s3[1].is_tomorrow);
        assert_eq!(s3[2].label, "8am");
        assert_eq!(s3[3].label, "9am");
        assert_eq!(s3[4].label, "12pm");
        assert_eq!(s3[5].label, "3pm");

        // 01:30 (early morning before 7am) -> resumes at 7am today: 7am, 8am, 9am, 12pm, 3pm
        let s4 = select_8h_forecast_slots(&weather, 1, 30);
        assert_eq!(s4[1].label, "7am");
        assert!(!s4[1].is_tomorrow);
        assert_eq!(s4[2].label, "8am");
        assert_eq!(s4[3].label, "9am");
        assert_eq!(s4[4].label, "12pm");
        assert_eq!(s4[5].label, "3pm");
    }
}
