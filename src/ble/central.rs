use esp32_nimble::{utilities::BleUuid, uuid128, BLEDevice, BLEScan};
use esp_idf_svc::hal::task::block_on;
use log::*;
use std::sync::{
    atomic::{AtomicBool, AtomicI16, AtomicI8, AtomicU32, Ordering},
    mpsc::{Receiver, SyncSender},
    Arc, Mutex,
};
use std::time::Duration;

use crate::config::*;
use crate::ipixel::protocol::*;

const WRITE_CHAR_UUID: BleUuid = uuid128!("0000fa02-0000-1000-8000-00805f9b34fb");
const NOTIFY_CHAR_UUID: BleUuid = uuid128!("0000fa03-0000-1000-8000-00805f9b34fb");

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum BleCommand {
    RawPacket(Vec<u8>),
    FrameRgb {
        rgb: Vec<u8>,
        width: usize,
        height: usize,
    },
    FramePng(Vec<u8>),
    SendText {
        segments: Vec<TextSegment>,
        speed: u8,
        matrix_height: usize,
    },
    SetPower(bool),
    SetBrightness(u8),
    SetDiyMode(bool),
}

#[allow(dead_code)]
pub struct BleStats {
    pub is_connected: AtomicBool,
    pub connection_epoch: AtomicU32,
    pub pending_power: AtomicI8,
    pub pending_brightness: AtomicI16,
    pub target_name: Mutex<String>,
    pub target_addr: Mutex<String>,
    pub frames_sent: AtomicU32,
    pub chunks_sent: AtomicU32,
    pub bytes_sent_kb: AtomicU32,
    pub matrix_width: AtomicU32,
    pub matrix_height: AtomicU32,
}

impl BleStats {
    pub fn new(default_width: u32, default_height: u32) -> Self {
        Self {
            is_connected: AtomicBool::new(false),
            connection_epoch: AtomicU32::new(0),
            pending_power: AtomicI8::new(-1),
            pending_brightness: AtomicI16::new(-1),
            target_name: Mutex::new(String::new()),
            target_addr: Mutex::new(String::new()),
            frames_sent: AtomicU32::new(0),
            chunks_sent: AtomicU32::new(0),
            bytes_sent_kb: AtomicU32::new(0),
            matrix_width: AtomicU32::new(default_width),
            matrix_height: AtomicU32::new(default_height),
        }
    }
}

impl Default for BleStats {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

pub struct BleBridge {
    pub stats: Arc<BleStats>,
    sender: SyncSender<BleCommand>,
}

impl BleBridge {
    pub fn new(cmd_queue_depth: usize) -> (Self, Receiver<BleCommand>) {
        Self::with_dimensions(cmd_queue_depth, 0, 0)
    }

    pub fn with_dimensions(
        cmd_queue_depth: usize,
        default_width: usize,
        default_height: usize,
    ) -> (Self, Receiver<BleCommand>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(cmd_queue_depth);
        let stats = Arc::new(BleStats::new(default_width as u32, default_height as u32));
        (Self { stats, sender: tx }, rx)
    }

