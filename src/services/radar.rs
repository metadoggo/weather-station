use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{self, AnyIOPin};
use esp_idf_hal::uart::config::Config as UartConfig;
use esp_idf_hal::uart::UartDriver;
use esp_idf_hal::units::Hertz;
use log::*;

use crate::config::{
    RADAR_GATE0_MIN_ENERGY, RADAR_GATE1_MIN_ENERGY, RADAR_GATE_WIDTH_CM, RADAR_MAX_DISTANCE_CM,
    RADAR_MAX_GATE, RADAR_MIN_DISTANCE_CM, RADAR_MIN_ENERGY,
};

pub const REPORT_HEADER: [u8; 4] = [0xF4, 0xF3, 0xF2, 0xF1];
pub const REPORT_FOOTER: [u8; 4] = [0xF8, 0xF7, 0xF6, 0xF5];
pub const CMD_HEADER: [u8; 4] = [0xFD, 0xFC, 0xFB, 0xFA];
pub const CMD_FOOTER: [u8; 4] = [0x04, 0x03, 0x02, 0x01];

// Commands to configure LD2420 into binary energy reporting mode
pub const CMD_ENABLE_CONF: [u8; 14] = [
    0xFD, 0xFC, 0xFB, 0xFA, 0x04, 0x00, 0xFF, 0x00, 0x02, 0x00, 0x04, 0x03, 0x02, 0x01,
];
pub const CMD_SET_ENERGY_MODE: [u8; 18] = [
    0xFD, 0xFC, 0xFB, 0xFA, 0x08, 0x00, 0x12, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x03,
    0x02, 0x01,
];
pub const CMD_DISABLE_CONF: [u8; 12] = [
    0xFD, 0xFC, 0xFB, 0xFA, 0x02, 0x00, 0xFE, 0x00, 0x04, 0x03, 0x02, 0x01,
];
/// Software restart / reboot module (0x0068) to recover from wedged DSP state after ESP32 soft-reboot
pub const CMD_RESTART: [u8; 12] = [
    0xFD, 0xFC, 0xFB, 0xFA, 0x02, 0x00, 0x68, 0x00, 0x04, 0x03, 0x02, 0x01,
];
/// Configures hardware gate limits for a 5m room:
/// Min Gate = 1 (~75cm, rejects antenna crosstalk), Max Gate = 6 (~525cm, 5m room boundary), Timeout = 15s
pub const CMD_SET_GATE_LIMITS_5M: [u8; 30] = [
    0xFD, 0xFC, 0xFB, 0xFA, 0x14, 0x00, 0x07,
    0x00, // Header (4) + Len 20 (2) + Cmd 0x0007 (2)
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, // Reg 0 (Min Gate): 1 (~75cm)
    0x01, 0x00, 0x06, 0x00, 0x00, 0x00, // Reg 1 (Max Gate): 6 (~525cm, 5m room limit)
    0x04, 0x00, 0x0F, 0x00, 0x00, 0x00, // Reg 4 (Timeout): 15 seconds
    0x04, 0x03, 0x02, 0x01, // Footer (4)
];

