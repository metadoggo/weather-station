use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{
    draw_text, draw_text_2x, draw_text_centered, draw_text_centered_2x, text_width, text_width_2x,
};
use super::icons::{
    draw_weather_icon_animated, draw_weather_icon_highres_animated, draw_wind_arrow,
};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};
use crate::services::WeatherCondition;

/// Renders Panel 0: Dedicated Current Info Panel (96x32)
/// Layout:
/// Left Column (Cols 0..58):
///   Row 1 (y: 2..10): DAY DATE (9px Arial)
///   Row 2 (y: 12..20): TIME (9px Arial)
///   Row 3 (y: 24..28): TEMP WIND DIR WIND SPEED (1x font)
/// Right Column (Cols 60..95): Full-Height 32x32 High-Res Animated Weather Icon (y: 0..31)
fn render_current_info_panel(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo,
    now_slot: Option<&ForecastSlot>,
    tick: usize,
) {
    let curr_temp = now_slot.map(|s| s.forecast.temp_c).unwrap_or(15.0);
    let curr_cond = now_slot.map(|s| s.forecast.condition()).unwrap_or(WeatherCondition::PartlyCloudy);
    let curr_is_night = now_slot.map(|s| s.is_night).unwrap_or(false);
    let curr_wind_speed = now_slot.map(|s| s.forecast.wind_speed_mph.round() as i32).unwrap_or(8);
    let curr_wind_dir = now_slot.map(|s| s.forecast.wind_dir_deg).unwrap_or(210.0);

    // =========================================================================
    // LEFT COLUMN (Cols 0..58, full height y: 0..31):
    // Row 1 (y: 2..10): DAY DATE (9px Arial font)
    // Row 2 (y: 12..20): TIME (9px Arial font)
    // Row 3 (y: 24..28): TEMP, WIND DIR, WIND SPEED (1x font)
    // =========================================================================
    // 1. Day of Week + Day of Month (y: 2..10, Arial 9px): e.g. "THU 18"
    let day_w = text_width_2x(&info.day_str);
    let date_w = text_width_2x(&info.date_day_str);
    let total_date_w = day_w + 4 + date_w;
    let date_start_x = ((59 - total_date_w) / 2).max(1);

    draw_text_2x(buf, &info.day_str, date_start_x, 2, Rgb888::new(255, 195, 30)); // Amber
    draw_text_2x(buf, &info.date_day_str, date_start_x + day_w + 4, 2, Rgb888::new(255, 255, 255)); // White

    // 2. Live Digital Clock (y: 12..20, Arial 9px): e.g. "17:40"
    let display_time = if info.colon_blink {
        info.time_str.clone()
    } else {
        info.time_str.replace(':', " ")
    };
    draw_text_centered_2x(buf, &display_time, 29, 12, Rgb888::new(0, 255, 185)); // Neon mint green

    // 3. Status Values (y: 24..28, 1x font): TEMP, WIND DIR, WIND SPEED
    let temp_str = format!("{}°", curr_temp.round() as i32);
    let t_color = temp_color(curr_temp);

    let wind_str = format!("{} MPH", curr_wind_speed);
    let wind_color = Rgb888::new(160, 205, 235);

    let temp_w = text_width(&temp_str);
    let arrow_w = 5;
    let wind_w = text_width(&wind_str);
    let gap_temp_arrow = 5;
    let gap_arrow_speed = 3;
    let total_bottom_w = temp_w + gap_temp_arrow + arrow_w + gap_arrow_speed + wind_w;
    let start_x = ((59 - total_bottom_w) / 2).max(1);

    let temp_x = start_x;
    let arrow_x = temp_x + temp_w + gap_temp_arrow;
    let wind_x = arrow_x + arrow_w + gap_arrow_speed;
    let row_y = 24;

    draw_text(buf, &temp_str, temp_x, row_y, t_color);
    draw_wind_arrow(buf, arrow_x, row_y, curr_wind_dir, wind_color);
    draw_text(buf, &wind_str, wind_x, row_y, wind_color);

    // Full-height Vertical Card Divider between left text column and right icon column
    buf.draw_vline(59, 0, 31, Rgb888::new(25, 40, 60));


    // =========================================================================
    // RIGHT COLUMN (Cols 60..95, full display height y: 0..31):
    // 32x32 Full-Height High-Res Animated Weather Icon (spans entire display height)
    // =========================================================================
    draw_weather_icon_highres_animated(buf, 62, 0, curr_cond, curr_is_night, tick);
}

