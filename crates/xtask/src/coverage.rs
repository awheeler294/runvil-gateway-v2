//! The ID check (R-36): every ID the spec defines has a test naming it or a
//! line in `not-yet-built.txt`; tests and the list name only IDs that exist;
//! no ID is both listed and tested, so the list only shrinks. The list's
//! header records the spec commit it was checked against.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::ids::{DOCUMENTS, Id, TestFn, defined_ids, ids_in_name, test_functions};
use crate::workspace::{read, rust_files, shown};

/// The list's file name, at the workspace root.
pub(crate) const LIST_FILE: &str = "not-yet-built.txt";

/// The header line that records the spec commit.
const COMMIT_LINE: &str = "# spec commit: ";

/// The fixed header text above the commit line.
const HEADER: &str = "\
# IDs the spec defines that have no test yet (REQUIREMENTS R-35, R-36).
# The ID check (cargo test -p xtask) fails when a spec ID has neither a test
# naming it nor a line here, when a test or a line names an ID the spec does
# not define, and when an ID is both listed and tested. Remove a line when its
# test is written: the list only shrinks, and is empty before the final
# release. When the spec moves on, review the IDs it added or changed, list
# the new ones that have no test, and record the new commit below.
";

/// The parsed list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct List {
    /// The spec commit recorded in the header.
    pub(crate) commit: Option<String>,
    /// Each listed ID with its 1-based line.
    pub(crate) entries: Vec<(Id, usize)>,
}

/// Reads the list; lines that are not IDs are reported.
pub(crate) fn parse_list(text: &str) -> (List, Vec<String>) {
    let mut problems = Vec::new();
    let mut list = List {
        commit: None,
        entries: Vec::new(),
    };
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if let Some(commit) = line.strip_prefix(COMMIT_LINE) {
            if list.commit.is_some() {
                problems.push(format!(
                    "{LIST_FILE} line {number} records a second spec commit"
                ));
            }
            list.commit = Some(commit.trim().to_owned());
            continue;
        }
        let entry = line.split_once('#').map_or(line, |(code, _)| code).trim();
        if entry.is_empty() {
            continue;
        }
        match Id::parse(entry) {
            Some(id) => list.entries.push((id, number)),
            None => problems.push(format!("{LIST_FILE} line {number} is not an ID: {entry:?}")),
        }
    }
    (list, problems)
}

/// The list's text for `commit` and `ids`.
pub(crate) fn render_list(commit: &str, ids: &BTreeSet<Id>) -> String {
    let mut text = format!("{HEADER}{COMMIT_LINE}{commit}\n\n");
    for id in ids {
        let _ = writeln!(text, "{id}");
    }
    text
}

/// Every test function in the workspace, with where it is.
pub(crate) fn workspace_tests(root: &Path) -> Result<Vec<(TestFn, String)>, String> {
    let mut found = Vec::new();
    for path in rust_files(&root.join("crates"))? {
        let text = read(&path)?;
        for test in test_functions(&text) {
            let place = format!("{}:{}", shown(root, &path), test.line);
            found.push((test, place));
        }
    }
    Ok(found)
}

/// Every ID the spec at `spec_dir` defines.
pub(crate) fn spec_ids(spec_dir: &Path) -> Result<BTreeSet<Id>, String> {
    let mut all = BTreeSet::new();
    for (document, letter) in DOCUMENTS {
        let text = read(&spec_dir.join(document))?;
        all.extend(defined_ids(document, letter, &text)?);
    }
    Ok(all)
}

/// The commit the spec checkout is at.
pub(crate) fn spec_commit(spec_dir: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(spec_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git cannot read the commit of {}: {}",
            spec_dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Fails when the spec checkout has uncommitted changes.
pub(crate) fn spec_unchanged(spec_dir: &Path) -> Result<(), String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(spec_dir)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git cannot read the state of {}: {}",
            spec_dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let changes = String::from_utf8_lossy(&output.stdout);
    if changes.trim().is_empty() {
        return Ok(());
    }
    let files: Vec<&str> = changes
        .lines()
        .map(|line| line.get(3..).unwrap_or(line))
        .collect();
    Err(format!(
        "the spec checkout {} has uncommitted changes ({}): the ID check reads only a committed spec, so commit or undo them there",
        spec_dir.display(),
        files.join(", ")
    ))
}

/// The spec checkout beside the workspace, or why it cannot be used.
pub(crate) fn spec_dir(root: &Path) -> Result<std::path::PathBuf, String> {
    let dir = root
        .parent()
        .map(|parent| parent.join("gateway-spec"))
        .ok_or_else(|| format!("{} has no parent folder", root.display()))?;
    if dir.join("SPEC.md").is_file() {
        Ok(dir)
    } else {
        Err(format!(
            "the spec checkout is missing: no SPEC.md in {}. The ID check reads the IDs from it; clone cprevatte/gateway-spec there",
            dir.display()
        ))
    }
}

/// What the comparison works on.
#[derive(Debug)]
pub(crate) struct Inputs<'a> {
    /// The IDs the spec defines.
    pub(crate) defined: &'a BTreeSet<Id>,
    /// The commit the spec checkout is at.
    pub(crate) commit: &'a str,
    /// The test functions and where they are.
    pub(crate) tests: &'a [(TestFn, String)],
    /// The list.
    pub(crate) list: &'a List,
}

