//! Start-up. Sprint 1 builds it; for now it works out the places the Gateway
//! would use and, in test builds, runs the test safeguard on them.

pub(crate) mod places;
#[cfg(debug_assertions)]
pub(crate) mod safeguard;
