use crc32fast::Hasher as Crc32Hasher;

pub const CMD_WRITE_PNG: u16 = 0x0002;
#[allow(dead_code)]
pub const CMD_WRITE_GIF: u16 = 0x0003;
pub const CMD_SET_DIY_MODE: u16 = 0x0104;
pub const CMD_SET_POWER: u16 = 0x0107;
#[allow(dead_code)]
pub const CMD_SET_CURRENT_TIME: u16 = 0x8001;
pub const CMD_SET_BRIGHTNESS: u16 = 0x8004;

pub const BUFFER_DIY_LIVE: u8 = 0x65;

/// Queries device info / sets time (CMD 0x8001)
/// Header layout: [Length LE: 8, CMD LE: 0x8001, hour, min, sec, lang: 0]
pub fn make_query_time_cmd(hour: u8, min: u8, sec: u8) -> [u8; 8] {
    [0x08, 0x00, 0x01, 0x80, hour, min, sec, 0x00]
}

/// Decodes the 1-byte LED_TYPE identifier returned by the iPixel controller (in response to CMD 0x8001)
/// into physical matrix resolution (width, height).
pub fn decode_led_type(byte: u8) -> Option<(usize, usize)> {
    match byte {
        128 => Some((64, 64)),  // 0x80 -> Type 0 (64x64)
        129 => Some((32, 32)),  // 0x81 -> Type 2 (32x32)
        130 => Some((32, 16)),  // 0x82 -> Type 4 (32x16)
        131 => Some((64, 16)),  // 0x83 -> Type 3 (64x16)
        132 => Some((96, 16)),  // 0x84 -> Type 1 (96x16)
        133 => Some((64, 20)),  // 0x85 -> Type 5 (64x20)
        134 => Some((128, 32)), // 0x86 -> Type 6 (128x32)
        135 => Some((144, 16)), // 0x87 -> Type 7 (144x16)
        136 => Some((192, 16)), // 0x88 -> Type 8 (192x16)
        137 => Some((48, 24)),  // 0x89 -> Type 9 (48x24)
        138 => Some((64, 32)),  // 0x8A -> Type 10 (64x32)
        139 => Some((96, 32)),  // 0x8B -> Type 11 (96x32)
        140 => Some((128, 32)), // 0x8C -> Type 12 (128x32)
        141 => Some((96, 32)),  // 0x8D -> Type 13 (96x32)
        142 => Some((160, 32)), // 0x8E -> Type 14 (160x32)
        143 => Some((192, 32)), // 0x8F -> Type 15 (192x32)
        144 => Some((256, 32)), // 0x90 -> Type 16 (256x32)
        145 => Some((320, 32)), // 0x91 -> Type 17 (320x32)
        146 => Some((384, 32)), // 0x92 -> Type 18 (384x32)
        147 => Some((448, 32)), // 0x93 -> Type 19 (448x32)
        // Also support zero-based indexes directly
        0 => Some((64, 64)),
        1 => Some((96, 16)),
        2 => Some((32, 32)),
        3 => Some((64, 16)),
        4 => Some((32, 16)),
        5 => Some((64, 20)),
        6 => Some((128, 32)),
        7 => Some((144, 16)),
        8 => Some((192, 16)),
        9 => Some((48, 24)),
        10 => Some((64, 32)),
        11 => Some((96, 32)),
        _ => None,
    }
}

/// Wraps data into the standard iPixel packet structure:
/// [LEN (2 bytes LE)][CMD (2 bytes LE)][PAYLOAD...]
/// where LEN = 2 (LEN) + 2 (CMD) + payload.len()
pub fn make_payload(cmd: u16, data: &[u8]) -> Vec<u8> {
    let total_len = (2 + 2 + data.len()) as u16;
    let mut packet = Vec::with_capacity(total_len as usize);
    packet.extend_from_slice(&total_len.to_le_bytes());
    packet.extend_from_slice(&cmd.to_le_bytes());
    packet.extend_from_slice(data);
    packet
}

