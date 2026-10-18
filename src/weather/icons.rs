use embedded_graphics::pixelcolor::Rgb888;
use super::buffer::MatrixBuffer;
use crate::services::WeatherCondition;

pub fn draw_weather_icon(
    buf: &mut MatrixBuffer,
    start_x: i32,
    start_y: i32,
    cond: WeatherCondition,
    is_night: bool,
) {
    let yellow = Rgb888::new(255, 220, 0);
    let amber = Rgb888::new(255, 140, 0);
    let cloud_white = Rgb888::new(235, 245, 255);
    let cloud_shadow = Rgb888::new(120, 150, 180);
    let cloud_dark = Rgb888::new(70, 90, 115);
    let rain_blue = Rgb888::new(0, 160, 255);
    let rain_dark = Rgb888::new(0, 100, 255);
    let cyan = Rgb888::new(0, 220, 255);
    let lightning = Rgb888::new(255, 245, 0);
    let mist = Rgb888::new(150, 175, 195);
    let snow_white = Rgb888::new(245, 250, 255);

    // Night Moon & Stars palette
    let moon_pale = Rgb888::new(255, 245, 170);
    let moon_gold = Rgb888::new(255, 215, 60);
    let moon_amber = Rgb888::new(230, 160, 20);
    let star_bright = Rgb888::new(210, 245, 255);
    let star_dim = Rgb888::new(140, 190, 240);

    match cond {
        WeatherCondition::Clear => {
            if is_night {
                // 8x8 Luminous Crescent Moon with twinkling stars
                // Row 0
                buf.set_pixel(start_x + 3, start_y + 0, moon_amber);
                buf.set_pixel(start_x + 4, start_y + 0, moon_pale);

                // Row 1
                buf.set_pixel(start_x + 2, start_y + 1, moon_amber);
                buf.set_pixel(start_x + 3, start_y + 1, moon_pale);
                buf.set_pixel(start_x + 4, start_y + 1, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 1, moon_amber);

                // Row 2
                buf.set_pixel(start_x + 1, start_y + 2, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 2, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 2, moon_gold);
                buf.set_pixel(start_x + 6, start_y + 2, star_bright);
                buf.set_pixel(start_x + 7, start_y + 2, star_dim);

                // Row 3
                buf.set_pixel(start_x + 1, start_y + 3, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 3, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 3, moon_amber);

                // Row 4
                buf.set_pixel(start_x + 1, start_y + 4, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 4, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 4, moon_gold);

                // Row 5
                buf.set_pixel(start_x + 1, start_y + 5, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 5, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 5, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 5, star_bright);

                // Row 6
                buf.set_pixel(start_x + 2, start_y + 6, moon_amber);
                buf.set_pixel(start_x + 3, start_y + 6, moon_pale);
                buf.set_pixel(start_x + 4, start_y + 6, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 6, moon_amber);

                // Row 7
                buf.set_pixel(start_x + 3, start_y + 7, moon_amber);
                buf.set_pixel(start_x + 4, start_y + 7, moon_pale);
            } else {
                // 8x8 Sun with rays
                // . . y . . y . .
                // . a a a a . . .
                // y a a a a a . y
                // . a a a a a a .
                // . a a a a a a .
                // y a a a a a . y
                // . . a a a a . .
                // . . y . . y . .
                buf.set_pixel(start_x + 2, start_y + 0, amber);
                buf.set_pixel(start_x + 5, start_y + 0, amber);
                buf.set_pixel(start_x + 0, start_y + 2, amber);
                buf.set_pixel(start_x + 7, start_y + 2, amber);
                buf.set_pixel(start_x + 0, start_y + 5, amber);
                buf.set_pixel(start_x + 7, start_y + 5, amber);
                buf.set_pixel(start_x + 2, start_y + 7, amber);
                buf.set_pixel(start_x + 5, start_y + 7, amber);

                for y in 2..=5 {
                    for x in 2..=5 {
                        buf.set_pixel(start_x + x, start_y + y, yellow);
                    }
                }
                buf.set_pixel(start_x + 3, start_y + 1, yellow);
                buf.set_pixel(start_x + 4, start_y + 1, yellow);
                buf.set_pixel(start_x + 3, start_y + 6, yellow);
                buf.set_pixel(start_x + 4, start_y + 6, yellow);
                buf.set_pixel(start_x + 1, start_y + 3, yellow);
                buf.set_pixel(start_x + 1, start_y + 4, yellow);
                buf.set_pixel(start_x + 6, start_y + 3, yellow);
                buf.set_pixel(start_x + 6, start_y + 4, yellow);
            }
        }

        WeatherCondition::PartlyCloudy => {
            if is_night {
                // Moon peeking over cloud on top right
                buf.set_pixel(start_x + 4, start_y + 0, moon_amber);
                buf.set_pixel(start_x + 5, start_y + 0, moon_pale);
                buf.set_pixel(start_x + 6, start_y + 0, moon_amber);

                buf.set_pixel(start_x + 4, start_y + 1, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 1, moon_pale);
                buf.set_pixel(start_x + 6, start_y + 1, moon_amber);

                buf.set_pixel(start_x + 5, start_y + 2, moon_gold);
                buf.set_pixel(start_x + 6, start_y + 2, moon_pale);

                // Cloud on lower half
                buf.set_pixel(start_x + 2, start_y + 2, cloud_white);
                buf.set_pixel(start_x + 3, start_y + 2, cloud_white);
                for x in 1..=5 {
                    buf.set_pixel(start_x + x, start_y + 3, cloud_white);
                }
                for x in 0..=6 {
                    buf.set_pixel(start_x + x, start_y + 4, cloud_white);
                }
                for x in 0..=6 {
                    buf.set_pixel(start_x + x, start_y + 5, cloud_shadow);
                }
            } else {
                // Sun on top right
                buf.set_pixel(start_x + 4, start_y + 0, amber);
                buf.set_pixel(start_x + 6, start_y + 0, amber);
                buf.set_pixel(start_x + 5, start_y + 1, yellow);
                buf.set_pixel(start_x + 6, start_y + 1, yellow);
                buf.set_pixel(start_x + 7, start_y + 1, amber);
                buf.set_pixel(start_x + 6, start_y + 2, yellow);

                // Cloud on lower half
                buf.set_pixel(start_x + 2, start_y + 2, cloud_white);
                buf.set_pixel(start_x + 3, start_y + 2, cloud_white);
                for x in 1..=5 {
                    buf.set_pixel(start_x + x, start_y + 3, cloud_white);
                }
                for x in 0..=6 {
                    buf.set_pixel(start_x + x, start_y + 4, cloud_white);
                }
                for x in 0..=6 {
                    buf.set_pixel(start_x + x, start_y + 5, cloud_shadow);
                }
            }
        }

        WeatherCondition::Overcast => {
            // Large fluffy cloud
            buf.set_pixel(start_x + 3, start_y + 1, cloud_white);
            buf.set_pixel(start_x + 4, start_y + 1, cloud_white);
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 4, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 5, cloud_shadow);
            }
        }

        WeatherCondition::Fog => {
            // Layered horizontal mist
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 1, mist);
                buf.set_pixel(start_x + x, start_y + 3, mist);
                buf.set_pixel(start_x + x, start_y + 5, mist);
            }
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 7, mist);
            }
        }

        WeatherCondition::Drizzle => {
            // Cloud + light cyan dots
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            // Drizzle droplets
            buf.set_pixel(start_x + 1, start_y + 5, cyan);
            buf.set_pixel(start_x + 4, start_y + 5, cyan);
            buf.set_pixel(start_x + 6, start_y + 6, cyan);
            buf.set_pixel(start_x + 2, start_y + 7, cyan);
        }

        WeatherCondition::Rain => {
            // Cloud + falling rain drops
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            // Slanted raindrops
            buf.set_pixel(start_x + 1, start_y + 5, rain_blue);
            buf.set_pixel(start_x + 0, start_y + 6, rain_blue);
            buf.set_pixel(start_x + 4, start_y + 5, rain_blue);
            buf.set_pixel(start_x + 3, start_y + 6, rain_blue);
            buf.set_pixel(start_x + 6, start_y + 6, rain_blue);
            buf.set_pixel(start_x + 5, start_y + 7, rain_blue);
        }

        WeatherCondition::HeavyRain => {
            // Darker storm cloud + dense rain
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_shadow);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_dark);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_dark);
            }
            // Dense rain streaks
            for y in 5..=7 {
                buf.set_pixel(start_x + 1, start_y + y, rain_dark);
                buf.set_pixel(start_x + 4, start_y + y, rain_dark);
                buf.set_pixel(start_x + 6, start_y + y, rain_dark);
            }
        }

        WeatherCondition::Thunderstorm => {
            // Dark cloud + lightning bolt
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_shadow);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_dark);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_dark);
            }
            // Lightning zig-zag
            buf.set_pixel(start_x + 4, start_y + 4, lightning);
            buf.set_pixel(start_x + 3, start_y + 5, lightning);
            buf.set_pixel(start_x + 4, start_y + 5, lightning);
            buf.set_pixel(start_x + 2, start_y + 6, lightning);
            buf.set_pixel(start_x + 3, start_y + 6, lightning);
            buf.set_pixel(start_x + 2, start_y + 7, lightning);
        }

        WeatherCondition::Snow => {
            // Cloud + snowflakes
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_shadow);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            // Flakes
            buf.set_pixel(start_x + 1, start_y + 5, snow_white);
            buf.set_pixel(start_x + 3, start_y + 6, cyan);
            buf.set_pixel(start_x + 5, start_y + 5, snow_white);
            buf.set_pixel(start_x + 6, start_y + 7, snow_white);
            buf.set_pixel(start_x + 2, start_y + 7, cyan);
        }
    }
}

