use embedded_graphics::pixelcolor::Rgb888;
use super::buffer::MatrixBuffer;

/// 3x5 micro bitmap font. Each character has 5 rows, where each row is 3 bits wide (bits 2, 1, 0).
fn glyph_bits(c: char) -> Option<[u8; 5]> {
    let uc = c.to_ascii_uppercase();
    let rows = match uc {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'N' => [0b110, 0b101, 0b101, 0b101, 0b101],
        'O' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b101, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        '%' => [0b101, 0b001, 0b010, 0b100, 0b101],
        '°' => [0b110, 0b110, 0b000, 0b000, 0b000], // Degree symbol
        ' ' => [0b000, 0b000, 0b000, 0b000, 0b000],
        _ => return None,
    };
    Some(rows)
}

pub fn char_width(c: char) -> i32 {
    if c == ' ' {
        2
    } else if c == ':' || c == '.' || c == ',' {
        2
    } else if c == '°' {
        3
    } else {
        3
    }
}

pub fn draw_char_scaled(
    buf: &mut MatrixBuffer,
    c: char,
    x: i32,
    y: i32,
    color: Rgb888,
    scale: i32,
) -> i32 {
    if let Some(rows) = glyph_bits(c) {
        let cw = char_width(c);
        for row in 0..5 {
            let row_bits = rows[row as usize];
            for col in 0..cw {
                // Bits are ordered from left (2) to right (0) for 3px width
                let shift = if cw == 2 {
                    if col == 0 { 1 } else { 0 }
                } else {
                    2 - col
                };
                if (row_bits & (1 << shift)) != 0 {
                    if scale <= 1 {
                        buf.set_pixel(x + col, y + row, color);
                    } else {
                        buf.fill_rect(x + col * scale, y + row * scale, scale, scale, color);
                    }
                }
            }
        }
        cw * scale
    } else {
        char_width(' ') * scale
    }
}

pub fn text_width_scaled(s: &str, scale: i32) -> i32 {
    let mut w = 0;
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        w += char_width(c) * scale;
        if i < chars.len() - 1 {
            w += 1; // 1px inter-character spacing
        }
    }
    w
}

pub fn draw_text_scaled(
    buf: &mut MatrixBuffer,
    s: &str,
    start_x: i32,
    y: i32,
    color: Rgb888,
    scale: i32,
) -> i32 {
    let mut cur_x = start_x;
    let char_count = s.chars().count();
    for (i, c) in s.chars().enumerate() {
        let cw = draw_char_scaled(buf, c, cur_x, y, color, scale);
        cur_x += cw;
        if i < char_count - 1 {
            cur_x += 1; // 1px inter-character spacing
        }
    }
    cur_x - start_x
}

pub fn draw_text_centered_scaled(
    buf: &mut MatrixBuffer,
    s: &str,
    center_x: i32,
    y: i32,
    color: Rgb888,
    scale: i32,
) {
    let w = text_width_scaled(s, scale);
    let start_x = center_x - (w / 2);
    draw_text_scaled(buf, s, start_x, y, color, scale);
}

// =============================================================================
// 1X CONVENIENCE FUNCTIONS (Backwards-compatible)
// =============================================================================

#[inline]
pub fn draw_char(buf: &mut MatrixBuffer, c: char, x: i32, y: i32, color: Rgb888) -> i32 {
    draw_char_scaled(buf, c, x, y, color, 1)
}

#[inline]
pub fn text_width(s: &str) -> i32 {
    text_width_scaled(s, 1)
}

#[inline]
pub fn draw_text(buf: &mut MatrixBuffer, s: &str, start_x: i32, y: i32, color: Rgb888) -> i32 {
    draw_text_scaled(buf, s, start_x, y, color, 1)
}

#[inline]
pub fn draw_text_centered(buf: &mut MatrixBuffer, s: &str, center_x: i32, y: i32, color: Rgb888) {
    draw_text_centered_scaled(buf, s, center_x, y, color, 1);
}

// =============================================================================
// 2X DOUBLED FONT FUNCTIONS (10px high for 20px displays)
// =============================================================================

#[inline]
pub fn text_width_2x(s: &str) -> i32 {
    text_width_scaled(s, 2)
}

#[inline]
pub fn draw_text_2x(buf: &mut MatrixBuffer, s: &str, start_x: i32, y: i32, color: Rgb888) -> i32 {
    draw_text_scaled(buf, s, start_x, y, color, 2)
}

#[inline]
pub fn draw_text_centered_2x(buf: &mut MatrixBuffer, s: &str, center_x: i32, y: i32, color: Rgb888) {
    draw_text_centered_scaled(buf, s, center_x, y, color, 2);
}
