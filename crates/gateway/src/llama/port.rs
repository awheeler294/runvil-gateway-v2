//! Ports for model servers (S-1.8, S-1.9): a free port on `127.0.0.1`
//! asked of the operating system, never one handed out in the last 60
//! seconds.

use std::io;
use std::net::TcpListener;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a handed-out port is not handed out again (S-1.9).
const RECENT: Duration = Duration::from_secs(60);

/// How many times the operating system is asked (S-1.9).
const TRIES: usize = 50;

/// The failure after [`TRIES`] answers that were all handed out lately
/// (S-1.9).
pub(crate) const NO_PORT: &str = "no free port that wasn't just handed out";

/// The ports handed to model servers lately; one per Gateway.
#[derive(Debug, Default)]
pub(crate) struct Ports(Mutex<Vec<(u16, Instant)>>);

impl Ports {
    /// A free port not handed out in the last 60 seconds, now handed out.
    pub(crate) fn pick(&self) -> Result<u16, String> {
        self.pick_with(ask_system, Instant::now())
    }

    /// [`Ports::pick`], asking `ask` for a free port, at `now`.
    pub(crate) fn pick_with(
        &self,
        mut ask: impl FnMut() -> io::Result<u16>,
        now: Instant,
    ) -> Result<u16, String> {
        let mut handed = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        handed.retain(|(_, at)| now.saturating_duration_since(*at) < RECENT);
        for _ in 0..TRIES {
            let port = ask().map_err(|error| format!("cannot find a free port: {error}"))?;
            if !handed.iter().any(|(listed, _)| *listed == port) {
                handed.push((port, now));
                return Ok(port);
            }
        }
        Err(NO_PORT.to_owned())
    }
}

/// A port on `127.0.0.1` that was free a moment ago: bind port 0, read the
/// port, release it (S-1.8).
fn ask_system() -> io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{NO_PORT, Ports};

    #[test]
    fn s1_8_a_free_loopback_port_is_asked_of_the_system() {
        let ports = Ports::default();
        let port = ports.pick().unwrap();
        assert_ne!(port, 0);
        // It was free: it can be bound on the loopback address.
        drop(std::net::TcpListener::bind(("127.0.0.1", port)).unwrap());
    }

    #[test]
    fn s1_9_a_port_handed_out_in_the_last_60_seconds_is_not_handed_out_again() {
        let ports = Ports::default();
        let now = Instant::now();
        assert_eq!(ports.pick_with(|| Ok(4000), now), Ok(4000));
        let mut answers = [4000, 4000, 4001].into_iter();
        let next = || Ok(answers.next().unwrap());
        assert_eq!(
            ports.pick_with(next, now + Duration::from_secs(59)),
            Ok(4001)
        );
        // After 60 seconds the first port may be handed out again.
        assert_eq!(
            ports.pick_with(|| Ok(4000), now + Duration::from_secs(60)),
            Ok(4000)
        );
    }

    #[test]
    fn s1_9_after_50_tries_without_such_a_port_the_load_fails() {
        let ports = Ports::default();
        let now = Instant::now();
        ports.pick_with(|| Ok(5000), now).unwrap();
        let mut asked = 0;
        let found = ports.pick_with(
            || {
                asked += 1;
                Ok(5000)
            },
            now,
        );
        assert_eq!(found, Err(NO_PORT.to_owned()));
        assert_eq!(asked, 50);
    }
}
