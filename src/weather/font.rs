use embedded_graphics::pixelcolor::Rgb888;
use super::buffer::MatrixBuffer;

/// Arial Neo-Grotesque sans-serif bitmap font. Clean, unadorned glyphs without slab serifs.
fn glyph_bits(c: char) -> Option<[u8; 5]> {
    let uc = c.to_ascii_uppercase();
    let rows = match uc {
        '0' => [0b010, 0b101, 0b101, 0b101, 0b010], // Arial oval
        '1' => [0b010, 0b110, 0b010, 0b010, 0b010], // Arial sans-serif: angled spur, clean vertical stem (no slab foot)
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111], // Arial arch and flat base
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110], // Arial rounded lobes
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001], // Arial open top, crossbar, stem
        '5' => [0b111, 0b100, 0b110, 0b001, 0b110], // Arial top bar, vertical drop, bottom loop
        '6' => [0b010, 0b100, 0b110, 0b101, 0b010], // Arial top curve, closed bowl
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010], // Arial flat top, clean drop
        '8' => [0b010, 0b101, 0b010, 0b101, 0b010], // Arial balanced figure-8
        '9' => [0b010, 0b101, 0b011, 0b001, 0b010], // Arial upper bowl, curved tail
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b001, 0b001, 0b001, 0b001, 0b001], // Arial pure vertical stroke (width 1, no serifs)
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010], // Arial clean sans-serif (no top serif)
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'N' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'O' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b001],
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
        '°' => [0b010, 0b101, 0b010, 0b000, 0b000], // Circular degree ring
        ' ' => [0b000, 0b000, 0b000, 0b000, 0b000],
        _ => return None,
    };
    Some(rows)
}

