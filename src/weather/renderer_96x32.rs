use embedded_graphics::pixelcolor::Rgb888;

use super::buffer::MatrixBuffer;
use super::font::{draw_text, draw_text_centered};
use super::icons::{draw_weather_icon, draw_wind_arrow};
use super::timeline::ForecastSlot;
use super::types::{temp_color, CurrentInfo};

/// Renders a full 4-column timeline forecast onto the 96x32 matrix canvas:
/// - Column 0 (x: 0..19): Date & Time (Day, Date, Month, Live Clock)
/// - Columns 1..4 (x: 20..95): 4 Timeline Slots (NOW, +3h, +6h, +9h/tomorrow)
pub fn render_frame_96x32(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo,
    slots: &[ForecastSlot],
    cycle_phase: u8, // 0: rain percentage, 1: rain amount / rating
) {
    buf.clear();

    let divider_color = Rgb888::new(25, 40, 60);

    // =========================================================================
    // COLUMN 0: CURRENT INFO (Cols 0..19, 20px wide)
    // =========================================================================
    // 1. Day of Week (Row 1): e.g. "THU"
    let day_color = Rgb888::new(255, 190, 0); // Amber
    draw_text_centered(buf, &info.day_str, 9, 1, day_color);

    // 2. Day of Month (Row 8): e.g. "15"
    let day_num_color = Rgb888::new(255, 255, 255); // Crisp white
    draw_text_centered(buf, &info.date_day_str, 9, 8, day_num_color);

    // 3. Month (Row 15): e.g. "OCT"
    let mon_color = Rgb888::new(190, 235, 255); // Soft cyan
    draw_text_centered(buf, &info.date_mon_str, 9, 15, mon_color);

    // 4. Time (Row 23): e.g. "17:40"
    let time_color = Rgb888::new(0, 255, 160); // Neon green
    let display_time = if info.colon_blink {
        info.time_str.clone()
    } else {
        info.time_str.replace(':', " ")
    };
    draw_text_centered(buf, &display_time, 9, 23, time_color);

    // Draw all vertical column dividers unconditionally
    buf.draw_vline(19, 0, 31, divider_color);
    buf.draw_vline(38, 0, 31, divider_color);
    buf.draw_vline(57, 0, 31, divider_color);
    buf.draw_vline(76, 0, 31, divider_color);

    // =========================================================================
    // COLUMNS 1..4: WEATHER PREDICTIONS (19px wide each)
    // =========================================================================
    let col_starts = [20, 39, 58, 77];

    for i in 0..4 {
        let x_start = col_starts[i];
        let x_center = x_start + 9;

        if let Some(slot) = slots.get(i) {
            // 1. Time Header (Row 1): e.g. "NOW", "10pm", "8am", "11am"
            let header_color = if slot.label == "NOW" {
                Rgb888::new(0, 255, 200) // Electric cyan/mint for NOW
            } else if slot.is_tomorrow {
                Rgb888::new(255, 210, 80) // Warm gold tint for tomorrow morning
            } else {
                Rgb888::new(240, 248, 255) // Clean crisp white
            };
            draw_text_centered(buf, &slot.label, x_center, 1, header_color);

            // 2. Weather Icon (Row 7..14, 8x8)
            let icon_x = x_center - 4;
            let icon_y = 7;
            draw_weather_icon(buf, icon_x, icon_y, slot.forecast.condition(), slot.is_night);

            // 3. Temperature (Row 16): e.g. "17°"
            let t_color = temp_color(slot.forecast.temp_c);
            let temp_str = format!("{}°", slot.forecast.temp_c.round() as i32);
            draw_text_centered(buf, &temp_str, x_center, 16, t_color);

            // 4. Rain Metric (Row 22):
            // Toggle cleanly between:
            // Phase 0: Percentage number: e.g. "10%", "85%"
            // Phase 1: Amount or rating: e.g. "0.2m", "SHWR", "HVY", "DRY"
            let rain_color = if slot.forecast.rain_prob > 50 || slot.forecast.rain_mm >= 1.0 {
                Rgb888::new(0, 200, 255) // Electric rain cyan
            } else if slot.forecast.rain_prob > 0 || slot.forecast.rain_mm > 0.0 {
                Rgb888::new(120, 210, 255) // Light blue
            } else {
                Rgb888::new(100, 140, 160) // Muted slate
            };

            let rain_text = if cycle_phase == 0 {
                // Just the percentage number with % symbol
                format!("{}%", slot.forecast.rain_prob)
            } else {
                // Amount or rating
                if slot.forecast.rain_mm >= 0.1 {
                    if slot.forecast.rain_mm >= 10.0 {
                        format!("{}m", slot.forecast.rain_mm.round() as i32)
                    } else {
                        format!("{:.1}m", slot.forecast.rain_mm)
                    }
                } else {
                    slot.forecast.rain_rating().to_string()
                }
            };
            draw_text_centered(buf, &rain_text, x_center, 22, rain_color);

            // 5. Wind Arrow + Speed (Row 27):
            // 5x5 arrow + 2-digit number (e.g. ↗ 8)
            let wind_color = Rgb888::new(160, 200, 230);
            let arrow_x = x_start + 2;
            let arrow_y = 27;
            draw_wind_arrow(buf, arrow_x, arrow_y, slot.forecast.wind_dir_deg, wind_color);

            let speed_str = format!("{}", slot.forecast.wind_speed_mph.round() as i32);
            draw_text(buf, &speed_str, arrow_x + 6, arrow_y, wind_color);
        } else {
            // Placeholder when slot is not yet loaded
            let placeholder_color = Rgb888::new(80, 110, 140);
            draw_text_centered(buf, "--", x_center, 1, placeholder_color);
            draw_text_centered(buf, "...", x_center, 16, placeholder_color);
        }
    }
}

/// Backwards-compatible alias
#[inline]
pub fn render_frame(
    buf: &mut MatrixBuffer,
    info: &CurrentInfo,
    slots: &[ForecastSlot],
    cycle_phase: u8,
) {
    render_frame_96x32(buf, info, slots, cycle_phase);
}
