use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{draw_text, draw_text_centered_8x, draw_text_centered_arial_9px, text_width};
use super::icons::{draw_sun_event_icon, draw_weather_icon_animated, draw_wind_arrow};
use super::timeline::{ForecastSlot, HOURLY_FORECAST_SLOTS};
use super::types::{temp_color, CurrentInfo};

/// Renders the main 96x32 weather stats & forecast display.
/// Layout (49px info area + 47px forecast area):
/// Left Column (Cols 0..30, Center 15):
///   Row 1 (y: 2..6): DAY + DATE in 1x font, no month (e.g. "THU 3")
///   Row 2 (y: 11..19): TIME in 9px Arial font
///   Row 3 (y: 24..29): Sunrise / Sunset icon + time in 1x font (e.g. [^] "07:35")
/// Divider 1 (Col 31, y: 0..31)
/// Middle Column (Cols 32..47, Width 16, Center 40):
///   - Top (y: 2..9): 8x8 animated weather icon
///   - Middle (y: 13..20): TEMPERATURE in 8px Matrix Light 8X font
///   - Bottom (y: 24..31): 8x8 precipitation bar centered in the column (back, bottom-anchored;
///     width = probability, height = amount) overlaid with WIND ARROW & SPEED (front, y: 24..28)
/// Divider 2 (Col 48, y: 0..31)
/// Forecast Columns (Cols 49..95): 10 hourly columns (next 10 hours, skipping the night window,
/// e.g. 11pm -> 7am; labelled with the 12h hour, e.g. "7"), each a 1px left gap + 8px content box, shown as pages of 5 columns in
/// fixed positions (Cols 49..95): hours 1-5, then 6-10, then back to the first page.
/// Each page holds for `PAGE_HOLD_TICKS` frames, then every row band (see `ROW_BANDS`) rolls
/// downward in place over `PAGE_ROLL_TICKS` frames: the current page slides out of the band's
/// bottom while the next page slides in from its top, clipped to the band. All bands roll
/// together, so taller bands move more px per frame.
///   Each column stacks: "tomorrow" marker (y: 0, an 8x1 line, only for tomorrow's hours),
///   label (y: 2..6), 8x8 icon (y: 8..15), temperature (y: 18..22),
///   precipitation bar (y: 24..31, bottom-anchored; width = probability, height = amount)
///   overlaid with wind (y: 24..28), alternating between the direction arrow and the speed.
fn render_current_info_panel(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    now_slot: Option<&ForecastSlot>,
    chart_slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
    roll: PageRoll,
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
    // MIDDLE COLUMN (Cols 32..47, Center 40, full height y: 0..31)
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
    // FORECAST COLUMNS (Cols 49..95): next 10 hours, 5 per page, rolling down between pages
    // =========================================================================
    render_forecast_columns(buf, chart_slots, tick, scroll_tick, roll);
}

const LEFT_CENTER_X: i32 = 15;
const DIVIDER_1_X: i32 = 31;
const MID_CENTER_X: i32 = 40;
const DIVIDER_2_X: i32 = 48;
const DIVIDER_COLOR: Rgb888 = Rgb888::new(25, 40, 60);

/// Forecast column geometry: each column is a 1px blank gap followed by an 8px content box.
/// On-screen column `c` has its gap at `FORECAST_X + c * COL_PITCH`.
const COL_W: i32 = 8;
const COL_PITCH: i32 = COL_W + 1;

/// Hourly forecast slots shown across all pages.
const FORECAST_SLOTS: usize = HOURLY_FORECAST_SLOTS;
/// On-screen forecast columns (one page).
const PAGE_COLS: usize = 5;
/// Pages of forecast columns; every page is full.
const PAGE_COUNT: usize = FORECAST_SLOTS / PAGE_COLS;
const _: () = assert!(FORECAST_SLOTS % PAGE_COLS == 0, "pages must be full");
/// The forecast window: everything right of divider 2 (Cols 49..95, 5 columns + 2px).
const FORECAST_X: i32 = DIVIDER_2_X + 1;
const FORECAST_W: i32 = 96 - FORECAST_X;
/// Horizontal row bands of the forecast columns, `(y_start, y_end)`, top to bottom: marker +
/// label, icon, temperature, precipitation bar + wind. Each band rolls between pages on its own,
/// clipped to its rows.
const ROW_BANDS: [(i32, i32); 4] = [
    (0, ICON_Y),
    (ICON_Y, TEMP_Y),
    (TEMP_Y, WIND_Y),
    (WIND_Y, 32),
];
/// Frames (one per `scroll_tick`, see `FRAME_INTERVAL_MS`) each page is shown fully, still.
const PAGE_HOLD_TICKS: u32 = 5;
/// Frame steps a page roll takes: the bands move `height / PAGE_ROLL_TICKS` px per frame, so the
/// next page has fully arrived `PAGE_ROLL_TICKS` frames after the hold ends.
const PAGE_ROLL_TICKS: u32 = 3;

