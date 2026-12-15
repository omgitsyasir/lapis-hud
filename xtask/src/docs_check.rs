//! `docs-check`: docs/reference/ against the names the code really has.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use lapis_hud_app::surface as app;
use lapis_hud_ipc::surface as ipc;

use crate::markdown::{entries, missing_fields};
use crate::scan;

const REFERENCE: &str = "docs/reference";
const INDEX: &str = "docs/reference/README.md";

fn names(tables: &[&[&str]]) -> Vec<String> {
    tables
        .iter()
        .flat_map(|table| table.iter())
        .map(|name| (*name).to_owned())
        .collect()
}

/// Each checked page and the names it must document, in order.
fn categories(root: &Path) -> Result<Vec<(&'static str, Vec<String>)>, String> {
    let presenters = scan::presenters(root)
        .map_err(|error| format!("crates/lapis-hud-app/src/present: {error}"))?;
    Ok(vec![
        (
            "ipc.md",
            names(&[ipc::METHODS_SENT, ipc::NOTIFICATIONS_CONSUMED]),
        ),
        ("errors.md", names(&[ipc::ERROR_CODES_HANDLED])),
        (
            "configuration.md",
            names(&[ipc::ENV_VARS, app::ENV_VARS, app::CLI_FLAGS, app::FILES]),
        ),
        ("presenters.md", presenters.into_iter().collect()),
    ])
}

/// The number of entries checked, or every problem found.
pub fn run(root: &Path) -> Result<usize, Vec<String>> {
    let categories = categories(root).map_err(|problem| vec![problem])?;
    let mut problems = Vec::new();
    let mut checked = 0;
    for (file, expected) in &categories {
        let shown = format!("{REFERENCE}/{file}");
        match fs::read_to_string(root.join(&shown)) {
            Ok(text) => {
                checked += entries(&text).0.len();
                problems.extend(compare(&shown, expected, &text));
            }
            Err(_) => problems.push(format!("{shown}: missing file")),
        }
    }
    let all: Vec<&String> = categories.iter().flat_map(|(_, names)| names).collect();
    match fs::read_to_string(root.join(INDEX)) {
        Ok(index) => problems.extend(index_gaps(&index, &all)),
        Err(_) => problems.push(format!("{INDEX}: missing file")),
    }
    match scan::literal_env_reads(root) {
        Ok(found) => problems.extend(found),
        Err(error) => problems.push(format!("crates: {error}")),
    }
    if problems.is_empty() {
        Ok(checked)
    } else {
        Err(problems)
    }
}

/// What is wrong with page `file`, whose text is `text`, which must document `expected`.
fn compare(file: &str, expected: &[String], text: &str) -> Vec<String> {
    let (found, malformed) = entries(text);
    let mut problems: Vec<String> = malformed
        .into_iter()
        .map(|problem| format!("{file}: {problem}"))
        .collect();
    let mut seen = BTreeMap::new();
    for entry in &found {
        let name = &entry.name;
        if let Some(first) = seen.insert(name.as_str(), entry.line) {
            problems.push(format!(
                "{file}:{}: `{name}` is documented twice (first on line {first})",
                entry.line
            ));
        }
        if !expected.contains(name) {
            problems.push(format!(
                "{file}:{}: `{name}` is documented but not in the code",
                entry.line
            ));
        }
        for field in missing_fields(entry) {
            problems.push(format!(
                "{file}:{}: `{name}` lacks **{field}:**",
                entry.line
            ));
        }
    }
    for name in expected {
        if !seen.contains_key(name.as_str()) {
            problems.push(format!("{file}: missing entry `{name}`"));
        }
    }
    problems
}

fn index_gaps(index: &str, names: &[&String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| !index.contains(&format!("`{name}`")))
        .map(|name| format!("{INDEX}: index lacks `{name}`"))
        .collect()
}

#[cfg(test)]
#[path = "docs_check_tests.rs"]
mod tests;