/// 5x5 rotational wind direction arrow.
/// Points in the direction the wind is blowing towards (standard meteorological compass).
pub fn draw_wind_arrow(buf: &mut MatrixBuffer, start_x: i32, start_y: i32, deg: f32, color: Rgb888) {
    // Normalize degrees to 0..360
    let d = ((deg % 360.0) + 360.0) % 360.0;
    // 8 sectors of 45 degrees:
    // 0: N (337.5..22.5) -> pointing UP
    // 1: NE (22.5..67.5) -> pointing UP-RIGHT
    // 2: E (67.5..112.5) -> pointing RIGHT
    // 3: SE (112.5..157.5) -> pointing DOWN-RIGHT
    // 4: S (157.5..202.5) -> pointing DOWN
    // 5: SW (202.5..247.5) -> pointing DOWN-LEFT
    // 6: W (247.5..292.5) -> pointing LEFT
    // 7: NW (292.5..337.5) -> pointing UP-LEFT
    let sector = (((d + 22.5) / 45.0).floor() as usize) % 8;

    let bitmap: [u8; 5] = match sector {
        0 => [0b00100, 0b01110, 0b10101, 0b00100, 0b00100], // North: ↑
        1 => [0b00111, 0b00011, 0b00101, 0b01000, 0b10000], // NE: ↗
        2 => [0b00100, 0b00010, 0b11111, 0b00010, 0b00100], // East: →
        3 => [0b10000, 0b01000, 0b00101, 0b00011, 0b00111], // SE: ↘
        4 => [0b00100, 0b00100, 0b10101, 0b01110, 0b00100], // South: ↓
        5 => [0b00001, 0b00010, 0b10100, 0b11000, 0b11100], // SW: ↙
        6 => [0b00100, 0b01000, 0b11111, 0b01000, 0b00100], // West: ←
        7 => [0b11100, 0b11000, 0b10100, 0b00010, 0b00001], // NW: ↖
        _ => [0b00100, 0b01110, 0b10101, 0b00100, 0b00100],
    };

    for row in 0..5 {
        let b = bitmap[row];
        for col in 0..5 {
            if (b & (1 << (4 - col))) != 0 {
                buf.set_pixel(start_x + col as i32, start_y + row as i32, color);
            }
        }
    }
}
