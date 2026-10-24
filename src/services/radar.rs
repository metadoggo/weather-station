use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{self, AnyIOPin};
use esp_idf_hal::uart::config::Config as UartConfig;
use esp_idf_hal::uart::UartDriver;
use esp_idf_hal::units::Hertz;
use log::*;

use crate::config::{RADAR_MAX_DISTANCE_CM, RADAR_MIN_DISTANCE_CM, RADAR_MIN_ENERGY};

pub const REPORT_HEADER: [u8; 4] = [0xF4, 0xF3, 0xF2, 0xF1];
pub const REPORT_FOOTER: [u8; 4] = [0xF8, 0xF7, 0xF6, 0xF5];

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

                // Attempt to send configuration command to ensure LD2420 is streaming binary frames
                FreeRtos::delay_ms(200);
                let _ = uart.write(&CMD_ENABLE_CONF);
                FreeRtos::delay_ms(50);
                let _ = uart.write(&CMD_SET_ENERGY_MODE);
                FreeRtos::delay_ms(50);
                let _ = uart.write(&CMD_DISABLE_CONF);

                let mut ring_buf = [0u8; 512];
                let mut ring_len = 0usize;
                let mut last_raw_log = Instant::now();
                let mut last_valid_frame = Instant::now();
                let mut last_state_log: Option<u8> = None;
                let mut last_periodic_log = Instant::now();

                loop {
                    let mut temp = [0u8; 128];
                    match uart.read(&mut temp, 50) {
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
                        _ => {}
                    }

                    // Check for ASCII mode fallback ("ON" / "OFF")
                    if ring_len >= 3 {
                        let text = String::from_utf8_lossy(&ring_buf[..ring_len]);
                        if text.contains("OFF") {
                            is_detected.store(false, Ordering::Relaxed);
                            last_valid_frame = Instant::now();
                            if last_state_log != Some(0) || last_periodic_log.elapsed() >= Duration::from_secs(1) {
                                last_state_log = Some(0);
                                last_periodic_log = Instant::now();
                                // info!("🎯 [LD2420 ASCII] Target: NONE (OFF)");
                            }
                        } else if text.contains("ON") {
                            is_detected.store(true, Ordering::Relaxed);
                            last_valid_frame = Instant::now();
                            if last_state_log != Some(1) || last_periodic_log.elapsed() >= Duration::from_secs(1) {
                                last_state_log = Some(1);
                                last_periodic_log = Instant::now();
                                // info!("🎯 [LD2420 ASCII] Target: DETECTED (ON)");
                            }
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

                            if full_frame_len > 256 {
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
                            if &ring_buf[footer_start..footer_start + 4] == REPORT_FOOTER {
                                last_valid_frame = Instant::now();
                                let payload = &ring_buf[6..footer_start];

                                if !payload.is_empty() {
                                    let target_state = payload[0];
                                    let mut dist = 0u16;
                                    let mut energy = 0u16;

                                    if payload.len() >= 3 {
                                        dist = u16::from_le_bytes([payload[1], payload[2]]);
                                        target_distance_cm.store(dist, Ordering::Relaxed);
                                    }
                                    if payload.len() >= 5 {
                                        energy = u16::from_le_bytes([payload[3], payload[4]]);
                                        target_energy.store(energy, Ordering::Relaxed);
                                    }

                                    // Filter out back-lobe bleed and out-of-range targets
                                    let in_range = (RADAR_MAX_DISTANCE_CM == 0 || dist <= RADAR_MAX_DISTANCE_CM)
                                        && (RADAR_MIN_DISTANCE_CM == 0 || dist >= RADAR_MIN_DISTANCE_CM);
                                    let has_sufficient_energy =
                                        RADAR_MIN_ENERGY == 0 || energy >= RADAR_MIN_ENERGY;

                                    let detected = target_state > 0 && in_range && has_sufficient_energy;
                                    is_detected.store(detected, Ordering::Relaxed);

                                    let should_log = last_state_log != Some(target_state)
                                        || last_periodic_log.elapsed() >= Duration::from_secs(1);

                                    if should_log {
                                        last_state_log = Some(target_state);
                                        last_periodic_log = Instant::now();
                                        match target_state {
                                            0 => info!("🎯 [LD2420 UART] Target: NONE (empty room)"),
                                            1..=3 => {
                                                let filter_str = if !in_range {
                                                    " [IGNORED: out of distance cutoff]"
                                                } else if !has_sufficient_energy {
                                                    " [IGNORED: low energy / rear bleed]"
                                                } else {
                                                    " [DETECTED: in-front presence]"
                                                };
                                                let state_str = match target_state {
                                                    1 => "MOVING",
                                                    2 => "STILL",
                                                    _ => "MOVING+STILL",
                                                };
                                                info!(
                                                    "🎯 [LD2420 UART] Target: {} | Dist: {} cm | Energy: {}{}",
                                                    state_str, dist, energy, filter_str
                                                );
                                            }
                                            _ => info!(
                                                "🎯 [LD2420 UART] Target code: {} | Dist: {} cm",
                                                target_state, dist
                                            ),
                                        }
                                    }
                                }
                            }

                            // Advance past this frame
                            ring_buf.copy_within(full_frame_len..ring_len, 0);
                            ring_len -= full_frame_len;
                        } else {
                            // Header not found in the first part, clear up to last 3 bytes
                            if ring_len > 3 {
                                ring_buf.copy_within(ring_len - 3..ring_len, 0);
                                ring_len = 3;
                            }
                            break;
                        }
                    }

                    // Periodic warning if completely quiet
                    if last_valid_frame.elapsed() > Duration::from_secs(4)
                        && last_raw_log.elapsed() > Duration::from_secs(3)
                    {
                        warn!(
                            "⚠️ [LD2420 UART] No radar packets detected. Confirm wiring: Supermini IO1 -> Radar RX, Supermini IO2 <- Radar TX (OT1/OT2)"
                        );
                        last_raw_log = Instant::now();
                    }

                    FreeRtos::delay_ms(10);
                }
            })?;

        Ok(())
    }
}