/// Turn display ON (true) or OFF (false)
pub fn make_power_cmd(on: bool) -> Vec<u8> {
    make_payload(CMD_SET_POWER, &[if on { 0x01 } else { 0x00 }])
}

/// Set display brightness (0 to 100)
pub fn make_brightness_cmd(brightness: u8) -> Vec<u8> {
    let val = brightness.min(100);
    make_payload(CMD_SET_BRIGHTNESS, &[val])
}

/// Switch DIY mode on or off (required for live streaming frames)
pub fn make_diy_mode_cmd(enable: bool) -> Vec<u8> {
    make_payload(CMD_SET_DIY_MODE, &[if enable { 0x01 } else { 0x00 }])
}

/// Wraps raw PNG file bytes into the iPixel PNG write command (0x0002)
/// Layout:
/// - 0x00 (1 byte)
/// - PNG Size (4 bytes LE)
/// - PNG CRC32 (4 bytes LE)
/// - 0x00 (1 byte)
/// - Buffer slot (1 byte: 0x65 for DIY live buffer, 0x01..0x64 for PRG)
/// - Raw PNG bytes
pub fn make_write_png_packet(png_bytes: &[u8], buffer_slot: u8) -> Vec<u8> {
    let mut hasher = Crc32Hasher::new();
    hasher.update(png_bytes);
    let crc = hasher.finalize();

    let mut payload = Vec::with_capacity(1 + 4 + 4 + 1 + 1 + png_bytes.len());
    payload.push(0x00);
    payload.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
    payload.extend_from_slice(&crc.to_le_bytes());
    payload.push(0x00);
    payload.push(buffer_slot);
    payload.extend_from_slice(png_bytes);

    make_payload(CMD_WRITE_PNG, &payload)
}

