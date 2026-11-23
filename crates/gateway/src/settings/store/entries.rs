//! The text of `gateway.secrets.toml` (S-2.13): one `[[key]]` table per
//! saved key, read leniently (a field of the wrong kind reads as absent, so
//! that key alone cannot be read) and written whole.

use std::fmt::Write as _;

use crate::settings::profiles::toml_string;

/// One saved key as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// The setting it belongs to, such as `hf.token`.
    pub(super) setting: String,
    /// The format version.
    pub(super) version: Option<i64>,
    /// The nonce, as hexadecimal.
    pub(super) nonce: Option<String>,
    /// The encrypted value with its tag, as hexadecimal.
    pub(super) sealed: Option<String>,
    /// When it was saved (RFC 3339).
    pub(super) saved: Option<String>,
}

/// The entries in `text`, in order; an entry with no `setting` text is left
/// out. Why, when `text` is not TOML or its `key` is not a list of tables.
pub(super) fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let table: toml::Table =
        toml::from_str(text).map_err(|error| error.message().trim().to_owned())?;
    let Some(list) = table.get("key") else {
        return Ok(Vec::new());
    };
    let list = list
        .as_array()
        .ok_or_else(|| "`key` is not a list of entries".to_owned())?;
    Ok(list
        .iter()
        .filter_map(toml::Value::as_table)
        .filter_map(|item| {
            let text = |name: &str| {
                item.get(name)
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
            };
            Some(Entry {
                setting: text("setting")?,
                version: item.get("version").and_then(toml::Value::as_integer),
                nonce: text("nonce"),
                sealed: text("sealed"),
                saved: text("saved"),
            })
        })
        .collect())
}

/// The file's text for `entries`.
pub(super) fn render(entries: &[Entry]) -> String {
    let mut text = String::from(
        "# Keys entered on the Settings page, encrypted with the key in\n\
         # secret.key (S-2.13). Written by the Gateway: a key changed by hand\n\
         # can no longer be read and must be entered again.\n",
    );
    for entry in entries {
        // Writing to a `String` cannot fail.
        let _ = write!(
            text,
            "\n[[key]]\nsetting = {}\n",
            toml_string(&entry.setting)
        );
        if let Some(version) = entry.version {
            let _ = writeln!(text, "version = {version}");
        }
        for (name, value) in [
            ("nonce", &entry.nonce),
            ("sealed", &entry.sealed),
            ("saved", &entry.saved),
        ] {
            if let Some(value) = value {
                let _ = writeln!(text, "{name} = {}", toml_string(value));
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Entry, parse, render};

    #[test]
    fn s2_13_entries_are_written_and_read_back_field_by_field() {
        let entries = vec![
            Entry {
                setting: "endpoint.a \"b\".api_key".to_owned(),
                version: Some(1),
                nonce: Some("00".to_owned()),
                sealed: Some("ff".to_owned()),
                saved: Some("2026-11-22T00:00:00Z".to_owned()),
            },
            Entry {
                setting: "hf.token".to_owned(),
                version: None,
                nonce: None,
                sealed: Some("ab".to_owned()),
                saved: None,
            },
        ];
        assert_eq!(parse(&render(&entries)).unwrap(), entries);
        assert_eq!(parse("").unwrap(), []);
        assert!(parse("key = 1\n").is_err());
        // A field of the wrong kind reads as absent; no setting, no entry.
        let odd =
            parse("[[key]]\nsetting = \"x\"\nversion = \"1\"\n[[key]]\nversion = 1\n").unwrap();
        assert_eq!(odd.len(), 1);
        assert_eq!(odd[0].version, None);
    }
}
