use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{
    draw_text, draw_text_centered_8x, draw_text_centered_arial_9px, text_width,
};
use super::icons::{draw_sun_event_icon, draw_weather_icon_animated, draw_wind_arrow};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};

/// Renders the main 96x32 weather stats & mini-forecast display.
/// Layout:
/// Left Column (Cols 0..41, Center 21):
///   Row 1 (y: 2..6): DATE in 1x font (e.g. "TUE 20 OCT")
///   Row 2 (y: 11..19): TIME in 9px Arial font
///   Row 3 (y: 24..29): Sunrise / Sunset icon + time in 1x font (e.g. [^] "07:35")
/// Divider 1 (Col 42, y: 0..31)
/// Middle Column (Cols 43..59, Width 17, Center 51):
///   - Top (y: 2..9): 8x8 animated weather icon (centered at x: 51)
///   - Middle (y: 13..20): TEMPERATURE in 8px Matrix Light 8X font (centered at x: 51)
///   - Bottom (y: 24..28): WIND DIRECTION ARROW & SPEED without "MPH" (centered at x: 51)
/// Divider 2 (Col 60, y: 0..31)
/// Right Mini-Forecast Column (Cols 61..95, 4 rows of 8px height):
///   - Cols 61..77: Hour labels in 12h format right-aligned to Col 77 (Col 78 blank)
///   - Cols 79..86: 8x8 full-brightness animated weather icon (Col 87 blank)
///   - Cols 88..95: Precipitation bar (back) overlaid with centered temperature (front)
///   - Rows 0..2: Next 3 individual hours (rounded start)
///   - Row 3: Following 3-hour consolidated window
fn render_current_info_panel(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    now_slot: Option<&ForecastSlot>,
    chart_slots: &[ForecastSlot],
    tick: usize,
) {
    // No forecast data for the current hour: show "--" rather than invented values.
    let now_slot = now_slot.filter(|s| s.available);

    // =========================================================================
    // LEFT COLUMN (Cols 0..41, Center 21, full height y: 0..31):
    // 1. DATE in 1x font (y: 2..6)
    // 2. TIME in 9px Arial font (y: 11..19)
    // 3. SUNRISE/SUNSET event icon + time in small 1x font (y: 24..29)
    // =========================================================================

    // 1. Date (1x 5px font): e.g. "TUE 20 OCT"
    let day_w = text_width(info.day_str);
    let date_str = format!("{} {}", info.date_day_str, info.date_mon_str);
    let date_w = text_width(&date_str);
    let total_date_w = day_w + 3 + date_w;
    let date_start_x = (21 - (total_date_w / 2)).max(1);

    draw_text(
        buf,
        info.day_str,
        date_start_x,
        2,
        Rgb888::new(255, 195, 30), // Warm amber
    );
    draw_text(
        buf,
        &date_str,
        date_start_x + day_w + 3,
        2,
        Rgb888::new(235, 245, 255), // Clean white
    );

    // 2. Digital Clock Time in 9px Arial font (y: 11..19)
    let display_time = if info.colon_blink {
        info.time_str.clone()
    } else {
        info.time_str.replace(':', " ")
    };
    draw_text_centered_arial_9px(buf, &display_time, 21, 11, Rgb888::new(0, 255, 185)); // Neon mint green

    // 3. Next Sunrise/Sunset Event (y: 24..29, small 1x font)
    let sun_time_w = text_width(&info.next_sun_time_str);
    let sun_total_w = 7 + 3 + sun_time_w;
    let sun_start_x = (21 - (sun_total_w / 2)).max(1);

    draw_sun_event_icon(buf, sun_start_x, 24, info.next_sun_is_sunrise);
    draw_text(
        buf,
        &info.next_sun_time_str,
        sun_start_x + 7 + 3,
        24,
        Rgb888::new(240, 245, 255), // Crisp soft white
    );

    // Vertical Divider 1 between left and middle columns
    buf.draw_vline(42, 0, 31, Rgb888::new(25, 40, 60));

    // =========================================================================
    // MIDDLE COLUMN (Cols 43..59, Width 17, Center 51, full height y: 0..31):
    // 1. Top (y: 2..9): 8x8 animated weather icon (centered at x: 51)
    // 2. Middle (y: 13..20): TEMPERATURE in 8px Matrix Light 8X font (centered at x: 51)
    // 3. Bottom (y: 24..28): WIND DIRECTION ARROW & SPEED without MPH (centered at x: 51)
    // =========================================================================

    if let Some(now) = now_slot {
        let curr_temp = now.forecast.temp_c;

        // 1. Weather Icon (8x8, x: 47..54, y: 2..9)
        draw_weather_icon_animated(buf, 51 - 4, 2, now.forecast.condition(), now.is_night, tick);

        // 2. Temperature (8px font, centered at x: 51, y: 13..20)
        let temp_str = format!("{}°", curr_temp.round() as i32);
        let t_color = temp_color(curr_temp);
        draw_text_centered_8x(buf, &temp_str, 51, 13, t_color);

        // 3. Wind Direction Arrow & Speed (without MPH suffix, centered at x: 51, y: 24..28)
        let wind_color = Rgb888::new(160, 215, 245);
        let wind_str = format!("{}", now.forecast.wind_speed_mph.round() as i32);
        let wind_w = text_width(&wind_str);
        let wind_total_w = 5 + 2 + wind_w;
        let wind_start_x = 51 - (wind_total_w / 2);

        draw_wind_arrow(buf, wind_start_x, 24, now.forecast.wind_dir_deg, wind_color);
        draw_text(buf, &wind_str, wind_start_x + 5 + 2, 24, wind_color);
    } else {
        draw_text_centered_8x(buf, "--", 51, 13, NO_DATA_COLOR);
    }

    // Vertical Divider 2 before right mini-forecast column
    buf.draw_vline(60, 0, 31, Rgb888::new(25, 40, 60));

    // =========================================================================
    // RIGHT MINI-FORECAST COLUMN (Cols 61..95, 4 rows of 8px height):
    // Next 3 hours + following 3-hour slot
    // =========================================================================
    render_mini_forecast_column(buf, chart_slots, tick);
}

