use super::buffer::MatrixBuffer;
use super::renderer_64x20::{render_frame_64x20, summarize_tomorrow_school_hours};
use super::renderer_96x32::render_frame_96x32;
use super::timeline::{select_hourly_forecast_slots, select_timeline_slots};
use super::types::CurrentInfo;
use crate::services::WeatherData;

/// Display styling targets supported by the adaptive renderer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayStyle {
    /// 96x32 Matrix: Single-panel Current Info & Mini-Forecast display with animated icons
    Matrix96x32,
    /// 64x20 Matrix: 4-screen rotation (Current Info, Timeline, Tomorrow, Summary)
    Matrix64x20,
}

impl DisplayStyle {
    /// Determines the appropriate display styling based on detected matrix dimensions
    pub fn from_dimensions(width: usize, height: usize) -> Self {
        if height <= 24 || width <= 64 {
            DisplayStyle::Matrix64x20
        } else {
            DisplayStyle::Matrix96x32
        }
    }
}

/// Metadata returned from adaptive rendering pass
#[derive(Debug, Clone)]
pub struct AdaptiveRenderResult {
    pub style: DisplayStyle,
    pub screen_or_panel_name: &'static str,
}

/// Automatically selects and renders the appropriate display styling based on matrix dimensions.
///
/// `second_counter` ticks every 500ms of wall time (drives timed screen rotation);
/// `anim_tick` advances once per frame actually delivered to the panel (drives animation and
/// scrolling, so a slow BLE link slows motion down instead of skipping steps).
#[allow(clippy::too_many_arguments)]
pub fn render_adaptive(
    buffer: &mut MatrixBuffer,
    info: &CurrentInfo<'_>,
    weather: &WeatherData,
    current_hour: u8,
    minute: u8,
    second_counter: u32,
    anim_tick: u32,
    is_presence_active: bool,
) -> AdaptiveRenderResult {
    let style = DisplayStyle::from_dimensions(buffer.width, buffer.height);
    match style {
        DisplayStyle::Matrix64x20 => {
            // 4 screens rotating every 8 seconds (16 ticks at 500ms/tick)
            let ticks_per_screen = 16u32;
            let screen_index = if !is_presence_active {
                0
            } else {
                ((second_counter / ticks_per_screen) % 4) as usize
            };
            let slots = select_timeline_slots(weather, current_hour, minute);
            let tomorrow = summarize_tomorrow_school_hours(weather);
            render_frame_64x20(buffer, info, &slots, &tomorrow, screen_index);
            let screen_names = ["Current Info", "Timeline", "Tomorrow", "Summary"];
            AdaptiveRenderResult {
                style,
                screen_or_panel_name: screen_names.get(screen_index).unwrap_or(&"Screen"),
            }
        }
        DisplayStyle::Matrix96x32 => {
            // One animation step and 1px of scroll per delivered frame.
            let slots = select_hourly_forecast_slots(weather, current_hour, minute);
            render_frame_96x32(buffer, info, &slots, anim_tick as usize, anim_tick);
            AdaptiveRenderResult {
                style,
                screen_or_panel_name: "Current Info",
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dimension_to_style_mapping() {
        assert_eq!(
            DisplayStyle::from_dimensions(64, 20),
            DisplayStyle::Matrix64x20
        );
        assert_eq!(
            DisplayStyle::from_dimensions(64, 16),
            DisplayStyle::Matrix64x20
        );
        assert_eq!(
            DisplayStyle::from_dimensions(32, 16),
            DisplayStyle::Matrix64x20
        );
        assert_eq!(
            DisplayStyle::from_dimensions(96, 32),
            DisplayStyle::Matrix96x32
        );
        assert_eq!(
            DisplayStyle::from_dimensions(128, 32),
            DisplayStyle::Matrix96x32
        );
    }

    #[test]
    fn test_render_adaptive_64x20() {
        let mut buf = MatrixBuffer::new(64, 20);
        let info = CurrentInfo {
            day_str: "FRI",
            date_day_str: "23".to_string(),
            date_mon_str: "OCT",
            time_str: "18:20".to_string(),
            colon_blink: true,
            next_sun_is_sunrise: false,
            next_sun_time_str: "17:50".to_string(),
        };
        let weather = WeatherData::test_fixture();
        let result = render_adaptive(&mut buf, &info, &weather, 18, 20, 0, 0, true);
        assert_eq!(result.style, DisplayStyle::Matrix64x20);
        assert_eq!(result.screen_or_panel_name, "Current Info");
        assert!(buf.pixels.iter().any(|&p| p > 0));
    }

    #[test]
    fn test_render_adaptive_96x32() {
        let mut buf = MatrixBuffer::new(96, 32);
        let info = CurrentInfo {
            day_str: "FRI",
            date_day_str: "23".to_string(),
            date_mon_str: "OCT",
            time_str: "18:20".to_string(),
            colon_blink: true,
            next_sun_is_sunrise: false,
            next_sun_time_str: "17:50".to_string(),
        };
        let weather = WeatherData::test_fixture();
        let result = render_adaptive(&mut buf, &info, &weather, 18, 20, 0, 0, true);
        assert_eq!(result.style, DisplayStyle::Matrix96x32);
        assert_eq!(result.screen_or_panel_name, "Current Info");
        assert!(buf.pixels.iter().any(|&p| p > 0));

        // Ensure no panel switching occurs at higher second_counter values
        let result_later = render_adaptive(&mut buf, &info, &weather, 18, 20, 20, 20, true);
        assert_eq!(result_later.style, DisplayStyle::Matrix96x32);
        assert_eq!(result_later.screen_or_panel_name, "Current Info");
    }
}