/// Compares the spec, the tests and the list.
pub(crate) fn compare(inputs: &Inputs<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    match inputs.list.commit.as_deref() {
        None => problems.push(format!("{LIST_FILE} does not record a spec commit")),
        Some(recorded) if recorded != inputs.commit => problems.push(format!(
            "the spec checkout is at commit {}, but {LIST_FILE} was checked against {recorded}: review the IDs the spec added or changed since, update {LIST_FILE}, then record the new commit in its header",
            inputs.commit
        )),
        Some(_) => {}
    }
    let mut tested: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    for (test, place) in inputs.tests {
        let ids = match ids_in_name(&test.name) {
            Ok(ids) => ids,
            Err(why) => {
                problems.push(format!(
                    "test `{}` ({place}) names an ID wrongly: {why}",
                    test.name
                ));
                continue;
            }
        };
        for id in ids {
            if inputs.defined.contains(&id) {
                tested
                    .entry(id)
                    .or_default()
                    .push(format!("`{}` ({place})", test.name));
            } else {
                problems.push(format!(
                    "test `{}` ({place}) names {id}, which the spec does not define",
                    test.name
                ));
            }
        }
    }
    let mut listed: BTreeMap<Id, usize> = BTreeMap::new();
    for (id, line) in &inputs.list.entries {
        if let Some(first) = listed.insert(*id, *line) {
            problems.push(format!(
                "{LIST_FILE} lists {id} twice (lines {first} and {line})"
            ));
        }
        if !inputs.defined.contains(id) {
            problems.push(format!(
                "{LIST_FILE} line {line} lists {id}, which the spec does not define"
            ));
        }
        if let Some(tests) = tested.get(id) {
            problems.push(format!(
                "{id} is tested by {} and still listed in {LIST_FILE} (line {line}): remove the line",
                tests.join(", ")
            ));
        }
    }
    for id in inputs.defined {
        if !tested.contains_key(id) && !listed.contains_key(id) {
            problems.push(format!(
                "{id} has no test and is not listed in {LIST_FILE}: write a test whose name starts with {}, or list it",
                id.test_prefix()
            ));
        }
    }
    problems
}

/// Runs the ID check on the workspace at `root`.
pub(crate) fn check(root: &Path) -> Vec<String> {
    match gather(root) {
        Ok(problems) => problems,
        Err(problem) => vec![problem],
    }
}

fn gather(root: &Path) -> Result<Vec<String>, String> {
    let spec = spec_dir(root)?;
    spec_unchanged(&spec)?;
    let defined = spec_ids(&spec)?;
    let commit = spec_commit(&spec)?;
    let tests = workspace_tests(root)?;
    let (list, mut problems) = parse_list(&read(&root.join(LIST_FILE))?);
    problems.extend(compare(&Inputs {
        defined: &defined,
        commit: &commit,
        tests: &tests,
        list: &list,
    }));
    Ok(problems)
}

/// Writes the first `not-yet-built.txt`: every defined ID no test names.
/// Refuses to replace an existing list, which may only shrink.
pub(crate) fn init(root: &Path) -> Result<String, String> {
    let path = root.join(LIST_FILE);
    if path.exists() {
        return Err(format!(
            "{} exists already; it may only shrink",
            path.display()
        ));
    }
    let spec = spec_dir(root)?;
    spec_unchanged(&spec)?;
    let mut ids = spec_ids(&spec)?;
    for (test, _) in workspace_tests(root)? {
        for id in ids_in_name(&test.name).unwrap_or_default() {
            ids.remove(&id);
        }
    }
    let commit = spec_commit(&spec)?;
    std::fs::write(&path, render_list(&commit, &ids))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(format!("wrote {} with {} IDs", path.display(), ids.len()))
}

#[cfg(test)]
#[path = "coverage-tests.rs"]
mod tests;
