use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use log::*;

#[derive(Debug)]
pub struct NetworkState {
    pub enabled: bool,
    pub restart_requested: bool,
}

#[derive(Clone)]
pub struct NetworkActivityController {
    inner: Arc<(Mutex<NetworkState>, Condvar)>,
}

impl NetworkActivityController {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(NetworkState {
                    enabled: initial_enabled,
                    restart_requested: initial_enabled,
                }),
                Condvar::new(),
            )),
        }
    }

    /// Disables network activity (called when presence is NONE)
    pub fn disable_network(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap();
        if state.enabled {
            info!("🌐 Network activity disabled (presence is NONE)");
            state.enabled = false;
            cvar.notify_all();
        }
    }

    /// Restarts network activity (called when presence is detected)
    pub fn restart_network(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap();
        info!("🌐 Network activity restarted (presence detected)");
        state.enabled = true;
        state.restart_requested = true;
        cvar.notify_all();
    }

    /// Checks if network activity is currently enabled
    pub fn is_enabled(&self) -> bool {
        self.inner.0.lock().unwrap().enabled
    }

    /// Blocks until network activity is enabled (presence != NONE) with zero CPU polling.
    pub fn wait_until_enabled(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap();
        while !state.enabled {
            state = cvar.wait(state).unwrap();
        }
        state.restart_requested = false;
    }

    /// Waits for up to `duration` without polling.
    /// Wakes up immediately if network activity is disabled or if a restart is requested.
    /// Returns `true` if it timed out normally (meaning network remained enabled the entire duration).
    /// Returns `false` if interrupted early.
    pub fn wait_timeout_or_interrupted(&self, duration: Duration) -> bool {
        let (lock, cvar) = &*self.inner;
        let state = lock.lock().unwrap();
        let (mut state, _res) = cvar
            .wait_timeout_while(state, duration, |s| s.enabled && !s.restart_requested)
            .unwrap();
        if !state.enabled {
            return false;
        }
        if state.restart_requested {
            state.restart_requested = false;
            return false;
        }
        true
    }
}
