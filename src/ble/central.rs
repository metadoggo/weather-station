use esp32_nimble::{utilities::BleUuid, uuid128, BLEDevice, BLEScan};
use esp_idf_svc::hal::task::block_on;
use log::*;
use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicI16, AtomicI8, AtomicU32, Ordering},
    mpsc::{Receiver, SyncSender, TryRecvError},
    Arc, Mutex,
};
use std::time::Duration;

use crate::config::*;
use crate::ipixel::protocol::*;
use crate::services::ConfigStore;

/// Consecutive scans in which a pinned panel must be missing before the station falls back to
/// pairing with any `BLE_TARGET_NAME_PREFIX` device (e.g. after the panel was replaced).
/// Each scan lasts 10s plus up to 12s back-off, so this is roughly 20+ minutes.
const PINNED_PANEL_MISSING_SCANS_BEFORE_REPAIR: u32 = 60;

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
    /// Set once the panel replied to the 0x8001 query with a known LED type.
    pub dimensions_detected: AtomicBool,
    /// FrameRgb commands successfully queued by `send_command` (wrapping).
    pub frames_queued: AtomicU32,
    /// Value of `frames_queued` the worker last saw with nothing left to send: every frame
    /// queued up to it has been sent or superseded. Equal to `frames_queued` = no frame in flight.
    pub frames_idle_seq: AtomicU32,
    /// FrameRgb frames fully written to the panel.
    pub frame_blasts: AtomicU32,
    /// Total time spent encoding + writing those frames, in ms.
    pub frame_blast_ms_total: AtomicU32,
    /// Total packet bytes of those frames.
    pub frame_bytes_total: AtomicU32,
    /// Queued frames dropped unsent because a newer frame (or a power-off) replaced them.
    pub frames_superseded: AtomicU32,
    /// GATT chunk size of the current connection (bytes per write).
    pub chunk_size: AtomicU32,
}