/// Helper to write a PNG chunk with CRC32
#[allow(dead_code)]
fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);

    let mut hasher = Crc32Hasher::new();
    hasher.update(tag);
    hasher.update(data);
    let crc = hasher.finalize();
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Fast, compliant PNG encoder for 24-bit RGB frames.
/// Uses fdeflate for raw DEFLATE compression, wrapped in a proper zlib envelope
/// (CMF/FLG header + Adler-32 checksum) as required by the PNG specification.
fn paeth_predictor(a: i16, b: i16, c: i16) -> u8 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Applies adaptive PNG scanline filtering (None, Sub, Up, Paeth) selecting the filter
/// that maximizes runs of zeros for optimal DEFLATE / fdeflate compression.
/// Uses stack-allocated row buffers for widths up to 128px (zero temporary row heap allocations)
/// and short-circuits when a scanline achieves 100% zero bytes.
fn apply_adaptive_png_filter(pixels: &[u8], is_rgba: bool, width: usize, height: usize) -> Vec<u8> {
    const BPP: usize = 4;
    const STACK_ROW_CAP: usize = 512; // 128px * 4 BPP
    let row_len = width * BPP;
    let mut out = Vec::with_capacity(height * (1 + row_len));

    let mut stack_prev = [0u8; STACK_ROW_CAP];
    let mut stack_curr = [0u8; STACK_ROW_CAP];
    let mut stack_cand = [0u8; STACK_ROW_CAP];
    let mut stack_best = [0u8; STACK_ROW_CAP];

    let mut heap_bufs = if row_len > STACK_ROW_CAP {
        vec![0u8; row_len * 4]
    } else {
        Vec::new()
    };

    let (prev_row, curr_row, candidate, best_filtered): (
        &mut [u8],
        &mut [u8],
        &mut [u8],
        &mut [u8],
    ) = if row_len <= STACK_ROW_CAP {
        (
            &mut stack_prev[..row_len],
            &mut stack_curr[..row_len],
            &mut stack_cand[..row_len],
            &mut stack_best[..row_len],
        )
    } else {
        let (a, rest) = heap_bufs.split_at_mut(row_len);
        let (b, rest) = rest.split_at_mut(row_len);
        let (c, d) = rest.split_at_mut(row_len);
        (a, b, c, d)
    };

    for y in 0..height {
        if is_rgba {
            let start = y * row_len;
            curr_row.copy_from_slice(&pixels[start..start + row_len]);
        } else {
            let row_rgb_start = y * width * 3;
            for x in 0..width {
                let px_idx = row_rgb_start + x * 3;
                let out_idx = x * 4;
                curr_row[out_idx] = pixels[px_idx];
                curr_row[out_idx + 1] = pixels[px_idx + 1];
                curr_row[out_idx + 2] = pixels[px_idx + 2];
                curr_row[out_idx + 3] = 0xFF;
            }
        }

        let mut best_filter = 0u8;
        let mut best_score = -1i32;

        for f in [0u8, 1, 2, 4] {
            let mut zeros = 0i32;
            for x in 0..row_len {
                let a = if x >= BPP { curr_row[x - BPP] } else { 0 };
                let b = if y > 0 { prev_row[x] } else { 0 };
                let c = if y > 0 && x >= BPP {
                    prev_row[x - BPP]
                } else {
                    0
                };

                let val = match f {
                    0 => curr_row[x],
                    1 => curr_row[x].wrapping_sub(a),
                    2 => curr_row[x].wrapping_sub(b),
                    4 => curr_row[x].wrapping_sub(paeth_predictor(a as i16, b as i16, c as i16)),
                    _ => unreachable!(),
                };
                if val == 0 {
                    zeros += 1;
                }
                candidate[x] = val;
            }
            if zeros > best_score {
                best_score = zeros;
                best_filter = f;
                best_filtered.copy_from_slice(candidate);
                if zeros == row_len as i32 {
                    break;
                }
            }
        }

        out.push(best_filter);
        out.extend_from_slice(best_filtered);

        prev_row.copy_from_slice(curr_row);
    }
    out
}

/// Fast, compliant PNG encoder for 24-bit RGB frames.
/// Uses streaming row filtering and fdeflate to produce ultra-compact payloads (~200-400 bytes)
/// without large temporary frame buffer allocations.
pub fn encode_rgb_to_png(pixels: &[u8], width: usize, height: usize) -> anyhow::Result<Vec<u8>> {
    let rgb_len = width * height * 3;
    let rgba_len = width * height * 4;
    let is_rgba = if pixels.len() == rgba_len {
        true
    } else if pixels.len() == rgb_len {
        false
    } else {
        anyhow::bail!(
            "Invalid frame length: got {}, expected {} (RGB) or {} (RGBA)",
            pixels.len(),
            rgb_len,
            rgba_len
        );
    };

    let filtered = apply_adaptive_png_filter(pixels, is_rgba, width, height);

    // PNG signature
    let mut png = Vec::with_capacity(512);
    png.extend_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

    // IHDR Chunk
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.push(8); // Bit depth: 8
    ihdr.push(6); // Color type: 6 (Truecolor RGBA with alpha channel)
    ihdr.push(0); // Compression method: 0 (Deflate)
    ihdr.push(0); // Filter method: 0 (Standard)
    ihdr.push(0); // Interlace method: 0 (None)
    write_png_chunk(&mut png, b"IHDR", &ihdr);

    // IDAT Chunk: fdeflate produces an RFC 1950 compliant zlib stream
    let zlib_data = fdeflate::compress_to_vec(&filtered);
    write_png_chunk(&mut png, b"IDAT", &zlib_data);

    // IEND Chunk
    write_png_chunk(&mut png, b"IEND", &[]);

    Ok(png)
}

#[allow(dead_code)]
pub const CMD_CAMERA_STREAM: u16 = 0x0000;