    pub fn send_command(
        &self,
        cmd: BleCommand,
    ) -> Result<(), std::sync::mpsc::TrySendError<BleCommand>> {
        match cmd {
            BleCommand::SetPower(on) => {
                // Control commands must never block the main loop or be dropped.
                // Try non-blocking channel send first; if full, coalesce into atomic slot.
                match self.sender.try_send(BleCommand::SetPower(on)) {
                    Ok(()) => Ok(()),
                    Err(std::sync::mpsc::TrySendError::Full(_)) => {
                        warn!("BLE queue congested; coalescing SetPower({}) into pending slot", on);
                        self.stats
                            .pending_power
                            .store(if on { 1 } else { 0 }, Ordering::SeqCst);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            BleCommand::SetBrightness(b) => {
                match self.sender.try_send(BleCommand::SetBrightness(b)) {
                    Ok(()) => Ok(()),
                    Err(std::sync::mpsc::TrySendError::Full(_)) => {
                        warn!("BLE queue congested; coalescing SetBrightness({}%) into pending slot", b);
                        self.stats
                            .pending_brightness
                            .store(b.min(100) as i16, Ordering::SeqCst);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            _ => {
                let res = self.sender.try_send(cmd);
                if let Err(ref e) = res {
                    debug!("BLE frame dropped (newer frame queued): {:?}", e);
                }
                res
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        self.stats.is_connected.load(Ordering::Relaxed)
    }

    pub fn connection_epoch(&self) -> u32 {
        self.stats.connection_epoch.load(Ordering::Relaxed)
    }

    pub fn matrix_dimensions(&self) -> (usize, usize) {
        (
            self.stats.matrix_width.load(Ordering::Relaxed) as usize,
            self.stats.matrix_height.load(Ordering::Relaxed) as usize,
        )
    }
}

/// Runs the BLE central scanning, connection, and chunk blasting loop
pub fn run_ble_central_task(stats: Arc<BleStats>, rx: Receiver<BleCommand>) {
    info!("Starting BLE Central task on ESP32-C6...");

    let ble_device = BLEDevice::take();
    let mut has_queried_dimensions = false;
    let mut scan_retry_secs = 2u64;

    loop {
        info!(
            "Scanning for iPixel displays (prefix: '{}')...",
            BLE_TARGET_NAME_PREFIX
        );
        stats.is_connected.store(false, Ordering::SeqCst);

        let target_device = block_on(async {
            let mut scan = BLEScan::new();
            scan.active_scan(true)
                .interval(160)
                .window(80)
                .start(ble_device, 10000, |device, data| {
                    let addr_str = device.addr().to_string();
                    if !BLE_TARGET_ADDR_OVERRIDE.is_empty()
                        && addr_str.eq_ignore_ascii_case(BLE_TARGET_ADDR_OVERRIDE)
                    {
                        info!("Found target device by explicit MAC address: {}", addr_str);
                        return Some(*device);
                    }

                    if let Some(name) = data.name() {
                        let name_bytes = &name[..];
                        if name_bytes.starts_with(BLE_TARGET_NAME_PREFIX.as_bytes()) {
                            let name_str = String::from_utf8_lossy(name_bytes);
                            info!(
                                "Discovered matching iPixel device: '{}' ({})",
                                name_str, addr_str
                            );
                            return Some(*device);
                        }
                    }
                    None
                })
                .await
        });

        let target_device = match target_device {
            Ok(Some(dev)) => {
                scan_retry_secs = 2;
                dev
            }
            Ok(None) => {
                warn!("Scan completed with no matching iPixel devices found. Retrying in {}s...", scan_retry_secs);
                std::thread::sleep(Duration::from_secs(scan_retry_secs));
                scan_retry_secs = (scan_retry_secs * 2).min(12);
                continue;
            }
            Err(e) => {
                error!("BLE scan error: {:?}. Retrying in {}s...", e, scan_retry_secs);
                std::thread::sleep(Duration::from_secs(scan_retry_secs));
                scan_retry_secs = (scan_retry_secs * 2).min(12);
                continue;
            }
        };

        let addr = target_device.addr();
        let addr_str = addr.to_string();
        info!("Connecting to target iPixel display at {}...", addr_str);

        let mut client = ble_device.new_client();
        let stats_disc = stats.clone();
        client.on_disconnect(move |reason| {
            warn!("BLE client disconnected (reason: 0x{:02x})", reason);
            stats_disc.is_connected.store(false, Ordering::SeqCst);
        });
        client.on_connect(|client| {
            info!("BLE connected! Requesting connection parameters (15-30ms, latency 2, 4s timeout)...");
            if let Err(e) = client.update_conn_params(12, 24, 2, 400) {
                warn!("Failed to update connection parameters: {:?}", e);
            }
        });

        let connect_res = block_on(async { client.connect(&addr).await });

        if let Err(e) = connect_res {
            error!(
                "Failed to connect to {}: {:?}. Retrying in 2 seconds...",
                addr_str, e
            );
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }

        info!(
            "Connected to {} successfully! Discovering GATT services...",
            addr_str
        );

        // Record target address (is_connected will be set to true once GATT discovery and worker loop are ready)
        *stats.target_addr.lock().unwrap() = addr_str.clone();

        let run_res = block_on(async {
            let negotiated_mtu = client.desc().map(|d| d.mtu()).unwrap_or(23);
            let chunk_size = (negotiated_mtu.saturating_sub(3) as usize).clamp(20, 240);
            info!(
                "Negotiated BLE MTU: {} -> Using GATT chunk size: {} bytes",
                negotiated_mtu, chunk_size
            );

            // Find write and notify characteristics across discovered services
            let mut write_char_opt = None;
            let mut notify_char_opt = None;

            let services = client.get_services().await?;
            for service in services {
                let characteristics = match service.get_characteristics().await {
                    Ok(chars) => chars,
                    Err(_) => continue,
                };

                for chr in characteristics {
                    if chr.uuid() == WRITE_CHAR_UUID {
                        write_char_opt = Some(chr);
                    } else if chr.uuid() == NOTIFY_CHAR_UUID {
                        notify_char_opt = Some(chr);
                    }
                }
            }

            let write_char = match write_char_opt {
                Some(c) => c,
                None => {
                    anyhow::bail!(
                        "Write characteristic {} not found on peripheral",
                        UUID_WRITE_CHAR
                    );
                }
            };

            info!(
                "Found Write Characteristic: {} (properties: {:?})",
                UUID_WRITE_CHAR,
                write_char.properties()
            );

            if let Some(notify_char) = notify_char_opt {
                info!(
                    "Found Notify Characteristic: {}. Subscribing...",
                    UUID_NOTIFY_CHAR
                );
                let stats_notify = stats.clone();
                notify_char.on_notify(move |data| {
                    // Check for CMD_SET_CURRENT_TIME response (0x8001):
                    // Layout: [len_l, len_h, 0x01, 0x80, LED_TYPE, ...]
                    if data.len() >= 5 && data[2] == 0x01 && data[3] == 0x80 {
                        let type_byte = data[4];
                        if let Some((w, h)) = decode_led_type(type_byte) {
                            stats_notify.matrix_width.store(w as u32, Ordering::SeqCst);
                            stats_notify.matrix_height.store(h as u32, Ordering::SeqCst);
                            info!("🎯 Auto-detected iPixel LED matrix resolution: {}x{} (type code 0x{:02x} / {})", w, h, type_byte, type_byte);
                        } else {
                            warn!("Unknown iPixel LED type code: 0x{:02x} ({})", type_byte, type_byte);
                        }
                    }
                });
                match notify_char.subscribe_notify(true).await {
                    Ok(_) => info!("Successfully subscribed to iPixel notifications!"),
                    Err(e) => warn!("Failed to subscribe to iPixel notifications: {:?}", e),
                }
            }

            // Initialization sequence for iPixel display: query matrix resolution with CMD 0x8001
            // Only query on first discovery to avoid waking up the stock iPixel clock on reconnects
            if !has_queried_dimensions {
                info!("Querying iPixel matrix resolution...");
                write_char
                    .write_value(&make_query_time_cmd(12, 0, 0), false)
                    .await?;
                esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                has_queried_dimensions = true;
            }

            // Drain any stale queued commands from before disconnect/reconnect
            while rx.try_recv().is_ok() {}
            stats.pending_power.store(-1, Ordering::SeqCst);
            stats.pending_brightness.store(-1, Ordering::SeqCst);

            info!("Ready! Blasting loop active. Ingested frames will be streamed to matrix.");
            stats.connection_epoch.fetch_add(1, Ordering::SeqCst);
            stats.is_connected.store(true, Ordering::SeqCst);

            let mut diy_mode_active = false;
            let mut current_brightness = 100u8;
            let mut pending_cmd: Option<BleCommand> = None;

            // Command and frame blast loop
            loop {
                // Prioritize coalesced control commands if queue ever saturated
                let p_pwr = stats.pending_power.swap(-1, Ordering::SeqCst);
                let mut cmd = if p_pwr >= 0 {
                    BleCommand::SetPower(p_pwr != 0)
                } else {
                    let p_brt = stats.pending_brightness.swap(-1, Ordering::SeqCst);
                    if p_brt >= 0 {
                        BleCommand::SetBrightness(p_brt as u8)
                    } else if let Some(pending) = pending_cmd.take() {
                        pending
                    } else {
                        match rx.recv_timeout(Duration::from_millis(200)) {
                            Ok(c) => c,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                                if !stats.is_connected.load(Ordering::Relaxed) {
                                    warn!("BLE client detected disconnection during idle poll. Reconnecting...");
                                    break;
                                }
                                continue;
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                                info!("Command channel disconnected. Terminating BLE worker.");
                                return Ok(());
                            }
                        }
                    }
                };

                // Drain any queued stale frames so the worker only processes the newest data.
                // If a non-FrameRgb command (e.g. SetPower or SetBrightness) is in the queue,
                // immediately prioritize it over obsolete display frames.
                if matches!(cmd, BleCommand::FrameRgb { .. }) {
                    while let Ok(newer) = rx.try_recv() {
                        if matches!(newer, BleCommand::FrameRgb { .. }) {
                            cmd = newer;
                        } else {
                            pending_cmd = Some(newer);
                            break;
                        }
                    }
                }

                // Convert command into outgoing packet bytes
                let packet_to_blast = match cmd {
                    BleCommand::RawPacket(pkt) => pkt,
                    BleCommand::SetPower(on) => {
                        let pkt = make_power_cmd(on);
                        info!("⚡ BLE executing: SetPower({}) [packet: {:02x?}]", on, pkt);
                        if on {
                            // Power ON first, wait for controller wake, then re-enable DIY mode & brightness
                            if let Err(e) = write_char.write_value(&pkt, false).await {
                                anyhow::bail!("SetPower(true) write failed: {:?}", e);
                            }
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(150);
                            if let Err(e) = write_char.write_value(&make_diy_mode_cmd(true), false).await {
                                warn!("DIY mode re-enable on wake failed: {:?}", e);
                                diy_mode_active = false;
                            } else {
                                diy_mode_active = true;
                            }
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                            let b_pkt = make_brightness_cmd(current_brightness);
                            let _ = write_char.write_value(&b_pkt, false).await;
                            stats.frames_sent.fetch_add(1, Ordering::Relaxed);
                            continue;
                        } else {
                            diy_mode_active = false;
                            // Sleep sequence:
                            // 1. Give any preceding black frame 100ms to completely finish decoding into display buffer
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(100);
                            // 2. Dim hardware brightness to 0% to extinguish any residual LED leakage
                            let b0_pkt = make_brightness_cmd(0);
                            if let Err(e) = write_char.write_value(&b0_pkt, false).await {
                                anyhow::bail!("SetPower(false) brightness 0 write failed: {:?}", e);
                            }
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                            // 3. Send power off command multiple times spaced out to guarantee delivery over BLE
                            // (Do NOT disable DIY mode: exiting DIY mode causes stock iPixel controllers to switch
                            // back to internal factory clock / animation mode, turning the display back on!)
                            if let Err(e) = write_char.write_value(&pkt, false).await {
                                anyhow::bail!("SetPower(false) write failed: {:?}", e);
                            }
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                            let _ = write_char.write_value(&pkt, false).await;
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                            pkt
                        }
                    }
                    BleCommand::SetBrightness(b) => {
                        current_brightness = b;
                        info!("🔆 BLE executing: SetBrightness({}%)", b);
                        esp_idf_svc::hal::delay::FreeRtos::delay_ms(30);
                        make_brightness_cmd(b)
                    }
                    BleCommand::SetDiyMode(m) => {
                        diy_mode_active = m;
                        make_diy_mode_cmd(m)
                    }
                    BleCommand::FramePng(png) => make_write_png_packet(&png, BUFFER_DIY_LIVE),
                    BleCommand::SendText {
                        segments,
                        speed,
                        matrix_height,
                    } => {
                        diy_mode_active = false;
                        let windows = make_send_text_segments_packets(&segments, speed, matrix_height);
                        if windows.is_empty() {
                            continue;
                        }
                        info!(
                            "📜 BLE executing: SendText ({} segments, speed={}, h={}, windows={})",
                            segments.len(),
                            speed,
                            matrix_height,
                            windows.len()
                        );
                        for (w_idx, pkt) in windows.iter().enumerate() {
                            for chunk in pkt.chunks(chunk_size) {
                                let mut retries = 0;
                                loop {
                                    match write_char.write_value(chunk, false).await {
                                        Ok(_) => break,
                                        Err(e) => {
                                            retries += 1;
                                            if retries > 5 {
                                                anyhow::bail!(
                                                    "Failed to write SendText GATT chunk after 5 retries: {:?}",
                                                    e
                                                );
                                            }
                                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(5);
                                        }
                                    }
                                }
                                if BLE_CHUNK_DELAY_MS > 0 {
                                    esp_idf_svc::hal::delay::FreeRtos::delay_ms(
                                        BLE_CHUNK_DELAY_MS as u32,
                                    );
                                }
                            }
                            if w_idx + 1 < windows.len() {
                                esp_idf_svc::hal::delay::FreeRtos::delay_ms(120);
                            }
                        }
                        stats.frames_sent.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    BleCommand::FrameRgb { rgb, width, height } => {
                        // Ensure DIY mode is enabled once (do NOT clear on every frame)
                        if !diy_mode_active {
                            info!("Enabling DIY mode before streaming frames...");
                            match write_char
                                .write_value(&make_diy_mode_cmd(true), false)
                                .await
                            {
                                Ok(_) => {
                                    diy_mode_active = true;
                                    info!("DIY mode command sent");
                                    // Ensure hardware brightness is applied inside DIY mode
                                    esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                                    let b_pkt = make_brightness_cmd(current_brightness);
                                    let _ = write_char.write_value(&b_pkt, false).await;
                                    info!(
                                        "🔆 Applied brightness ({}%) inside DIY mode",
                                        current_brightness
                                    );
                                }
                                Err(e) => anyhow::bail!("DIY mode write failed: {:?}", e),
                            }
                            esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                        }

                        // Try PNG path first (documented protocol), fall back to camera stream
                        match make_live_frame_packet(&rgb, width, height) {
                            Ok(pkt) => pkt,
                            Err(e) => {
                                warn!("PNG encode failed: {:?}, falling back to camera stream", e);
                                make_camera_frame_packet(&rgb)
                            }
                        }
                    }
                };

                // Blast chunked GATT writes without response
                let total_bytes = packet_to_blast.len();
                let num_chunks = (total_bytes + chunk_size - 1) / chunk_size;
                debug!(
                    "Blasting packet: {} bytes ({} chunks, chunk size {})",
                    total_bytes, num_chunks, chunk_size
                );
                let mut chunk_count = 0u32;

                for chunk in packet_to_blast.chunks(chunk_size) {
                    // Write without response for ultra-fast streaming
                    let mut retries = 0;
                    loop {
                        match write_char.write_value(chunk, false).await {
                            Ok(_) => {
                                chunk_count += 1;
                                break;
                            }
                            Err(e) => {
                                retries += 1;
                                if retries > 5 {
                                    // Abort immediately and reconnect rather than sending a truncated PNG frame
                                    // that freezes the iPixel controller's packet parser.
                                    anyhow::bail!("Failed to write GATT chunk after 5 retries: {:?}", e);
                                }
                                esp_idf_svc::hal::delay::FreeRtos::delay_ms(5);
                            }
                        }
                    }

                    if BLE_CHUNK_DELAY_MS > 0 {
                        esp_idf_svc::hal::delay::FreeRtos::delay_ms(BLE_CHUNK_DELAY_MS as u32);
                    }
                }

                stats.frames_sent.fetch_add(1, Ordering::Relaxed);
                stats.chunks_sent.fetch_add(chunk_count, Ordering::Relaxed);
                stats
                    .bytes_sent_kb
                    .fetch_add((total_bytes / 1024).max(1) as u32, Ordering::Relaxed);
            }

            #[allow(unreachable_code)]
            Ok::<(), anyhow::Error>(())
        });

        if let Err(e) = run_res {
            error!("BLE connection / blast session ended: {:?}", e);
        }

        stats.is_connected.store(false, Ordering::SeqCst);
        let _ = client.disconnect();
        // Wait for NimBLE to finish processing the gap disconnect before dropping client
        for _ in 0..20 {
            if !client.connected() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        info!("Cleaned up BLE connection. Reconnecting in 2 seconds...");
        std::thread::sleep(Duration::from_secs(2));
    }
}
