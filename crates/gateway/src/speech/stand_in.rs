//! The test-only stand-in for the speech runtime (PLAN-32.md question 9,
//! R-49). A test build started with
//! `RUNVIL_GATEWAY_TEST_SPEECH_STAND_IN=<runtime zip's sha256>,<voice-activity file's sha256>`
//! checks those two files against these pins instead of the fixed ones,
//! and runs a scripted decoder and a loudness detector instead of opening
//! the runtime (milestone 20.6 wires it). A release build never reads the
//! switch, and the scripted parts are not in it.

#[cfg(debug_assertions)]
mod scripted;

#[cfg(debug_assertions)]
#[cfg_attr(not(test), expect(unused_imports, reason = "used from milestone 20.6"))]
pub(crate) use scripted::{Loudness, StandInFactory};

/// The test-only switch (R-49).
#[cfg(debug_assertions)]
const VARIABLE: &str = "RUNVIL_GATEWAY_TEST_SPEECH_STAND_IN";

/// The stand-in's pins, lowercase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pins {
    /// The stand-in runtime zip's SHA-256.
    pub(crate) runtime: String,
    /// The stand-in voice-activity file's SHA-256.
    pub(crate) voice_activity: String,
}

/// The stand-in's pins when this is a test build started with the switch;
/// `None` otherwise, and always in a release build.
pub(crate) fn pins() -> Option<Pins> {
    #[cfg(debug_assertions)]
    let value = std::env::var(VARIABLE).ok();
    #[cfg(not(debug_assertions))]
    let value: Option<String> = None;
    pins_of(value.as_deref(), cfg!(debug_assertions))
}

/// The pins `value` names (two SHA-256s, a comma between): only in a test
/// build (`test_build`), and only when both are 64 hexadecimal digits.
fn pins_of(value: Option<&str>, test_build: bool) -> Option<Pins> {
    if !test_build {
        return None;
    }
    let (runtime, voice_activity) = value?.split_once(',')?;
    let pin = |text: &str| {
        let text = text.trim();
        (text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| text.to_ascii_lowercase())
    };
    Some(Pins {
        runtime: pin(runtime)?,
        voice_activity: pin(voice_activity)?,
    })
}

#[cfg(test)]
#[path = "stand_in-tests.rs"]
mod tests;