/// Dim placeholder colour for "--" when no forecast data is available.
const NO_DATA_COLOR: Rgb888 = Rgb888::new(50, 75, 100);

fn to_12h(hour24: u8) -> u8 {
    let h = hour24 % 12;
    if h == 0 {
        12
    } else {
        h
    }
}

fn format_mini_hour_label(slot: &ForecastSlot, is_range_row: bool) -> String {
    if let Some((start_s, end_s)) = slot.label.split_once('.').or_else(|| slot.label.split_once('-')) {
        if let (Ok(start_h), Ok(end_h)) = (start_s.parse::<u8>(), end_s.parse::<u8>()) {
            return format!("{}-{}", to_12h(start_h), to_12h(end_h));
        }
    }
    if is_range_row {
        format!("{}-{}", to_12h(slot.hour), to_12h((slot.hour + 2) % 24))
    } else {
        format!("{}", to_12h(slot.hour))
    }
}

/// Renders the 4-row mini-forecast column (Cols 61..95) as 4 stacked 8px-tall rows:
/// - Cols 61..77: 12-hour label right-aligned to x = 77 (x = 78 blank)
/// - Cols 79..86: 8x8 full-brightness weather icon (x = 87 blank)
/// - Cols 88..95: Precipitation bar (back) overlaid with centered temperature (front)
/// Slots 0..2 are the next 3 individual hours and slot 3 is the following 3-hour window.
fn render_mini_forecast_column(buf: &mut MatrixBuffer, chart_slots: &[ForecastSlot], tick: usize) {
    const LABEL_RIGHT_X: i32 = 77;
    const ICON_X: i32 = 79;
    const TEMP_X: i32 = 88;
    const BAR_W: i32 = 8;

    let label_color = Rgb888::new(255, 215, 80);
    let bar_color = Rgb888::new(32, 72, 138);
    let snow_bar_color = Rgb888::new(45, 80, 135);

    for row in 0..4 {
        let row_y = (row as i32) * 8;
        if let Some(slot) = chart_slots.get(row) {
            // 1. 12-hour label right-aligned to x = 77
            let hour_label = format_mini_hour_label(slot, row == 3);
            let label_w = text_width(&hour_label);
            let label_x = (LABEL_RIGHT_X + 1) - label_w;
            draw_text(buf, &hour_label, label_x, row_y + 2, label_color);

            if !slot.available {
                draw_text(buf, "--", TEMP_X, row_y + 2, NO_DATA_COLOR);
                continue;
            }

            // 2. 8x8 Weather Icon (full brightness at x = 79..=86)
            draw_weather_icon_animated(
                buf,
                ICON_X,
                row_y,
                slot.forecast.condition(),
                slot.is_night,
                tick,
            );

            // 3. Layer 1 (Back, x = 88..=95): Precipitation Bar
            let precip_mm = slot.forecast.precip_mm;
            let mut prob = slot.forecast.precip_prob.min(100);
            if prob == 0 && precip_mm > 0.0 {
                prob = if precip_mm >= 1.0 { 80 } else { 50 };
            }

            if prob > 0 || precip_mm > 0.0 {
                let bar_w = ((prob as i32 * BAR_W + 50) / 100).clamp(1, BAR_W);
                let bar_h = if precip_mm >= 2.0 {
                    8
                } else if precip_mm >= 0.8 {
                    6
                } else if precip_mm >= 0.25 {
                    4
                } else if precip_mm >= 0.05 {
                    2
                } else {
                    1
                };
                let bar_y = row_y + 8 - bar_h;
                let color = if slot.forecast.is_snow() {
                    snow_bar_color
                } else {
                    bar_color
                };
                buf.fill_rect(TEMP_X, bar_y, bar_w, bar_h, color);
            }

            // 4. Layer 2 (Front, x = 88..=95): Centered Temperature (no background)
            let temp_int = slot.forecast.temp_c.round() as i32;
            let t_color = temp_color(slot.forecast.temp_c);
            let temp_str = format!("{}", temp_int);
            let temp_y = row_y + 2;
            let w = text_width(&temp_str);
            if w <= BAR_W {
                draw_text(buf, &temp_str, TEMP_X + (BAR_W - w) / 2, temp_y, t_color);
            } else {
                // Compact fallback for double-digit negative temperatures (e.g. "-12")
                let abs_str = format!("{}", temp_int.abs());
                let abs_w = text_width(&abs_str);
                let minus_w = if abs_w <= BAR_W - 2 { 2 } else { 1 };
                let start_x = TEMP_X + (BAR_W - (minus_w + abs_w)).max(0) / 2;
                buf.fill_rect(start_x, temp_y + 2, minus_w, 1, t_color);
                draw_text(buf, &abs_str, start_x + minus_w, temp_y, t_color);
            }
        } else {
            draw_text(buf, "--", TEMP_X, row_y + 2, NO_DATA_COLOR);
        }
    }
}

