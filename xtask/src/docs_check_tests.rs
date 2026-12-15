use super::*;
use crate::markdown::FIELDS;
use crate::scan::presenters_in;

const FILE: &str = "docs/reference/x.md";

fn entry(name: &str, fields: &[&str]) -> String {
    let mut text = format!("### `{name}`\n\n");
    for field in fields {
        text.push_str(&format!("- **{field}:** something\n"));
    }
    text.push('\n');
    text
}

fn complete(name: &str) -> String {
    entry(name, &FIELDS)
}

fn expected(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_complete_entry_passes() {
    let text = format!("# Page\n\nIntro.\n\n## Section\n\n{}", complete("hello"));
    assert_eq!(
        compare(FILE, &expected(&["hello"]), &text),
        Vec::<String>::new()
    );
}

#[test]
fn a_missing_name_is_reported() {
    let text = complete("hello");
    let problems = compare(FILE, &expected(&["hello", "resumed"]), &text);
    assert_eq!(problems, [format!("{FILE}: missing entry `resumed`")]);
}

#[test]
fn a_name_gone_from_the_code_is_reported_as_stale() {
    let text = format!("{}{}", complete("hello"), complete("--fullscreen"));
    let problems = compare(FILE, &expected(&["hello"]), &text);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`--fullscreen` is documented but not in the code"));
}

#[test]
fn a_missing_field_is_reported() {
    let text = entry("hud.log", &FIELDS[..6]);
    let problems = compare(FILE, &expected(&["hud.log"]), &text);
    assert_eq!(problems, [format!("{FILE}:1: `hud.log` lacks **Notes:**")]);
}

#[test]
fn a_heading_without_backticks_is_reported() {
    let text = format!("### Foo\n\n{}", complete("hello"));
    let problems = compare(FILE, &expected(&["hello"]), &text);
    assert_eq!(
        problems,
        [format!("{FILE}: line 1: entry headings must be ### `name`")]
    );
}

#[test]
fn a_heading_inside_a_fence_is_not_an_entry() {
    let text = format!("{}```md\n### `inside`\n```\n", complete("hello"));
    assert_eq!(
        compare(FILE, &expected(&["hello"]), &text),
        Vec::<String>::new()
    );
}

#[test]
fn a_duplicate_is_reported() {
    let text = format!("{}{}", complete("hello"), complete("hello"));
    let problems = compare(FILE, &expected(&["hello"]), &text);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("documented twice"));
}

#[test]
fn fields_count_with_or_without_a_list_marker() {
    let mut text = String::from("### `hello`\n\n**Since:** 0.1.0\n");
    for field in &FIELDS[1..] {
        text.push_str(&format!("  - **{field}:** something\n"));
    }
    let (found, problems) = entries(&text);
    assert!(problems.is_empty());
    assert_eq!(missing_fields(&found[0]), Vec::<&str>::new());
}

#[test]
fn the_index_must_name_everything() {
    let names = expected(&["hello", "resumed"]);
    let gaps = index_gaps(
        "| [`hello`](ipc.md#hello) |",
        &names.iter().collect::<Vec<_>>(),
    );
    assert_eq!(gaps, [format!("{INDEX}: index lacks `resumed`")]);
}

#[test]
fn presenters_are_found_by_their_impl() {
    let text = "pub struct WindowsPresenter;\n\nimpl Presenter for WindowsPresenter {\n}\n";
    assert_eq!(presenters_in(text), ["WindowsPresenter"]);
    assert_eq!(presenters_in("impl Other for X {}"), Vec::<String>::new());
}
