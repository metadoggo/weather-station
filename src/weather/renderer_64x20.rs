use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{draw_text_2x, draw_text_centered_2x, text_width_2x};
use super::icons::{draw_weather_icon, draw_wind_arrow};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};
use crate::services::{WeatherCondition, WeatherData};

#[derive(Debug, Clone)]
pub struct TomorrowSchoolSummary {
    /// False when the forecast has no school-hour entries for tomorrow; the other fields are then
    /// placeholders and must not be shown.
    pub available: bool,
    pub max_temp_c: f32,
    pub max_precip_prob: u8,
    pub max_precip_mm: f32,
    pub max_wind_mph: f32,
    pub wind_dir_deg: f32,
    pub dominant_condition: WeatherCondition,
}



/// Dim placeholder colour for "--" when no forecast data is available.
const NO_DATA_COLOR: Rgb888 = Rgb888::new(50, 75, 100);

pub fn summarize_tomorrow_school_hours(weather: &WeatherData) -> TomorrowSchoolSummary {
    // School hours: 8am (08:00) to 5pm (17:00) inclusive
    let school_entries = weather
        .hourly
        .iter()
        .filter(|e| e.is_tomorrow && e.hour >= 8 && e.hour <= 17);

    let mut count = 0usize;
    let mut max_temp: f32 = -100.0;
    let mut max_precip_prob: u8 = 0;
    let mut max_precip_mm: f32 = 0.0;
    let mut max_wind_mph: f32 = 0.0;
    let mut max_wind_dir: f32 = 210.0;

    let mut has_thunderstorm = false;
    let mut has_heavy_rain = false;
    let mut has_snow = false;
    let mut has_rain = false;
    let mut has_drizzle = false;
    let mut has_fog = false;
    let mut has_overcast = false;
    let mut has_partly_cloudy = false;

    for e in school_entries {
        count += 1;
        if e.temp_c > max_temp {
            max_temp = e.temp_c;
        }
        if e.precip_prob > max_precip_prob {
            max_precip_prob = e.precip_prob;
        }
        if e.precip_mm > max_precip_mm {
            max_precip_mm = e.precip_mm;
        }
        if e.wind_speed_mph > max_wind_mph {
            max_wind_mph = e.wind_speed_mph;
            max_wind_dir = e.wind_dir_deg;
        }

        match e.condition() {
            WeatherCondition::Thunderstorm => has_thunderstorm = true,
            WeatherCondition::HeavyRain => has_heavy_rain = true,
            WeatherCondition::Snow => has_snow = true,
            WeatherCondition::Rain => has_rain = true,
            WeatherCondition::Drizzle => has_drizzle = true,
            WeatherCondition::Fog => has_fog = true,
            WeatherCondition::Overcast => has_overcast = true,
            WeatherCondition::PartlyCloudy => has_partly_cloudy = true,
            WeatherCondition::Clear => {}
        }
    }

    let dominant_condition = if has_thunderstorm {
        WeatherCondition::Thunderstorm
    } else if has_heavy_rain {
        WeatherCondition::HeavyRain
    } else if has_snow {
        WeatherCondition::Snow
    } else if has_rain {
        WeatherCondition::Rain
    } else if has_drizzle {
        WeatherCondition::Drizzle
    } else if has_fog {
        WeatherCondition::Fog
    } else if has_overcast {
        WeatherCondition::Overcast
    } else if has_partly_cloudy {
        WeatherCondition::PartlyCloudy
    } else {
        WeatherCondition::Clear
    };

    if count == 0 {
        return TomorrowSchoolSummary {
            available: false,
            max_temp_c: 0.0,
            max_precip_prob: 0,
            max_precip_mm: 0.0,
            max_wind_mph: 0.0,
            wind_dir_deg: 0.0,
            dominant_condition: WeatherCondition::Clear,
        };
    }

    TomorrowSchoolSummary {
        available: true,
        max_temp_c: max_temp,
        max_precip_prob,
        max_precip_mm,
        max_wind_mph,
        wind_dir_deg: max_wind_dir,
        dominant_condition,
    }
}

