use std::sync::{Arc, Mutex};
use std::time::Duration;
use esp_idf_svc::hal::delay::FreeRtos;
use log::*;

#[derive(Debug)]
pub struct NetworkState {
    pub enabled: bool,
    pub restart_requested: bool,
}

#[derive(Clone)]
pub struct NetworkActivityController {
    inner: Arc<Mutex<NetworkState>>,
}

impl NetworkActivityController {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(NetworkState {
                enabled: initial_enabled,
                restart_requested: initial_enabled,
            })),
        }
    }

    /// Disables network activity (called when presence is NONE)
    pub fn disable_network(&self) {
        let mut state = self.inner.lock().unwrap();
        if state.enabled {
            info!("🌐 Network activity disabled (presence is NONE)");
            state.enabled = false;
        }
    }

    /// Restarts network activity (called when presence is detected)
    pub fn restart_network(&self) {
        let mut state = self.inner.lock().unwrap();
        info!("🌐 Network activity restarted (presence detected)");
        state.enabled = true;
        state.restart_requested = true;
    }

    /// Checks if network activity is currently enabled
    pub fn is_enabled(&self) -> bool {
        self.inner.lock().unwrap().enabled
    }

    /// Blocks until network activity is enabled (presence != NONE), yielding to FreeRTOS.
    pub fn wait_until_enabled(&self) {
        loop {
            {
                let mut state = self.inner.lock().unwrap();
                if state.enabled {
                    state.restart_requested = false;
                    break;
                }
            }
            FreeRtos::delay_ms(200);
        }
    }

    /// Waits for up to `duration`, yielding to FreeRTOS every 200ms.
    /// Wakes up immediately if network activity is disabled or if a restart is requested.
    /// Returns `true` if it timed out normally (meaning network remained enabled the entire duration).
    /// Returns `false` if interrupted early.
    pub fn wait_timeout_or_interrupted(&self, duration: Duration) -> bool {
        let step = Duration::from_millis(200);
        let mut remaining = duration;
        while remaining > Duration::ZERO {
            {
                let mut state = self.inner.lock().unwrap();
                if !state.enabled {
                    return false;
                }
                if state.restart_requested {
                    state.restart_requested = false;
                    return false;
                }
            }
            let sleep_chunk = remaining.min(step);
            FreeRtos::delay_ms(sleep_chunk.as_millis() as u32);
            remaining = remaining.saturating_sub(sleep_chunk);
        }
        true
    }
}