/// "Tomorrow" marker: an 8x1 line across the top of the column's content box.
const TOMORROW_Y: i32 = 0;
const TOMORROW_COLOR: Rgb888 = Rgb888::new(255, 215, 80);
const LABEL_Y: i32 = 2;
const ICON_Y: i32 = 8;
const TEMP_Y: i32 = 18;
const BAR_BOTTOM_Y: i32 = 31;
const BAR_MAX_H: i32 = 8;
const WIND_Y: i32 = 24;
const WIND_COLOR: Rgb888 = Rgb888::new(160, 215, 245);
/// Forecast-column wind alternates arrow / speed every `WIND_PHASE_TICKS` frames.
const WIND_PHASE_TICKS: u32 = 4;

/// Marquee timing for text wider than a column's 8px box (in `scroll_tick` units, one per frame):
/// hold the start of the text, then scroll 1px per tick through it and a blank gap back to the start.
const MARQUEE_HOLD_TICKS: i32 = 4;
const MARQUEE_GAP: i32 = 4;

/// Dim placeholder colour for "--" when no forecast data is available.
const NO_DATA_COLOR: Rgb888 = Rgb888::new(50, 75, 100);
const LABEL_COLOR: Rgb888 = Rgb888::new(255, 215, 80);

fn to_12h(hour24: u8) -> u8 {
    let h = hour24 % 12;
    if h == 0 {
        12
    } else {
        h
    }
}

