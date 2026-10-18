use std::time::Duration;
use log::*;

/// Exponential backoff controller for resilient remote network operations.
///
/// Features:
/// - Starts with `min_delay` and doubles after each failure up to `max_delay`.
/// - Tracks failure count for informative logging.
/// - Resets cleanly on `success()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExponentialBackoff {
    pub min_delay: Duration,
    pub max_delay: Duration,
    pub current_delay: Duration,
    pub failures: u32,
}

impl ExponentialBackoff {
    /// Creates a new ExponentialBackoff with specified minimum and maximum delays.
    pub fn new(min_delay: Duration, max_delay: Duration) -> Self {
        Self {
            min_delay,
            max_delay,
            current_delay: min_delay,
            failures: 0,
        }
    }

    /// Convenience constructor using integer seconds.
    pub fn from_secs(min_secs: u64, max_secs: u64) -> Self {
        Self::new(Duration::from_secs(min_secs), Duration::from_secs(max_secs))
    }

    /// Registers a failure, increments the counter, returns the delay to wait,
    /// and doubles the delay for the subsequent failure (saturating at `max_delay`).
    pub fn fail(&mut self) -> Duration {
        self.failures = self.failures.saturating_add(1);
        let delay_to_wait = self.current_delay;

        // Double delay for next attempt: current * 2, capped at max_delay
        let next_millis = (self.current_delay.as_millis() as u64)
            .saturating_mul(2);
        self.current_delay = Duration::from_millis(next_millis).min(self.max_delay);

        delay_to_wait
    }

    /// Registers a success, resetting failures and current delay back to `min_delay`.
    pub fn success(&mut self) {
        self.current_delay = self.min_delay;
        self.failures = 0;
    }

    /// Returns the number of consecutive failures so far.
    pub fn failures(&self) -> u32 {
        self.failures
    }
}

/// Executes an operation with exponential backoff retries up to `max_attempts`.
pub fn retry_with_backoff<T, F>(
    op_name: &str,
    mut backoff: ExponentialBackoff,
    max_attempts: usize,
    mut op: F,
) -> anyhow::Result<T>
where
    F: FnMut() -> anyhow::Result<T>,
{
    let mut attempt = 0;
    loop {
        attempt += 1;
        match op() {
            Ok(val) => {
                backoff.success();
                return Ok(val);
            }
            Err(e) => {
                let delay = backoff.fail();
                if attempt >= max_attempts {
                    warn!(
                        "[{}] Attempt {}/{} failed: {:?}. Maximum attempts reached.",
                        op_name, attempt, max_attempts, e
                    );
                    return Err(e);
                }
                warn!(
                    "[{}] Attempt {}/{} failed: {:?}. Retrying in {:?} (exponential backoff)...",
                    op_name, attempt, max_attempts, e, delay
                );
                std::thread::sleep(delay);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backoff_doubling_and_cap() {
        let mut b = ExponentialBackoff::from_secs(2, 20);
        assert_eq!(b.failures(), 0);

        // Attempt 1 fails -> delay is 2s, next is 4s
        assert_eq!(b.fail(), Duration::from_secs(2));
        assert_eq!(b.failures(), 1);

        // Attempt 2 fails -> delay is 4s, next is 8s
        assert_eq!(b.fail(), Duration::from_secs(4));
        assert_eq!(b.failures(), 2);

        // Attempt 3 fails -> delay is 8s, next is 16s
        assert_eq!(b.fail(), Duration::from_secs(8));
        assert_eq!(b.failures(), 3);

        // Attempt 4 fails -> delay is 16s, next is capped at 20s
        assert_eq!(b.fail(), Duration::from_secs(16));
        assert_eq!(b.failures(), 4);

        // Attempt 5 fails -> delay is capped at 20s
        assert_eq!(b.fail(), Duration::from_secs(20));
        assert_eq!(b.failures(), 5);

        // Success resets
        b.success();
        assert_eq!(b.failures(), 0);
        assert_eq!(b.fail(), Duration::from_secs(2));
    }
}
