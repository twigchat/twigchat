use std::time::Duration;

const INITIAL_DELAY: Duration = Duration::from_secs(1);
const MAX_DELAY: Duration = Duration::from_secs(30);
const RESET_AFTER: Duration = Duration::from_secs(30);

pub(super) struct ReconnectBackoff {
    next_delay: Duration,
}

impl Default for ReconnectBackoff {
    fn default() -> Self {
        Self {
            next_delay: INITIAL_DELAY,
        }
    }
}

impl ReconnectBackoff {
    pub fn after_disconnect(&mut self, connection_duration: Duration) -> Duration {
        if connection_duration >= RESET_AFTER {
            self.next_delay = INITIAL_DELAY;
        }
        let delay = self.next_delay;
        self.next_delay = (delay * 2).min(MAX_DELAY);
        delay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_connections_back_off_to_the_cap_and_a_stable_connection_resets_it() {
        let mut backoff = ReconnectBackoff::default();
        for seconds in [1, 2, 4, 8, 16, 30, 30] {
            assert_eq!(
                backoff.after_disconnect(Duration::ZERO),
                Duration::from_secs(seconds)
            );
        }
        assert_eq!(backoff.after_disconnect(RESET_AFTER), INITIAL_DELAY);
        assert_eq!(backoff.after_disconnect(Duration::ZERO), INITIAL_DELAY * 2);
    }
}
