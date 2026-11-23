//! A staged edit's settings file (S-2.7): the JSON document sent, in the
//! shape `GET /admin/config` gives (sections as objects, arrays of tables
//! as arrays), written over `gateway.toml` as it is on disk now so its
//! layout survives (S-2.9 b, E-1.22). A value the edit leaves as it is
//! keeps its spelling, comment and place; a changed value keeps the
//! comment beside it; a removed key goes with its line; a new key goes at
//! the end of its section, and a new section in S-2.1's order. The entries
//! of an array of tables are matched by their `id` or `name` (else their
//! place), so editing one keeps the others' comments. A value is "left as
//! it is" when the file's value, shown as `GET /admin/config` shows it
//! (a key as `"***"`), equals the one sent; `null` leaves a key out.

use serde_json::{Map, Value as Json};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::settings::view::config::{self, Values};

/// The top-level sections in the order S-2.1 gives for a section an apply
/// adds.
const ORDER: &[&str] = &[
    "server",
    "timeouts",
    "local",
    "downloads",
    "hf",
    "tools",
    "stt",
    "ui",
    "workshop",
    "dominion",
    "endpoint",
    "model",
    "local_model",
    "alias",
    "stt_model",
    "profile",
];

/// The text of `on_disk` (a settings file's text) changed into `wanted`;
/// why, when `on_disk` is not TOML.
pub(crate) fn merged(on_disk: &str, wanted: &Map<String, Json>) -> Result<String, String> {
    let mut document: DocumentMut = on_disk
        .parse()
        .map_err(|_| "the settings file on disk is not valid TOML".to_owned())?;
    let before: Vec<String> = document
        .as_table()
        .iter()
        .map(|(key, _)| key.to_owned())
        .collect();
    merge(document.as_table_mut(), wanted, true);
    place_new_sections(document.as_table_mut(), &before);
    Ok(document.to_string())
}

/// `item` as a plain TOML value, for comparing.
fn plain(item: &Item) -> Option<toml::Value> {
    match item {
        Item::None => None,
        Item::Value(value) => Some(plain_value(value)),
        Item::Table(table) => Some(plain_table(table)),
        Item::ArrayOfTables(tables) => Some(toml::Value::Array(
            tables.iter().map(|table| plain_table(table)).collect(),
        )),
    }
}

/// `table` as a plain TOML table value.
fn plain_table(table: &dyn TableLike) -> toml::Value {
    toml::Value::Table(
        table
            .iter()
            .filter_map(|(key, item)| Some((key.to_owned(), plain(item)?)))
            .collect(),
    )
}

/// `value` as a plain TOML value.
fn plain_value(value: &Value) -> toml::Value {
    match value {
        Value::String(text) => toml::Value::String(text.value().clone()),
        Value::Integer(number) => toml::Value::Integer(*number.value()),
        Value::Float(number) => toml::Value::Float(*number.value()),
        Value::Boolean(switch) => toml::Value::Boolean(*switch.value()),
        Value::Datetime(when) => toml::Value::Datetime(*when.value()),
        Value::Array(items) => toml::Value::Array(items.iter().map(plain_value).collect()),
        Value::InlineTable(table) => plain_table(table),
    }
}

/// `item`, the value of `key`, as `GET /admin/config` shows it, but for
/// the values of `headers` and `env`, compared as written: a `"***"`
/// sent for one of them is worked out before (`hidden_values`).
fn shown(key: &str, item: &Item) -> Option<Json> {
    let mut one = toml::Table::new();
    one.insert(key.to_owned(), plain(item)?);
    config::object_as(&one, &|text| text.to_owned(), Values::Written).remove(key)
}

/// `item` as JSON with its keys as written (not hidden), for comparing with
/// a kept key the document carries as written.
fn written(item: &Item) -> Option<Json> {
    plain(item).map(|value| config::json_as(&value, &|text| text.to_owned(), Values::Written))
}

/// Changes `table` into `wanted`: keys not wanted (or `null`) are removed,
/// those left as they are kept untouched, others changed or added. New
/// objects become `[tables]` when `standard` (in the file's top level and
/// its sections), else inline tables.
fn merge(table: &mut dyn TableLike, wanted: &Map<String, Json>, standard: bool) {
    let gone: Vec<String> = table
        .iter()
        .map(|(key, _)| key.to_owned())
        .filter(|key| wanted.get(key).is_none_or(Json::is_null))
        .collect();
    for key in gone {
        table.remove(&key);
    }
    for (key, value) in wanted {
        if value.is_null() {
            continue;
        }
        match table.get_mut(key) {
            Some(item)
                if shown(key, item).as_ref() == Some(value)
                    || written(item).as_ref() == Some(value) => {}
            Some(item) => change(item, value, standard),
            None => {
                table.insert(key, new_item(value, standard));
            }
        }
    }
}