pub fn char_width(c: char) -> i32 {
    let uc = c.to_ascii_uppercase();
    if uc == ' ' {
        2
    } else if uc == ':' || uc == '.' || uc == ',' {
        2
    } else if uc == 'I' {
        1
    } else if uc == '°' {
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
                let shift = if cw == 1 {
                    0
                } else if cw == 2 {
                    if col == 0 { 1 } else { 0 }
                } else {
                    2 - col
                };
                if (row_bits & (1 << shift)) != 0 {
                    if scale == 1 {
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
// 1X CONVENIENCE FUNCTIONS (Standard 1x Scale)
// =============================================================================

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
// HIGH-RESOLUTION ARIAL 9PX FONT (For smooth, non-blocky Day/Date & Time)
// =============================================================================

/// Native 9-pixel high proportional Arial neo-grotesque sans-serif bitmap glyphs.
/// Hand-crafted with 1-pixel strokes and smooth curves on ovals and diagonals
/// to completely eliminate blocky doubled pixels on LED matrices.
fn glyph_bits_arial_9px(c: char) -> Option<(i32, [u8; 9])> {
    let uc = c.to_ascii_uppercase();
    let (width, rows) = match uc {
        // Digits: 5px wide (except 1: 4px)
        '0' => (5, [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        '1' => (4, [0b0010, 0b0110, 0b1010, 0b0010, 0b0010, 0b0010, 0b0010, 0b0010, 0b0010]),
        '2' => (5, [0b01110, 0b10001, 0b00001, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111]),
        '3' => (5, [0b01110, 0b10001, 0b00001, 0b00010, 0b01110, 0b00001, 0b00001, 0b10001, 0b01110]),
        '4' => (5, [0b00010, 0b00110, 0b01010, 0b10010, 0b10010, 0b11111, 0b00010, 0b00010, 0b00010]),
        '5' => (5, [0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b00001, 0b10001, 0b01110]),
        '6' => (5, [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        '7' => (5, [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b01000, 0b01000, 0b01000]),
        '8' => (5, [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        '9' => (5, [0b01110, 0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b00010, 0b01100]),

        // Uppercase Letters: 5px wide (I: 1px, J: 4px, L: 4px)
        'A' => (5, [0b01110, 0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0b10001]),
        'B' => (5, [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
        'C' => (5, [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111]),
        'D' => (5, [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
        'E' => (5, [0b11111, 0b10000, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b11111]),
        'F' => (5, [0b11111, 0b10000, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b10000]),
        'G' => (5, [0b01111, 0b10000, 0b10000, 0b10000, 0b10111, 0b10001, 0b10001, 0b10001, 0b01111]),
        'H' => (5, [0b10001, 0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0b10001]),
        'I' => (1, [0b1, 0b1, 0b1, 0b1, 0b1, 0b1, 0b1, 0b1, 0b1]),
        'J' => (4, [0b0001, 0b0001, 0b0001, 0b0001, 0b0001, 0b0001, 0b1001, 0b1001, 0b0110]),
        'K' => (5, [0b10001, 0b10010, 0b10100, 0b11000, 0b11000, 0b10100, 0b10010, 0b10001, 0b10001]),
        'L' => (4, [0b1000, 0b1000, 0b1000, 0b1000, 0b1000, 0b1000, 0b1000, 0b1000, 0b1111]),
        'M' => (5, [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001]),
        'N' => (5, [0b10001, 0b11001, 0b11001, 0b10101, 0b10101, 0b10011, 0b10011, 0b10001, 0b10001]),
        'O' => (5, [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        'P' => (5, [0b11110, 0b10001, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000, 0b10000]),
        'Q' => (5, [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10101, 0b01110, 0b00011]),
        'R' => (5, [0b11110, 0b10001, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001, 0b10001]),
        'S' => (5, [0b01110, 0b10001, 0b10000, 0b01110, 0b00001, 0b00001, 0b00001, 0b10001, 0b01110]),
        'T' => (5, [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
        'U' => (5, [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        'V' => (5, [0b10001, 0b10001, 0b10001, 0b01010, 0b01010, 0b01010, 0b00100, 0b00100, 0b00100]),
        'W' => (5, [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b01110, 0b00100]),
        'X' => (5, [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b01010, 0b10001, 0b10001]),
        'Y' => (5, [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
        'Z' => (5, [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000, 0b11111]),

        // Punctuation & Symbols
        ':' => (4, [0b0000, 0b0000, 0b0110, 0b0110, 0b0000, 0b0110, 0b0110, 0b0000, 0b0000]),
        '-' => (4, [0b0000, 0b0000, 0b0000, 0b0000, 0b1111, 0b0000, 0b0000, 0b0000, 0b0000]),
        '.' => (2, [0b00, 0b00, 0b00, 0b00, 0b00, 0b00, 0b00, 0b11, 0b11]),
        '/' => (4, [0b0001, 0b0001, 0b0010, 0b0010, 0b0100, 0b0100, 0b1000, 0b1000, 0b1000]),
        '%' => (5, [0b11001, 0b11010, 0b00100, 0b01000, 0b10011, 0b00110, 0b00000, 0b00000, 0b00000]),
        '°' => (4, [0b0110, 0b1001, 0b1001, 0b0110, 0b0000, 0b0000, 0b0000, 0b0000, 0b0000]),
        ' ' => (4, [0, 0, 0, 0, 0, 0, 0, 0, 0]),
        _ => return None,
    };
    Some((width, rows))
}

pub fn char_width_2x(c: char) -> i32 {
    if c == ' ' {
        4
    } else if let Some((w, _)) = glyph_bits_arial_9px(c) {
        w
    } else {
        char_width(c) * 2
    }
}

pub fn draw_char_2x(buf: &mut MatrixBuffer, c: char, x: i32, y: i32, color: Rgb888) -> i32 {
    if let Some((width, rows)) = glyph_bits_arial_9px(c) {
        for row in 0..9 {
            let row_bits = rows[row as usize];
            for col in 0..width {
                let shift = (width - 1) - col;
                if (row_bits & (1 << shift)) != 0 {
                    buf.set_pixel(x + col, y + row, color);
                }
            }
        }
        width
    } else {
        // Fallback to scaled 1x glyph if unknown character
        draw_char_scaled(buf, c, x, y, color, 2)
    }
}

pub fn text_width_2x(s: &str) -> i32 {
    let mut w = 0;
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        w += char_width_2x(c);
        if i < chars.len() - 1 {
            w += 1; // 1px inter-character spacing
        }
    }
    w
}

pub fn draw_text_2x(buf: &mut MatrixBuffer, s: &str, start_x: i32, y: i32, color: Rgb888) -> i32 {
    let mut cur_x = start_x;
    let char_count = s.chars().count();
    for (i, c) in s.chars().enumerate() {
        let cw = draw_char_2x(buf, c, cur_x, y, color);
        cur_x += cw;
        if i < char_count - 1 {
            cur_x += 1; // 1px inter-character spacing
        }
    }
    cur_x - start_x
}

pub fn draw_text_centered_2x(buf: &mut MatrixBuffer, s: &str, center_x: i32, y: i32, color: Rgb888) {
    let w = text_width_2x(s);
    let start_x = center_x - (w / 2);
    draw_text_2x(buf, s, start_x, y, color);
}
