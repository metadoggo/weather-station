use embedded_graphics::pixelcolor::Rgb888;

/// Common live date, day of week, and time information passed to renderers
#[derive(Debug, Clone)]
pub struct CurrentInfo {
    pub day_str: String,      // e.g. "THU"
    pub date_day_str: String, // e.g. "15"
    pub date_mon_str: String, // e.g. "OCT"
    pub time_str: String,     // e.g. "17:40"
    pub colon_blink: bool,
}

/// Dynamic color mapping for temperatures across all displays
pub fn temp_color(temp_c: f32) -> Rgb888 {
    if temp_c < 5.0 {
        Rgb888::new(0, 215, 255) // Ice blue
    } else if temp_c < 15.0 {
        Rgb888::new(60, 240, 100) // Fresh green
    } else if temp_c < 22.0 {
        Rgb888::new(255, 185, 0) // Gold / Amber
    } else {
        Rgb888::new(255, 80, 40) // Vivid coral / orange
    }
}
