//! `${NAME}` references in a staged edit (S-2.7; OVERNIGHT-DECISIONS.md
//! 398, 406): one may be written only by a hand edit of `gateway.toml`, in
//! any setting, since it sends a value of the environment or `.env` to
//! wherever it is put. A staged write may send back a reference the
//! current settings (the staged edit when one is staged, else the file on
//! disk; decision 379) already hold in the same place, unchanged (a round
//! trip). Any other is refused, one problem for each place.
//!
//! "The same place": the same key; in a list of entries (`[[endpoint]]`,
//! `[[local_model]]`, ...) the entry with the same label (its `id` or
//! `name` as written); in a list of values, the same place in the list. A
//! connection (`[[endpoint]]`) or the web search (`[tools.web_search]`)
//! whose `base_url` differs from the current one holds no reference the
//! current settings could keep: each would follow it to the new address.
//! Nor does an online model (`[[model]]`) whose `endpoints` changed, or one
//! of whose connections is at another address: its references would follow
//! it to another connection.
//!
//! Everywhere, the three key places (`hf.token`, `tools.web_search.api_key`,
//! each connection's `api_key`) and header values included, any text
//! holding a `${` not written `$${` names a variable (S-2.3; D-147), not
//! only a lone `${NAME}`: `sk-${X}` in a key field is refused, not saved
//! as a key. A model's `env` and the settings only a hand edit changes are
//! refused before this when changed (S-2.11, S-11.24).

use serde_json::{Map, Value};
use toml::{Table, Value as Toml};

use super::secrets::{address, address_sent};
use crate::settings::expand::resolve;
use crate::settings::problem::{Place, Problem, Problems};
use crate::settings::view::config::label;

/// How to fix a reference a staged write may not write (E-1.5).
pub(crate) const HINT: &str =
    "References can only be written by editing gateway.toml by hand; send the key itself instead.";

/// Whether `text` names a variable as the file's values are read (S-2.3):
/// a `${` not written `$${`, closed or not.
pub(crate) fn names_a_variable(text: &str) -> bool {
    resolve(text, &|_| None).is_err()
}

/// Which table is being walked, for the places its position settles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    /// The document itself.
    Top,
    /// `[tools]`.
    Tools,
    /// Any other.
    Other,
}

/// The rules of a table (or of each entry of a list of entries).
#[derive(Debug, Clone, Copy, Default)]
struct Rules {
    /// Whether its `base_url` must be the current one for a reference in
    /// it to be kept.
    addressed: bool,
    /// Whether it is an online model, whose connections must be the same.
    online: bool,
}

/// The kind of the value at `key` in a table that is `within`, and its
/// rules.
fn rules_of(within: Within, key: &str) -> (Within, Rules) {
    let rules = |addressed, online| Rules { addressed, online };
    match (within, key) {
        (Within::Top, "tools") => (Within::Tools, Rules::default()),
        (Within::Tools, "web_search") | (Within::Top, "endpoint") => {
            (Within::Other, rules(true, false))
        }
        (Within::Top, "model") => (Within::Other, rules(false, true)),
        _ => (Within::Other, Rules::default()),
    }
}

/// Where a value is: the setting as messages name it, and its place in
/// the document sent.
type At<'a> = (&'a str, &'a Place);

/// `name.more`, or `more` at the top.
fn joined(name: &str, more: &str) -> String {
    if name.is_empty() {
        more.to_owned()
    } else {
        format!("{name}.{more}")
    }
}

/// The entry labelled `named` in the list `list`, as JSON or TOML.
fn labelled<'a, T>(
    list: impl IntoIterator<Item = &'a T>,
    named: &str,
    fields: impl Fn(&'a T) -> Option<(Option<&'a str>, Option<&'a str>)>,
) -> Option<&'a T>
where
    T: 'a,
{
    list.into_iter().enumerate().find_map(|(index, item)| {
        let (id, name) = fields(item)?;
        (label(id, name, index) == named).then_some(item)
    })
}

/// The `id` and `name` of a TOML entry.
fn toml_fields(item: &Toml) -> Option<(Option<&str>, Option<&str>)> {
    let item = item.as_table()?;
    Some((
        item.get("id").and_then(Toml::as_str),
        item.get("name").and_then(Toml::as_str),
    ))
}

/// The `id` and `name` of a JSON entry.
fn json_fields(item: &Value) -> Option<(Option<&str>, Option<&str>)> {
    let item = item.as_object()?;
    Some((
        item.get("id").and_then(Value::as_str),
        item.get("name").and_then(Value::as_str),
    ))
}

