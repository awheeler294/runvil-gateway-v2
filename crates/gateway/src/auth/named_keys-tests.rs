use std::fs;

use time::{Duration, OffsetDateTime};

use super::{NamedKeys, Revoked, hex_encode, sha256};
use crate::http::key::Named;
use crate::llama::scratch::Scratch;

/// The file in `scratch`.
fn file(scratch: &Scratch) -> std::path::PathBuf {
    scratch.join("api-keys.toml")
}

fn is_lower_hex(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[test]
fn s3_16_a_key_is_rvgw_and_48_hex_and_only_its_hash_is_in_the_file() {
    let scratch = Scratch::new("s3_16_only_the_hash");
    let keys = NamedKeys::load(file(&scratch));
    let created = keys.create("Hermes", None).unwrap();
    let key = created.key.as_str().to_owned();
    let digits = key.strip_prefix("rvgw-").unwrap();
    assert_eq!(digits.len(), 48);
    assert!(is_lower_hex(digits), "{digits}");
    let chars: Vec<char> = key.chars().collect();
    let hint = format!(
        "{}\u{2026}{}",
        chars[..3].iter().collect::<String>(),
        chars[chars.len() - 4..].iter().collect::<String>()
    );
    assert_eq!(created.row.hint, hint);
    assert_eq!(created.row.name, "Hermes");
    assert_eq!(created.row.expires_at, None);
    assert!(!created.row.expired);
    // Ids: 16 hexadecimal digits.
    assert_eq!(created.row.id.len(), 16);
    assert!(is_lower_hex(&created.row.id));
    let text = fs::read_to_string(file(&scratch)).unwrap();
    assert!(!text.contains(&key), "{text}");
    assert!(!text.contains(digits), "{text}");
    assert!(
        text.contains(&hex_encode(&sha256(key.as_bytes()))),
        "{text}"
    );
    assert!(text.contains("Hermes"));
    assert!(text.contains(&created.row.id));
    // Never shown by its debug form either.
    assert!(!format!("{created:?}").contains(digits));
    assert!(!format!("{keys:?}").contains(digits));
}

#[test]
fn s3_16_s3_1_a_key_is_judged_by_its_hash_against_every_stored_one() {
    let scratch = Scratch::new("s3_16_judged_by_hash");
    let keys = NamedKeys::load(file(&scratch));
    let made: Vec<_> = (0..5)
        .map(|n| keys.create(&format!("app {n}"), None).unwrap())
        .collect();
    for created in &made {
        let Named::Valid(id) = keys.judge(created.key.as_str().as_bytes()) else {
            panic!("{} is not valid", created.row.name);
        };
        assert_eq!(id.as_str(), created.row.id);
    }
    let last = made[4].key.as_str();
    let mut changed = last.to_owned();
    changed.pop();
    changed.push(if last.ends_with('0') { '1' } else { '0' });
    for other in [changed.as_str(), "rvgw-", "", "the-key", &last[1..]] {
        assert_eq!(keys.judge(other.as_bytes()), Named::Unknown, "{other}");
    }
    // Names may repeat; ids never do.
    let twin = keys.create("app 0", None).unwrap();
    assert_ne!(twin.row.id, made[0].row.id);
    let rows = keys.rows();
    assert_eq!(rows.len(), 6);
    // Oldest first.
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(
        names,
        ["app 0", "app 1", "app 2", "app 3", "app 4", "app 0"]
    );
}

#[test]
fn s3_16_a_key_past_its_expiry_is_expired() {
    let scratch = Scratch::new("s3_16_expiry");
    let keys = NamedKeys::load(file(&scratch));
    let now = OffsetDateTime::now_utc();
    let expires = now + Duration::hours(1);
    let created = keys.create("short", Some(expires)).unwrap();
    let key = created.key.as_str().as_bytes();
    assert!(matches!(keys.judge_at(key, now), Named::Valid(_)));
    assert_eq!(keys.judge_at(key, expires), Named::Expired);
    assert_eq!(keys.judge_at(key, now + Duration::hours(2)), Named::Expired);
    let later = keys.rows_at(now + Duration::hours(2));
    assert!(later[0].expired);
    assert!(!keys.rows_at(now)[0].expired);
    let written = OffsetDateTime::parse(
        later[0].expires_at.as_deref().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    assert_eq!(written, expires);
}

#[test]
fn s3_16_revoking_takes_effect_at_once_and_leaves_the_others() {
    let scratch = Scratch::new("s3_16_revoke");
    let keys = NamedKeys::load(file(&scratch));
    let gone = keys.create("gone", None).unwrap();
    let kept = keys.create("kept", None).unwrap();
    assert_eq!(keys.revoke(&gone.row.id), Ok(Revoked::Done));
    assert_eq!(keys.judge(gone.key.as_str().as_bytes()), Named::Unknown);
    assert!(matches!(
        keys.judge(kept.key.as_str().as_bytes()),
        Named::Valid(_)
    ));
    assert_eq!(keys.revoke(&gone.row.id), Ok(Revoked::NotFound));
    assert_eq!(keys.revoke("nope"), Ok(Revoked::NotFound));
    let text = fs::read_to_string(file(&scratch)).unwrap();
    assert!(!text.contains(&gone.row.id), "{text}");
    assert!(text.contains(&kept.row.id), "{text}");
}

#[test]
fn s3_16_keys_are_read_back_at_the_next_start() {
    let scratch = Scratch::new("s3_16_read_back");
    let expires = OffsetDateTime::now_utc() + Duration::days(30);
    let (first, rows) = {
        let keys = NamedKeys::load(file(&scratch));
        let first = keys.create("one", Some(expires)).unwrap();
        keys.create("two", None).unwrap();
        (first, keys.rows())
    };
    let again = NamedKeys::load(file(&scratch));
    assert_eq!(again.rows(), rows);
    assert!(matches!(
        again.judge(first.key.as_str().as_bytes()),
        Named::Valid(_)
    ));
}

#[test]
fn s3_16_s2_33_a_failed_write_changes_nothing() {
    let scratch = Scratch::new("s3_16_failed_write");
    // A folder that cannot be made: a file has its name.
    fs::write(scratch.join("blocked"), "a file").unwrap();
    let blocked = NamedKeys::load(scratch.join("blocked").join("api-keys.toml"));
    assert!(blocked.create("x", None).is_err());
    assert!(blocked.rows().is_empty());
    // A revoke that cannot be written keeps the key working.
    let folder = scratch.join("state");
    fs::create_dir(&folder).unwrap();
    let keys = NamedKeys::load(folder.join("api-keys.toml"));
    let created = keys.create("stays", None).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    fs::write(&folder, "a file now").unwrap();
    assert!(keys.revoke(&created.row.id).is_err());
    assert!(matches!(
        keys.judge(created.key.as_str().as_bytes()),
        Named::Valid(_)
    ));
    assert!(keys.create("more", None).is_err());
    assert_eq!(keys.rows().len(), 1);
}

#[test]
fn s3_16_an_unreadable_file_works_no_key_and_is_never_overwritten() {
    let scratch = Scratch::new("s3_16_unreadable");
    let text = "this is not [ toml";
    fs::write(file(&scratch), text).unwrap();
    let keys = NamedKeys::load(file(&scratch));
    assert!(keys.rows().is_empty());
    let refused = keys.create("x", None).unwrap_err();
    assert!(refused.0.contains("api-keys.toml"), "{refused:?}");
    assert!(keys.revoke("0123456789abcdef").is_err());
    assert_eq!(fs::read_to_string(file(&scratch)).unwrap(), text);
}

#[test]
fn s3_16_two_keys_with_one_id_make_the_file_unreadable() {
    let scratch = Scratch::new("s3_16_twin_ids");
    let made = {
        let keys = NamedKeys::load(file(&scratch));
        keys.create("one", None).unwrap();
        keys.create("two", None).unwrap();
        keys.rows()
    };
    // A hand edit gives the second key the first one's id.
    let text = fs::read_to_string(file(&scratch))
        .unwrap()
        .replace(&made[1].id, &made[0].id);
    fs::write(file(&scratch), &text).unwrap();
    let keys = NamedKeys::load(file(&scratch));
    assert!(keys.rows().is_empty());
    let refused = keys.create("three", None).unwrap_err();
    assert!(refused.0.contains(&made[0].id), "{refused:?}");
    assert!(keys.revoke(&made[0].id).is_err());
    assert_eq!(fs::read_to_string(file(&scratch)).unwrap(), text);
}
