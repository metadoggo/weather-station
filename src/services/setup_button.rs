use std::sync::Arc;
use std::time::{Duration, Instant};

use esp_idf_hal::gpio::{Gpio9, PinDriver, Pull};
use log::*;

use crate::config::SETUP_BUTTON_HOLD_SECS;
use crate::wifi::WifiManager;

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Watches the BOOT button (GPIO9, active low) and starts the setup hotspot when it is held for
/// `SETUP_BUTTON_HOLD_SECS`. GPIO9 is a strapping pin: it is only read here, after boot, as an
/// input with the internal pull-up enabled.
pub fn spawn_setup_button_task(pin: Gpio9, wifi_mgr: Arc<WifiManager>) -> anyhow::Result<()> {
    let mut button = PinDriver::input(pin)?;
    button.set_pull(Pull::Up)?;
    std::thread::Builder::new()
        .name("setup_button".into())
        .stack_size(4096)
        .spawn(move || {
            let hold = Duration::from_secs(SETUP_BUTTON_HOLD_SECS);
            let mut pressed_since: Option<Instant> = None;
            let mut fired = false;
            loop {
                std::thread::sleep(POLL_INTERVAL);
                if button.is_high() {
                    pressed_since = None;
                    fired = false;
                    continue;
                }
                let since = *pressed_since.get_or_insert_with(Instant::now);
                if !fired && since.elapsed() >= hold {
                    fired = true; // One trigger per press; release before the next.
                    info!(
                        "🔘 BOOT button held for {}s: starting setup hotspot",
                        SETUP_BUTTON_HOLD_SECS
                    );
                    if let Err(e) = wifi_mgr.start_setup_window() {
                        warn!("Could not start setup hotspot: {}", e);
                    }
                }
            }
        })?;
    info!(
        "🔘 Hold the BOOT button (GPIO9) for {}s to start the setup hotspot",
        SETUP_BUTTON_HOLD_SECS
    );
    Ok(())
}