/// Renders one of the 4 rotating screens onto a 64x20 matrix buffer using doubled (2x) font size:
/// - Each line is 10 pixels high: Line 1 (y: 0..9), Line 2 (y: 10..19), utilizing all 20 rows.
/// - Screen 0: Current Date & Time
/// - Screen 1: Weather NOW
/// - Screen 2: Weather NEXT
/// - Screen 3: Weather TOMORROW (8am - 5pm summary)
pub fn render_frame_64x20(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    tomorrow_summary: &TomorrowSchoolSummary,
    screen_index: usize,
) {
    buf.clear();

    let divider_color = Rgb888::new(28, 42, 60);

    match screen_index {
        // =====================================================================
        // SCREEN 0: CURRENT DATE & TIME (Doubled 2x font: 10px per line)
        // =====================================================================
        0 => {
            // Line 1 (y: 0..9): Date e.g. "THU 15"
            // "THU" (amber), "15" (pure white)
            let day_color = Rgb888::new(255, 195, 30);
            let date_num_color = Rgb888::new(255, 255, 255);

            let day_w = text_width_2x(&info.day_str);
            let date_w = text_width_2x(&info.date_day_str);
            let space_w = 4;
            let total_date_w = day_w + space_w + date_w;
            let date_start_x = ((64 - total_date_w as i32) / 2).max(0);

            draw_text_2x(buf, &info.day_str, date_start_x, 0, day_color);
            draw_text_2x(
                buf,
                &info.date_day_str,
                date_start_x + day_w as i32 + space_w,
                0,
                date_num_color,
            );

            // Line 2 (y: 10..19): Time e.g. "21:15" with blinking colon in 2x font
            let time_color = Rgb888::new(0, 255, 185); // Electric mint green
            let display_time = if info.colon_blink {
                info.time_str.clone()
            } else {
                info.time_str.replace(':', " ")
            };
            draw_text_centered_2x(buf, &display_time, 32, 10, time_color);
        }

        // =====================================================================
        // SCREEN 1: WEATHER NOW (Doubled 2x font: 10px per line)
        // =====================================================================
        1 => {
            if slots.first().is_some_and(|s| !s.available) {
                draw_text_2x(buf, "NOW", 10, 0, Rgb888::new(0, 255, 200));
                draw_text_2x(buf, "--", 10, 10, NO_DATA_COLOR);
            } else if let Some(slot) = slots.first() {
                // 1. Weather Icon (Cols 1..8, Rows 6..13 - 8x8 vertically centered)
                draw_weather_icon(buf, 1, 6, slot.forecast.condition(), slot.is_night);

                // 2. Center Column: Tag (Line 1, y: 0) + Temperature (Line 2, y: 10)
                draw_text_2x(buf, "NOW", 10, 0, Rgb888::new(0, 255, 200));
                let t_color = temp_color(slot.forecast.temp_c);
                let temp_str = format!("{}°", slot.forecast.temp_c.round() as i32);
                draw_text_2x(buf, &temp_str, 10, 10, t_color);

                // Divider line (y: 0..19, full height)
                buf.draw_vline(37, 0, 19, divider_color);

                // 3. Right Column: Precipitation Chance (Line 1, y: 0) + Wind (Line 2, y: 10)
                let prob = slot.forecast.precip_prob;
                let is_snow = slot.forecast.is_snow();
                let precip_color = if is_snow {
                    if prob > 50 {
                        Rgb888::new(210, 240, 255) // Frosty crystalline white
                    } else {
                        Rgb888::new(160, 205, 240)
                    }
                } else if prob > 50 {
                    Rgb888::new(0, 210, 255)
                } else {
                    Rgb888::new(130, 215, 255)
                };
                let precip_str = if prob >= 100 {
                    "99%".to_string()
                } else {
                    format!("{}%", prob)
                };
                draw_text_2x(buf, &precip_str, 39, 0, precip_color);

                let wind_color = Rgb888::new(160, 205, 235);
                draw_wind_arrow(buf, 39, 12, slot.forecast.wind_dir_deg, wind_color);
                let wind_str = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
                draw_text_2x(buf, &wind_str, 46, 10, wind_color);
            }
        }

        // =====================================================================
        // SCREEN 2: WEATHER NEXT (Doubled 2x font: 10px per line)
        // =====================================================================
        2 => {
            let next_slot = slots.get(1).or_else(|| slots.first());
            if let Some(slot) = next_slot.filter(|s| !s.available) {
                draw_text_2x(buf, &slot.label, 10, 0, Rgb888::new(240, 248, 255));
                draw_text_2x(buf, "--", 10, 10, NO_DATA_COLOR);
            } else if let Some(slot) = next_slot {
                // 1. Weather Icon (Cols 1..8, Rows 6..13)
                draw_weather_icon(buf, 1, 6, slot.forecast.condition(), slot.is_night);

                // 2. Center Column: Target Time Label (Line 1, y: 0) + Temperature (Line 2, y: 10)
                let tag_color = if slot.is_tomorrow {
                    Rgb888::new(255, 210, 80) // Warm gold for tomorrow
                } else {
                    Rgb888::new(240, 248, 255) // Clean white
                };
                draw_text_2x(buf, &slot.label, 10, 0, tag_color);

                let t_color = temp_color(slot.forecast.temp_c);
                let temp_str = format!("{}°", slot.forecast.temp_c.round() as i32);
                draw_text_2x(buf, &temp_str, 10, 10, t_color);

                // Divider line (y: 0..19)
                buf.draw_vline(37, 0, 19, divider_color);

                // 3. Right Column: Precipitation Chance (Line 1, y: 0) + Wind (Line 2, y: 10)
                let prob = slot.forecast.precip_prob;
                let is_snow = slot.forecast.is_snow();
                let precip_color = if is_snow {
                    if prob > 50 {
                        Rgb888::new(210, 240, 255)
                    } else {
                        Rgb888::new(160, 205, 240)
                    }
                } else if prob > 50 {
                    Rgb888::new(0, 210, 255)
                } else {
                    Rgb888::new(130, 215, 255)
                };
                let precip_str = if prob >= 100 {
                    "99%".to_string()
                } else {
                    format!("{}%", prob)
                };
                draw_text_2x(buf, &precip_str, 39, 0, precip_color);

                let wind_color = Rgb888::new(160, 205, 235);
                draw_wind_arrow(buf, 39, 12, slot.forecast.wind_dir_deg, wind_color);
                let wind_str = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
                draw_text_2x(buf, &wind_str, 46, 10, wind_color);
            }
        }

        // =====================================================================
        // SCREEN 3: WEATHER TOMORROW (8AM - 5PM SCHOOL DAY SUMMARY in 2x font)
        // =====================================================================
        3 if !tomorrow_summary.available => {
            draw_text_2x(buf, "TMRW", 10, 0, Rgb888::new(255, 185, 30)); // Golden amber
            draw_text_2x(buf, "--", 10, 10, NO_DATA_COLOR);
        }
        3 => {
            // 1. Dominant Weather Icon (Daytime school hours)
            draw_weather_icon(buf, 1, 6, tomorrow_summary.dominant_condition, false);

            // 2. Center Column: "TMRW" label (Line 1, y: 0) + Max Temperature (Line 2, y: 10)
            draw_text_2x(buf, "TMRW", 10, 0, Rgb888::new(255, 185, 30)); // Golden amber

            let t_color = temp_color(tomorrow_summary.max_temp_c);
            let temp_str = format!("{}°", tomorrow_summary.max_temp_c.round() as i32);
            draw_text_2x(buf, &temp_str, 10, 10, t_color);

            // Divider line (y: 0..19)
            buf.draw_vline(37, 0, 19, divider_color);

            // 3. Right Column: Peak Precipitation Chance (Line 1, y: 0) + Peak Wind (Line 2, y: 10)
            let prob = tomorrow_summary.max_precip_prob;
            let is_snow = matches!(tomorrow_summary.dominant_condition, WeatherCondition::Snow);
            let precip_color = if is_snow {
                if prob > 50 {
                    Rgb888::new(210, 240, 255)
                } else {
                    Rgb888::new(160, 205, 240)
                }
            } else if prob > 50 {
                Rgb888::new(0, 210, 255)
            } else {
                Rgb888::new(130, 215, 255)
            };
            let precip_str = if prob >= 100 {
                "99%".to_string()
            } else {
                format!("{}%", prob)
            };
            draw_text_2x(buf, &precip_str, 39, 0, precip_color);

            let wind_color = Rgb888::new(160, 205, 235);
            draw_wind_arrow(buf, 39, 12, tomorrow_summary.wind_dir_deg, wind_color);
            let wind_str = format!("{}", tomorrow_summary.max_wind_mph.round() as i32);
            draw_text_2x(buf, &wind_str, 46, 10, wind_color);
        }

        _ => {}
    }

    // =========================================================================
    // Page Rotation Indicator Dots (Bottom Right: x=57, 59, 61, 63, y=19)
    // =========================================================================
    let dot_active = Rgb888::new(0, 240, 220);
    let dot_inactive = Rgb888::new(20, 30, 42);

    for p in 0..4 {
        let dot_x = 57 + (p as i32 * 2);
        let color = if p == screen_index {
            dot_active
        } else {
            dot_inactive
        };
        buf.set_pixel(dot_x, 19, color);
    }
}