/// Changes `item` into `wanted`, keeping what can be kept: a table or an
/// array of tables is merged, and so is a list of inline tables; a value
/// keeps its decoration (the spaces and comment around it).
fn change(item: &mut Item, wanted: &Json, standard: bool) {
    match (item, wanted) {
        (Item::Table(table), Json::Object(object)) => merge(table, object, standard),
        (Item::Value(Value::InlineTable(table)), Json::Object(object)) => {
            merge(table, object, false);
        }
        (Item::ArrayOfTables(tables), Json::Array(items)) if all_objects(items) => {
            merge_entries(tables, items);
        }
        (Item::Value(Value::Array(array)), Json::Array(items)) => merge_inline(array, items),
        (Item::Value(old), wanted) => {
            if let Some(mut new) = value(wanted) {
                *new.decor_mut() = old.decor().clone();
                *old = new;
            }
        }
        (item, wanted) => *item = new_item(wanted, standard),
    }
}

/// Whether `items` is a list of objects with at least one.
fn all_objects(items: &[Json]) -> bool {
    !items.is_empty() && items.iter().all(Json::is_object)
}

/// How an entry is matched: its `id`, else its `name`.
fn entry_label<'a>(id: Option<&'a str>, name: Option<&'a str>) -> Option<&'a str> {
    id.or(name)
}

/// What an entry already there is, for matching.
enum Had {
    /// A table with this label.
    Labelled(String),
    /// A table with no label.
    Unlabelled,
    /// Not a table.
    Other,
}

impl Had {
    /// What the table `table` is.
    fn table(table: &dyn TableLike) -> Self {
        label_of(table).map_or(Self::Unlabelled, Self::Labelled)
    }
}

/// For each entry of `wanted`, the place in `old` of the entry it is:
/// the same label, else, with neither labelled, the same place; `None`
/// for a new one.
fn matched(old: &[Had], wanted: &[Json]) -> Vec<Option<usize>> {
    let mut used = vec![false; old.len()];
    wanted
        .iter()
        .enumerate()
        .map(|(place, item)| {
            let object = item.as_object()?;
            let label = entry_label(
                object.get("id").and_then(Json::as_str),
                object.get("name").and_then(Json::as_str),
            );
            let found = old.iter().enumerate().position(|(index, had)| {
                !used[index]
                    && match (label, had) {
                        (Some(wanted), Had::Labelled(had)) => wanted == had,
                        (None, Had::Unlabelled) => index == place,
                        _ => false,
                    }
            })?;
            used[found] = true;
            Some(found)
        })
        .collect()
}

/// The label of the table `table`.
fn label_of(table: &dyn TableLike) -> Option<String> {
    let text = |key| table.get(key).and_then(Item::as_str);
    entry_label(text("id"), text("name")).map(str::to_owned)
}

/// Changes the entries `tables` into `wanted`, in `wanted`'s order: an
/// entry matched ([`matched`]) is merged, keeping its comments; others are
/// new. When the order changes, the entries take the places the old ones
/// had, in the new order, and the tables inside each follow their entry.
fn merge_entries(tables: &mut ArrayOfTables, wanted: &[Json]) {
    let old: Vec<Table> = tables.iter().cloned().collect();
    let labels: Vec<Had> = old.iter().map(|table| Had::table(table)).collect();
    let found = matched(&labels, wanted);
    let mut entries = Vec::new();
    for (item, at) in wanted.iter().zip(&found) {
        let Some(object) = item.as_object() else {
            continue;
        };
        let table = match at {
            Some(index) => {
                let mut table = old[*index].clone();
                merge(&mut table, object, false);
                table
            }
            None => new_table(object, false),
        };
        entries.push(table);
    }
    let kept: Vec<usize> = found.iter().flatten().copied().collect();
    if kept.windows(2).any(|pair| pair[0] > pair[1]) {
        let mut places: Vec<isize> = old.iter().filter_map(Table::position).collect();
        places.sort_unstable();
        for (index, table) in entries.iter_mut().enumerate() {
            table.set_position(places.get(index).copied());
            follow(table);
        }
    }
    tables.clear();
    for table in entries {
        tables.push(table);
    }
}

/// Lets every table and array of tables inside `table`, at any depth, be
/// written right after it, so each stays with its entry.
fn follow(table: &mut Table) {
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(inner) => {
                inner.set_position(None);
                follow(inner);
            }
            Item::ArrayOfTables(inner) => {
                for entry in inner.iter_mut() {
                    entry.set_position(None);
                    follow(entry);
                }
            }
            _ => {}
        }
    }
}

