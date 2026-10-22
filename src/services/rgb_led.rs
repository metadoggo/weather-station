//! Onboard WS2812 RGB LED Driver for ESP32-C6 Supermini (GPIO 8)
//!
//! Provides distance-to-color mapping for radar presence:
//! - 0.2m (20 cm)  -> Pure Red (255, 0, 0)
//! - 8.0m (800 cm) -> Ice Blue (0, 200, 255)

use esp_idf_hal::gpio::OutputPin;
use esp_idf_hal::peripheral::Peripheral;
use esp_idf_hal::rmt::RmtChannel;
use log::*;
use ws2812_esp32_rmt_driver::{Ws2812Esp32RmtDriver, Ws2812Esp32RmtDriverError};

/// Maps presence distance in centimeters to an RGB color between Red (20cm) and Ice Blue (800cm).
/// Returns (R, G, B) scaled by `brightness_pct` (1..100%).
pub fn distance_to_rgb(dist_cm: u16, brightness_pct: u8) -> (u8, u8, u8) {
    if dist_cm == 0 {
        // Fallback default color when active but distance is resolving: Warm Amber
        return scale_rgb(255, 100, 0, brightness_pct);
    }

    // Clamp distance between 20 cm (0.2m) and 800 cm (8.0m)
    let d = dist_cm.clamp(20, 800) as f32;
    let t = (d - 20.0) / (800.0 - 20.0); // 0.0 at 0.2m, 1.0 at 8.0m

    // Hue transition from 0° (Red) through Orange, Yellow, Green, Cyan to 195° (Ice Blue)
    let hue_deg = t * 195.0;
    let (r_base, g_base, b_base) = hue_to_rgb(hue_deg);

    scale_rgb(r_base, g_base, b_base, brightness_pct)
}

fn scale_rgb(r: u8, g: u8, b: u8, brightness_pct: u8) -> (u8, u8, u8) {
    let factor = (brightness_pct as f32 / 100.0).clamp(0.01, 1.0);
    (
        ((r as f32) * factor).round() as u8,
        ((g as f32) * factor).round() as u8,
        ((b as f32) * factor).round() as u8,
    )
}

/// Converts Hue (0.0° to 360.0°) with Saturation=1.0 and Value=1.0 to RGB
fn hue_to_rgb(hue_deg: f32) -> (u8, u8, u8) {
    let h = hue_deg.clamp(0.0, 360.0);
    let c = 255.0;
    let x = (1.0 - (((h / 60.0) % 2.0) - 1.0).abs()) * c;

    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => {
            // In the 180-240 zone (Cyan to Blue), blend slightly towards frosty Ice Blue:
            // Ice Blue: R ~ 0..30, G ~ 200..220, B = 255
            let progress = (h - 180.0) / 60.0;
            let g_val = (1.0 - progress * 0.2) * 255.0;
            (progress * 40.0, g_val, 255.0)
        }
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    (r.round() as u8, g.round() as u8, b.round() as u8)
}

pub struct RgbLedDriver<'d> {
    ws2812: Ws2812Esp32RmtDriver<'d>,
    last_color: (u8, u8, u8),
}

impl<'d> RgbLedDriver<'d> {
    pub fn new<C: RmtChannel>(
        channel: impl Peripheral<P = C> + 'd,
        pin: impl Peripheral<P = impl OutputPin> + 'd,
    ) -> Result<Self, Ws2812Esp32RmtDriverError> {
        let mut ws2812 = Ws2812Esp32RmtDriver::new(channel, pin)?;
        // Start with LED off (WS2812 protocol order: Green, Red, Blue)
        let _ = ws2812.write_blocking([0u8, 0u8, 0u8].into_iter());
        info!("💡 Onboard WS2812 RGB LED initialized on GPIO 8 (RMT channel active)");
        Ok(Self {
            ws2812,
            last_color: (0, 0, 0),
        })
    }

    /// Set RGB color directly (r, g, b in 0..255).
    /// Note: WS2812 wire protocol sends Green first, then Red, then Blue.
    pub fn set_rgb(&mut self, r: u8, g: u8, b: u8) {
        if self.last_color == (r, g, b) {
            return;
        }
        self.last_color = (r, g, b);
        let grb = [g, r, b];
        if let Err(e) = self.ws2812.write_blocking(grb.into_iter()) {
            warn!("Failed to write RGB LED color: {:?}", e);
        }
    }

    /// Updates the LED state based on human presence and distance.
    /// When presence is inactive, LED is turned off.
    /// When presence is active, LED transitions from Red (0.2m) to Ice Blue (8.0m).
    pub fn update_presence(
        &mut self,
        is_presence_active: bool,
        dist_cm: u16,
        brightness_pct: u8,
    ) {
        if !is_presence_active {
            self.set_rgb(0, 0, 0);
        } else {
            let (r, g, b) = distance_to_rgb(dist_cm, brightness_pct);
            self.set_rgb(r, g, b);
        }
    }

    /// Turn off the LED.
    pub fn turn_off(&mut self) {
        self.set_rgb(0, 0, 0);
    }
}
