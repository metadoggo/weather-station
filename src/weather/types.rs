use embedded_graphics::pixelcolor::Rgb888;

/// Common live date, day of week, and time information passed to renderers
#[derive(Debug, Clone)]
pub struct CurrentInfo<'a> {
    pub day_str: &'a str,      // e.g. "THU"
    pub date_day_str: String,  // e.g. "15"
    pub date_mon_str: &'a str, // e.g. "OCT"
    pub time_str: String,      // e.g. "17:40"
    pub colon_blink: bool,
    pub next_sun_is_sunrise: bool, // true if sunrise, false if sunset
    pub next_sun_time_str: String, // e.g. "07:35"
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
