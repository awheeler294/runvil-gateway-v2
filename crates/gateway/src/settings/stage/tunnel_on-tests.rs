//! S-3.21: only the owner, with the sign-in cookie, stages an edit that
//! turns the public address on; a key stages it off, or keeps it as it is.
//! Until the wrong-key slow-down is built, nobody turns it on (decision
//! 621): these S-3.21 tests unlock it as a test build may.

use serde_json::json;

use crate::http::key::{KeyId, KeyName};
use crate::http::registry::{Credential, Scope};
use crate::settings::apply::test_home::{BASE, Home, base};
use crate::settings::stage::Refusal;
use crate::settings::stage::review::by::{By, Kind};

/// The environment of a test build with the public address unlocked.
const UNLOCKED: &[(&str, &str)] = &[("RUNVIL_TEST_UNLOCK_PUBLIC_ADDRESS", "1")];

/// The caller a named key with `scope` is.
fn named(scope: Scope) -> By {
    let mut extensions = axum::http::Extensions::new();
    extensions.insert(Credential::NamedKey(KeyId(*b"0123456789abcdef"), scope));
    extensions.insert(KeyName("agent".to_owned()));
    By::of(&extensions)
}

/// [`base`] with `public_tunnel` set to `on`.
fn tunnel(on: bool) -> serde_json::Value {
    let mut config = base(1);
    config["server"]["public_tunnel"] = json!(on);
    config
}

/// Stages `config` for `caller` in `home` with the public address unlocked.
fn stage(home: &Home, config: &serde_json::Value, caller: &By) -> Result<(), Refusal> {
    home.stage_by_with(config, caller, UNLOCKED).map(|_| ())
}

#[test]
fn s3_21_staging_it_on_needs_the_sign_in_cookie() {
    let home = Home::new("s3_21_staging_on", BASE);
    for caller in [
        By::kind(Kind::GatewayKey),
        named(Scope::Admin),
        named(Scope::Stage),
    ] {
        let refused = stage(&home, &tunnel(true), &caller).unwrap_err();
        assert_eq!(refused, Refusal::SignInRequired, "{caller:?}");
        assert!(!home.next().exists());
    }
    // The owner stages it on.
    assert!(stage(&home, &tunnel(true), &By::kind(Kind::Page)).is_ok());
    // A later write by a key that keeps it on turns nothing on.
    assert!(stage(&home, &tunnel(true), &By::kind(Kind::GatewayKey)).is_ok());
    // A key may stage it off; then on again is the owner's.
    assert!(stage(&home, &tunnel(false), &named(Scope::Stage)).is_ok());
    let refused = stage(&home, &tunnel(true), &By::kind(Kind::GatewayKey)).unwrap_err();
    assert_eq!(refused, Refusal::SignInRequired);
}

#[test]
fn s3_21_a_hand_edit_that_turned_it_on_is_the_owner_s() {
    let written = BASE.replace("[server]\n", "[server]\npublic_tunnel = true\n");
    let home = Home::new("s3_21_hand_edit_on", &written);
    assert!(stage(&home, &tunnel(true), &By::kind(Kind::GatewayKey)).is_ok());
}

#[test]
fn d621_staging_it_on_is_refused_for_every_caller() {
    let home = Home::new("d621_staging_on", BASE);
    for caller in [
        By::kind(Kind::Page),
        By::kind(Kind::GatewayKey),
        named(Scope::Admin),
    ] {
        let refused = home.stage_by(&tunnel(true), &caller).unwrap_err();
        let Refusal::Rejected(refused) = refused else {
            panic!("{caller:?}: {refused:?}");
        };
        let errors = serde_json::to_value(&refused.errors).unwrap();
        assert_eq!(
            errors,
            json!([{
                "pointer": "/config/server/public_tunnel",
                "message": "The public address is not available yet: it waits for the wrong-key slow-down.",
                "hint": "Leave server.public_tunnel off for now."
            }]),
            "{caller:?}"
        );
        assert!(
            refused.message.contains("not available yet"),
            "{}",
            refused.message
        );
        assert!(!home.next().exists());
    }
    // Off, and anything else, is staged as before.
    assert!(
        home.stage_by(&tunnel(false), &By::kind(Kind::GatewayKey))
            .is_ok()
    );
}

#[test]
fn d621_a_hand_edit_that_says_on_still_lets_it_be_turned_off() {
    let written = BASE.replace("[server]\n", "[server]\npublic_tunnel = true\n");
    let home = Home::new("d621_hand_edit_on", &written);
    // Keeping what the file says turns nothing on.
    assert!(home.stage_by(&tunnel(true), &By::kind(Kind::Page)).is_ok());
    assert!(home.stage_by(&tunnel(false), &named(Scope::Stage)).is_ok());
    let refused = home
        .stage_by(&tunnel(true), &By::kind(Kind::Page))
        .unwrap_err();
    assert!(matches!(refused, Refusal::Rejected(_)), "{refused:?}");
}