/// Creates a live real-time camera/display streaming packet (CMD 0x0000)
/// Matches go-ipxl's Payload(TYPE_CAMERA, ...) format exactly:
/// Header layout (9 bytes):
/// - Length (2 bytes LE): 9 + rgb_len
/// - CMD (2 bytes LE): 0x0000 (TYPE_CAMERA)
/// - Option (1 byte): 0x00
/// - Frame Length (4 bytes LE): DEFAULT_LED_FRAME_SIZE = 1024
/// Followed by raw RGB24 pixel bytes: [R, G, B, R, G, B, ...]
/// No CRC is included (shouldCrc returns false for TYPE_CAMERA)
pub fn make_camera_frame_packet(rgb: &[u8]) -> Vec<u8> {
    let total_len = (9 + rgb.len()) as u16;
    let mut packet = Vec::with_capacity(total_len as usize);
    packet.extend_from_slice(&total_len.to_le_bytes()); // Length LE
    packet.extend_from_slice(&CMD_CAMERA_STREAM.to_le_bytes()); // CMD 0x0000 LE
    packet.push(0x00); // Option: 0
    packet.extend_from_slice(&(1024u32).to_le_bytes()); // Frame length: 1024 LE
    packet.extend_from_slice(rgb); // Raw RGB24 bytes
    packet
}

/// Encodes raw RGB24 pixels to a standard 32-bit RGBA PNG and wraps into the iPixel live frame BLE packet (buffer 0x65)
pub fn make_live_frame_packet(rgb: &[u8], width: usize, height: usize) -> anyhow::Result<Vec<u8>> {
    let png = encode_rgb_to_png(rgb, width, height)?;
    Ok(make_write_png_packet(&png, BUFFER_DIY_LIVE))
}

/// Test pattern generation helpers
pub mod patterns {

    /// Generates a smooth animated rainbow gradient
    pub fn rainbow_gradient(width: usize, height: usize, step: usize) -> Vec<u8> {
        let mut buf = vec![0u8; width * height * 3];
        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) * 3;
                let hue = ((x * 256 / width + step * 4) % 256) as u8;
                let (r, g, b) = hsv_to_rgb(hue, 255, 200);
                buf[idx] = r;
                buf[idx + 1] = g;
                buf[idx + 2] = b;
            }
        }
        buf
    }

    /// Solid color pattern
    pub fn solid_color(width: usize, height: usize, r: u8, g: u8, b: u8) -> Vec<u8> {
        let mut buf = vec![0u8; width * height * 3];
        for i in 0..(width * height) {
            buf[i * 3] = r;
            buf[i * 3 + 1] = g;
            buf[i * 3 + 2] = b;
        }
        buf
    }

    /// Checkerboard pattern
    pub fn checkerboard(width: usize, height: usize, step: usize) -> Vec<u8> {
        let mut buf = vec![0u8; width * height * 3];
        let tile = 8;
        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) * 3;
                let is_white = ((x / tile) + (y / tile) + (step / 10)) % 2 == 0;
                if is_white {
                    buf[idx] = 0;
                    buf[idx + 1] = 180;
                    buf[idx + 2] = 255;
                } else {
                    buf[idx] = 255;
                    buf[idx + 1] = 40;
                    buf[idx + 2] = 120;
                }
            }
        }
        buf
    }

    fn hsv_to_rgb(h: u8, s: u8, v: u8) -> (u8, u8, u8) {
        if s == 0 {
            return (v, v, v);
        }
        let region = h / 43;
        let remainder = (h - (region * 43)) * 6;

        let p = ((v as u16 * (255 - s as u16)) >> 8) as u8;
        let q = ((v as u16 * (255 - ((s as u16 * remainder as u16) >> 8))) >> 8) as u8;
        let t = ((v as u16 * (255 - ((s as u16 * (255 - remainder as u16)) >> 8))) >> 8) as u8;

        match region {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        }
    }
}
