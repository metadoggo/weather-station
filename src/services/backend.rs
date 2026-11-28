use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use log::*;
use serde::{Deserialize, Serialize};

use crate::config::{
    MESSAGE_BASE_DISPLAY_SECS, MESSAGE_EXTRA_PER_MSG_SECS, PRESENCE_REPORT_INTERVAL_SECS,
    WEATHER_DISPLAY_INTERVAL_SECS,
};
use crate::ipixel::protocol::TextSegment;
use crate::services::backoff::ExponentialBackoff;
use crate::services::http::{http_post_json, http_sse_stream};
use crate::wifi::WifiManager;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveMessage {
    pub id: String,
    pub text: String,
    pub color: [u8; 3],
    pub speed: u8,
    pub starts_at: i64,
    pub expires_at: i64,
}

impl ActiveMessage {
    pub fn is_active_at(&self, now_epoch: i64) -> bool {
        now_epoch >= self.starts_at && now_epoch < self.expires_at
    }
}

#[derive(Debug, Clone, Default)]
pub struct PresenceSnapshot {
    pub is_present: bool,
    pub distance_cm: u16,
    pub energy: u16,
    pub display_power: bool,
    pub matrix_width: usize,
    pub matrix_height: usize,
}

#[derive(Serialize)]
struct HeartbeatRequest<'a> {
    station_id: &'a str,
    is_present: bool,
    distance_cm: u16,
    energy: u16,
    display_power: bool,
    matrix_width: usize,
    matrix_height: usize,
    ip_addr: Option<&'a str>,
}

#[derive(Deserialize)]
struct WireMessage {
    id: String,
    text: String,
    color: String,
    speed: u8,
    starts_at: i64,
    expires_at: i64,
}

#[derive(Deserialize)]
struct MessagesEnvelope {
    #[serde(default)]
    messages: Vec<WireMessage>,
}

pub fn parse_hex_color(hex: &str) -> [u8; 3] {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    [255, 204, 0] // Default warm amber
}

pub fn parse_messages_envelope(json_str: &str) -> anyhow::Result<Vec<ActiveMessage>> {
    let env: MessagesEnvelope = serde_json::from_str(json_str)?;
    Ok(env
        .messages
        .into_iter()
        .map(|m| ActiveMessage {
            id: m.id,
            text: m.text,
            color: parse_hex_color(&m.color),
            speed: m.speed.clamp(1, 100),
            starts_at: m.starts_at,
            expires_at: m.expires_at,
        })
        .collect())
}

/// Computes message slot duration: 15s for 1 message + 10s per additional message.
pub fn message_display_duration_secs(active_count: usize) -> u64 {
    if active_count == 0 {
        return 0;
    }
    MESSAGE_BASE_DISPLAY_SECS + MESSAGE_EXTRA_PER_MSG_SECS * (active_count.saturating_sub(1) as u64)
}

#[derive(Clone)]
pub struct BackendSyncService {
    presence: Arc<Mutex<PresenceSnapshot>>,
    messages: Arc<Mutex<Vec<ActiveMessage>>>,
    wakeup: Arc<(Mutex<bool>, Condvar)>,
    sse_reset: Arc<AtomicBool>,
}