/// One walk of a document sent against the current settings.
struct Walk<'a> {
    /// The document sent.
    sent: &'a Map<String, Value>,
    /// The current settings.
    current: &'a Table,
    /// The problems found.
    problems: Problems,
}

impl Walk<'_> {
    /// Whether the connection `id` has the same address sent as now.
    fn same_connection(&self, id: &str) -> bool {
        let sent = self
            .sent
            .get("endpoint")
            .and_then(Value::as_array)
            .and_then(|list| labelled(list, id, json_fields))
            .and_then(Value::as_object)
            .map(|entry| entry.get("base_url").cloned());
        let now = self
            .current
            .get("endpoint")
            .and_then(Toml::as_array)
            .and_then(|list| labelled(list, id, toml_fields))
            .and_then(Toml::as_table)
            .map(address);
        sent == now
    }

    /// `had` when the table `sent` holds what it holds at the same place:
    /// the same address, and for an online model the same connections at
    /// the same addresses.
    fn kept<'h>(
        &self,
        had: Option<&'h Table>,
        sent: &Map<String, Value>,
        rules: Rules,
    ) -> Option<&'h Table> {
        let had = had
            .filter(|had| !rules.addressed || address(had) == address_sent(sent.get("base_url")))?;
        if rules.online {
            let names = sent.get("endpoints").and_then(Value::as_array);
            let ids: Vec<&str> = names
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let before: Vec<&str> = had
                .get("endpoints")
                .and_then(Toml::as_array)
                .into_iter()
                .flatten()
                .filter_map(Toml::as_str)
                .collect();
            if ids != before || !ids.iter().all(|id| self.same_connection(id)) {
                return None;
            }
        }
        Some(had)
    }

    /// Each reference in the table `sent`, which is `within`, that `had`
    /// (the current table at the same place) does not hold.
    fn table(
        &mut self,
        sent: &Map<String, Value>,
        had: Option<&Table>,
        within: Within,
        (name, place): At<'_>,
    ) {
        for (key, value) in sent {
            let here = joined(name, key);
            let at = place.clone().then(key);
            let had = had.and_then(|had| had.get(key));
            self.value(value, had, rules_of(within, key), (&here, &at));
        }
    }

    /// [`Walk::table`] for `value`, where the current settings hold `had`;
    /// its kind and rules.
    fn value(
        &mut self,
        value: &Value,
        had: Option<&Toml>,
        (within, rules): (Within, Rules),
        (name, place): At<'_>,
    ) {
        match value {
            Value::String(text) => {
                if names_a_variable(text) && had.and_then(Toml::as_str) != Some(text.as_str()) {
                    let message = format!(
                        "{name}: a ${{...}} reference can only be added by editing gateway.toml"
                    );
                    self.problems
                        .add(Problem::at(place.clone(), message).hinted(HINT));
                }
            }
            Value::Object(sent) => {
                let had = self.kept(had.and_then(Toml::as_table), sent, rules);
                self.table(sent, had, within, (name, place));
            }
            Value::Array(items) => {
                let had = had.and_then(Toml::as_array);
                for (index, item) in items.iter().enumerate() {
                    let at = place.clone().at(index);
                    if let Value::Object(entry) = item {
                        let named = label(
                            entry.get("id").and_then(Value::as_str),
                            entry.get("name").and_then(Value::as_str),
                            index,
                        );
                        let before = had
                            .and_then(|had| labelled(had, &named, toml_fields))
                            .and_then(Toml::as_table);
                        let before = self.kept(before, entry, rules);
                        let here = joined(name, &named);
                        self.table(entry, before, Within::Other, (&here, &at));
                    } else {
                        let here = format!("{name}[{}]", index + 1);
                        let had = had.and_then(|had| had.get(index));
                        let plain = (Within::Other, Rules::default());
                        self.value(item, had, plain, (&here, &at));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The problems of each `${NAME}` reference `sent` (the document sent)
/// puts where `current` does not already hold it.
pub(crate) fn added(sent: &Map<String, Value>, current: &Table) -> Problems {
    let mut walk = Walk {
        sent,
        current,
        problems: Problems::default(),
    };
    walk.table(sent, Some(current), Within::Top, ("", &Place::whole()));
    walk.problems
}

#[cfg(test)]
#[path = "references-tests.rs"]
mod tests;
