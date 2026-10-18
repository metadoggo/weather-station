use embedded_graphics::pixelcolor::Rgb888;
use super::buffer::MatrixBuffer;
use crate::services::WeatherCondition;

#[inline]
pub fn draw_weather_icon(
    buf: &mut MatrixBuffer,
    start_x: i32,
    start_y: i32,
    cond: WeatherCondition,
    is_night: bool,
) {
    draw_weather_icon_animated(buf, start_x, start_y, cond, is_night, 0);
}

pub fn draw_weather_icon_animated(
    buf: &mut MatrixBuffer,
    start_x: i32,
    start_y: i32,
    cond: WeatherCondition,
    is_night: bool,
    tick: usize,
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
                // 8x8 Luminous Crescent Moon with twinkling stars (1fps)
                let star_anim = tick % 2;
                buf.set_pixel(start_x + 3, start_y + 0, moon_amber);
                buf.set_pixel(start_x + 4, start_y + 0, moon_pale);

                buf.set_pixel(start_x + 2, start_y + 1, moon_amber);
                buf.set_pixel(start_x + 3, start_y + 1, moon_pale);
                buf.set_pixel(start_x + 4, start_y + 1, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 1, moon_amber);

                buf.set_pixel(start_x + 1, start_y + 2, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 2, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 2, moon_gold);
                // Star 1 at (6, 2)
                buf.set_pixel(
                    start_x + 6,
                    start_y + 2,
                    if star_anim == 0 { star_bright } else { star_dim },
                );
                buf.set_pixel(start_x + 7, start_y + 2, star_dim);

                buf.set_pixel(start_x + 1, start_y + 3, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 3, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 3, moon_amber);

                buf.set_pixel(start_x + 1, start_y + 4, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 4, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 4, moon_gold);

                buf.set_pixel(start_x + 1, start_y + 5, moon_amber);
                buf.set_pixel(start_x + 2, start_y + 5, moon_pale);
                buf.set_pixel(start_x + 3, start_y + 5, moon_gold);
                // Star 2 at (5, 5)
                buf.set_pixel(
                    start_x + 5,
                    start_y + 5,
                    if star_anim == 1 { star_bright } else { star_dim },
                );

                buf.set_pixel(start_x + 2, start_y + 6, moon_amber);
                buf.set_pixel(start_x + 3, start_y + 6, moon_pale);
                buf.set_pixel(start_x + 4, start_y + 6, moon_gold);
                buf.set_pixel(start_x + 5, start_y + 6, moon_amber);

                buf.set_pixel(start_x + 3, start_y + 7, moon_amber);
                buf.set_pixel(start_x + 4, start_y + 7, moon_pale);
            } else {
                // 8x8 Sun with rays pulsing/rotating at 1fps
                let ray_anim = tick % 2;
                if ray_anim == 0 {
                    // Cardinal rays
                    buf.set_pixel(start_x + 2, start_y + 0, amber);
                    buf.set_pixel(start_x + 5, start_y + 0, amber);
                    buf.set_pixel(start_x + 0, start_y + 2, amber);
                    buf.set_pixel(start_x + 7, start_y + 2, amber);
                    buf.set_pixel(start_x + 0, start_y + 5, amber);
                    buf.set_pixel(start_x + 7, start_y + 5, amber);
                    buf.set_pixel(start_x + 2, start_y + 7, amber);
                    buf.set_pixel(start_x + 5, start_y + 7, amber);
                } else {
                    // Diagonal flare rays
                    buf.set_pixel(start_x + 1, start_y + 1, amber);
                    buf.set_pixel(start_x + 6, start_y + 1, amber);
                    buf.set_pixel(start_x + 1, start_y + 6, amber);
                    buf.set_pixel(start_x + 6, start_y + 6, amber);
                    buf.set_pixel(start_x + 3, start_y + 0, yellow);
                    buf.set_pixel(start_x + 4, start_y + 0, yellow);
                    buf.set_pixel(start_x + 3, start_y + 7, yellow);
                    buf.set_pixel(start_x + 4, start_y + 7, yellow);
                }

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
            let anim = (tick % 2) as i32;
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

                // Cloud on lower half shifting slightly at 1fps
                buf.set_pixel(start_x + 2 + anim, start_y + 2, cloud_white);
                buf.set_pixel(start_x + 3 + anim, start_y + 2, cloud_white);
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
                // Sun rays pulse at top right
                if anim == 0 {
                    buf.set_pixel(start_x + 4, start_y + 0, amber);
                    buf.set_pixel(start_x + 6, start_y + 0, amber);
                    buf.set_pixel(start_x + 7, start_y + 1, amber);
                } else {
                    buf.set_pixel(start_x + 3, start_y + 0, yellow);
                    buf.set_pixel(start_x + 5, start_y + 0, yellow);
                    buf.set_pixel(start_x + 7, start_y + 0, amber);
                    buf.set_pixel(start_x + 7, start_y + 2, amber);
                }
                buf.set_pixel(start_x + 5, start_y + 1, yellow);
                buf.set_pixel(start_x + 6, start_y + 1, yellow);
                buf.set_pixel(start_x + 6, start_y + 2, yellow);

                // Cloud on lower half
                buf.set_pixel(start_x + 2 + anim, start_y + 2, cloud_white);
                buf.set_pixel(start_x + 3 + anim, start_y + 2, cloud_white);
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
            // Large fluffy cloud with subtle puff animation at 1fps
            let puff = (tick % 2) as i32;
            buf.set_pixel(start_x + 3 + puff, start_y + 1, cloud_white);
            buf.set_pixel(start_x + 4 + puff, start_y + 1, cloud_white);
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
            // Layered horizontal mist drifting at 1fps
            let drift = (tick % 2) as i32;
            for x in (1 + drift)..=(6 + drift).min(7) {
                buf.set_pixel(start_x + x, start_y + 1, mist);
                buf.set_pixel(start_x + x, start_y + 5, mist);
            }
            for x in (1 + (1 - drift))..=(6 + (1 - drift)).min(7) {
                buf.set_pixel(start_x + x, start_y + 3, mist);
            }
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 7, mist);
            }
        }

        WeatherCondition::Drizzle => {
            // Cloud + light cyan dots falling at 1fps
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            let step = (tick % 3) as i32;
            buf.set_pixel(start_x + 1, start_y + 5 + (step % 3), cyan);
            buf.set_pixel(start_x + 4, start_y + 5 + ((step + 1) % 3), cyan);
            buf.set_pixel(start_x + 6, start_y + 5 + ((step + 2) % 3), cyan);
            buf.set_pixel(start_x + 2, start_y + 5 + (step % 3), cyan);
        }

        WeatherCondition::Rain => {
            // Cloud + falling rain drops (1fps)
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_white);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            let step = (tick % 3) as i32;
            buf.set_pixel(start_x + 1, start_y + 4 + step, rain_blue);
            buf.set_pixel(start_x + 4, start_y + 4 + ((step + 1) % 3), rain_blue);
            buf.set_pixel(start_x + 6, start_y + 4 + ((step + 2) % 3), rain_blue);
            buf.set_pixel(start_x + 2, start_y + 5 + step.min(2), rain_dark);
        }

        WeatherCondition::HeavyRain => {
            // Darker storm cloud + dense rain cascading at 1fps
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_shadow);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_dark);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_dark);
            }
            let step = (tick % 2) as i32;
            for y in 4..=6 {
                buf.set_pixel(start_x + 1, start_y + y + step, rain_dark);
                buf.set_pixel(start_x + 4, start_y + y + (1 - step), cyan);
                buf.set_pixel(start_x + 6, start_y + y + step, rain_dark);
            }
        }

        WeatherCondition::Thunderstorm => {
            // Dark cloud + lightning bolt flashing at 1fps
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_shadow);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_dark);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_dark);
            }
            let strike = (tick % 2) == 1;
            if strike {
                buf.set_pixel(start_x + 4, start_y + 4, lightning);
                buf.set_pixel(start_x + 3, start_y + 5, lightning);
                buf.set_pixel(start_x + 4, start_y + 5, lightning);
                buf.set_pixel(start_x + 2, start_y + 6, lightning);
                buf.set_pixel(start_x + 3, start_y + 6, lightning);
                buf.set_pixel(start_x + 2, start_y + 7, lightning);
            } else {
                buf.set_pixel(start_x + 2, start_y + 5, rain_blue);
                buf.set_pixel(start_x + 5, start_y + 6, rain_blue);
            }
        }

        WeatherCondition::Snow => {
            // Cloud + snowflakes swaying at 1fps
            for x in 2..=5 {
                buf.set_pixel(start_x + x, start_y + 1, cloud_white);
            }
            for x in 1..=6 {
                buf.set_pixel(start_x + x, start_y + 2, cloud_shadow);
            }
            for x in 0..=7 {
                buf.set_pixel(start_x + x, start_y + 3, cloud_shadow);
            }
            let drift = (tick % 2) as i32;
            buf.set_pixel(start_x + 1 + drift, start_y + 5, snow_white);
            buf.set_pixel(start_x + 4 - drift, start_y + 6, cyan);
            buf.set_pixel(start_x + 6 + drift, start_y + 5, snow_white);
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

/// Helper: Draws a 3D volumetric cloud on a 32x32 canvas
fn draw_highres_cloud(buf: &mut MatrixBuffer, bx: i32, by: i32, base_x: i32, base_y: i32, is_dark: bool) {
    let highlight = if is_dark { Rgb888::new(140, 160, 185) } else { Rgb888::new(250, 252, 255) };
    let body = if is_dark { Rgb888::new(85, 105, 130) } else { Rgb888::new(210, 230, 248) };
    let shadow = if is_dark { Rgb888::new(50, 65, 85) } else { Rgb888::new(135, 160, 190) };
    let deep_shadow = if is_dark { Rgb888::new(35, 45, 60) } else { Rgb888::new(80, 105, 135) };

    let puffs = [
        (base_x + 6, base_y + 8, 5i32),
        (base_x + 13, base_y + 4, 7i32),
        (base_x + 20, base_y + 7, 5i32),
    ];

    for dy in -7..=11 {
        for dx in 0..=26 {
            let px = base_x + dx;
            let py = base_y + dy;

            let in_base = py >= base_y + 5 && py <= base_y + 11 && px >= base_x + 2 && px <= base_x + 24;
            let in_puff = puffs.iter().any(|&(cx, cy, r)| {
                let ddx = px - cx;
                let ddy = py - cy;
                ddx * ddx + ddy * ddy <= r * r
            });

            if in_base || in_puff {
                let color = if py <= base_y + 3 {
                    highlight
                } else if py <= base_y + 7 {
                    body
                } else if py <= base_y + 10 {
                    shadow
                } else {
                    deep_shadow
                };
                buf.set_pixel(bx + px, by + py, color);
            }
        }
    }
}

/// Renders a native 32x32 full-display-height high-resolution animated weather icon onto the matrix buffer:
/// - Clear Day: Rotating/pulsing solar disc with 8 radiating rays spanning full 32px height
/// - Clear Night: 32px Crescent moon with 4 animated twinkling stars
/// - Partly Cloudy: Pulsing sun with floating 3D volumetric cloud
/// - Overcast: Layered dual cloud with volumetric depth
/// - Rain/Drizzle: 3D cloud with animated falling rain streaks (spanning 14px drop)
/// - Heavy Rain: Storm cloud with dense animated cascade and splash particles at ground
/// - Thunderstorm: Storm cloud with animated rain and full-height live flashing lightning bolt
/// - Snow: Animated fluttering 6-point crystal snowflakes
/// - Fog: Multi-tier floating parallax mist banks across full height
pub fn draw_weather_icon_highres_animated(
    buf: &mut MatrixBuffer,
    start_x: i32,
    start_y: i32,
    cond: WeatherCondition,
    is_night: bool,
    tick: usize,
) {
    let yellow_core = Rgb888::new(255, 255, 180);
    let yellow_body = Rgb888::new(255, 220, 20);
    let amber_rim = Rgb888::new(255, 150, 0);
    let deep_orange = Rgb888::new(245, 100, 0);

    match cond {
        WeatherCondition::Clear => {
            if is_night {
                // 32x32 Crescent Moon with twinkling stars
                let moon_pale = Rgb888::new(255, 250, 195);
                let moon_gold = Rgb888::new(255, 215, 60);
                let moon_amber = Rgb888::new(225, 145, 20);

                let mcx = 12i32;
                let mcy = 16i32;
                let scx = 17i32;
                let scy = 13i32;

                for dy in -10..=10 {
                    for dx in -10..=10 {
                        let d1 = dx * dx + dy * dy;
                        let ddx = (mcx + dx) - scx;
                        let ddy = (mcy + dy) - scy;
                        let d2 = ddx * ddx + ddy * ddy;

                        if d1 <= 100 && d2 > 64 {
                            let px = start_x + mcx + dx;
                            let py = start_y + mcy + dy;
                            let col = if d1 <= 40 {
                                moon_pale
                            } else if d1 <= 75 {
                                moon_gold
                            } else {
                                moon_amber
                            };
                            buf.set_pixel(px, py, col);
                        }
                    }
                }

                // 4 Twinkling Stars
                let frame = tick % 2;
                let star_white = Rgb888::new(255, 255, 255);
                let star_cyan = Rgb888::new(140, 215, 255);
                let star_dim = Rgb888::new(70, 115, 160);

                // Star 1 at (25, 6)
                let s1_main = if frame == 0 { star_white } else { star_dim };
                buf.set_pixel(start_x + 25, start_y + 6, s1_main);
                if frame == 0 {
                    buf.set_pixel(start_x + 24, start_y + 6, star_cyan);
                    buf.set_pixel(start_x + 26, start_y + 6, star_cyan);
                    buf.set_pixel(start_x + 25, start_y + 5, star_cyan);
                    buf.set_pixel(start_x + 25, start_y + 7, star_cyan);
                }

                // Star 2 at (28, 16)
                let s2_main = if frame == 1 { star_white } else { star_dim };
                buf.set_pixel(start_x + 28, start_y + 16, s2_main);
                if frame == 1 {
                    buf.set_pixel(start_x + 27, start_y + 16, star_cyan);
                    buf.set_pixel(start_x + 29, start_y + 16, star_cyan);
                    buf.set_pixel(start_x + 28, start_y + 15, star_cyan);
                    buf.set_pixel(start_x + 28, start_y + 17, star_cyan);
                }

                // Star 3 at (23, 26)
                let s3_main = if frame == 0 { star_white } else { star_dim };
                buf.set_pixel(start_x + 23, start_y + 26, s3_main);

                // Star 4 at (7, 4)
                let s4_main = if frame == 1 { star_cyan } else { star_dim };
                buf.set_pixel(start_x + 7, start_y + 4, s4_main);
            } else {
                // 32x32 Animated Sun with pulsing radial rays (spans full 32px height)
                let cx = start_x + 16;
                let cy = start_y + 16;

                // Circular disc (radius 7)
                for dy in -7..=7 {
                    for dx in -7..=7 {
                        let d2 = dx * dx + dy * dy;
                        if d2 <= 50 {
                            let c = if d2 <= 16 {
                                yellow_core
                            } else if d2 <= 36 {
                                yellow_body
                            } else {
                                amber_rim
                            };
                            buf.set_pixel(cx + dx, cy + dy, c);
                        }
                    }
                }

                // 8 Animated radiating rays reaching out to radius 15
                let anim = tick % 2;
                let card_len = if anim == 0 { 7 } else { 5 };
                let diag_len = if anim == 0 { 5 } else { 7 };

                // North
                for i in 1..=card_len {
                    let c = if i <= 3 { amber_rim } else { deep_orange };
                    buf.set_pixel(cx, cy - 7 - i, c);
                    buf.set_pixel(cx + 1, cy - 7 - i, c);
                }
                // South
                for i in 1..=card_len {
                    let c = if i <= 3 { amber_rim } else { deep_orange };
                    buf.set_pixel(cx, cy + 7 + i, c);
                    buf.set_pixel(cx + 1, cy + 7 + i, c);
                }
                // West
                for i in 1..=card_len {
                    let c = if i <= 3 { amber_rim } else { deep_orange };
                    buf.set_pixel(cx - 7 - i, cy, c);
                    buf.set_pixel(cx - 7 - i, cy + 1, c);
                }
                // East
                for i in 1..=card_len {
                    let c = if i <= 3 { amber_rim } else { deep_orange };
                    buf.set_pixel(cx + 7 + i, cy, c);
                    buf.set_pixel(cx + 7 + i, cy + 1, c);
                }

                // Diagonals
                for i in 1..=diag_len {
                    let c = if i <= 3 { amber_rim } else { deep_orange };
                    buf.set_pixel(cx + 5 + i, cy + 5 + i, c);
                    buf.set_pixel(cx - 5 - i, cy + 5 + i, c);
                    buf.set_pixel(cx + 5 + i, cy - 5 - i, c);
                    buf.set_pixel(cx - 5 - i, cy - 5 - i, c);
                }
            }
        }

        WeatherCondition::PartlyCloudy => {
            // Sun peeking on top-left (centered at 8, 8)
            let scx = start_x + 8;
            let scy = start_y + 8;
            for dy in -5..=5 {
                for dx in -5..=5 {
                    let d2 = dx * dx + dy * dy;
                    if d2 <= 25 {
                        let c = if d2 <= 9 { yellow_core } else { yellow_body };
                        buf.set_pixel(scx + dx, scy + dy, c);
                    }
                }
            }
            // Sun rays top/left
            let anim = tick % 2;
            let r_len = if anim == 0 { 5 } else { 3 };
            for i in 1..=r_len {
                buf.set_pixel(scx, scy - 5 - i, deep_orange);
                buf.set_pixel(scx - 5 - i, scy, deep_orange);
                buf.set_pixel(scx - 4 - i, scy - 4 - i, deep_orange);
            }

            // Floating volumetric cloud on bottom-right
            let drift = (tick % 2) as i32;
            draw_highres_cloud(buf, start_x, start_y, 4 + drift, 14, false);
        }

        WeatherCondition::Overcast => {
            // Dual-layered overcast cloud filling 32px height
            let drift = (tick % 2) as i32;
            draw_highres_cloud(buf, start_x, start_y, 1, 7, true);
            draw_highres_cloud(buf, start_x, start_y, 3 + drift, 14, false);
        }

        WeatherCondition::Drizzle => {
            draw_highres_cloud(buf, start_x, start_y, 2, 4, false);
            // Light rain streaks falling from y: 17..30
            let step = (tick % 3) as i32;
            let cols = [6, 11, 16, 21, 26];
            let drizzle_cyan = Rgb888::new(0, 215, 255);
            for (k, &x_off) in cols.iter().enumerate() {
                let off = (k as i32 * 2) % 3;
                let drop_y = 17 + ((step + off) % 4) * 3;
                buf.set_pixel(start_x + x_off, start_y + drop_y, drizzle_cyan);
                buf.set_pixel(start_x + x_off, start_y + drop_y + 1, drizzle_cyan);
            }
        }

        WeatherCondition::Rain => {
            draw_highres_cloud(buf, start_x, start_y, 2, 4, true);
            let step = (tick % 3) as i32;
            let cols = [5, 10, 15, 20, 25];
            let rain_blue = Rgb888::new(0, 185, 255);
            for (k, &x_off) in cols.iter().enumerate() {
                let off = (k as i32 * 2) % 3;
                let drop_y = 17 + ((step + off) % 4) * 3;
                buf.draw_vline(start_x + x_off, start_y + drop_y, start_y + drop_y + 2, rain_blue);
            }
        }

        WeatherCondition::HeavyRain => {
            draw_highres_cloud(buf, start_x, start_y, 2, 3, true);
            let step = (tick % 3) as i32;
            let cols = [5, 9, 13, 17, 21, 26];
            let rain_dark = Rgb888::new(0, 130, 255);
            let rain_cyan = Rgb888::new(60, 230, 255);
            for (k, &x_off) in cols.iter().enumerate() {
                let off = (k as i32 * 2) % 3;
                let drop_y = 16 + ((step + off) % 4) * 3;
                buf.draw_vline(start_x + x_off, start_y + drop_y, start_y + drop_y + 3, rain_dark);
                buf.draw_vline(start_x + x_off + 1, start_y + drop_y + 1, start_y + drop_y + 3, rain_cyan);
            }
            // Splash droplets at the ground (y: 31)
            let splash = (tick % 2) as i32;
            buf.set_pixel(start_x + 7 + splash, start_y + 31, rain_cyan);
            buf.set_pixel(start_x + 18 - splash, start_y + 31, rain_cyan);
            buf.set_pixel(start_x + 25 + splash, start_y + 31, rain_cyan);
        }

        WeatherCondition::Thunderstorm => {
            // Dark storm cloud
            draw_highres_cloud(buf, start_x, start_y, 2, 3, true);

            // Falling rain on sides
            let step = (tick % 2) as i32;
            let cols = [4, 8, 22, 26];
            for (k, &x_off) in cols.iter().enumerate() {
                let drop_y = 17 + ((step + k as i32) % 3) * 4;
                buf.draw_vline(start_x + x_off, start_y + drop_y, start_y + drop_y + 3, Rgb888::new(0, 140, 255));
            }

            // Animated lightning strike spanning full height down to y: 31
            let strike = (tick % 4) == 1 || (tick % 4) == 2;
            if strike {
                let l_core = Rgb888::new(255, 255, 255);
                let l_glow = Rgb888::new(255, 240, 0);

                let bolt_pts = [
                    (16, 12), (14, 15), (17, 18), (13, 22), (16, 24), (11, 28), (13, 29), (12, 31)
                ];

                for i in 0..bolt_pts.len() - 1 {
                    let (x0, y0) = bolt_pts[i];
                    let (x1, y1) = bolt_pts[i + 1];
                    buf.draw_line(start_x + x0, start_y + y0, start_x + x1, start_y + y1, l_core);
                    buf.set_pixel(start_x + x0 + 1, start_y + y0, l_glow);
                    buf.set_pixel(start_x + x1 - 1, start_y + y1, l_glow);
                }
            }
        }

        WeatherCondition::Snow => {
            draw_highres_cloud(buf, start_x, start_y, 2, 4, false);
            let frame = (tick % 2) as i32;
            let snow_white = Rgb888::new(255, 255, 255);
            let snow_ice = Rgb888::new(170, 235, 255);

            // 4 Animated 3x3 crystalline snowflakes falling from y: 17 to y: 30
            let flakes = [
                (start_x + 6 + frame, start_y + 17 + frame * 3),
                (start_x + 13 - frame, start_y + 22 - frame * 3),
                (start_x + 20 + frame, start_y + 18 + frame * 2),
                (start_x + 26 - frame, start_y + 24 - frame * 2),
            ];

            for &(fx, fy) in &flakes {
                buf.set_pixel(fx, fy, snow_white);
                buf.set_pixel(fx - 1, fy, snow_ice);
                buf.set_pixel(fx + 1, fy, snow_ice);
                buf.set_pixel(fx, fy - 1, snow_ice);
                buf.set_pixel(fx, fy + 1, snow_ice);
            }
        }

        WeatherCondition::Fog => {
            let drift = (tick % 2) as i32;
            let mist_c = Rgb888::new(160, 190, 215);
            let mist_dim = Rgb888::new(100, 130, 160);

            // 5 Layered horizontal mist bands across full 32px height
            let bands = [
                (start_x + 3 + drift, start_y + 5, 23i32),
                (start_x + 5 - drift, start_y + 11, 20i32),
                (start_x + 2 + drift, start_y + 17, 24i32),
                (start_x + 4 - drift, start_y + 23, 21i32),
                (start_x + 3 + drift, start_y + 28, 22i32),
            ];

            for &(bx, by, bw) in &bands {
                buf.draw_hline(bx + 1, bx + bw - 2, by, mist_c);
                buf.draw_hline(bx, bx + bw - 1, by + 1, mist_dim);
            }
        }
    }
}

