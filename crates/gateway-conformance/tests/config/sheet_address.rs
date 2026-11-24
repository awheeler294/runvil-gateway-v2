//! Milestone 15.3 (feature 29a): `[server] cloud_models_url` (E-1.23's
//! second half). Every test Gateway gets `RUNVIL_MODELS_SHEET_URL` from the
//! harness (decision 440), so the variable decides: the setting shows
//! `source: "environment"` and cannot be changed.

use serde_json::json;

use super::sections::write;
use super::staging::{file, finish, get, refusal, start};

#[test]
fn e1_23_while_the_variable_is_set_it_decides_the_sheet_address() {
    let (home, gateway, found) = start("e1_23_sheet_address", &file(""));
    let entry = &get(&found, "/admin/settings/server")["settings"]["cloud_models_url"];
    assert_eq!(
        entry,
        &json!({"value": null,
            "default": "https://github.com/cppalliance/runvil-cloud-providers/releases/download/models/cloud-provider-models.json",
            "source": "environment", "applies": "next_download", "changeable": false})
    );
    let answer = write(
        &found,
        "PATCH",
        "server",
        &json!({"cloud_models_url": "https://example.com/sheet.json"}),
    );
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "set_by_environment"));
    assert_eq!(
        message,
        "The cloud model sheet's address is set by the environment variable RUNVIL_MODELS_SHEET_URL."
    );
    assert_eq!(
        answer.json().unwrap()["error"]["errors"][0]["pointer"],
        "/cloud_models_url"
    );
    finish(home, gateway);
}
