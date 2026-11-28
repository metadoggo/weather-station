use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use log::*;
use serde::Serialize;

use crate::config::PRESENCE_REPORT_INTERVAL_SECS;
use crate::services::backoff::ExponentialBackoff;
use crate::services::http::http_post_json;
use crate::wifi::WifiManager;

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

#[derive(Clone)]
pub struct BackendSyncService {
    presence: Arc<Mutex<PresenceSnapshot>>,
    wakeup: Arc<(Mutex<bool>, Condvar)>,
}

impl BackendSyncService {
    pub fn new() -> Self {
        Self {
            presence: Arc::new(Mutex::new(PresenceSnapshot {
                matrix_width: 96,
                matrix_height: 32,
                ..Default::default()
            })),
            wakeup: Arc::new((Mutex::new(false), Condvar::new())),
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
        let (lock, cvar) = &*self.wakeup;
        *lock.lock().unwrap() = true;
        cvar.notify_all();
    }

    pub fn start_workers(&self, wifi_mgr: Arc<WifiManager>) -> anyhow::Result<()> {
        let presence_ref = self.presence.clone();
        let wakeup_hb = self.wakeup.clone();
        let wifi_hb = wifi_mgr;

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
                        Ok(_) => {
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

        Ok(())
    }
}
