//! S-3.21: only the owner, with the sign-in cookie, stages an edit that
//! turns the public address on; a key stages it off, or keeps it as it is.

use serde_json::json;

use crate::http::key::{KeyId, KeyName};
use crate::http::registry::{Credential, Scope};
use crate::settings::apply::test_home::{BASE, Home, base};
use crate::settings::stage::Refusal;
use crate::settings::stage::review::by::{By, Kind};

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

#[test]
fn s3_21_staging_it_on_needs_the_sign_in_cookie() {
    let home = Home::new("s3_21_staging_on", BASE);
    for caller in [
        By::kind(Kind::GatewayKey),
        named(Scope::Admin),
        named(Scope::Stage),
    ] {
        let refused = home.stage_by(&tunnel(true), &caller).unwrap_err();
        assert_eq!(refused, Refusal::SignInRequired, "{caller:?}");
        assert!(!home.next().exists());
    }
    // The owner stages it on.
    assert!(home.stage_by(&tunnel(true), &By::kind(Kind::Page)).is_ok());
    // A later write by a key that keeps it on turns nothing on.
    assert!(
        home.stage_by(&tunnel(true), &By::kind(Kind::GatewayKey))
            .is_ok()
    );
    // A key may stage it off; then on again is the owner's.
    assert!(home.stage_by(&tunnel(false), &named(Scope::Stage)).is_ok());
    let refused = home
        .stage_by(&tunnel(true), &By::kind(Kind::GatewayKey))
        .unwrap_err();
    assert_eq!(refused, Refusal::SignInRequired);
}

#[test]
fn s3_21_a_hand_edit_that_turned_it_on_is_the_owner_s() {
    let written = BASE.replace("[server]\n", "[server]\npublic_tunnel = true\n");
    let home = Home::new("s3_21_hand_edit_on", &written);
    assert!(
        home.stage_by(&tunnel(true), &By::kind(Kind::GatewayKey))
            .is_ok()
    );
}