/// Changes the inline list `array` into `wanted`, in `wanted`'s order: an
/// inline table matched ([`matched`]) is merged, keeping its keys as
/// written (a key kept as `"***"` stays the file's own); an item left as
/// it is at its place is kept; others are new.
fn merge_inline(array: &mut Array, wanted: &[Json]) {
    let old: Vec<Value> = array.iter().cloned().collect();
    let labels: Vec<Had> = old
        .iter()
        .map(|item| {
            item.as_inline_table()
                .map_or(Had::Other, |table| Had::table(table))
        })
        .collect();
    let found = matched(&labels, wanted);
    let mut items = Vec::new();
    for (place, (item, at)) in wanted.iter().zip(&found).enumerate() {
        let new = match (at, item) {
            (Some(index), Json::Object(object)) => {
                let mut kept = old[*index].clone();
                if let Value::InlineTable(table) = &mut kept {
                    merge(table, object, false);
                }
                Some(kept)
            }
            _ => match old.get(place) {
                Some(had) if Some(item) == written(&Item::Value(had.clone())).as_ref() => {
                    Some(had.clone())
                }
                _ => value(item),
            },
        };
        items.extend(new);
    }
    array.clear();
    for item in items {
        array.push_formatted(item);
    }
}

/// A new item for `wanted`: an object is a `[table]` when `standard`, a
/// list of objects an array of tables when `standard`, others values.
fn new_item(wanted: &Json, standard: bool) -> Item {
    match wanted {
        Json::Object(object) if standard => Item::Table(new_table(object, true)),
        Json::Array(items) if standard && all_objects(items) => {
            let mut tables = ArrayOfTables::new();
            for object in items.iter().filter_map(Json::as_object) {
                tables.push(new_table(object, false));
            }
            Item::ArrayOfTables(tables)
        }
        other => value(other).map_or(Item::None, Item::Value),
    }
}

/// A new table holding `object`; its objects are tables too when
/// `standard`. A table holding only tables writes no header of its own.
fn new_table(object: &Map<String, Json>, standard: bool) -> Table {
    let mut table = Table::new();
    merge(&mut table, object, standard);
    let only_tables = !table.is_empty() && table.iter().all(|(_, item)| item.is_table());
    table.set_implicit(only_tables);
    table
}

/// `wanted` as a TOML value; `None` for `null` (TOML has none). A number
/// is whole when JSON gives a whole number that fits, else a float.
fn value(wanted: &Json) -> Option<Value> {
    Some(match wanted {
        Json::Null => return None,
        Json::Bool(switch) => Value::from(*switch),
        Json::Number(number) => match number.as_i64() {
            Some(whole) => Value::from(whole),
            None => Value::from(number.as_f64().unwrap_or(f64::NAN)),
        },
        Json::String(text) => Value::from(text.as_str()),
        Json::Array(items) => Value::Array(items.iter().filter_map(value).collect::<Array>()),
        Json::Object(object) => {
            let mut table = InlineTable::new();
            merge(&mut table, object, false);
            Value::InlineTable(table)
        }
    })
}

/// The place in the document of the top-level `item` (its last entry's,
/// for an array of tables); `None` for a value.
fn position(item: &Item) -> Option<isize> {
    match item {
        Item::Table(table) => table.position(),
        Item::ArrayOfTables(tables) => tables.iter().filter_map(Table::position).max(),
        _ => None,
    }
}

/// Places each top-level section added (not in `before`) in S-2.1's order:
/// just after the last section there that S-2.1 puts before it, else
/// before them all. A section S-2.1 does not name stays at the end.
fn place_new_sections(root: &mut Table, before: &[String]) {
    let rank = |name: &str| ORDER.iter().position(|known| *known == name);
    let placed: Vec<(usize, isize)> = before
        .iter()
        .filter_map(|name| Some((rank(name)?, position(root.get(name)?)?)))
        .collect();
    let first = placed.iter().map(|(_, at)| *at).min();
    let added: Vec<String> = root
        .iter()
        .map(|(key, _)| key.to_owned())
        .filter(|key| !before.contains(key))
        .collect();
    for name in added {
        let Some(own) = rank(&name) else {
            continue;
        };
        let after = placed
            .iter()
            .filter(|(other, _)| *other < own)
            .max_by_key(|(other, _)| *other)
            .map(|(_, at)| *at);
        let Some(at) = after.or_else(|| first.map(|first| first - 1)) else {
            continue;
        };
        match root.get_mut(&name) {
            Some(Item::Table(table)) => table.set_position(Some(at)),
            Some(Item::ArrayOfTables(tables)) => {
                for table in tables.iter_mut() {
                    table.set_position(Some(at));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "document-tests.rs"]
mod tests;