/// Snapshot of the frame-delivery counters (see `BleBridge::frame_stats`).
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    pub blasts: u32,
    pub blast_ms_total: u32,
    pub bytes_total: u32,
    pub superseded: u32,
    pub chunk_size: u32,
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
            dimensions_detected: AtomicBool::new(false),
            frames_queued: AtomicU32::new(0),
            frames_idle_seq: AtomicU32::new(0),
            frame_blasts: AtomicU32::new(0),
            frame_blast_ms_total: AtomicU32::new(0),
            frame_bytes_total: AtomicU32::new(0),
            frames_superseded: AtomicU32::new(0),
            chunk_size: AtomicU32::new(0),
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
                // Clear any older coalesced value *before* queueing, so a slot value the worker
                // observes is always newer than every SetPower it has already dequeued (it discards
                // those as stale). Relies on the main loop being the only sender.
                self.stats.pending_power.store(-1, Ordering::SeqCst);
                match self.sender.try_send(BleCommand::SetPower(on)) {
                    Ok(()) => Ok(()),
                    Err(std::sync::mpsc::TrySendError::Full(_)) => {
                        warn!(
                            "BLE queue congested; coalescing SetPower({}) into pending slot",
                            on
                        );
                        self.stats
                            .pending_power
                            .store(if on { 1 } else { 0 }, Ordering::SeqCst);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            BleCommand::SetBrightness(b) => {
                // Same ordering rule as SetPower: drop the older coalesced value before queueing.
                self.stats.pending_brightness.store(-1, Ordering::SeqCst);
                match self.sender.try_send(BleCommand::SetBrightness(b)) {
                    Ok(()) => Ok(()),
                    Err(std::sync::mpsc::TrySendError::Full(_)) => {
                        warn!(
                            "BLE queue congested; coalescing SetBrightness({}%) into pending slot",
                            b
                        );
                        self.stats
                            .pending_brightness
                            .store(b.min(100) as i16, Ordering::SeqCst);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            _ => {
                let is_frame = matches!(cmd, BleCommand::FrameRgb { .. });
                let res = self.sender.try_send(cmd);
                match res {
                    // Counted after queueing, so the worker can never mark this frame done early.
                    Ok(()) if is_frame => {
                        self.stats.frames_queued.fetch_add(1, Ordering::SeqCst);
                    }
                    Err(ref e) => debug!("BLE frame dropped (queue full): {:?}", e),
                    _ => {}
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

    /// True while a queued frame has not yet been fully written to the panel (or superseded).
    /// The main loop waits for this to clear before rendering the next animation step, so steps
    /// are never silently skipped (a 3-frame loop missing every other frame plays backwards).
    pub fn frame_in_flight(&self) -> bool {
        self.stats.frames_queued.load(Ordering::SeqCst)
            != self.stats.frames_idle_seq.load(Ordering::SeqCst)
    }

    pub fn frame_stats(&self) -> FrameStats {
        FrameStats {
            blasts: self.stats.frame_blasts.load(Ordering::Relaxed),
            blast_ms_total: self.stats.frame_blast_ms_total.load(Ordering::Relaxed),
            bytes_total: self.stats.frame_bytes_total.load(Ordering::Relaxed),
            superseded: self.stats.frames_superseded.load(Ordering::Relaxed),
            chunk_size: self.stats.chunk_size.load(Ordering::Relaxed),
        }
    }

    pub fn matrix_dimensions(&self) -> (usize, usize) {
        (
            self.stats.matrix_width.load(Ordering::Relaxed) as usize,
            self.stats.matrix_height.load(Ordering::Relaxed) as usize,
        )
    }
}

/// Runs the BLE central scanning, connection, and chunk blasting loop.
///
/// The first panel the station connects to is pinned (persisted in NVS via `config_store`, and
/// always kept for the rest of the boot) so later reconnects never grab a neighbouring panel.
/// `BLE_TARGET_ADDR_OVERRIDE` takes precedence over the stored pin.
pub fn run_ble_central_task(
    stats: Arc<BleStats>,
    rx: Receiver<BleCommand>,
    config_store: Option<Arc<Mutex<ConfigStore>>>,
) {
    info!("Starting BLE Central task on ESP32-C6...");

    let ble_device = BLEDevice::take();
    let mut scan_retry_secs = 2u64;
    let mut pinned_addr: Option<String> = if !BLE_TARGET_ADDR_OVERRIDE.is_empty() {
        Some(BLE_TARGET_ADDR_OVERRIDE.to_string())
    } else {
        config_store
            .as_ref()
            .and_then(|store| store.lock().ok().and_then(|s| s.ble_panel_addr()))
    };
    if let Some(ref addr) = pinned_addr {
        info!("BLE central pinned to iPixel panel {}", addr);
    }
    let mut pinned_missing_scans = 0u32;
    let mut last_peer_addr: Option<String> = None;

    loop {
        stats.is_connected.store(false, Ordering::SeqCst);

        // Only scan for the pinned panel, unless it has been missing for a long time (and was not
        // pinned explicitly at compile time), in which case allow re-pairing with any panel.
        let allow_any = pinned_addr.is_none()
            || (BLE_TARGET_ADDR_OVERRIDE.is_empty()
                && pinned_missing_scans >= PINNED_PANEL_MISSING_SCANS_BEFORE_REPAIR);
        match (&pinned_addr, allow_any) {
            (Some(addr), false) => info!("Scanning for pinned iPixel display {}...", addr),
            (Some(addr), true) => warn!(
                "Pinned iPixel display {} missing for {} scans; scanning for any '{}' display...",
                addr, pinned_missing_scans, BLE_TARGET_NAME_PREFIX
            ),
            (None, _) => info!(
                "Scanning for iPixel displays (prefix: '{}')...",
                BLE_TARGET_NAME_PREFIX
            ),
        }
        let pinned_scan = pinned_addr.clone();

        let target_device = block_on(async {
            let mut scan = BLEScan::new();
            scan.active_scan(true)
                .interval(160)
                .window(80)
                .start(ble_device, 10000, |device, data| {
                    let addr_str = device.addr().to_string();
                    if let Some(ref pinned) = pinned_scan {
                        if addr_str.eq_ignore_ascii_case(pinned) {
                            info!("Found pinned iPixel display: {}", addr_str);
                            return Some(*device);
                        }
                        if !allow_any {
                            return None;
                        }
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
                if pinned_addr.is_some() {
                    pinned_missing_scans = pinned_missing_scans.saturating_add(1);
                }
                warn!(
                    "Scan completed with no matching iPixel devices found. Retrying in {}s...",
                    scan_retry_secs
                );
                std::thread::sleep(Duration::from_secs(scan_retry_secs));
                scan_retry_secs = (scan_retry_secs * 2).min(12);
                continue;
            }
            Err(e) => {
                error!(
                    "BLE scan error: {:?}. Retrying in {}s...",
                    e, scan_retry_secs
                );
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
        pinned_missing_scans = 0;

        // A different panel may have a different resolution: re-run auto-detection for it.
        if last_peer_addr
            .as_deref()
            .map(|prev| !prev.eq_ignore_ascii_case(&addr_str))
            .unwrap_or(false)
        {
            stats.dimensions_detected.store(false, Ordering::SeqCst);
        }
        last_peer_addr = Some(addr_str.clone());

        // Pin this panel for future reconnects (this boot and, if possible, across reboots).
        let is_new_pin = pinned_addr
            .as_deref()
            .map(|p| !p.eq_ignore_ascii_case(&addr_str))
            .unwrap_or(true);
        if is_new_pin && BLE_TARGET_ADDR_OVERRIDE.is_empty() {
            info!("Pinning iPixel panel {} for future reconnects", addr_str);
            pinned_addr = Some(addr_str.clone());
            if let Some(ref store) = config_store {
                if let Ok(mut store) = store.lock() {
                    store.save_ble_panel_addr(&addr_str);
                }
            }
        }

        let run_res = block_on(async {
            let negotiated_mtu = client.desc().map(|d| d.mtu()).unwrap_or(23);
            let chunk_size = (negotiated_mtu.saturating_sub(3) as usize).clamp(20, 240);
            info!(
                "Negotiated BLE MTU: {} -> Using GATT chunk size: {} bytes",
                negotiated_mtu, chunk_size
            );
            stats.chunk_size.store(chunk_size as u32, Ordering::Relaxed);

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

            let mut notify_subscribed = false;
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
                            stats_notify.dimensions_detected.store(true, Ordering::SeqCst);
                            info!("🎯 Auto-detected iPixel LED matrix resolution: {}x{} (type code 0x{:02x} / {})", w, h, type_byte, type_byte);
                        } else {
                            warn!("Unknown iPixel LED type code: 0x{:02x} ({})", type_byte, type_byte);
                        }
                    }
                });
                match notify_char.subscribe_notify(true).await {
                    Ok(_) => {
                        notify_subscribed = true;
                        info!("Successfully subscribed to iPixel notifications!");
                    }
                    Err(e) => warn!("Failed to subscribe to iPixel notifications: {:?}", e),
                }
            }

            // Initialization sequence for iPixel display: query matrix resolution with CMD 0x8001.
            // Re-query on each connection until a valid reply has been decoded (or the panel
            // changed), but not after that, to avoid waking up the stock iPixel clock on reconnects.
            // Without a notify subscription the reply cannot arrive, so skip until the next connection.
            if !stats.dimensions_detected.load(Ordering::SeqCst) {
                if notify_subscribed {
                    info!("Querying iPixel matrix resolution...");
                    write_char
                        .write_value(&make_query_time_cmd(12, 0, 0), false)
                        .await?;
                    esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
                } else {
                    warn!("Skipping iPixel resolution query (notifications unavailable); will retry on reconnect");
                }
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
            // Commands already taken off the channel, in execution order (older than anything in rx).
            let mut backlog: VecDeque<BleCommand> = VecDeque::new();

            // Command and frame blast loop
            loop {
                // Move everything queued so far into the backlog *before* reading the coalesced
                // control slots. send_command clears a slot before queueing a newer command of the
                // same kind, so a slot value seen here is newer than every command already in the
                // backlog (anything queued after this point stays in rx and runs later, in order).
                backlog.extend(rx.try_iter());

                // Run coalesced control commands first and discard the backlog commands they
                // supersede, so stale queued items cannot undo them (e.g. an old frame re-enabling
                // DIY mode and lighting the panel after a coalesced power-off).
                let p_pwr = stats.pending_power.swap(-1, Ordering::SeqCst);
                let p_brt = stats.pending_brightness.swap(-1, Ordering::SeqCst);
                if p_pwr >= 0 || p_brt >= 0 {
                    let queued: Vec<BleCommand> = backlog.drain(..).collect();
                    let mut dropped = 0usize;
                    for c in queued {
                        let stale = match c {
                            BleCommand::SetPower(_) => p_pwr >= 0,
                            BleCommand::SetBrightness(_) => p_brt >= 0,
                            BleCommand::FrameRgb { .. } | BleCommand::FramePng(_) => p_pwr == 0,
                            _ => false,
                        };
                        if stale {
                            if matches!(c, BleCommand::FrameRgb { .. }) {
                                stats.frames_superseded.fetch_add(1, Ordering::Relaxed);
                            }
                            dropped += 1;
                        } else {
                            backlog.push_back(c);
                        }
                    }
                    if p_brt >= 0 {
                        backlog.push_front(BleCommand::SetBrightness(p_brt as u8));
                    }
                    if p_pwr >= 0 {
                        backlog.push_front(BleCommand::SetPower(p_pwr != 0));
                    }
                    if dropped > 0 {
                        info!("Discarded {} stale queued BLE command(s) superseded by coalesced controls", dropped);
                    }
                }

                let mut cmd = if let Some(next) = backlog.pop_front() {
                    next
                } else {
                    // Nothing in the backlog and the previous command is finished. If rx is also
                    // empty, every frame counted in `q` (loaded first: frames are counted only
                    // after being queued) has been sent or superseded, so none is in flight.
                    let q = stats.frames_queued.load(Ordering::SeqCst);
                    let polled = match rx.try_recv() {
                        Ok(c) => Ok(c),
                        Err(TryRecvError::Empty) => {
                            stats.frames_idle_seq.store(q, Ordering::SeqCst);
                            rx.recv_timeout(Duration::from_millis(200))
                        }
                        Err(TryRecvError::Disconnected) => {
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
                        }
                    };
                    match polled {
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
                };

                // Drain any queued stale frames so the worker only processes the newest data.
                // Stop at the first non-FrameRgb command (e.g. SetPower or SetBrightness) and run it
                // next, so it keeps its order relative to the frames. Only pull from rx once the
                // backlog is empty, so a newer frame never jumps ahead of older commands.
                if matches!(cmd, BleCommand::FrameRgb { .. }) {
                    while matches!(backlog.front(), Some(BleCommand::FrameRgb { .. })) {
                        cmd = backlog.pop_front().unwrap();
                        stats.frames_superseded.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if matches!(cmd, BleCommand::FrameRgb { .. }) && backlog.is_empty() {
                    while let Ok(newer) = rx.try_recv() {
                        if matches!(newer, BleCommand::FrameRgb { .. }) {
                            cmd = newer;
                            stats.frames_superseded.fetch_add(1, Ordering::Relaxed);
                        } else {
                            backlog.push_back(newer);
                            break;
                        }
                    }
                }

                let is_frame = matches!(cmd, BleCommand::FrameRgb { .. });
                let blast_start = std::time::Instant::now();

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
                            if let Err(e) = write_char
                                .write_value(&make_diy_mode_cmd(true), false)
                                .await
                            {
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
                                    anyhow::bail!(
                                        "Failed to write GATT chunk after 5 retries: {:?}",
                                        e
                                    );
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
                if is_frame {
                    stats.frame_blasts.fetch_add(1, Ordering::Relaxed);
                    stats
                        .frame_blast_ms_total
                        .fetch_add(blast_start.elapsed().as_millis() as u32, Ordering::Relaxed);
                    stats
                        .frame_bytes_total
                        .fetch_add(total_bytes as u32, Ordering::Relaxed);
                }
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
