//! The public address stays locked until the wrong-key slow-down is built
//! (the owner's decisions 620 and 621; milestone 18.8): nobody turns it on,
//! the owner with the sign-in cookie included, and a `gateway.toml` that
//! says `public_tunnel = true` does not start it.
//!
//! Test builds only (`debug_assertions`) may unlock it, with the
//! environment variable [`UNLOCK`] set to `1`, for the tests of what the
//! public address does; a release build has no way to unlock it.

use std::ffi::OsString;

/// Why the public address cannot be turned on yet, as the refusal, the log
/// and `GET /admin/config` say it.
pub(crate) const MESSAGE: &str =
    "The public address is not available yet: it waits for the wrong-key slow-down.";

/// How to fix the refusal.
pub(crate) const HINT: &str = "Leave server.public_tunnel off for now.";

/// The variable that unlocks the public address in test builds (set to
/// `1`); release builds never read it.
#[cfg(debug_assertions)]
pub(crate) const UNLOCK: &str = "RUNVIL_TEST_UNLOCK_PUBLIC_ADDRESS";

/// Whether the public address is locked, with the environment read through
/// `var_os`: always in a release build; in a test build unless [`UNLOCK`]
/// is `1`.
pub(crate) fn is_locked(var_os: &dyn Fn(&str) -> Option<OsString>) -> bool {
    #[cfg(debug_assertions)]
    let locked = var_os(UNLOCK).is_none_or(|value| value != "1");
    #[cfg(not(debug_assertions))]
    let locked = {
        let _ = var_os;
        true
    };
    locked
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::is_locked;

    /// The environment with only the unlocking variable, set to `value`.
    fn set(value: &'static str) -> impl Fn(&str) -> Option<OsString> {
        move |name| (name == "RUNVIL_TEST_UNLOCK_PUBLIC_ADDRESS").then(|| OsString::from(value))
    }

    #[test]
    fn d621_locked_unless_a_test_build_sets_the_variable() {
        assert!(is_locked(&|_| None));
        assert!(is_locked(&set("0")));
        assert!(is_locked(
            &|name| (name == "OTHER").then(|| OsString::from("1"))
        ));
        // Only a test build (`debug_assertions`) reads the variable.
        assert_eq!(is_locked(&set("1")), !cfg!(debug_assertions));
    }
}