/// Sends a single LD2420 command and reads its ACK frame (up to 500ms) so commands are paced
/// properly and any error status codes are surfaced in logs instead of polluting the stream buffer.
/// DISABLE_CONF in particular can take >150ms because the module persists settings to flash.
fn send_cmd_and_read_ack(uart: &UartDriver<'_>, label: &str, cmd: &[u8]) -> Option<u16> {
    let _ = uart.write(cmd);
    let mut buf = [0u8; 128];
    let mut len = 0usize;
    let deadline = Instant::now() + Duration::from_millis(500);

    while Instant::now() < deadline {
        if len == buf.len() {
            // Drop stale stream bytes but keep a tail in case a header straddles the boundary
            buf.copy_within(len - 16..len, 0);
            len = 16;
        }
        let mut tmp = [0u8; 32];
        // `read` timeout is in FreeRTOS ticks (100Hz => 2 ticks = 20ms)
        match uart.read(&mut tmp, 2) {
            Ok(n) if n > 0 => {
                let copy_len = n.min(buf.len() - len);
                buf[len..len + copy_len].copy_from_slice(&tmp[..copy_len]);
                len += copy_len;

                if let Some(hpos) = buf[..len].windows(4).position(|w| w == CMD_HEADER) {
                    if len >= hpos + 6 {
                        let plen = u16::from_le_bytes([buf[hpos + 4], buf[hpos + 5]]) as usize;
                        let frame_end = hpos + 6 + plen + 4;
                        if plen >= 4
                            && frame_end <= len
                            && &buf[hpos + 6 + plen..frame_end] == CMD_FOOTER
                        {
                            let ack_cmd = u16::from_le_bytes([buf[hpos + 6], buf[hpos + 7]]);
                            let status = u16::from_le_bytes([buf[hpos + 8], buf[hpos + 9]]);
                            if status == 0 {
                                info!("📡 [LD2420 CMD] {} ACK OK (cmd=0x{:04x})", label, ack_cmd);
                            } else {
                                warn!(
                                    "⚠️ [LD2420 CMD] {} ACK ERROR (cmd=0x{:04x}, status=0x{:04x})",
                                    label, ack_cmd, status
                                );
                            }
                            return Some(status);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    warn!(
        "⚠️ [LD2420 CMD] {} timed out waiting for ACK ({} raw bytes)",
        label, len
    );
    None
}

/// Applies energy-mode + gate-limit configuration. Returns true only if every command was ACKed OK.
fn send_ld2420_config(uart: &UartDriver<'_>) -> bool {
    let _ = uart.clear_rx();
    let steps: [(&str, &[u8]); 4] = [
        ("ENABLE_CONF", &CMD_ENABLE_CONF),
        ("SET_ENERGY_MODE", &CMD_SET_ENERGY_MODE),
        ("SET_GATE_LIMITS_5M", &CMD_SET_GATE_LIMITS_5M),
        ("DISABLE_CONF", &CMD_DISABLE_CONF),
    ];
    let mut ok = true;
    for (label, cmd) in steps {
        ok &= send_cmd_and_read_ack(uart, label, cmd) == Some(0);
    }
    ok
}

/// Configures the LD2420, retrying (with a module restart as last resort) until energy mode is confirmed.
fn configure_ld2420_with_retry(uart: &UartDriver<'_>) {
    for attempt in 1..=3 {
        if send_ld2420_config(uart) {
            return;
        }
        warn!(
            "⚠️ [LD2420 CMD] Configuration attempt {} incomplete; retrying...",
            attempt
        );
        FreeRtos::delay_ms(200);
    }
    restart_and_configure_ld2420(uart);
}

fn restart_and_configure_ld2420(uart: &UartDriver<'_>) {
    let _ = uart.clear_rx();
    send_cmd_and_read_ack(uart, "ENABLE_CONF", &CMD_ENABLE_CONF);
    // LD2420 reboots immediately on 0x0068 and typically does not send an ACK
    let _ = uart.write(&CMD_RESTART);
    info!("📡 [LD2420 CMD] Sent RESTART (0x0068); waiting for radar reboot...");
    FreeRtos::delay_ms(600);
    let _ = send_ld2420_config(uart);
}

#[derive(Clone)]
pub struct RadarService {
    is_detected: Arc<AtomicBool>,
    target_distance_cm: Arc<AtomicU16>,
    target_energy: Arc<AtomicU16>,
    has_received_data: Arc<AtomicBool>,
}

impl RadarService {
    pub fn new() -> Self {
        Self {
            is_detected: Arc::new(AtomicBool::new(false)),
            target_distance_cm: Arc::new(AtomicU16::new(0)),
            target_energy: Arc::new(AtomicU16::new(0)),
            has_received_data: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_present(&self) -> bool {
        self.is_detected.load(Ordering::Relaxed)
    }

    pub fn distance_cm(&self) -> u16 {
        self.target_distance_cm.load(Ordering::Relaxed)
    }

    pub fn energy(&self) -> u16 {
        self.target_energy.load(Ordering::Relaxed)
    }

    pub fn has_data(&self) -> bool {
        self.has_received_data.load(Ordering::Relaxed)
    }

    pub fn start_worker(
        &self,
        uart_peripheral: esp_idf_hal::uart::UART1,
        tx_pin: AnyIOPin,
        rx_pin: AnyIOPin,
        baud_rate: u32,
    ) -> anyhow::Result<()> {
        let is_detected = self.is_detected.clone();
        let target_distance_cm = self.target_distance_cm.clone();
        let target_energy = self.target_energy.clone();
        let has_received_data = self.has_received_data.clone();

        info!(
            "📡 Initializing HLK-LD2420 UART driver (Baud: {}, TX: GPIO 1 -> Radar RX, RX: GPIO 2 <- Radar TX)...",
            baud_rate
        );

        let config = UartConfig::default().baudrate(Hertz(baud_rate));
        let uart = UartDriver::new(
            uart_peripheral,
            tx_pin,
            rx_pin,
            Option::<gpio::Gpio0>::None,
            Option::<gpio::Gpio1>::None,
            &config,
        )?;

        std::thread::Builder::new()
            .name("ld2420-uart".to_string())
            .stack_size(4096)
            .spawn(move || {
                info!("📡 HLK-LD2420 radar UART telemetry parser active!");

                // Attempt to send configuration command to ensure LD2420 is streaming binary frames with 5m room limits
                FreeRtos::delay_ms(200);
                configure_ld2420_with_retry(&uart);

                let mut ring_buf = [0u8; 512];
                let mut ring_len = 0usize;
                let mut last_raw_log = Instant::now();
                let mut last_valid_frame = Instant::now();
                let mut last_binary_frame: Option<Instant> = None;
                let mut last_reinit_attempt = Instant::now();
                let mut last_state_log: Option<u8> = None;
                let mut last_periodic_log = Instant::now();

                // Multi-frame debounce counters: require sustained frames to change detection state
                let mut consecutive_detects: u8 = 0;
                let mut consecutive_clears: u8 = 0;
                const DETECT_DEBOUNCE_FRAMES: u8 = 3; // ~300ms of continuous detection to assert presence
                const CLEAR_DEBOUNCE_FRAMES: u8 = 4;  // ~400ms of continuous absence to clear presence

                // 500ms rolling average window (5 frames @ 10Hz) to smooth multipath / breathing dips
                let mut energy_history = [0u16; 5];
                let mut energy_idx = 0usize;
                let mut energy_count = 0usize;

                loop {
                    let mut temp = [0u8; 128];
                    let mut read_err = false;
                    // `read` timeout is in FreeRTOS ticks (100Hz => 5 ticks = 50ms)
                    match uart.read(&mut temp, 5) {
                        Ok(n) if n > 0 => {
                            has_received_data.store(true, Ordering::Relaxed);
                            if ring_len + n <= ring_buf.len() {
                                ring_buf[ring_len..ring_len + n].copy_from_slice(&temp[..n]);
                                ring_len += n;
                            } else {
                                // Prevent overflow: shift tail to start
                                let keep = 256.min(ring_len);
                                ring_buf.copy_within(ring_len - keep..ring_len, 0);
                                ring_len = keep;
                                let to_copy = n.min(ring_buf.len() - ring_len);
                                ring_buf[ring_len..ring_len + to_copy].copy_from_slice(&temp[..to_copy]);
                                ring_len += to_copy;
                            }

                            // Periodically log raw byte preview if no frames decoded
                            if last_valid_frame.elapsed() > Duration::from_secs(2)
                                && last_raw_log.elapsed() > Duration::from_secs(2)
                            {
                                info!(
                                    "📡 [LD2420 Raw RX] Got {} bytes: {:02x?}",
                                    ring_len,
                                    &ring_buf[..ring_len.min(24)]
                                );
                                last_raw_log = Instant::now();
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            read_err = true;
                        }
                    }

                    // Check for ASCII mode fallback ("ON" / "OFF") ONLY when no binary frame header is present
                    // and no binary frame has been decoded recently, consuming each processed line so it cannot latch.
                    let in_binary_mode = last_binary_frame
                        .map(|t| t.elapsed() <= Duration::from_secs(3))
                        .unwrap_or(false);
                    let has_binary_header = ring_buf[..ring_len]
                        .windows(4)
                        .any(|w| w == REPORT_HEADER);

                    if !in_binary_mode && !has_binary_header && ring_len > 0 {
                        while let Some(eol_pos) = ring_buf[..ring_len]
                            .iter()
                            .position(|&b| b == b'\n' || b == b'\r')
                        {
                            let line = String::from_utf8_lossy(&ring_buf[..eol_pos]);
                            let trimmed = line.trim();
                            if trimmed == "OFF" || trimmed.ends_with("OFF") {
                                consecutive_clears = consecutive_clears.saturating_add(1);
                                consecutive_detects = 0;
                                if consecutive_clears >= CLEAR_DEBOUNCE_FRAMES {
                                    is_detected.store(false, Ordering::Relaxed);
                                }
                                last_valid_frame = Instant::now();
                                if last_state_log != Some(0) || last_periodic_log.elapsed() >= Duration::from_secs(1) {
                                    last_state_log = Some(0);
                                    last_periodic_log = Instant::now();
                                }
                            } else if trimmed == "ON" || trimmed.ends_with("ON") {
                                consecutive_detects = consecutive_detects.saturating_add(1);
                                consecutive_clears = 0;
                                if consecutive_detects >= DETECT_DEBOUNCE_FRAMES {
                                    is_detected.store(true, Ordering::Relaxed);
                                }
                                last_valid_frame = Instant::now();
                                if last_state_log != Some(1) || last_periodic_log.elapsed() >= Duration::from_secs(1) {
                                    last_state_log = Some(1);
                                    last_periodic_log = Instant::now();
                                }
                            }

                            // Consume line + line terminator(s)
                            let mut consume_end = eol_pos + 1;
                            while consume_end < ring_len
                                && (ring_buf[consume_end] == b'\r' || ring_buf[consume_end] == b'\n')
                            {
                                consume_end += 1;
                            }
                            ring_buf.copy_within(consume_end..ring_len, 0);
                            ring_len -= consume_end;
                        }
                    }

                    // Scan ring buffer for valid REPORT_HEADER [F4, F3, F2, F1]
                    while ring_len >= 10 {
                        // Find header position
                        if let Some(pos) = ring_buf[..ring_len]
                            .windows(4)
                            .position(|w| w == REPORT_HEADER)
                        {
                            if pos > 0 {
                                // Discard garbage bytes before header
                                ring_buf.copy_within(pos..ring_len, 0);
                                ring_len -= pos;
                            }

                            // Need at least header (4) + length (2)
                            if ring_len < 6 {
                                break;
                            }

                            let payload_len = u16::from_le_bytes([ring_buf[4], ring_buf[5]]) as usize;
                            let full_frame_len = 4 + 2 + payload_len + 4; // Header(4) + Len(2) + Payload + Footer(4)

                            if payload_len == 0 || payload_len > 128 || full_frame_len > 256 {
                                // Invalid payload length, discard corrupt header byte
                                ring_buf.copy_within(1..ring_len, 0);
                                ring_len -= 1;
                                continue;
                            }

                            if ring_len < full_frame_len {
                                // Wait for remaining bytes of this frame to arrive
                                break;
                            }

                            // Check footer [F8, F7, F6, F5]
                            let footer_start = 6 + payload_len;
                            if &ring_buf[footer_start..footer_start + 4] != REPORT_FOOTER {
                                // False header or corrupted frame: advance by 1 byte so subsequent valid headers are not skipped
                                ring_buf.copy_within(1..ring_len, 0);
                                ring_len -= 1;
                                continue;
                            }

                            let now_frame = Instant::now();
                            last_valid_frame = now_frame;
                            last_binary_frame = Some(now_frame);
                            let payload = &ring_buf[6..footer_start];

                            if !payload.is_empty() {
                                let target_state = payload[0];

                                if target_state == 0 {
                                    // Clear rolling energy & distance state when room is empty
                                    energy_history = [0u16; 5];
                                    energy_idx = 0;
                                    energy_count = 0;
                                    target_distance_cm.store(0, Ordering::Relaxed);
                                    target_energy.store(0, Ordering::Relaxed);

                                    consecutive_clears = consecutive_clears.saturating_add(1);
                                    consecutive_detects = 0;
                                    if consecutive_clears >= CLEAR_DEBOUNCE_FRAMES {
                                        is_detected.store(false, Ordering::Relaxed);
                                    }

                                    let should_log = last_state_log != Some(target_state)
                                        || last_periodic_log.elapsed() >= Duration::from_secs(1);
                                    if should_log {
                                        last_state_log = Some(target_state);
                                        last_periodic_log = Instant::now();
                                        info!("🎯 [LD2420 UART] Target: NONE (empty room)");
                                    }
                                } else {
                                    let dist = if payload.len() >= 3 {
                                        u16::from_le_bytes([payload[1], payload[2]])
                                    } else {
                                        0
                                    };

                                    // Decode 16 distance gate energies (each uint16 LE).
                                    // LD2420 gates are ~70cm wide and the module reports the gate centre
                                    // (Gate 0 -> 35cm, Gate 1 -> 105cm, ...).
                                    let mut gate_energies = [0u16; 16];
                                    for (i, g) in gate_energies.iter_mut().enumerate() {
                                        let offset = 3 + i * 2;
                                        if payload.len() >= offset + 2 {
                                            *g = u16::from_le_bytes([payload[offset], payload[offset + 1]]);
                                        }
                                    }

                                    let target_gate = ((dist as usize) / (RADAR_GATE_WIDTH_CM as usize)).min(15);

                                    // Evaluate a local gate window without letting high near-field noise
                                    // floors (Gate 0 ~26k, Gate 1 ~6.5k) bleed into farther gates.
                                    let window_energy = match target_gate {
                                        0 => gate_energies[0].max(gate_energies[1]),
                                        1 => gate_energies[1].max(gate_energies[2]),
                                        g => {
                                            let prev = if g > 2 { gate_energies[g - 1] } else { 0 };
                                            let next = if g < 15 { gate_energies[g + 1] } else { 0 };
                                            prev.max(gate_energies[g]).max(next)
                                        }
                                    };

                                    // Update 500ms rolling average window (5 frames @ 10Hz) to smooth
                                    // single-frame multipath / phase-cancellation dips.
                                    energy_history[energy_idx] = window_energy;
                                    energy_idx = (energy_idx + 1) % 5;
                                    if energy_count < 5 {
                                        energy_count += 1;
                                    }
                                    let avg_energy: u16 = (energy_history[..energy_count]
                                        .iter()
                                        .map(|&e| e as u32)
                                        .sum::<u32>()
                                        / (energy_count as u32)) as u16;
                                    target_energy.store(avg_energy, Ordering::Relaxed);

                                    let in_range = target_gate <= RADAR_MAX_GATE
                                        && (RADAR_MAX_DISTANCE_CM == 0 || dist <= RADAR_MAX_DISTANCE_CM)
                                        && (RADAR_MIN_DISTANCE_CM == 0 || dist >= RADAR_MIN_DISTANCE_CM);

                                    let threshold = match target_gate {
                                        0 => RADAR_GATE0_MIN_ENERGY,
                                        1 => RADAR_GATE1_MIN_ENERGY,
                                        _ => RADAR_MIN_ENERGY,
                                    };
                                    let has_sufficient_energy = threshold == 0 || avg_energy >= threshold;

                                    let raw_detected = in_range && has_sufficient_energy;
                                    target_distance_cm.store(if raw_detected { dist } else { 0 }, Ordering::Relaxed);

                                    // Multi-frame debounce logic
                                    if raw_detected {
                                        consecutive_detects = consecutive_detects.saturating_add(1);
                                        consecutive_clears = 0;
                                        if consecutive_detects >= DETECT_DEBOUNCE_FRAMES {
                                            is_detected.store(true, Ordering::Relaxed);
                                        }
                                    } else {
                                        consecutive_clears = consecutive_clears.saturating_add(1);
                                        consecutive_detects = 0;
                                        if consecutive_clears >= CLEAR_DEBOUNCE_FRAMES {
                                            is_detected.store(false, Ordering::Relaxed);
                                        }
                                    }

                                    let active_detected = is_detected.load(Ordering::Relaxed);

                                    let should_log = last_state_log != Some(target_state)
                                        || last_periodic_log.elapsed() >= Duration::from_secs(1);

                                    if should_log {
                                        last_state_log = Some(target_state);
                                        last_periodic_log = Instant::now();
                                        let state_str = match target_state {
                                            1 => "MOVING",
                                            2 => "STILL",
                                            3 => "MOVING+STILL",
                                            _ => "OTHER",
                                        };
                                        let filter_str = if target_gate > RADAR_MAX_GATE {
                                            "IGNORED: outside 5m room"
                                        } else if !in_range {
                                            "IGNORED: out of distance cutoff"
                                        } else if !has_sufficient_energy {
                                            "IGNORED: below gate threshold"
                                        } else if !active_detected {
                                            "DEBOUNCING"
                                        } else {
                                            "DETECTED"
                                        };
                                        info!(
                                            "🎯 [LD2420 UART] Target: {} | Dist: {} cm (Gate {}) | Window: {} (500ms Avg: {}, Thr: {}) [{}]",
                                            state_str, dist, target_gate, window_energy, avg_energy, threshold, filter_str
                                        );
                                    }
                                }
                            }

                            // Advance past this valid frame
                            ring_buf.copy_within(full_frame_len..ring_len, 0);
                            ring_len -= full_frame_len;
                        } else {
                            // Header not found: keep at most last 3 bytes unless waiting for an ASCII line
                            if (in_binary_mode && ring_len > 3) || ring_len > 64 {
                                ring_buf.copy_within(ring_len - 3..ring_len, 0);
                                ring_len = 3;
                            }
                            break;
                        }
                    }

                    // Watchdog: clear stuck presence and periodically re-configure LD2420 if UART goes silent
                    if last_valid_frame.elapsed() > Duration::from_secs(4) {
                        if is_detected.swap(false, Ordering::Relaxed) {
                            warn!("⚠️ [LD2420 UART] Radar stream timeout (>4s); clearing stuck presence state");
                        }
                        target_distance_cm.store(0, Ordering::Relaxed);
                        target_energy.store(0, Ordering::Relaxed);
                        consecutive_detects = 0;
                        consecutive_clears = 0;
                        energy_history = [0u16; 5];
                        energy_idx = 0;
                        energy_count = 0;

                        if last_raw_log.elapsed() > Duration::from_secs(3) {
                            warn!(
                                "⚠️ [LD2420 UART] No radar packets detected. Confirm wiring: Supermini IO1 -> Radar RX, Supermini IO2 <- Radar TX (OT1/OT2)"
                            );
                            last_raw_log = Instant::now();
                        }

                        if last_reinit_attempt.elapsed() > Duration::from_secs(10) {
                            warn!("📡 [LD2420 UART] Radar stream stalled (>4s); sending software restart (0x0068) and re-configuring...");
                            restart_and_configure_ld2420(&uart);
                            ring_len = 0;
                            last_reinit_attempt = Instant::now();
                        }
                    } else if !in_binary_mode
                        && last_reinit_attempt.elapsed() > Duration::from_secs(10)
                    {
                        // Module is alive but streaming ASCII "ON"/"Range" (simple mode) instead of energy
                        // frames, e.g. after a config sequence that wasn't fully ACKed. Without energy
                        // frames the gate-0 filtering can't run, so force energy mode again.
                        warn!("📡 [LD2420 UART] No energy frames (simple/ASCII mode); re-applying energy mode config...");
                        configure_ld2420_with_retry(&uart);
                        ring_len = 0;
                        last_reinit_attempt = Instant::now();
                    }

                    if read_err {
                        FreeRtos::delay_ms(10);
                    }
                }
            })?;

        Ok(())
    }
}
