use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{draw_text, draw_text_centered_8x, draw_text_centered_arial_9px, text_width};
use super::icons::{draw_sun_event_icon, draw_weather_icon_animated, draw_wind_arrow};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};

/// Renders the main 96x32 weather stats & forecast display.
/// Layout (51px info area + 45px forecast area):
/// Left Column (Cols 0..30, Center 15):
///   Row 1 (y: 2..6): DAY + DATE in 1x font, no month (e.g. "THU 3")
///   Row 2 (y: 11..19): TIME in 9px Arial font
///   Row 3 (y: 24..29): Sunrise / Sunset icon + time in 1x font (e.g. [^] "07:35")
/// Divider 1 (Col 31, y: 0..31)
/// Middle Column (Cols 32..49, Width 18, Center 41):
///   - Top (y: 2..9): 8x8 animated weather icon
///   - Middle (y: 13..20): TEMPERATURE in 8px Matrix Light 8X font
///   - Bottom (y: 24..31): 8x8 precipitation bar centered in the column (back, bottom-anchored;
///     width = probability, height = amount) overlaid with WIND ARROW & SPEED (front, y: 24..28)
/// Divider 2 (Col 50, y: 0..31)
/// Forecast Columns (Cols 51..95): 5 columns, each a 1px left gap + 8px content box:
///   - Columns 0..2: next 3 individual hours, labelled with the 12h hour (e.g. "7")
///   - Columns 3..4: following two 3-hour windows, labelled "start-end" in 12h (e.g. "5-7"),
///     scrolling inside the 8px box when wider than it
///   Each column stacks: label (y: 0..4), 8x8 icon (y: 6..13), temperature (y: 15..19),
///   precipitation bar (y: 24..31, bottom-anchored; width = probability, height = amount)
///   overlaid with wind (y: 24..28), alternating between the direction arrow and the speed.
fn render_current_info_panel(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    now_slot: Option<&ForecastSlot>,
    chart_slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
) {
    // No forecast data for the current hour: show "--" rather than invented values.
    let now_slot = now_slot.filter(|s| s.available);

    // =========================================================================
    // LEFT COLUMN (Cols 0..30, Center 15, full height y: 0..31)
    // =========================================================================

    // 1. Day + date (1x 5px font), no month: e.g. "THU 3"
    let day_w = text_width(info.day_str);
    let date_w = text_width(&info.date_day_str);
    let total_date_w = day_w + 3 + date_w;
    let date_start_x = (LEFT_CENTER_X - (total_date_w / 2)).max(0);

    draw_text(
        buf,
        info.day_str,
        date_start_x,
        2,
        Rgb888::new(255, 195, 30), // Warm amber
    );
    draw_text(
        buf,
        &info.date_day_str,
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
    draw_text_centered_arial_9px(
        buf,
        &display_time,
        LEFT_CENTER_X,
        11,
        Rgb888::new(0, 255, 185),
    ); // Neon mint green

    // 3. Next Sunrise/Sunset Event (y: 24..29, small 1x font)
    let sun_time_w = text_width(&info.next_sun_time_str);
    let sun_total_w = 7 + 3 + sun_time_w;
    let sun_start_x = (LEFT_CENTER_X - (sun_total_w / 2)).max(0);

    draw_sun_event_icon(buf, sun_start_x, 24, info.next_sun_is_sunrise);
    draw_text(
        buf,
        &info.next_sun_time_str,
        sun_start_x + 7 + 3,
        24,
        Rgb888::new(240, 245, 255), // Crisp soft white
    );

    // Vertical Divider 1 between left and middle columns
    buf.draw_vline(DIVIDER_1_X, 0, 31, DIVIDER_COLOR);

    // =========================================================================
    // MIDDLE COLUMN (Cols 32..49, Center 41, full height y: 0..31)
    // =========================================================================

    if let Some(now) = now_slot {
        let curr_temp = now.forecast.temp_c;

        // 1. Weather Icon (8x8, y: 2..9)
        draw_weather_icon_animated(
            buf,
            MID_CENTER_X - 4,
            2,
            now.forecast.condition(),
            now.is_night,
            tick,
        );

        // 2. Temperature (8px font, y: 13..20)
        let temp_str = format!("{}°", curr_temp.round() as i32);
        let t_color = temp_color(curr_temp);
        draw_text_centered_8x(buf, &temp_str, MID_CENTER_X, 13, t_color);

        // 3. Precipitation bar (back, y: 24..31): same 8x8 box as the forecast columns, centered
        draw_precip_bar(buf, now, MID_CENTER_X - COL_W / 2);

        // 4. Wind Direction Arrow & Speed over the bar (front, without MPH suffix, y: 24..28)
        let wind_color = WIND_COLOR;
        let wind_str = format!("{}", now.forecast.wind_speed_mph.round() as i32);
        let wind_w = text_width(&wind_str);
        let wind_total_w = 5 + 2 + wind_w;
        let wind_start_x = MID_CENTER_X - (wind_total_w / 2);

        draw_wind_arrow(buf, wind_start_x, 24, now.forecast.wind_dir_deg, wind_color);
        draw_text(buf, &wind_str, wind_start_x + 5 + 2, 24, wind_color);
    } else {
        draw_text_centered_8x(buf, "--", MID_CENTER_X, 13, NO_DATA_COLOR);
    }

    // Vertical Divider 2 before the forecast columns
    buf.draw_vline(DIVIDER_2_X, 0, 31, DIVIDER_COLOR);

    // =========================================================================
    // FORECAST COLUMNS (Cols 51..95): next 3 hours + two 3-hour windows
    // =========================================================================
    render_forecast_columns(buf, chart_slots, tick, scroll_tick);
}

const LEFT_CENTER_X: i32 = 15;
const DIVIDER_1_X: i32 = 31;
const MID_CENTER_X: i32 = 41;
const DIVIDER_2_X: i32 = 50;
const DIVIDER_COLOR: Rgb888 = Rgb888::new(25, 40, 60);

/// Forecast column geometry: column `i` has a blank gap at `FORECAST_X + i * COL_PITCH` and its
/// 8px content box at `FORECAST_X + i * COL_PITCH + 1 ..= + COL_W`.
const FORECAST_X: i32 = 51;
const FORECAST_COLS: usize = 5;
const HOURLY_COLS: usize = 3;
const COL_W: i32 = 8;
const COL_PITCH: i32 = COL_W + 1;

const LABEL_Y: i32 = 0;
const ICON_Y: i32 = 6;
const TEMP_Y: i32 = 16;
const BAR_BOTTOM_Y: i32 = 31;
const BAR_MAX_H: i32 = 8;
const WIND_Y: i32 = 24;
const WIND_COLOR: Rgb888 = Rgb888::new(160, 215, 245);
/// Forecast-column wind alternates arrow / speed every `WIND_PHASE_TICKS` (500ms each).
const WIND_PHASE_TICKS: u32 = 4;

/// Marquee timing (in `scroll_tick` units, 500ms each): hold the start of the label, then scroll
/// 1px per tick through the label and a blank gap back to the start.
const MARQUEE_HOLD_TICKS: i32 = 4;
const MARQUEE_GAP: i32 = 4;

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
    if let Some((start_s, end_s)) = slot
        .label
        .split_once('.')
        .or_else(|| slot.label.split_once('-'))
    {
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

/// Horizontal scroll offset (px) of a marquee label of width `text_w` at `scroll_tick`.
fn marquee_offset(text_w: i32, scroll_tick: u32) -> i32 {
    let period = text_w + MARQUEE_GAP;
    let cycle = (MARQUEE_HOLD_TICKS + period) as u32;
    ((scroll_tick % cycle) as i32 - MARQUEE_HOLD_TICKS).max(0)
}

/// Draws `s` (1x font) inside the box `x..x + box_w`. Text that fits is centered; wider text
/// scrolls right-to-left as a looping marquee and is clipped to the box.
fn draw_text_marquee(
    buf: &mut MatrixBuffer,
    s: &str,
    x: i32,
    y: i32,
    box_w: i32,
    color: Rgb888,
    scroll_tick: u32,
) {
    let text_w = text_width(s);
    if text_w <= box_w {
        draw_text(buf, s, x + (box_w - text_w) / 2, y, color);
        return;
    }

    // Render the full label off-screen, then copy only the visible window into the box.
    const GLYPH_H: usize = 6;
    let mut strip = MatrixBuffer::new(text_w as usize, GLYPH_H);
    draw_text(&mut strip, s, 0, 0, color);

    let period = text_w + MARQUEE_GAP;
    let offset = marquee_offset(text_w, scroll_tick);
    for dx in 0..box_w {
        let sx = (offset + dx) % period;
        if sx >= text_w {
            continue; // blank gap between repeats
        }
        for dy in 0..GLYPH_H {
            let idx = (dy * strip.width + sx as usize) * 3;
            let px = &strip.pixels[idx..idx + 3];
            if px != [0, 0, 0] {
                buf.set_pixel(x + dx, y + dy as i32, Rgb888::new(px[0], px[1], px[2]));
            }
        }
    }
}

/// Draws a temperature centered in the 8px box at `x`, compacting double-digit negatives.
fn draw_column_temp(buf: &mut MatrixBuffer, temp_c: f32, x: i32, y: i32) {
    let temp_int = temp_c.round() as i32;
    let t_color = temp_color(temp_c);
    let temp_str = format!("{}", temp_int);
    let w = text_width(&temp_str);
    if w <= COL_W {
        draw_text(buf, &temp_str, x + (COL_W - w) / 2, y, t_color);
    } else {
        // Compact fallback for double-digit negative temperatures (e.g. "-12")
        let abs_str = format!("{}", temp_int.abs());
        let abs_w = text_width(&abs_str);
        let minus_w = if abs_w <= COL_W - 2 { 2 } else { 1 };
        let start_x = x + (COL_W - (minus_w + abs_w)).max(0) / 2;
        buf.fill_rect(start_x, y + 2, minus_w, 1, t_color);
        draw_text(buf, &abs_str, start_x + minus_w, y, t_color);
    }
}

/// Draws the precipitation bar in the 8x8 box at `x` ending at `BAR_BOTTOM_Y`:
/// width encodes probability, height encodes amount (mm).
fn draw_precip_bar(buf: &mut MatrixBuffer, slot: &ForecastSlot, x: i32) {
    let precip_mm = slot.forecast.precip_mm;
    let mut prob = slot.forecast.precip_prob.min(100);
    if prob == 0 && precip_mm > 0.0 {
        prob = if precip_mm >= 1.0 { 80 } else { 50 };
    }
    if prob == 0 && precip_mm <= 0.0 {
        return;
    }

    let bar_w = ((prob as i32 * COL_W + 50) / 100).clamp(1, COL_W);
    let bar_h = if precip_mm >= 2.0 {
        BAR_MAX_H
    } else if precip_mm >= 0.8 {
        6
    } else if precip_mm >= 0.25 {
        4
    } else if precip_mm >= 0.05 {
        2
    } else {
        1
    };
    let color = if slot.forecast.is_snow() {
        Rgb888::new(45, 80, 135)
    } else {
        Rgb888::new(32, 72, 138)
    };
    buf.fill_rect(x, BAR_BOTTOM_Y + 1 - bar_h, bar_w, bar_h, color);
}

/// Draws wind over a forecast column's precipitation bar. The arrow and the speed don't both
/// fit in the 8px box, so they alternate every `WIND_PHASE_TICKS`.
fn draw_column_wind(buf: &mut MatrixBuffer, slot: &ForecastSlot, x: i32, scroll_tick: u32) {
    if (scroll_tick / WIND_PHASE_TICKS) % 2 == 0 {
        draw_wind_arrow(
            buf,
            x + (COL_W - 5) / 2,
            WIND_Y,
            slot.forecast.wind_dir_deg,
            WIND_COLOR,
        );
    } else {
        let speed = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
        draw_text_marquee(buf, &speed, x, WIND_Y, COL_W, WIND_COLOR, scroll_tick);
    }
}

/// Renders the 5 forecast columns (Cols 51..95), each a 1px blank gap + 8px content box.
/// Slots 0..2 are the next 3 individual hours; slots 3..4 are the following 3-hour windows.
fn render_forecast_columns(
    buf: &mut MatrixBuffer,
    chart_slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
) {
    let label_color = Rgb888::new(255, 215, 80);

    for col in 0..FORECAST_COLS {
        let x = FORECAST_X + col as i32 * COL_PITCH + 1;
        let Some(slot) = chart_slots.get(col) else {
            draw_text(buf, "--", x + 1, TEMP_Y, NO_DATA_COLOR);
            continue;
        };

        // 1. Label: 12h hour, or "start-end" range (scrolls within the 8px box)
        let label = format_mini_hour_label(slot, col >= HOURLY_COLS);
        draw_text_marquee(buf, &label, x, LABEL_Y, COL_W, label_color, scroll_tick);

        if !slot.available {
            draw_text(buf, "--", x + 1, TEMP_Y, NO_DATA_COLOR);
            continue;
        }

        // 2. 8x8 weather icon
        draw_weather_icon_animated(
            buf,
            x,
            ICON_Y,
            slot.forecast.condition(),
            slot.is_night,
            tick,
        );

        // 3. Temperature
        draw_column_temp(buf, slot.forecast.temp_c, x, TEMP_Y);

        // 4. Precipitation bar (back) overlaid with wind (front)
        draw_precip_bar(buf, slot, x);
        draw_column_wind(buf, slot, x, scroll_tick);
    }
}

/// Renders the weather station display for the 96x32 LED matrix:
/// Current date, time, sunrise/sunset, current weather icon/temperature/wind,
/// and the 5 forecast columns.
/// `tick` drives icon animation; `scroll_tick` (one step per 500ms frame) drives label scrolling.
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
) {
    buf.clear();

    let now_slot = slots.first();

    // If slots contains slot 0 = "NOW", the forecast slots start at index 1
    let chart_slots = if slots.len() > 1 && &*slots[0].label == "NOW" {
        &slots[1..]
    } else {
        slots
    };

    render_current_info_panel(buf, info, now_slot, chart_slots, tick, scroll_tick);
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

    fn make_slot(
        label: &str,
        hour: u8,
        temp_c: f32,
        precip_prob: u8,
        precip_mm: f32,
        weather_code: u16,
    ) -> ForecastSlot {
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

    fn has_lit(buf: &MatrixBuffer, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> bool {
        ys.clone()
            .any(|y| xs.clone().any(|x| pixel_at(buf, x, y) != [0, 0, 0]))
    }

    fn has_color(
        buf: &MatrixBuffer,
        xs: std::ops::Range<usize>,
        ys: std::ops::Range<usize>,
        rgb: [u8; 3],
    ) -> bool {
        ys.clone()
            .any(|y| xs.clone().any(|x| pixel_at(buf, x, y) == rgb))
    }

    /// x range of forecast column `col`'s 8px content box.
    fn col_box(col: usize) -> std::ops::Range<usize> {
        let x = 51 + col * 9 + 1;
        x..x + 8
    }

    #[test]
    fn test_layout_dividers_columns_and_gaps() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = sample_info();
        let weather = WeatherData::test_fixture();
        // 14:25 -> rounded 14 -> next 3h: 15, 16, 17; windows 18.20 (6-8), 21.23 (9-11)
        let slots = select_8h_forecast_slots(&weather, 14, 25);

        render_frame_96x32(&mut buf, &info, &slots, 0, 0);

        let divider_rgb = [25, 40, 60];
        for y in 0..32 {
            assert_eq!(pixel_at(&buf, 31, y), divider_rgb);
            assert_eq!(pixel_at(&buf, 50, y), divider_rgb);
            // 1px blank left gap before each forecast column
            for col in 0..5 {
                assert_eq!(
                    pixel_at(&buf, 51 + col * 9, y),
                    [0, 0, 0],
                    "gap col {} y {}",
                    col,
                    y
                );
            }
        }

        // Left column (x=0..31): date, time, sun event
        assert!(has_lit(&buf, 0..31, 2..7), "date row");
        assert!(has_lit(&buf, 0..31, 11..20), "time row");
        assert!(has_lit(&buf, 0..31, 24..30), "sun row");

        // Middle column (x=32..50): icon, temp, wind
        assert!(has_lit(&buf, 32..50, 2..10), "current icon");
        assert!(has_lit(&buf, 32..50, 13..21), "current temp");
        assert!(has_lit(&buf, 32..50, 24..29), "wind");

        let label_rgb = [255, 215, 80];
        for col in 0..5 {
            let xs = col_box(col);
            assert!(
                has_color(&buf, xs.clone(), 0..6, label_rgb),
                "label col {}",
                col
            );
            assert!(has_lit(&buf, xs.clone(), 6..14), "icon col {}", col);
            assert!(has_lit(&buf, xs.clone(), 15..21), "temp col {}", col);
            // Fixture has >= 10% precip probability everywhere -> bar present
            assert!(has_lit(&buf, xs, 24..32), "precip bar col {}", col);
        }
    }

    #[test]
    fn test_date_has_no_month() {
        let mut buf = MatrixBuffer::new(96, 32);
        let mut info = sample_info();
        info.day_str = "THU";
        info.date_day_str = "3".to_string();
        let weather = WeatherData::test_fixture();
        let slots = select_8h_forecast_slots(&weather, 14, 25);
        render_frame_96x32(&mut buf, &info, &slots, 0, 0);

        // "THU 3" = 3+1+4+1+3 + 3 + 3 = 18px, centered at x=15 -> x=6..24
        let white = [235, 245, 255];
        let amber = [255, 195, 30];
        assert!(has_color(&buf, 0..31, 2..8, amber));
        assert!(has_color(&buf, 0..31, 2..8, white));
        let max_x = (0..31)
            .filter(|&x| (2..8).any(|y| pixel_at(&buf, x, y) != [0, 0, 0]))
            .max()
            .unwrap();
        assert!(
            max_x <= 24,
            "date row should end at x<=24 without month, got {}",
            max_x
        );
    }

    #[test]
    fn test_hour_and_range_labels() {
        let weather = WeatherData::test_fixture();
        let slots = select_8h_forecast_slots(&weather, 14, 25);
        let chart = &slots[1..];
        assert_eq!(format_mini_hour_label(&chart[0], false), "3");
        assert_eq!(format_mini_hour_label(&chart[2], false), "5");
        assert_eq!(format_mini_hour_label(&chart[3], true), "6-8");
        assert_eq!(format_mini_hour_label(&chart[4], true), "9-11");
    }

    #[test]
    fn test_wide_range_label_scrolls_and_is_clipped() {
        let label_rgb = [255, 215, 80];
        let mut slots = vec![
            make_slot("NOW", 8, 15.0, 0, 0.0, 1),
            make_slot("9", 9, 15.0, 0, 0.0, 1),
            make_slot("10", 10, 15.0, 0, 0.0, 1),
            make_slot("11", 11, 15.0, 0, 0.0, 1),
            // "12-2" (2+1+3+1+3+1+3 = 14px) is wider than the 8px box
            make_slot("12.14", 12, 15.0, 0, 0.0, 1),
            // "3-5" (11px) is also wider than 8px
            make_slot("15.17", 15, 15.0, 0, 0.0, 1),
        ];
        slots[4].label = "12.14".into();

        let render = |scroll: u32| {
            let mut buf = MatrixBuffer::new(96, 32);
            render_frame_96x32(&mut buf, &sample_info(), &slots, 0, scroll);
            buf
        };
        let label_row = |buf: &MatrixBuffer, col: usize| -> Vec<[u8; 3]> {
            col_box(col)
                .flat_map(|x| (0..6).map(move |y| (x, y)))
                .map(|(x, y)| pixel_at(buf, x, y))
                .collect()
        };

        let held = render(0);
        let scrolled = render(MARQUEE_HOLD_TICKS as u32 + 3);
        assert_eq!(
            label_row(&held, 3),
            label_row(&render(1), 3),
            "label holds before scrolling"
        );
        assert_ne!(
            label_row(&held, 3),
            label_row(&scrolled, 3),
            "label scrolls after hold"
        );

        // Clipping: label pixels never spill into the gaps on either side of the box.
        for scroll in 0..40 {
            let buf = render(scroll);
            for gap_x in [51 + 3 * 9, 51 + 4 * 9, 51 + 5 * 9 - 0] {
                if gap_x < 96 {
                    for y in 0..6 {
                        assert_ne!(
                            pixel_at(&buf, gap_x, y),
                            label_rgb,
                            "scroll {} gap x {}",
                            scroll,
                            gap_x
                        );
                    }
                }
            }
        }

        // Cycle wraps back to the start.
        let w = text_width("12-2");
        let cycle = (MARQUEE_HOLD_TICKS + w + MARQUEE_GAP) as u32;
        assert_eq!(label_row(&render(cycle), 3), label_row(&held, 3));

        // Short hourly labels don't move.
        assert_eq!(label_row(&held, 0), label_row(&scrolled, 0));
    }

    #[test]
    fn test_precip_bar_and_negative_temp_stay_in_box() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = sample_info();
        let slots = vec![
            make_slot("NOW", 14, 15.0, 0, 0.0, 1),
            // Heavy rain, 100% / 3.0mm -> full 8x8 bar
            make_slot("15", 15, 34.0, 100, 3.0, 65),
            // Double-digit negative temp "-12"
            make_slot("16", 16, -12.0, 0, 0.0, 0),
            make_slot("17", 17, 7.0, 50, 0.5, 61),
            make_slot("18.20", 18, 4.0, 20, 0.1, 3),
            make_slot("21.23", 21, 4.0, 0, 0.0, 3),
        ];

        render_frame_96x32(&mut buf, &info, &slots, 0, 0);

        // Column 0: full 8x8 precip bar at y=24..31, with wind drawn over it
        let bar_rgb = [32, 72, 138];
        let wind_rgb = [160, 215, 245];
        for x in col_box(0) {
            for y in 24..32 {
                let px = pixel_at(&buf, x, y);
                assert!(
                    px == bar_rgb || px == wind_rgb,
                    "x {} y {} = {:?}",
                    x,
                    y,
                    px
                );
            }
        }
        assert!(
            has_color(&buf, col_box(0), 24..32, wind_rgb),
            "wind over bar"
        );

        // Column 2: 50% -> 4px wide, 0.5mm -> 4px tall bar, bottom-anchored
        let bx = col_box(2).start;
        assert_eq!(pixel_at(&buf, bx, 31), bar_rgb);
        assert_eq!(pixel_at(&buf, bx + 3, 30), bar_rgb);
        assert_ne!(pixel_at(&buf, bx + 4, 31), bar_rgb);
        assert_ne!(pixel_at(&buf, bx, 27), bar_rgb);

        // Column 4: no precip -> no bar, but wind is still shown
        assert!(!has_color(&buf, col_box(4), 24..32, bar_rgb));
        assert!(has_color(&buf, col_box(4), 24..32, wind_rgb));

        // Column 1: "-12" stays inside its box
        let neg_tc = temp_color(-12.0);
        let neg_rgb = [neg_tc.r(), neg_tc.g(), neg_tc.b()];
        assert!(has_color(&buf, col_box(1), 15..21, neg_rgb));
        for y in 15..21 {
            assert_eq!(pixel_at(&buf, 51 + 9, y), [0, 0, 0]);
            assert_eq!(pixel_at(&buf, 51 + 18, y), [0, 0, 0]);
        }

        // Column 2: single-digit "7" (3px) centered at box x+2..x+4
        let tc7 = temp_color(7.0);
        let rgb7 = [tc7.r(), tc7.g(), tc7.b()];
        assert!(has_color(&buf, (bx + 2)..(bx + 5), 15..21, rgb7));
        assert!(!has_color(&buf, bx..(bx + 2), 15..21, rgb7));
    }

    #[test]
    fn test_current_column_precip_bar_under_wind() {
        let bar_rgb = [32, 72, 138];
        let wind_rgb = [160, 215, 245];
        let mut slots = vec![make_slot("NOW", 14, 15.0, 100, 3.0, 65)];
        slots.extend((15..20).map(|h| make_slot(&h.to_string(), h, 15.0, 0, 0.0, 1)));

        let mut buf = MatrixBuffer::new(96, 32);
        render_frame_96x32(&mut buf, &sample_info(), &slots, 0, 0);
        // 100% / 3mm -> full 8x8 bar centered in the middle column (x 37..44, y 24..31)
        for x in 37..45 {
            for y in 24..32 {
                let px = pixel_at(&buf, x, y);
                assert!(
                    px == bar_rgb || px == wind_rgb,
                    "x {} y {} = {:?}",
                    x,
                    y,
                    px
                );
            }
        }
        assert!(has_color(&buf, 32..50, 24..29, wind_rgb));
        assert!(
            !has_color(&buf, 32..37, 24..32, bar_rgb),
            "bar no wider than 8px"
        );
        assert!(
            !has_color(&buf, 45..50, 24..32, bar_rgb),
            "bar no wider than 8px"
        );

        // No precip -> no bar, wind only
        slots[0] = make_slot("NOW", 14, 15.0, 0, 0.0, 1);
        let mut buf = MatrixBuffer::new(96, 32);
        render_frame_96x32(&mut buf, &sample_info(), &slots, 0, 0);
        assert!(!has_color(&buf, 32..50, 24..32, bar_rgb));
        assert!(has_color(&buf, 32..50, 24..29, wind_rgb));
    }

    #[test]
    fn test_forecast_wind_alternates_arrow_and_speed() {
        let wind_rgb = [160, 215, 245];
        let slots: Vec<_> = (14..20)
            .map(|h| make_slot(&h.to_string(), h, 15.0, 0, 0.0, 1))
            .collect();
        let wind_px = |scroll: u32| -> Vec<bool> {
            let mut buf = MatrixBuffer::new(96, 32);
            render_frame_96x32(&mut buf, &sample_info(), &slots, 0, scroll);
            col_box(0)
                .flat_map(|x| (24..32).map(move |y| (x, y)))
                .map(|(x, y)| pixel_at(&buf, x, y) == wind_rgb)
                .collect()
        };
        let arrow = wind_px(0);
        let speed = wind_px(WIND_PHASE_TICKS);
        assert!(arrow.iter().any(|&b| b) && speed.iter().any(|&b| b));
        assert_ne!(arrow, speed, "arrow and speed alternate");
        assert_eq!(arrow, wind_px(2 * WIND_PHASE_TICKS));
    }
}