/// Renders Panel 1: Dedicated Unified Charts Panel (96x32)
/// Displays the 8-hour forecast with:
/// - 5 columns across the 96x32 display
/// - Time labels restored on top row (y = 1) for each column
/// - Transparent overlay: no solid backgrounds, dividers, or box fills
/// - Layer ordering (back to front):
///   1. Rain amount solid bar graph (20% brightness)
///   2. Rain chance line graph (40% brightness)
///   3. Wind direction/speed, Temperature, Weather Condition icons (100% full brightness)
fn render_unified_charts_panel(
    buf: &mut MatrixBuffer,
    chart_slots: &[ForecastSlot],
    tick: usize,
) {
    let col_centers = [9, 28, 48, 67, 86];

    // Top Row (y: 1..5): Time labels for each of the 5 columns
    for i in 0..5 {
        let x_center = col_centers[i];
        if let Some(slot) = chart_slots.get(i) {
            let label = slot.label.to_ascii_uppercase();
            draw_text_centered(buf, &label, x_center, 1, Rgb888::new(255, 215, 80)); // Warm gold
        } else {
            draw_text_centered(buf, "--", x_center, 1, Rgb888::new(70, 95, 120));
        }
    }

    // =========================================================================
    // LAYER 1: Precipitation Bar Chart
    // (Solid columns rising from the bottom with glowing caps indicating rain/snow)
    // Height depends strictly on precipitation amount (precip_mm)
    // =========================================================================
    for i in 0..5 {
        if let Some(slot) = chart_slots.get(i) {
            let x_center = col_centers[i];
            let precip_mm = slot.forecast.precip_mm;
            let is_snow = slot.forecast.is_snow();

            // Determine bar height and colors based ONLY on precipitation amount (mm)
            let (bar_height, bar_color, cap_color) = if is_snow {
                if precip_mm >= 2.5 {
                    (20, Rgb888::new(45, 65, 95), Rgb888::new(225, 245, 255)) // Heavy snow (>=2.5mm): 20px high, cool slate + crystalline white cap
                } else if precip_mm >= 1.0 {
                    (14, Rgb888::new(35, 50, 75), Rgb888::new(180, 220, 255)) // Moderate snow (>=1.0mm): 14px high, slate + frosty cyan cap
                } else if precip_mm >= 0.2 {
                    (8, Rgb888::new(25, 40, 60), Rgb888::new(150, 195, 240))  // Light snow / flurries (>=0.2mm): 8px high, slate blue + soft ice cap
                } else if precip_mm > 0.0 {
                    (4, Rgb888::new(20, 32, 50), Rgb888::new(130, 175, 220))  // Trace flurries (>0mm): 4px high
                } else {
                    (0, Rgb888::new(0, 0, 0), Rgb888::new(0, 0, 0))
                }
            } else if precip_mm >= 2.5 {
                (20, Rgb888::new(10, 80, 160), Rgb888::new(50, 220, 255)) // Heavy rain (>=2.5mm): 20px high, royal blue + electric cyan cap
            } else if precip_mm >= 1.0 {
                (14, Rgb888::new(8, 60, 130), Rgb888::new(0, 180, 245))  // Moderate rain (>=1.0mm): 14px high, medium blue + cyan cap
            } else if precip_mm >= 0.2 {
                (8, Rgb888::new(5, 45, 100), Rgb888::new(0, 140, 220))   // Light rain/drizzle (>=0.2mm): 8px high, deep navy + bright blue cap
            } else if precip_mm > 0.0 {
                (4, Rgb888::new(4, 30, 70), Rgb888::new(0, 110, 180))    // Trace drizzle (>0mm): 4px high
            } else {
                (0, Rgb888::new(0, 0, 0), Rgb888::new(0, 0, 0))
            };

            if bar_height > 0 {
                let bar_w = 14;
                let bar_x = x_center - 7;
                let bar_y = 32 - bar_height;
                // Bar body
                buf.fill_rect(bar_x, bar_y, bar_w, bar_height, bar_color);
                // Luminous top cap for crisp visibility
                buf.draw_hline(bar_x, bar_x + bar_w - 1, bar_y, cap_color);
            }
        }
    }

    // =========================================================================
    // LAYER 2: Precipitation Probability Line Graph
    // (Overlayed electric line showing 0-100% probability with glowing nodes)
    // =========================================================================
    let mut precip_pts: Vec<(i32, i32, u8, bool)> = Vec::with_capacity(5);
    for i in 0..5 {
        if let Some(slot) = chart_slots.get(i) {
            let x_center = col_centers[i];
            let prob = slot.forecast.precip_prob.min(100);
            let pt_y = 31 - ((prob as i32 * 21) / 100);
            let is_snow = slot.forecast.is_snow();
            precip_pts.push((x_center, pt_y, prob, is_snow));
        }
    }

    let has_any_precip = precip_pts.iter().any(|&(_, _, p, _)| p > 0);

    if precip_pts.len() >= 2 && has_any_precip {
        for i in 0..precip_pts.len() - 1 {
            let (x0, y0, p0, is_snow0) = precip_pts[i];
            let (x1, y1, p1, is_snow1) = precip_pts[i + 1];

            let seg_color = if p0 > 0 || p1 > 0 {
                if is_snow0 || is_snow1 {
                    Rgb888::new(170, 225, 255) // Frosty ice line for snow
                } else {
                    Rgb888::new(0, 210, 240) // Vivid electric cyan line for rain
                }
            } else {
                Rgb888::new(15, 35, 55) // Subtle dark baseline
            };
            buf.draw_line(x0, y0, x1, y1, seg_color);
        }
    }

    // Precipitation probability data points with glowing wings
    for &(px, py, prob, is_snow) in &precip_pts {
        if prob > 0 {
            let wing_color = if is_snow {
                Rgb888::new(180, 225, 255) // Frosty wing for snow
            } else {
                Rgb888::new(0, 180, 230) // Cyan wing for rain
            };
            buf.set_pixel(px, py, Rgb888::new(255, 255, 255)); // Bright white core
            buf.set_pixel(px - 1, py, wing_color);
            buf.set_pixel(px + 1, py, wing_color);
        }
    }

    // =========================================================================
    // LAYER 3 (FRONT): Weather Condition Icons, Temperature, Wind Speed & Dir
    // =========================================================================
    for i in 0..5 {
        let x_center = col_centers[i];

        if let Some(slot) = chart_slots.get(i) {
            // 1. Weather Condition Icon (Row 7..14, 8x8)
            let icon_x = x_center - 4;
            let icon_y = 7;
            draw_weather_icon_animated(
                buf,
                icon_x,
                icon_y,
                slot.forecast.condition(),
                slot.is_night,
                tick,
            );

            // 2. Temperature (Row 16..20): e.g. "17°"
            let t_color = temp_color(slot.forecast.temp_c);
            let temp_str = format!("{}°", slot.forecast.temp_c.round() as i32);
            draw_text_centered(buf, &temp_str, x_center, 16, t_color);

            // 3. Wind Speed and Direction Chart (Row 23..27):
            let wind_color = Rgb888::new(160, 205, 235);
            let speed_str = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
            let speed_w = text_width(&speed_str);
            let total_wind_w = 5 + 1 + speed_w;
            let arrow_x = x_center - (total_wind_w / 2);
            let arrow_y = 23;

            draw_wind_arrow(buf, arrow_x, arrow_y, slot.forecast.wind_dir_deg, wind_color);
            draw_text(buf, &speed_str, arrow_x + 6, arrow_y, wind_color);
        } else {
            draw_text_centered(buf, "...", x_center, 16, Rgb888::new(50, 75, 100));
        }
    }

}

/// Renders the rotating weather station display for the 96x32 LED matrix:
/// - Panel 0: Dedicated Current Info Panel (Date, Day, Month, Temp, Weather Icon, Wind, Time in 2x font)
/// - Panel 1: Dedicated Unified Charts Panel (8-hour forecast, overlayed rain/wind/temp graph, last time label overlayed)
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo,
    slots: &[ForecastSlot],
    panel_index: usize,
    tick: usize,
) {
    buf.clear();

    let now_slot = slots.first();

    // If slots contains slot 0 = "NOW", the forecast slots start at index 1
    let chart_slots = if slots.len() > 1 && slots[0].label == "NOW" {
        &slots[1..]
    } else {
        slots
    };

    match panel_index % 2 {
        0 => render_current_info_panel(buf, info, now_slot, tick),
        _ => render_unified_charts_panel(buf, chart_slots, tick),
    }
}

