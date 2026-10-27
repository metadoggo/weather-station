use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{
    draw_temperature_centered_11px, draw_text, draw_text_centered, draw_text_centered_2x,
    draw_text_centered_arial_9px, text_width,
};
use super::icons::{
    draw_sun_event_icon, draw_weather_icon_animated, draw_weather_icon_medium_animated,
    draw_wind_arrow,
};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};
use crate::services::WeatherCondition;

/// Renders Panel 0: Dedicated Current Info Panel (96x32)
/// Layout:
/// Left Column (Cols 0..53, Center 27):
///   Row 1 (y: 2..6): DATE in 1x font (e.g. "TUE 20 OCT")
///   Row 2 (y: 11..19): TIME in 9px Arial font (reduced)
///   Row 3 (y: 24..29): Sunrise / Sunset icon + time in 1x font (e.g. [^] "07:35")
/// Divider (Col 54, y: 0..31)
/// Right Column (Cols 55..95, Center 75):
///   Top Area (y: 2..21):
///     - Increased 20x20 animated weather icon (x: 56..75)
///     - TEMPERATURE in 9px Arial placed to the right of icon (x: 77..95, y: 8..16)
///   Bottom Row (y: 24..28):
///     - WIND DIRECTION & SPEED in 1x font (same size as sunrise/sunset time)
fn render_current_info_panel(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    now_slot: Option<&ForecastSlot>,
    tick: usize,
) {
    let curr_temp = now_slot.map(|s| s.forecast.temp_c).unwrap_or(15.0);
    let curr_cond = now_slot
        .map(|s| s.forecast.condition())
        .unwrap_or(WeatherCondition::PartlyCloudy);
    let curr_is_night = now_slot.map(|s| s.is_night).unwrap_or(false);
    let curr_wind_speed = now_slot
        .map(|s| s.forecast.wind_speed_mph.round() as i32)
        .unwrap_or(8);
    let curr_wind_dir = now_slot.map(|s| s.forecast.wind_dir_deg).unwrap_or(210.0);

    // =========================================================================
    // LEFT COLUMN (Cols 0..53, Center 27, full height y: 0..31):
    // 1. DATE in 1x font (y: 2..6)
    // 2. TIME in 9px Arial font (y: 11..19, reduced font size)
    // 3. SUNRISE/SUNSET event icon + time in small 1x font (y: 24..29)
    // =========================================================================

    // 1. Date (1x 5px font): e.g. "TUE 20 OCT"
    let day_w = text_width(info.day_str);
    let date_str = format!("{} {}", info.date_day_str, info.date_mon_str);
    let date_w = text_width(&date_str);
    let total_date_w = day_w + 3 + date_w;
    let date_start_x = (27 - (total_date_w / 2)).max(1);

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

    // 2. Digital Clock Time in 9px Arial font (y: 11..19, reduced size)
    let display_time = if info.colon_blink {
        info.time_str.clone()
    } else {
        info.time_str.replace(':', " ")
    };
    draw_text_centered_arial_9px(buf, &display_time, 27, 11, Rgb888::new(0, 255, 185)); // Neon mint green

    // 3. Next Sunrise/Sunset Event (y: 24..29, small 1x font)
    let sun_time_w = text_width(&info.next_sun_time_str);
    let sun_total_w = 7 + 3 + sun_time_w;
    let sun_start_x = (27 - (sun_total_w / 2)).max(1);

    draw_sun_event_icon(buf, sun_start_x, 24, info.next_sun_is_sunrise);
    draw_text(
        buf,
        &info.next_sun_time_str,
        sun_start_x + 7 + 3,
        24,
        Rgb888::new(240, 245, 255), // Crisp soft white
    );

    // Vertical Divider between columns
    buf.draw_vline(54, 0, 31, Rgb888::new(25, 40, 60));

    // =========================================================================
    // RIGHT COLUMN (Cols 55..95, Center 75, full display height y: 0..31):
    // 1. Increased 20x20 animated weather icon (x: 56..75, y: 2..21)
    // 2. TEMPERATURE in 9px Arial placed to the right of icon (x: 77..95, y: 8..16)
    // 3. WIND DIRECTION & SPEED in 1x font (y: 24..28, same size as sunrise/sunset)
    // =========================================================================

    // 1. Increased Weather Icon (20x20, x: 56..75, y: 2..21)
    draw_weather_icon_medium_animated(buf, 56, 2, curr_cond, curr_is_night, tick);

    // 2. Temperature placed to the right of the weather icon (centered in cols 77..95, y: 6..16)
    let temp_str = format!("{}°", curr_temp.round() as i32);
    let t_color = temp_color(curr_temp);
    draw_temperature_centered_11px(buf, &temp_str, 86, 6, t_color);

    // 3. Wind Direction Arrow & Speed in 1x font (same as sunrise/sunset time, y: 24..28)
    let wind_color = Rgb888::new(160, 215, 245);
    let wind_str = format!("{} MPH", curr_wind_speed);
    let wind_w = text_width(&wind_str);
    let wind_total_w = 5 + 3 + wind_w;
    let wind_start_x = 75 - (wind_total_w / 2);

    draw_wind_arrow(buf, wind_start_x, 24, curr_wind_dir, wind_color);
    draw_text(buf, &wind_str, wind_start_x + 5 + 3, 24, wind_color);
}

