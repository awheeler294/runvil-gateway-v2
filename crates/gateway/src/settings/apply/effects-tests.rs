use super::answer;
use crate::settings::stage::review::rows::Change;
use crate::settings::view::entries::Applies;

fn change(path: &str, applies: Applies) -> Change {
    Change {
        path: path.to_owned(),
        running: serde_json::Value::Null,
        pending: serde_json::Value::Null,
        applies,
        secret: false,
    }
}

#[test]
fn s2_9_reloaded_and_restart_required_follow_the_rows() {
    assert_eq!(answer(&[]), (false, false));
    let at_once = change("local_model.n", Applies::Apply);
    let next_load = change("local_model.m.context", Applies::NextLoad);
    let next_start = change("profile.default.models", Applies::NextStart);
    let not_yet = change("local.scan_dirs", Applies::NextStart);
    assert_eq!(answer(std::slice::from_ref(&at_once)), (true, false));
    assert_eq!(answer(&[next_load]), (true, false));
    assert_eq!(answer(std::slice::from_ref(&next_start)), (false, true));
    assert_eq!(answer(&[not_yet]), (false, true));
    assert_eq!(answer(&[at_once, next_start]), (true, true));
}