/// Renders the weather station display for the 96x32 LED matrix:
/// Current date, time, sunrise/sunset, current weather icon/temperature/wind,
/// and the 4-row mini-forecast column.
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    tick: usize,
) {
    buf.clear();

    let now_slot = slots.first();

    // If slots contains slot 0 = "NOW", the forecast slots start at index 1
    let chart_slots = if slots.len() > 1 && &*slots[0].label == "NOW" {
        &slots[1..]
    } else {
        slots
    };

    render_current_info_panel(buf, info, now_slot, chart_slots, tick);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{HourlyForecast, WeatherData};
    use crate::weather::timeline::select_8h_forecast_slots;
    use embedded_graphics::prelude::RgbColor;

    fn pixel_at(buf: &MatrixBuffer, x: usize, y: usize) -> [u8; 3] {
        let idx = (y * buf.width + x) * 3;
        [buf.pixels[idx], buf.pixels[idx + 1], buf.pixels[idx + 2]]
    }

    fn sample_info() -> CurrentInfo<'static> {
        CurrentInfo {
            day_str: "WED",
            date_day_str: "28".to_string(),
            date_mon_str: "MAY",
            time_str: "14:25".to_string(),
            colon_blink: true,
            next_sun_is_sunrise: false,
            next_sun_time_str: "20:15".to_string(),
        }
    }

    fn make_slot(label: &str, hour: u8, temp_c: f32, precip_prob: u8, precip_mm: f32, weather_code: u16) -> ForecastSlot {
        ForecastSlot {
            label: label.into(),
            hour,
            is_tomorrow: false,
            is_night: false,
            available: true,
            forecast: HourlyForecast {
                hour,
                is_tomorrow: false,
                is_day: true,
                temp_c,
                precip_prob,
                precip_mm,
                weather_code,
                wind_speed_mph: 10.0,
                wind_dir_deg: 180.0,
            },
        }
    }

    #[test]
    fn test_mini_hour_label_12h_formatting() {
        assert_eq!(to_12h(0), 12);
        assert_eq!(to_12h(1), 1);
        assert_eq!(to_12h(12), 12);
        assert_eq!(to_12h(13), 1);
        assert_eq!(to_12h(23), 11);

        assert_eq!(
            format_mini_hour_label(&make_slot("0", 0, 10.0, 0, 0.0, 0), false),
            "12"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("13", 13, 10.0, 0, 0.0, 0), false),
            "1"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("7.9", 7, 10.0, 0, 0.0, 0), true),
            "7-9"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("14.16", 14, 10.0, 0, 0.0, 0), true),
            "2-4"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("22.0", 22, 10.0, 0, 0.0, 0), true),
            "10-12"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("11.13", 11, 10.0, 0, 0.0, 0), true),
            "11-1"
        );
    }

    #[test]
    fn test_panel0_layout_dividers_and_mini_forecast_rows() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = sample_info();
        let weather = WeatherData::test_fixture();
        // 14:25 -> rounded 14 -> next 3h: 15 (3), 16 (4), 17 (5); next 3h block: 18.20 (6-8)
        let slots = select_8h_forecast_slots(&weather, 14, 25);

        render_frame_96x32(&mut buf, &info, &slots, 0);

        let divider_rgb = [25, 40, 60];
        let label_rgb = [255, 215, 80];

        // Divider 1 at x=42, Divider 2 at x=60, and 1px blank gaps at x=78 and x=87
        for y in 0..32 {
            assert_eq!(pixel_at(&buf, 42, y), divider_rgb);
            assert_eq!(pixel_at(&buf, 60, y), divider_rgb);
            assert_eq!(pixel_at(&buf, 78, y), [0, 0, 0]);
            assert_eq!(pixel_at(&buf, 87, y), [0, 0, 0]);
        }

        // Middle column (x=43..60) has top icon (y=2..10), middle temp (y=13..21), bottom wind (y=24..29)
        for (y_start, y_end, name) in [(2, 10, "icon"), (13, 21, "temp"), (24, 29, "wind")] {
            let mut has_lit = false;
            for y in y_start..y_end {
                for x in 43..60 {
                    if pixel_at(&buf, x, y) != [0, 0, 0] {
                        has_lit = true;
                        break;
                    }
                }
                if has_lit {
                    break;
                }
            }
            assert!(has_lit, "middle column missing lit pixels in {} band", name);
        }

        // Forecast rows 0..3: right-aligned 12h label (x<=77), 8x8 icon (79..87), temp/precip (88..96)
        for row in 0..4 {
            let y0 = row * 8;

            // Hour label right-aligned up to x=77
            let mut saw_label_right = false;
            for y in (y0 + 2)..(y0 + 7) {
                for x in 75..=77 {
                    if pixel_at(&buf, x, y) == label_rgb {
                        saw_label_right = true;
                    }
                }
            }
            assert!(saw_label_right, "expected right-aligned 12h label in row {}", row);

            // Row 3 ("6-8") extends left within x=61..77 without touching Divider 2 (x=60)
            if row == 3 {
                let mut saw_range_left = false;
                for y in (y0 + 2)..(y0 + 7) {
                    for x in 61..74 {
                        if pixel_at(&buf, x, y) == label_rgb {
                            saw_range_left = true;
                        }
                    }
                }
                assert!(saw_range_left, "expected 3h range label pixels in x=61..74");
            }

            // 8x8 icon in x=79..87
            let mut has_icon = false;
            for y in y0..(y0 + 8) {
                for x in 79..87 {
                    if pixel_at(&buf, x, y) != [0, 0, 0] {
                        has_icon = true;
                        break;
                    }
                }
                if has_icon {
                    break;
                }
            }
            assert!(has_icon, "expected 8x8 weather icon in row {}", row);

            // Precip + temp in x=88..96
            let mut has_temp_or_precip = false;
            for y in y0..(y0 + 8) {
                for x in 88..96 {
                    if pixel_at(&buf, x, y) != [0, 0, 0] {
                        has_temp_or_precip = true;
                        break;
                    }
                }
                if has_temp_or_precip {
                    break;
                }
            }
            assert!(has_temp_or_precip, "expected precip/temp pixels in row {}", row);
        }
    }

    #[test]
    fn test_mini_forecast_transparent_layering_and_negative_temp_bounds() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = sample_info();
        let slots = vec![
            make_slot("NOW", 14, 15.0, 0, 0.0, 1),
            // Heavy rain (65) with 100% precip prob, 3.0mm -> full 8x8 precip bar, left-aligned temp "34"
            make_slot("15", 15, 34.0, 100, 3.0, 65),
            // Double-digit negative temp "-12" with Clear sky
            make_slot("16", 16, -12.0, 0, 0.0, 0),
            make_slot("17", 17, 7.0, 50, 0.5, 61),
            make_slot("18.20", 18, 4.0, 20, 0.1, 3),
        ];

        render_frame_96x32(&mut buf, &info, &slots, 0);

        // Row 0 (y=0..8, x=88..96): precip bar and full-brightness centered temp "34" must coexist
        let bar_rgb = [32, 72, 138];
        let tc = temp_color(34.0);
        let temp_rgb = [tc.r(), tc.g(), tc.b()];

        let mut saw_bar = false;
        let mut saw_temp = false;
        for y in 0..8 {
            for x in 88..96 {
                let p = pixel_at(&buf, x, y);
                if p == bar_rgb {
                    saw_bar = true;
                } else if p == temp_rgb {
                    saw_temp = true;
                }
            }
        }
        assert!(saw_bar, "expected precipitation bar pixels visible beneath temperature");
        assert!(saw_temp, "expected full-brightness temperature pixels on top");

        // Row 2 (y=16..24): single-digit "7" (width 3) is centered at x=90..=92, not at x=88
        let tc7 = temp_color(7.0);
        let temp7_rgb = [tc7.r(), tc7.g(), tc7.b()];
        let mut saw_centered_7 = false;
        for y in 18..23 {
            assert_ne!(pixel_at(&buf, 88, y), temp7_rgb);
            for x in 90..=92 {
                if pixel_at(&buf, x, y) == temp7_rgb {
                    saw_centered_7 = true;
                }
            }
        }
        assert!(saw_centered_7, "expected single-digit temperature '7' centered in x=90..=92");

        // Row 1 (y=8..16): "-12" must stay inside x=88..95 without bleeding into x=87, and icon sits in x=79..87
        for y in 8..16 {
            assert_eq!(pixel_at(&buf, 87, y), [0, 0, 0]);
        }
        let neg_tc = temp_color(-12.0);
        let neg_rgb = [neg_tc.r(), neg_tc.g(), neg_tc.b()];
        let mut saw_neg_temp = false;
        for y in 8..16 {
            for x in 88..96 {
                if pixel_at(&buf, x, y) == neg_rgb {
                    saw_neg_temp = true;
                }
            }
        }
        assert!(saw_neg_temp, "expected negative temperature pixels inside x=88..96");
    }
}