impl BackendSyncService {
    pub fn new() -> Self {
        Self {
            presence: Arc::new(Mutex::new(PresenceSnapshot {
                matrix_width: 96,
                matrix_height: 32,
                ..Default::default()
            })),
            messages: Arc::new(Mutex::new(Vec::new())),
            wakeup: Arc::new((Mutex::new(false), Condvar::new())),
            sse_reset: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn update_presence(&self, snapshot: PresenceSnapshot, state_changed: bool) {
        *self.presence.lock().unwrap() = snapshot;
        if state_changed {
            let (lock, cvar) = &*self.wakeup;
            *lock.lock().unwrap() = true;
            cvar.notify_all();
        }
    }

    pub fn notify_config_changed(&self) {
        self.sse_reset.store(true, Ordering::SeqCst);
        let (lock, cvar) = &*self.wakeup;
        *lock.lock().unwrap() = true;
        cvar.notify_all();
    }

    pub fn current_messages(&self) -> Vec<ActiveMessage> {
        self.messages.lock().unwrap().clone()
    }

    pub fn start_workers(&self, wifi_mgr: Arc<WifiManager>) -> anyhow::Result<()> {
        // 1. Periodic & transition presence heartbeat thread
        let presence_ref = self.presence.clone();
        let messages_hb = self.messages.clone();
        let wakeup_hb = self.wakeup.clone();
        let wifi_hb = wifi_mgr.clone();

        std::thread::Builder::new()
            .name("backend_heartbeat".into())
            .stack_size(12288)
            .spawn(move || {
                let mut backoff = ExponentialBackoff::from_secs(5, PRESENCE_REPORT_INTERVAL_SECS);
                loop {
                    let cfg = wifi_hb.backend_config();
                    let wifi_st = wifi_hb.status();

                    if !wifi_st.is_connected || !cfg.is_configured() {
                        let (lock, cvar) = &*wakeup_hb;
                        let guard = lock.lock().unwrap();
                        let (mut g, _) = cvar
                            .wait_timeout_while(guard, Duration::from_secs(5), |w| !*w)
                            .unwrap();
                        *g = false;
                        continue;
                    }

                    let snap = presence_ref.lock().unwrap().clone();
                    let url = format!("{}/api/station/heartbeat", cfg.url);
                    let req = HeartbeatRequest {
                        station_id: &cfg.station_id,
                        is_present: snap.is_present,
                        distance_cm: snap.distance_cm,
                        energy: snap.energy,
                        display_power: snap.display_power,
                        matrix_width: snap.matrix_width,
                        matrix_height: snap.matrix_height,
                        ip_addr: wifi_st.sta_ip.as_deref(),
                    };

                    let wait_dur = match serde_json::to_string(&req)
                        .map_err(anyhow::Error::from)
                        .and_then(|body| {
                            http_post_json(&url, Some(&cfg.api_key), &body)
                        }) {
                        Ok(resp_str) => {
                            if let Ok(parsed) = parse_messages_envelope(&resp_str) {
                                *messages_hb.lock().unwrap() = parsed;
                            }
                            backoff.success();
                            Duration::from_secs(PRESENCE_REPORT_INTERVAL_SECS)
                        }
                        Err(e) => {
                            let delay = backoff.fail();
                            warn!("Backend heartbeat failed: {:?}. Retrying in {:?}", e, delay);
                            delay
                        }
                    };

                    let (lock, cvar) = &*wakeup_hb;
                    let guard = lock.lock().unwrap();
                    let (mut g, _) = cvar
                        .wait_timeout_while(guard, wait_dur, |w| !*w)
                        .unwrap();
                    *g = false;
                }
            })?;

        // 2. Real-time SSE listener thread for instant message updates
        let messages_sse = self.messages.clone();
        let sse_reset = self.sse_reset.clone();
        let wifi_sse = wifi_mgr;

        std::thread::Builder::new()
            .name("backend_sse".into())
            .stack_size(12288)
            .spawn(move || {
                let mut backoff = ExponentialBackoff::from_secs(2, 60);
                loop {
                    sse_reset.store(false, Ordering::SeqCst);
                    let cfg = wifi_sse.backend_config();
                    if !wifi_sse.is_connected() || !cfg.is_configured() {
                        std::thread::sleep(Duration::from_secs(3));
                        continue;
                    }

                    let url = format!(
                        "{}/api/station/events?station_id={}",
                        cfg.url, cfg.station_id
                    );
                    let res = http_sse_stream(&url, Some(&cfg.api_key), &sse_reset, |event, data| {
                        if event == "snapshot" || event == "messages" {
                            match parse_messages_envelope(data) {
                                Ok(parsed) => {
                                    info!(
                                        "📨 SSE '{}' received ({} scheduled message(s))",
                                        event,
                                        parsed.len()
                                    );
                                    *messages_sse.lock().unwrap() = parsed;
                                }
                                Err(e) => {
                                    warn!("Failed to parse SSE '{}' payload: {:?}", event, e);
                                }
                            }
                        }
                    });

                    match res {
                        Ok(()) => {
                            backoff.success();
                        }
                        Err(e) => {
                            let delay = backoff.fail();
                            warn!("Backend SSE disconnected: {:?}. Reconnecting in {:?}", e, delay);
                            std::thread::sleep(delay);
                        }
                    }
                }
            })?;

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DisplayMode {
    Weather,
    Message,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayAction {
    RenderWeather { force_redraw: bool },
    SendMessage { segments: Vec<TextSegment>, speed: u8 },
    HoldMessage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MessageBatchSignature {
    items: Vec<(String, String, [u8; 3], u8)>,
}

impl MessageBatchSignature {
    fn from_active(msgs: &[&ActiveMessage]) -> Self {
        Self {
            items: msgs
                .iter()
                .map(|m| (m.id.clone(), m.text.clone(), m.color, m.speed))
                .collect(),
        }
    }
}

/// Alternates between Weather (15s) and one combined scrolling Message strip
/// (`15 + 10 * (N - 1)` seconds for N concurrently active messages).
pub struct DisplayPhaseController {
    mode: DisplayMode,
    phase_started_at: Instant,
    last_sent: Option<MessageBatchSignature>,
}

impl DisplayPhaseController {
    pub fn new() -> Self {
        Self {
            mode: DisplayMode::Weather,
            phase_started_at: Instant::now(),
            last_sent: None,
        }
    }

    pub fn reset(&mut self) {
        self.mode = DisplayMode::Weather;
        self.phase_started_at = Instant::now();
        self.last_sent = None;
    }

    pub fn tick(
        &mut self,
        now_instant: Instant,
        now_epoch: i64,
        messages: &[ActiveMessage],
        display_on: bool,
        is_ap_active: bool,
        ble_reconnected: bool,
    ) -> DisplayAction {
        if !display_on || is_ap_active {
            self.mode = DisplayMode::Weather;
            self.phase_started_at = now_instant;
            self.last_sent = None;
            return DisplayAction::RenderWeather { force_redraw: false };
        }

        let active_now: Vec<&ActiveMessage> = messages
            .iter()
            .filter(|m| m.is_active_at(now_epoch))
            .collect();

        if active_now.is_empty() {
            let was_message = self.mode == DisplayMode::Message;
            self.mode = DisplayMode::Weather;
            self.last_sent = None;
            if was_message {
                self.phase_started_at = now_instant;
            }
            return DisplayAction::RenderWeather {
                force_redraw: was_message,
            };
        }

        let sig = MessageBatchSignature::from_active(&active_now);
        let speed = active_now[0].speed;
        let msg_duration = Duration::from_secs(message_display_duration_secs(active_now.len()));

        let build_segments = || -> Vec<TextSegment> {
            active_now
                .iter()
                .map(|m| TextSegment {
                    text: m.text.clone(),
                    color: m.color,
                })
                .collect()
        };

        match self.mode {
            DisplayMode::Weather => {
                if now_instant.duration_since(self.phase_started_at)
                    >= Duration::from_secs(WEATHER_DISPLAY_INTERVAL_SECS)
                {
                    self.mode = DisplayMode::Message;
                    self.phase_started_at = now_instant;
                    self.last_sent = Some(sig);
                    DisplayAction::SendMessage {
                        segments: build_segments(),
                        speed,
                    }
                } else {
                    DisplayAction::RenderWeather { force_redraw: false }
                }
            }
            DisplayMode::Message => {
                if now_instant.duration_since(self.phase_started_at) >= msg_duration {
                    self.mode = DisplayMode::Weather;
                    self.phase_started_at = now_instant;
                    self.last_sent = None;
                    DisplayAction::RenderWeather { force_redraw: true }
                } else if ble_reconnected || self.last_sent.as_ref() != Some(&sig) {
                    self.phase_started_at = now_instant;
                    self.last_sent = Some(sig);
                    DisplayAction::SendMessage {
                        segments: build_segments(),
                        speed,
                    }
                } else {
                    DisplayAction::HoldMessage
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_msg(id: &str, text: &str, color: [u8; 3], starts_at: i64, expires_at: i64) -> ActiveMessage {
        ActiveMessage {
            id: id.to_string(),
            text: text.to_string(),
            color,
            speed: 65,
            starts_at,
            expires_at,
        }
    }

    #[test]
    fn test_message_duration_scaling() {
        assert_eq!(message_display_duration_secs(0), 0);
        assert_eq!(message_display_duration_secs(1), 15);
        assert_eq!(message_display_duration_secs(2), 25);
        assert_eq!(message_display_duration_secs(3), 35);
    }

    #[test]
    fn test_parse_hex_and_envelope() {
        assert_eq!(parse_hex_color("#38BDF8"), [0x38, 0xBD, 0xF8]);
        assert_eq!(parse_hex_color("invalid"), [255, 204, 0]);

        let json = r##"{"server_time":1000,"messages":[{"id":"1","text":"Hi","color":"#22C55E","speed":80,"starts_at":900,"expires_at":1200}]}"##;
        let parsed = parse_messages_envelope(json).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].color, [0x22, 0xC5, 0x5E]);
        assert!(parsed[0].is_active_at(1000));
        assert!(!parsed[0].is_active_at(1200));
    }

    #[test]
    fn test_phase_controller_single_and_multi_message_alternation() {
        let mut ctrl = DisplayPhaseController::new();
        let t0 = Instant::now();
        let msgs = vec![
            sample_msg("1", "First", [255, 0, 0], 100, 200),
            sample_msg("2", "Second", [0, 255, 0], 100, 200),
        ];

        // Initially in Weather
        assert_eq!(
            ctrl.tick(t0, 110, &msgs, true, false, false),
            DisplayAction::RenderWeather { force_redraw: false }
        );

        // At +15s, transitions to Message with both active segments
        let t15 = t0 + Duration::from_secs(15);
        match ctrl.tick(t15, 125, &msgs, true, false, false) {
            DisplayAction::SendMessage { segments, .. } => assert_eq!(segments.len(), 2),
            other => panic!("expected SendMessage, got {:?}", other),
        }

        // At +30s (15s into Message), 2 messages get 25s -> still HoldMessage!
        let t30 = t15 + Duration::from_secs(15);
        assert_eq!(
            ctrl.tick(t30, 140, &msgs, true, false, false),
            DisplayAction::HoldMessage
        );

        // At +40s (25s into Message), switches back to Weather with force_redraw
        let t40 = t15 + Duration::from_secs(25);
        assert_eq!(
            ctrl.tick(t40, 150, &msgs, true, false, false),
            DisplayAction::RenderWeather { force_redraw: true }
        );
    }

    #[test]
    fn test_mid_window_expiry_returns_to_weather_immediately() {
        let mut ctrl = DisplayPhaseController::new();
        let t0 = Instant::now();
        let msgs = vec![sample_msg("1", "Urgent", [255, 255, 255], 100, 120)];

        let t15 = t0 + Duration::from_secs(15);
        assert!(matches!(
            ctrl.tick(t15, 115, &msgs, true, false, false),
            DisplayAction::SendMessage { .. }
        ));

        // Message expires at epoch 120 while still inside the 15s message window
        let t21 = t15 + Duration::from_secs(6);
        assert_eq!(
            ctrl.tick(t21, 120, &msgs, true, false, false),
            DisplayAction::RenderWeather { force_redraw: true }
        );
    }
}
