//! Pure fitting rules for graphics-card memory: S-12's plan, estimate and
//! out-of-memory retries. Exposed through `lib.rs`'s flat facade.

mod retry;

pub use self::retry::{MAX_RETRIES, Plan, Step, out_of_memory};