fn format_mini_hour_label(slot: &ForecastSlot) -> String {
    format!("{}", to_12h(slot.hour))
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

/// Draws one forecast column whose 8px content box starts at `x` (`None` = no slot at all).
fn draw_forecast_column(
    buf: &mut MatrixBuffer,
    slot: Option<&ForecastSlot>,
    x: i32,
    tick: usize,
    scroll_tick: u32,
) {
    let Some(slot) = slot else {
        draw_text(buf, "--", x + 1, TEMP_Y, NO_DATA_COLOR);
        return;
    };

    // 1. "Tomorrow" marker + label (12h hour)
    if slot.is_tomorrow {
        buf.fill_rect(x, TOMORROW_Y, COL_W, 1, TOMORROW_COLOR);
    }
    let label = format_mini_hour_label(slot);
    draw_text_marquee(buf, &label, x, LABEL_Y, COL_W, LABEL_COLOR, scroll_tick);

    if !slot.available {
        draw_text(buf, "--", x + 1, TEMP_Y, NO_DATA_COLOR);
        return;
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

/// Where the forecast pages are at a given frame: `page` is shown, rolling down towards the next
/// page by `step` of `PAGE_ROLL_TICKS` steps (`step == 0`: `page` is shown fully, still).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PageRoll {
    page: usize,
    step: u32,
}

/// Page state at `scroll_tick`. Each page lasts `PAGE_HOLD_TICKS + PAGE_ROLL_TICKS - 1` frames:
/// `PAGE_HOLD_TICKS` still frames, then `PAGE_ROLL_TICKS - 1` part-rolled frames; the frame after
/// that shows the next page fully (the roll's last step), starting its hold. Ticks are reduced
/// modulo the full cycle first, so this never overflows.
fn page_roll(scroll_tick: u32) -> PageRoll {
    let period = PAGE_HOLD_TICKS + PAGE_ROLL_TICKS - 1;
    let t = scroll_tick % (period * PAGE_COUNT as u32);
    let (page, t) = ((t / period) as usize, t % period);
    PageRoll {
        page,
        step: t.saturating_sub(PAGE_HOLD_TICKS - 1),
    }
}

/// How far (px) a band `band_h` tall has rolled down at `step` of `PAGE_ROLL_TICKS`: evenly
/// spread, rounded, so a band 8px tall moves 3, 2, 3 px per frame.
fn roll_offset_px(band_h: i32, step: u32) -> i32 {
    let n = PAGE_ROLL_TICKS as i32;
    (band_h * step as i32 * 2 + n) / (2 * n)
}

/// Draws page `page`'s 5 forecast columns in their fixed positions.
fn draw_page(
    buf: &mut MatrixBuffer,
    chart_slots: &[ForecastSlot],
    page: usize,
    tick: usize,
    scroll_tick: u32,
) {
    for c in 0..PAGE_COLS {
        let j = page * PAGE_COLS + c;
        let gap_x = FORECAST_X + c as i32 * COL_PITCH;
        draw_forecast_column(buf, chart_slots.get(j), gap_x + 1, tick, scroll_tick);
    }
}

/// Renders the forecast columns (Cols 49..95), each a 1px blank gap + 8px content box, showing
/// page `roll.page`. While rolling, each row band (see `ROW_BANDS`) is shifted down by its own
/// `roll_offset_px`, clipped to the band: the current page's rows slide out of the band's
/// bottom while the next page's slide in from its top. Only the window is written, so divider 2
/// and the info panel are never touched.
fn render_forecast_columns(
    buf: &mut MatrixBuffer,
    chart_slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
    roll: PageRoll,
) {
    let mut cur = MatrixBuffer::new(buf.width, buf.height);
    draw_page(&mut cur, chart_slots, roll.page, tick, scroll_tick);
    let mut next = MatrixBuffer::new(buf.width, buf.height);
    if roll.step > 0 {
        draw_page(
            &mut next,
            chart_slots,
            (roll.page + 1) % PAGE_COUNT,
            tick,
            scroll_tick,
        );
    }

    let x0 = FORECAST_X as usize;
    let x1 = buf.width.min((FORECAST_X + FORECAST_W) as usize);
    for &(y0, y1) in ROW_BANDS.iter() {
        let off = roll_offset_px(y1 - y0, roll.step);
        for y in y0.max(0)..y1.min(buf.height as i32) {
            // Rows above the shifted current page show the bottom of the next page.
            let (src, sy) = if y - y0 >= off {
                (&cur, y - off)
            } else {
                (&next, y - off + (y1 - y0))
            };
            let (row, src_row) = (y as usize * buf.width, sy as usize * buf.width);
            buf.pixels[(row + x0) * 3..(row + x1) * 3]
                .copy_from_slice(&src.pixels[(src_row + x0) * 3..(src_row + x1) * 3]);
        }
    }
}

/// Renders the weather station display for the 96x32 LED matrix:
/// Current date, time, sunrise/sunset, current weather icon/temperature/wind,
/// and the 10 hourly forecast columns, 5 per page, rolling down between pages.
/// `tick` drives icon animation; `scroll_tick` (one step per frame) drives the page hold/roll
/// (see `page_roll`), the wind arrow/speed alternation and text marquees.
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
) {
    render_frame_96x32_paged(buf, info, slots, tick, scroll_tick, page_roll(scroll_tick));
}

/// Forecast slots after the leading "NOW" slot, if present.
fn chart_slots_of(slots: &[ForecastSlot]) -> &[ForecastSlot] {
    if slots.len() > 1 && &*slots[0].label == "NOW" {
        &slots[1..]
    } else {
        slots
    }
}

/// `render_frame_96x32` with the forecast pages at an explicit `roll` state.
fn render_frame_96x32_paged(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    tick: usize,
    scroll_tick: u32,
    roll: PageRoll,
) {
    buf.clear();

    let now_slot = slots.first();

    // If slots contains slot 0 = "NOW", the forecast slots start at index 1
    let chart_slots = chart_slots_of(slots);

    render_current_info_panel(buf, info, now_slot, chart_slots, tick, scroll_tick, roll);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{HourlyForecast, WeatherData};
    use crate::weather::timeline::select_hourly_forecast_slots;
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
            format_mini_hour_label(&make_slot("0", 0, 10.0, 0, 0.0, 0)),
            "12"
        );
        assert_eq!(
            format_mini_hour_label(&make_slot("13", 13, 10.0, 0, 0.0, 0)),
            "1"
        );
        // Widest label ("12") still fits the 8px box, so hourly labels never marquee.
        assert!(text_width("12") <= COL_W);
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

    /// x of the 1px blank gap before on-screen forecast column `col` (at scroll position 0):
    /// the strip starts right after divider 2 (x 48).
    fn col_gap(col: usize) -> usize {
        49 + col * 9
    }

    /// x range of on-screen forecast column `col`'s 8px content box (at scroll position 0).
    fn col_box(col: usize) -> std::ops::Range<usize> {
        let x = col_gap(col) + 1;
        x..x + 8
    }

    #[test]
    fn test_layout_dividers_columns_and_gaps() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = sample_info();
        let weather = WeatherData::test_fixture();
        // 14:25 -> rounded 14 -> next 10h: 15..=0; columns 0..4 (15..19) visible at tick 0
        let slots = select_hourly_forecast_slots(&weather, 14, 25);

        render_frame_96x32(&mut buf, &info, &slots, 0, 0);

        let divider_rgb = [25, 40, 60];
        for y in 0..32 {
            assert_eq!(pixel_at(&buf, 31, y), divider_rgb);
            assert_eq!(pixel_at(&buf, 48, y), divider_rgb);
            // 1px blank left gap before each forecast column
            for col in 0..5 {
                assert_eq!(
                    pixel_at(&buf, col_gap(col), y),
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

        // Middle column (x=32..48): icon, temp, wind
        assert!(has_lit(&buf, 32..48, 2..10), "current icon");
        assert!(has_lit(&buf, 32..48, 13..21), "current temp");
        assert!(has_lit(&buf, 32..48, 24..29), "wind");

        let label_rgb = [255, 215, 80];
        for col in 0..5 {
            let xs = col_box(col);
            assert!(
                has_color(&buf, xs.clone(), 2..8, label_rgb),
                "label col {}",
                col
            );
            // Today's hours only (14:25 -> 3pm..11pm): no "tomorrow" marker on the top row.
            assert!(
                !has_lit(&buf, xs.clone(), 0..2),
                "no tomorrow marker col {}",
                col
            );
            assert!(has_lit(&buf, xs.clone(), 8..16), "icon col {}", col);
            assert!(has_lit(&buf, xs.clone(), 18..24), "temp col {}", col);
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
        let slots = select_hourly_forecast_slots(&weather, 14, 25);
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
    fn test_hour_labels() {
        let weather = WeatherData::test_fixture();
        let slots = select_hourly_forecast_slots(&weather, 14, 25);
        let labels: Vec<_> = slots[1..].iter().map(format_mini_hour_label).collect();
        assert_eq!(
            labels,
            ["3", "4", "5", "6", "7", "8", "9", "10", "11", "12"]
        );
    }

    /// NOW + 10 hourly slots with distinct temperatures/conditions so every column looks different.
    fn distinct_slots() -> Vec<ForecastSlot> {
        let mut slots = vec![make_slot("NOW", 8, 15.0, 0, 0.0, 1)];
        slots.extend((0..10u8).map(|i| {
            let h = 9 + i;
            let code = [0, 1, 2, 3, 45, 51, 61, 71, 95, 3][i as usize];
            make_slot(
                &h.to_string(),
                h,
                -5.0 + 4.0 * i as f32,
                10 * i,
                0.3 * i as f32,
                code,
            )
        }));
        slots
    }

    /// Renders with the forecast pages at `roll` (and `scroll_tick` = 0, so the wind phase and
    /// marquees are fixed).
    fn render_paged(slots: &[ForecastSlot], page: usize, step: u32) -> MatrixBuffer {
        let mut buf = MatrixBuffer::new(96, 32);
        render_frame_96x32_paged(
            &mut buf,
            &sample_info(),
            slots,
            0,
            0,
            PageRoll { page, step },
        );
        buf
    }

    fn region_rows(
        buf: &MatrixBuffer,
        xs: std::ops::Range<usize>,
        ys: std::ops::Range<usize>,
    ) -> Vec<[u8; 3]> {
        ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
            .map(|(x, y)| pixel_at(buf, x, y))
            .collect()
    }

    /// NOW + the 96x32 selection at 5:01pm: 6pm..11pm, (night skipped) 7am..10am.
    fn night_skip_slots() -> Vec<ForecastSlot> {
        let mut slots = distinct_slots();
        let hours = [18, 19, 20, 21, 22, 23, 7, 8, 9, 10];
        for (i, &h) in hours.iter().enumerate() {
            let s = &mut slots[1 + i];
            s.label = h.to_string().into();
            s.hour = h;
            s.forecast.hour = h;
            s.is_tomorrow = i >= 6;
            s.forecast.is_tomorrow = i >= 6;
        }
        slots
    }

    #[test]
    fn test_page_roll_timeline() {
        let r = |page, step| PageRoll { page, step };
        // Page 1 held for 5 frames, rolling for 2 more; the 3rd roll step is page 2 arriving.
        let want = [
            r(0, 0),
            r(0, 0),
            r(0, 0),
            r(0, 0),
            r(0, 0),
            r(0, 1),
            r(0, 2),
            r(1, 0),
            r(1, 0),
            r(1, 0),
            r(1, 0),
            r(1, 0),
            r(1, 1),
            r(1, 2),
            r(0, 0),
        ];
        for (t, &w) in want.iter().enumerate() {
            assert_eq!(page_roll(t as u32), w, "tick {}", t);
        }
        // Ticks wrapping around u32 never overflow.
        let _ = page_roll(u32::MAX);
    }

    #[test]
    fn test_roll_completes_over_3_frames_scaled_to_band_height() {
        assert_eq!(PAGE_ROLL_TICKS, 3);
        for &(y0, y1) in ROW_BANDS.iter() {
            let h = y1 - y0;
            let offs: Vec<_> = (0..=PAGE_ROLL_TICKS)
                .map(|s| roll_offset_px(h, s))
                .collect();
            assert_eq!(offs[0], 0);
            assert_eq!(
                offs[PAGE_ROLL_TICKS as usize], h,
                "band {}..{} done in 3 frames",
                y0, y1
            );
            // Evenly spread: every frame moves, per-frame steps differ by at most 1px.
            let steps: Vec<_> = offs.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(steps.iter().all(|&d| d > 0), "{:?}", steps);
            assert!(steps.iter().max().unwrap() - steps.iter().min().unwrap() <= 1);
        }
        // Taller bands move faster: 10px icon band vs 6px temperature band.
        assert!(roll_offset_px(10, 1) > roll_offset_px(6, 1));
    }

    #[test]
    fn test_pages_show_5_columns_in_place() {
        for slots in [distinct_slots(), night_skip_slots()] {
            let chart = &slots[1..];
            for page in 0..PAGE_COUNT {
                let buf = render_paged(&slots, page, 0);
                for c in 0..PAGE_COLS {
                    let j = page * PAGE_COLS + c;
                    let mut want = MatrixBuffer::new(96, 32);
                    draw_forecast_column(&mut want, chart.get(j), col_box(c).start as i32, 0, 0);
                    assert_eq!(
                        region_rows(&buf, col_box(c), 0..32),
                        region_rows(&want, col_box(c), 0..32),
                        "page {} col {}",
                        page,
                        c
                    );
                }
            }
            // No blank columns: page 2's 5th column holds hour 10.
            assert!(has_lit(&render_paged(&slots, 1, 0), col_box(4), 8..16));
        }
    }

    #[test]
    fn test_bands_roll_down_in_place_clipped() {
        for slots in [distinct_slots(), night_skip_slots()] {
            for page in 0..PAGE_COUNT {
                let cur = render_paged(&slots, page, 0);
                let next = render_paged(&slots, (page + 1) % PAGE_COUNT, 0);
                for step in 1..PAGE_ROLL_TICKS {
                    let buf = render_paged(&slots, page, step);
                    for &(y0, y1) in ROW_BANDS.iter() {
                        let h = y1 - y0;
                        let off = roll_offset_px(h, step);
                        for y in y0..y1 {
                            // Current page shifted down by `off`; the next page's bottom `off`
                            // rows fill the top. Nothing crosses into another band.
                            let (src, sy) = if y - y0 >= off {
                                (&cur, y - off)
                            } else {
                                (&next, y - off + h)
                            };
                            assert_eq!(
                                region_rows(&buf, 49..96, y as usize..y as usize + 1),
                                region_rows(src, 49..96, sy as usize..sy as usize + 1),
                                "page {} step {} y {}",
                                page,
                                step,
                                y
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn test_frames_follow_page_roll() {
        let slots = distinct_slots();
        let period = PAGE_HOLD_TICKS + PAGE_ROLL_TICKS - 1;
        for t in 0..2 * period * PAGE_COUNT as u32 {
            let mut buf = MatrixBuffer::new(96, 32);
            render_frame_96x32(&mut buf, &sample_info(), &slots, 0, t);
            let mut want = MatrixBuffer::new(96, 32);
            render_frame_96x32_paged(&mut want, &sample_info(), &slots, 0, t, page_roll(t));
            assert_eq!(buf.pixels, want.pixels, "tick {}", t);
        }
    }

    #[test]
    fn test_tomorrow_marker_line() {
        let slots = night_skip_slots();
        let marker_rgb = [255, 215, 80];
        // 7am tomorrow (slot 6) is page 2, column 1: full 8x1 line on the top row, nothing on the
        // row below it or in the gaps beside it.
        let buf = render_paged(&slots, 1, 0);
        for x in col_box(1) {
            assert_eq!(pixel_at(&buf, x, 0), marker_rgb, "marker x {}", x);
            assert_eq!(pixel_at(&buf, x, 1), [0, 0, 0], "below marker x {}", x);
        }
        assert_eq!(pixel_at(&buf, col_gap(1), 0), [0, 0, 0]);
        assert_eq!(pixel_at(&buf, col_box(1).end, 0), [0, 0, 0]);
        // 11pm (page 2, column 0) is today: no marker.
        assert!(!has_lit(&buf, col_box(0), 0..2));

        // Page 1: today's hours, no markers.
        let buf = render_paged(&slots, 0, 0);
        assert!(!has_lit(&buf, col_box(0), 0..2));
        assert!(!has_lit(&buf, col_box(1), 0..2));
    }

    #[test]
    fn test_info_panel_and_divider_stay_put_while_rolling() {
        for slots in [distinct_slots(), night_skip_slots()] {
            let mut start = MatrixBuffer::new(96, 32);
            render_frame_96x32(&mut start, &sample_info(), &slots, 0, 0);
            for t in 0..2 * (PAGE_HOLD_TICKS + PAGE_ROLL_TICKS) * PAGE_COUNT as u32 {
                let mut buf = MatrixBuffer::new(96, 32);
                render_frame_96x32(&mut buf, &sample_info(), &slots, 0, t);
                assert_eq!(
                    region_rows(&buf, 0..49, 0..32),
                    region_rows(&start, 0..49, 0..32),
                    "tick {}",
                    t
                );
            }
        }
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
        assert!(has_color(&buf, col_box(1), 18..24, neg_rgb));
        for y in 18..24 {
            assert_eq!(pixel_at(&buf, col_gap(1), y), [0, 0, 0]);
            assert_eq!(pixel_at(&buf, col_gap(2), y), [0, 0, 0]);
        }

        // Column 2: single-digit "7" (3px) centered at box x+2..x+4
        let tc7 = temp_color(7.0);
        let rgb7 = [tc7.r(), tc7.g(), tc7.b()];
        assert!(has_color(&buf, (bx + 2)..(bx + 5), 18..24, rgb7));
        assert!(!has_color(&buf, bx..(bx + 2), 18..24, rgb7));
    }

    #[test]
    fn test_current_column_precip_bar_under_wind() {
        let bar_rgb = [32, 72, 138];
        let wind_rgb = [160, 215, 245];
        let mut slots = vec![make_slot("NOW", 14, 15.0, 100, 3.0, 65)];
        slots.extend((15..20).map(|h| make_slot(&h.to_string(), h, 15.0, 0, 0.0, 1)));

        let mut buf = MatrixBuffer::new(96, 32);
        render_frame_96x32(&mut buf, &sample_info(), &slots, 0, 0);
        // 100% / 3mm -> full 8x8 bar centered in the middle column (x 36..43, y 24..31)
        for x in 36..44 {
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
        assert!(has_color(&buf, 32..48, 24..29, wind_rgb));
        assert!(
            !has_color(&buf, 32..36, 24..32, bar_rgb),
            "bar no wider than 8px"
        );
        assert!(
            !has_color(&buf, 44..48, 24..32, bar_rgb),
            "bar no wider than 8px"
        );

        // No precip -> no bar, wind only
        slots[0] = make_slot("NOW", 14, 15.0, 0, 0.0, 1);
        let mut buf = MatrixBuffer::new(96, 32);
        render_frame_96x32(&mut buf, &sample_info(), &slots, 0, 0);
        assert!(!has_color(&buf, 32..48, 24..32, bar_rgb));
        assert!(has_color(&buf, 32..48, 24..29, wind_rgb));
    }

    #[test]
    fn test_forecast_wind_alternates_arrow_and_speed() {
        let wind_rgb = [160, 215, 245];
        let slots: Vec<_> = (14..20)
            .map(|h| make_slot(&h.to_string(), h, 15.0, 0, 0.0, 1))
            .collect();
        // Page held still so only the wind phase (driven by `scroll_tick`) changes.
        let wind_px = |scroll_tick: u32| -> Vec<bool> {
            let mut buf = MatrixBuffer::new(96, 32);
            render_frame_96x32_paged(
                &mut buf,
                &sample_info(),
                &slots,
                0,
                scroll_tick,
                PageRoll { page: 0, step: 0 },
            );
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
