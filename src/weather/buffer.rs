#![allow(dead_code)]
use embedded_graphics::pixelcolor::Rgb888;
use embedded_graphics::prelude::RgbColor;

pub struct MatrixBuffer {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl MatrixBuffer {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; width * height * 3],
        }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    pub fn apply_brightness(&mut self, brightness_pct: u8) {
        if brightness_pct >= 100 {
            return;
        }
        if brightness_pct == 0 {
            self.clear();
            return;
        }
        // Human perceived brightness mapping (CIE 1931 / Gamma 2.2 inverse correction)
        // Ensures low percentages (like 10% night) remain clear and legible (RGB ~90)
        // behind the smoked acrylic matrix faceplate instead of extinguishing into pitch black.
        let factor: u32 = match brightness_pct {
            80..=99 => 90,
            60..=79 => 80,
            45..=59 => 70,
            30..=44 => 60,
            15..=29 => 48,
            8..=14 => 35,
            1..=7 => 25,
            _ => 100,
        };
        for p in self.pixels.iter_mut() {
            if *p > 0 {
                *p = (((*p as u32 * factor) / 100) as u8).max(3);
            }
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Rgb888) {
        if x >= 0 && x < self.width as i32 && y >= 0 && y < self.height as i32 {
            let idx = (y as usize * self.width + x as usize) * 3;
            self.pixels[idx] = color.r();
            self.pixels[idx + 1] = color.g();
            self.pixels[idx + 2] = color.b();
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Rgb888, alpha: u8) {
        if alpha == 0 {
            return;
        }
        if alpha == 255 {
            self.set_pixel(x, y, color);
            return;
        }
        if x >= 0 && x < self.width as i32 && y >= 0 && y < self.height as i32 {
            let idx = (y as usize * self.width + x as usize) * 3;
            let a = alpha as u32;
            let inv_a = 255 - a;
            self.pixels[idx] = ((self.pixels[idx] as u32 * inv_a + color.r() as u32 * a) / 255) as u8;
            self.pixels[idx + 1] = ((self.pixels[idx + 1] as u32 * inv_a + color.g() as u32 * a) / 255) as u8;
            self.pixels[idx + 2] = ((self.pixels[idx + 2] as u32 * inv_a + color.b() as u32 * a) / 255) as u8;
        }
    }

    pub fn draw_vline(&mut self, x: i32, y0: i32, y1: i32, color: Rgb888) {
        let (min_y, max_y) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        for y in min_y..=max_y {
            self.set_pixel(x, y, color);
        }
    }

    pub fn draw_hline(&mut self, x0: i32, x1: i32, y: i32, color: Rgb888) {
        let (min_x, max_x) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        for x in min_x..=max_x {
            self.set_pixel(x, y, color);
        }
    }

    pub fn fill_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, color: Rgb888) {
        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                self.set_pixel(x, y, color);
            }
        }
    }
}
