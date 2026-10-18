#![allow(unused_imports)]

// Generic rendering primitives
pub mod buffer;
pub mod font;
pub mod icons;
pub mod timeline;
pub mod types;

// Target-specific display renderers
pub mod renderer_64x16; // Legacy compatibility
pub mod renderer_64x20; // ESP32-C6 Supermini (64x20 panel)
pub mod renderer_96x32; // ESP32-C6 Station (96x32 panel)
pub mod renderer;        // Compatibility wrapper for renderer_96x32

// Re-exports: Generic Primitives
pub use buffer::MatrixBuffer;
pub use font::{
    draw_text, draw_text_2x, draw_text_centered, draw_text_centered_2x, text_width, text_width_2x,
};
pub use icons::{draw_weather_icon, draw_wind_arrow};
pub use timeline::{select_timeline_slots, ForecastSlot};
pub use types::{temp_color, CurrentInfo};

// Re-exports: Target-Specific Renderers
pub use renderer_64x20::{render_frame_64x20, summarize_tomorrow_school_hours, TomorrowSchoolSummary};
pub use renderer_96x32::render_frame_96x32;

// Backwards-compatible aliases
pub use renderer_64x16::render_frame_64x16;
pub use renderer_96x32::render_frame_96x32 as render_frame;
