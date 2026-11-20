//! The page's libraries (`web-check`; CLAUDE.md "Building"): every package
//! in `web/package-lock.json`, direct and indirect, has a license on the
//! allowed list (the `[licenses] allow` list of `deny.toml`, the same 15 as
//! for Rust), comes from the npm registry, and every version `package.json`
//! asks for is exact.

use std::path::Path;

use serde_json::Value;

use crate::workspace::read;

/// Where npm packages may come from.
const REGISTRY: &str = "https://registry.npmjs.org/";

/// The `[licenses] allow` list of `deny.toml`.
pub(crate) fn allowed_licenses(deny_toml: &str) -> Result<Vec<String>, String> {
    let mut section = "";
    let mut inside_allow = false;
    let mut found = Vec::new();
    for line in deny_toml.lines() {
        let code = line.split_once('#').map_or(line, |(code, _)| code).trim();
        if let Some(name) = code
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            section = name.trim();
            inside_allow = false;
            continue;
        }
        if section != "licenses" {
            continue;
        }
        if code.starts_with("allow") && code.contains('[') {
            inside_allow = true;
        }
        if inside_allow {
            found.extend(code.split('"').skip(1).step_by(2).map(str::to_owned));
            if code.contains(']') {
                inside_allow = false;
            }
        }
    }
    if found.is_empty() {
        Err("deny.toml has no [licenses] allow list".to_owned())
    } else {
        Ok(found)
    }
}

/// An SPDX expression's words: `(`, `)`, `OR`, `AND`, `WITH` and names.
fn spdx_words(expression: &str) -> Vec<String> {
    expression
        .replace('(', " ( ")
        .replace(')', " ) ")
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Reads an SPDX expression and says whether it is allowed: one allowed
/// alternative of an `OR` is enough, every part of an `AND` must be
/// allowed, and `X WITH Y` must be on the list as a whole.
struct Spdx<'a> {
    words: Vec<String>,
    at: usize,
    allowed: &'a [String],
}

impl Spdx<'_> {
    fn next(&mut self) -> Option<String> {
        let word = self.words.get(self.at).cloned();
        self.at += 1;
        word
    }

    fn peek(&self) -> Option<&str> {
        self.words.get(self.at).map(String::as_str)
    }

    fn any(&mut self) -> Result<bool, String> {
        let mut ok = self.all()?;
        while self.peek() == Some("OR") {
            self.at += 1;
            ok |= self.all()?;
        }
        Ok(ok)
    }

    fn all(&mut self) -> Result<bool, String> {
        let mut ok = self.term()?;
        while self.peek() == Some("AND") {
            self.at += 1;
            ok &= self.term()?;
        }
        Ok(ok)
    }

    fn term(&mut self) -> Result<bool, String> {
        match self.next().as_deref() {
            Some("(") => {
                let ok = self.any()?;
                if self.next().as_deref() == Some(")") {
                    Ok(ok)
                } else {
                    Err("a `(` is not closed".to_owned())
                }
            }
            Some(word) if !matches!(word, ")" | "OR" | "AND" | "WITH") => {
                let mut name = word.to_owned();
                if self.peek() == Some("WITH") {
                    self.at += 1;
                    let exception = self.next().ok_or("`WITH` has no exception")?;
                    name = format!("{name} WITH {exception}");
                }
                Ok(self.allowed.contains(&name))
            }
            _ => Err("a license name is missing".to_owned()),
        }
    }
}

/// Whether the SPDX `expression` is allowed under `allowed`.
pub(crate) fn license_allowed(expression: &str, allowed: &[String]) -> Result<bool, String> {
    let mut reader = Spdx {
        words: spdx_words(expression),
        at: 0,
        allowed,
    };
    let ok = reader.any()?;
    if reader.at == reader.words.len() {
        Ok(ok)
    } else {
        Err("unexpected words at the end".to_owned())
    }
}

/// A package's license expression: `"license": "MIT"`, or the old
/// `"license": {"type": "MIT"}`.
fn license_of(entry: &Value) -> Option<String> {
    match entry.get("license")? {
        Value::String(text) => Some(text.clone()),
        Value::Object(old) => old.get("type")?.as_str().map(str::to_owned),
        _ => None,
    }
}

/// The problems with the packages of a `package-lock.json` text.
pub(crate) fn lock_problems(lock: &str, allowed: &[String]) -> Vec<String> {
    let parsed: Value = match serde_json::from_str(lock) {
        Ok(parsed) => parsed,
        Err(error) => return vec![format!("web/package-lock.json is not JSON: {error}")],
    };
    let Some(packages) = parsed.get("packages").and_then(Value::as_object) else {
        return vec![
            "web/package-lock.json has no `packages` (npm's lockfile version 3)".to_owned(),
        ];
    };
    let mut problems = Vec::new();
    for (key, entry) in packages {
        if key.is_empty() {
            continue;
        }
        let name = key.rsplit("node_modules/").next().unwrap_or(key);
        let version = entry.get("version").and_then(Value::as_str).unwrap_or("?");
        let package = format!("{name}@{version}");
        match license_of(entry) {
            None => problems.push(format!("{package} names no license in web/package-lock.json")),
            Some(license) => match license_allowed(&license, allowed) {
                Ok(true) => {}
                Ok(false) => problems.push(format!(
                    "{package} has the license {license:?}, which is not on the allowed list (deny.toml)"
                )),
                Err(why) => problems.push(format!(
                    "{package} has the license {license:?}, which cannot be read: {why}"
                )),
            },
        }
        let resolved = entry.get("resolved").and_then(Value::as_str).unwrap_or("");
        if !resolved.starts_with(REGISTRY) {
            problems.push(format!(
                "{package} does not come from {REGISTRY} (resolved: {resolved:?})"
            ));
        }
    }
    // In package order whether or not serde_json keeps the file's order (its
    // `preserve_order` feature, which another crate may turn on).
    problems.sort();
    problems
}

/// Whether `version` is one exact version (`1.2.3`, `1.2.3-rc.1`).
fn exact(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The problems with the versions a `package.json` text asks for.
pub(crate) fn manifest_problems(manifest: &str) -> Vec<String> {
    let parsed: Value = match serde_json::from_str(manifest) {
        Ok(parsed) => parsed,
        Err(error) => return vec![format!("web/package.json is not JSON: {error}")],
    };
    let mut problems = Vec::new();
    for field in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        let Some(listed) = parsed.get(field).and_then(Value::as_object) else {
            continue;
        };
        for (name, version) in listed {
            let version = version.as_str().unwrap_or("");
            if !exact(version) {
                problems.push(format!(
                    "web/package.json asks for {name} {version:?} in {field}; pin one exact version"
                ));
            }
        }
    }
    problems
}

/// Every library check for the page at `root/web`.
pub(crate) fn check(root: &Path) -> Vec<String> {
    let allowed = match read(&root.join("deny.toml")).and_then(|text| allowed_licenses(&text)) {
        Ok(allowed) => allowed,
        Err(problem) => return vec![problem],
    };
    let web = root.join("web");
    let mut problems = match read(&web.join("package.json")) {
        Ok(text) => manifest_problems(&text),
        Err(problem) => vec![problem],
    };
    match read(&web.join("package-lock.json")) {
        Ok(text) => problems.extend(lock_problems(&text, &allowed)),
        Err(problem) => problems.push(problem),
    }
    problems
}

#[cfg(test)]
#[path = "web_licenses-tests.rs"]
mod tests;