/// Renders Panel 1: Dedicated Unified Charts Panel (96x32)
/// Displays the 8-hour forecast with:
/// - 5 columns across the 96x32 display
/// - Time labels on top row (y = 1) for each column
/// - Transparent overlay: no solid backgrounds, dividers, or box fills
/// - Layer ordering (back to front):
///   1. Precipitation bar chart:
///      - Height communicates precipitation amount (mm)
///      - Width communicates precipitation probability (0% = hidden, 10% = 2px, 100% = 19px)
///   2. Wind direction/speed, Temperature, Weather Condition icons (100% full brightness)
fn render_unified_charts_panel(buf: &mut MatrixBuffer, chart_slots: &[ForecastSlot], tick: usize) {
    // 5 uniform columns of 19px each across the 96px width (cols 0..19, 19..38, 38..57, 57..76, 76..95)
    let col_lefts = [0, 19, 38, 57, 76];
    let col_centers = [9, 28, 47, 66, 85];

    // Top Row (y: 0..5): Time labels for each of the 5 columns
    for i in 0..5 {
        let x_center = col_centers[i];
        if let Some(slot) = chart_slots.get(i) {
            let label = slot.label.to_ascii_uppercase();
            draw_text_centered(buf, &label, x_center, 0, Rgb888::new(255, 215, 80));
        // Warm gold
        } else {
            draw_text_centered(buf, "--", x_center, 0, Rgb888::new(70, 95, 120));
        }
    }

    // =========================================================================
    // LAYER 1: Precipitation Bar Chart
    // (Solid columns rising from the bottom, left-aligned in each column)
    // - Height communicates precipitation amount (mm)
    // - Width communicates precipitation probability (0% = hidden, 10% = 2px, 100% = 19px)
    // =========================================================================
    let bar_color = Rgb888::new(32, 72, 138);
    let snow_bar_color = Rgb888::new(45, 80, 135);

    for i in 0..5 {
        if let Some(slot) = chart_slots.get(i) {
            let col_left = col_lefts[i];
            let precip_mm = slot.forecast.precip_mm;
            let mut prob = slot.forecast.precip_prob.min(100);

            // If precip_mm indicates rain/snow but probability was unreported/0, infer fallback prob
            if prob == 0 && precip_mm > 0.0 {
                prob = if precip_mm >= 1.0 { 80 } else { 50 };
            }

            if prob > 0 || precip_mm > 0.0 {
                let bar_w = ((prob as i32 * 19 + 50) / 100).clamp(2, 19);
                let bar_x = col_left;

                let bar_height = if precip_mm >= 2.0 {
                    20
                } else if precip_mm >= 0.8 {
                    14
                } else if precip_mm >= 0.25 {
                    10
                } else if precip_mm >= 0.05 {
                    6
                } else {
                    4
                };

                let bar_y = 32 - bar_height;
                let color = if slot.forecast.is_snow() {
                    snow_bar_color
                } else {
                    bar_color
                };
                buf.fill_rect(bar_x, bar_y, bar_w, bar_height, color);
            }
        }
    }

    // =========================================================================
    // LAYER 2 (FRONT): Weather Condition Icons, Temperature, Wind Speed & Dir
    // =========================================================================
    for i in 0..5 {
        let x_center = col_centers[i];

        if let Some(slot) = chart_slots.get(i) {
            // 1. Weather Condition Icon (Row 7..14, 8x8)
            let icon_x = x_center - 4;
            let icon_y = 6;
            draw_weather_icon_animated(
                buf,
                icon_x,
                icon_y,
                slot.forecast.condition(),
                slot.is_night,
                tick,
            );

            // 2. Temperature in larger 9px Arial font (Row 15..23): e.g. "17°"
            let t_color = temp_color(slot.forecast.temp_c);
            let temp_str = format!("{}°", slot.forecast.temp_c.round() as i32);
            draw_text_centered_2x(buf, &temp_str, x_center, 16, t_color);

            // 3. Wind Speed and Direction Chart (Row 25..29):
            let wind_color = Rgb888::new(160, 205, 235);
            let speed_str = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
            let speed_w = text_width(&speed_str);
            let total_wind_w = 5 + 1 + speed_w;
            let arrow_x = x_center - (total_wind_w / 2);
            let arrow_y = 26;

            draw_wind_arrow(
                buf,
                arrow_x,
                arrow_y,
                slot.forecast.wind_dir_deg,
                wind_color,
            );
            draw_text(buf, &speed_str, arrow_x + 6, arrow_y, wind_color);
        } else {
            draw_text_centered_2x(buf, "--", x_center, 15, Rgb888::new(50, 75, 100));
        }
    }
}

/// Renders the rotating weather station display for the 96x32 LED matrix:
/// - Panel 0: Dedicated Current Info Panel (Date, Day, Month, Temp, Weather Icon, Wind, Time in 2x font)
/// - Panel 1: Dedicated Unified Charts Panel (8-hour forecast, overlayed rain/wind/temp graph, last time label overlayed)
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    slots: &[ForecastSlot],
    panel_index: usize,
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

    match panel_index % 2 {
        0 => render_current_info_panel(buf, info, now_slot, tick),
        _ => render_unified_charts_panel(buf, chart_slots, tick),
    }
}
