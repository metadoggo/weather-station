use embedded_graphics::pixelcolor::Rgb888;
use super::buffer::MatrixBuffer;
use super::font::{draw_text, draw_text_centered};

pub fn render_setup_screen(
    buf: &mut MatrixBuffer,
    ap_ssid: &str,
    ap_pass: &str,
    ap_ip: &str,
    second_counter: u32,
) {
    buf.clear();

    let amber = Rgb888::new(255, 180, 0);
    let white = Rgb888::new(255, 255, 255);
    let cyan = Rgb888::new(0, 220, 255);
    let green = Rgb888::new(50, 255, 120);

    if buf.height >= 32 {
        // 96x32 Matrix layout: 4 clear lines
        draw_text_centered(buf, "WIFI SETUP", (buf.width as i32) / 2, 2, amber);
        draw_text(buf, &format!("AP: {}", ap_ssid), 3, 10, white);
        draw_text(buf, &format!("PW: {}", ap_pass), 3, 18, cyan);
        draw_text(buf, &format!("IP: {}", ap_ip), 3, 26, green);
    } else {
        // 64x20 (Supermini) Matrix layout: alternate slides every 4 seconds
        // (`second_counter` ticks every 500ms, so 8 ticks = 4s)
        let slide = (second_counter / 8) % 2;
        let center_x = (buf.width as i32) / 2;

        if slide == 0 {
            draw_text_centered(buf, "WIFI SETUP", center_x, 2, amber);
            draw_text_centered(buf, ap_ssid, center_x, 11, white);
        } else {
            draw_text_centered(buf, &format!("PW: {}", ap_pass), center_x, 2, cyan);
            draw_text_centered(buf, ap_ip, center_x, 11, green);
        }
    }
}
