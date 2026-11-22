//! The latest release, kept for a day (S-13.23): an answer is kept 24
//! hours after a success and 60 seconds after a failure; `force_refresh`
//! asks again, except during a rate-limit hold (S-13.9), when a kept
//! success is still used and otherwise the hold's error is the answer,
//! kept like any failure. Checks that arrive together with nothing kept
//! share one request (OVERNIGHT-DECISIONS.md 189): one asks at a time, and
//! an answer kept while a check waited is its answer.

use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::hold::{self, Hold};
use crate::llama::github::Release;

/// How long a success is kept.
pub(crate) const KEEP_SUCCESS: Duration = Duration::from_hours(24);

/// How long a failure is kept.
pub(crate) const KEEP_FAILURE: Duration = Duration::from_secs(60);

/// Whether an answer (a success when `success`) kept for `age` is still
/// used.
pub(crate) fn fresh(success: bool, age: Duration) -> bool {
    age < if success { KEEP_SUCCESS } else { KEEP_FAILURE }
}

/// The lookup's answer.
pub(crate) type Answer = Result<Release, String>;

/// The kept answer.
#[derive(Debug, Default)]
pub(crate) struct Latest {
    /// The answer and when it came.
    kept: Mutex<Option<(Instant, Answer)>>,
    /// Held while GitHub is asked: one request at a time.
    asking: tokio::sync::Mutex<()>,
}

impl Latest {
    /// The kept answer, when it is still used.
    fn kept(&self, now: Instant) -> Option<Answer> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.as_ref()
            .filter(|(at, answer)| fresh(answer.is_ok(), now.duration_since(*at)))
            .map(|(_, answer)| answer.clone())
    }

    /// The kept answer, when it came at `since` or later and is still used.
    fn kept_since(&self, since: Instant) -> Option<Answer> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.as_ref()
            .filter(|(at, answer)| *at >= since && fresh(answer.is_ok(), at.elapsed()))
            .map(|(_, answer)| answer.clone())
    }

    /// Keeps `answer` from now and gives it back.
    pub(crate) fn keep(&self, answer: Answer) -> Answer {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        *kept = Some((Instant::now(), answer.clone()));
        answer
    }

    /// Drops the kept answer: after an install, update or switch (S-13.23).
    pub(crate) fn forget(&self) {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The latest release: kept, or from `ask` (S-13.23, S-13.9).
    pub(crate) async fn get<F>(&self, force: bool, hold: &Hold, ask: impl FnOnce() -> F) -> Answer
    where
        F: Future<Output = Answer>,
    {
        let arrived = Instant::now();
        if !force && let Some(answer) = self.kept(arrived) {
            return answer;
        }
        let _asking = self.asking.lock().await;
        if let Some(answer) = self.kept_since(arrived) {
            return answer;
        }
        let kept = self.kept(Instant::now());
        let hold_left = hold.remaining();
        match (kept, hold_left) {
            (Some(answer), _) if !force => answer,
            (Some(Ok(release)), Some(_)) => Ok(release),
            (_, Some(left)) => self.keep(Err(hold::text(left))),
            (_, None) => {
                let answer = ask().await;
                self.keep(answer)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn release(tag: &str) -> Release {
        serde_json::from_value(serde_json::json!({"tag_name": tag})).unwrap()
    }

    #[test]
    fn s13_23_kept_a_day_or_a_minute() {
        assert!(fresh(
            true,
            Duration::from_hours(24) - Duration::from_secs(1)
        ));
        assert!(!fresh(true, Duration::from_hours(24)));
        assert!(fresh(false, Duration::from_secs(59)));
        assert!(!fresh(false, Duration::from_secs(60)));
    }

    #[tokio::test]
    async fn s13_23_s13_9_force_refresh_asks_again_except_during_a_hold() {
        let latest = Latest::default();
        let hold = Hold::default();
        let first = latest
            .get(false, &hold, || async { Ok(release("b1")) })
            .await;
        assert_eq!(first.unwrap().tag_name, "b1");
        let kept = latest
            .get(false, &hold, || async { Ok(release("b2")) })
            .await;
        assert_eq!(kept.unwrap().tag_name, "b1");
        let forced = latest
            .get(true, &hold, || async { Ok(release("b2")) })
            .await;
        assert_eq!(forced.unwrap().tag_name, "b2");
        // During a hold, a kept success is used, and GitHub is not asked.
        hold.start(Duration::from_secs(60));
        let during = latest
            .get(true, &hold, || async { Err("asked".to_owned()) })
            .await;
        assert_eq!(during.unwrap().tag_name, "b2");
        // Without one, the hold's error, kept as a failure.
        let latest = Latest::default();
        let refused = latest
            .get(true, &hold, || async { Err("asked".to_owned()) })
            .await;
        assert!(refused.unwrap_err().starts_with("GitHub is rate limiting"));
    }

    /// After an install the kept latest release is dropped (S-13.23,
    /// S-13.42): the next check asks again.
    #[tokio::test]
    async fn s13_23_s13_42_a_dropped_answer_is_asked_again() {
        let latest = Latest::default();
        let hold = Hold::default();
        let first = latest
            .get(false, &hold, || async { Ok(release("b1")) })
            .await;
        assert_eq!(first.unwrap().tag_name, "b1");
        latest.forget();
        let again = latest
            .get(false, &hold, || async { Ok(release("b2")) })
            .await;
        assert_eq!(again.unwrap().tag_name, "b2");
    }

    /// OVERNIGHT-DECISIONS.md 189: checks that arrive together with nothing
    /// kept share one request.
    #[tokio::test]
    async fn s13_23_checks_arriving_together_share_one_request() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let latest = Latest::default();
        let hold = Hold::default();
        let asked = AtomicUsize::new(0);
        let ask = || async {
            asked.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(200)).await;
            Ok(release("b1"))
        };
        let (first, second, third) = tokio::join!(
            latest.get(false, &hold, ask),
            latest.get(false, &hold, ask),
            latest.get(true, &hold, ask),
        );
        assert_eq!(first.unwrap().tag_name, "b1");
        assert_eq!(second.unwrap().tag_name, "b1");
        assert_eq!(third.unwrap().tag_name, "b1");
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }
}
