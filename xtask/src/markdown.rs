//! Reading entries out of a reference page. Pure: no I/O.

/// The fields every entry has, after its `### `name`` heading.
pub const FIELDS: [&str; 7] = [
    "Since", "Params", "Result", "Errors", "Events", "Example", "Notes",
];

/// One `### `name`` heading and the lines up to the next heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// 1-based.
    pub line: usize,
    pub body: Vec<String>,
}

/// The entries of `text`, and a problem for each `###` heading that is not an entry.
pub fn entries(text: &str) -> (Vec<Entry>, Vec<String>) {
    let (mut entries, mut problems) = (Vec::new(), Vec::new());
    let mut current: Option<Entry> = None;
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced && line.starts_with('#') {
            entries.extend(current.take());
            if line.starts_with("### ") {
                match entry_name(line) {
                    Some(name) => {
                        current = Some(Entry {
                            name: name.to_owned(),
                            line: index + 1,
                            body: Vec::new(),
                        });
                    }
                    None => problems.push(format!(
                        "line {}: entry headings must be ### `name`",
                        index + 1
                    )),
                }
            }
            continue;
        }
        if let Some(entry) = current.as_mut() {
            entry.body.push(line.to_owned());
        }
    }
    entries.extend(current);
    (entries, problems)
}

/// `NAME` of a line that is exactly `### `NAME``.
fn entry_name(line: &str) -> Option<&str> {
    let name = line.trim_end().strip_prefix("### `")?.strip_suffix('`')?;
    (!name.is_empty() && !name.contains('`')).then_some(name)
}

/// The template fields `entry` lacks, in template order.
pub fn missing_fields(entry: &Entry) -> Vec<&'static str> {
    FIELDS
        .into_iter()
        .filter(|field| {
            let label = format!("**{field}:**");
            !entry.body.iter().any(|line| {
                let line = line.trim_start();
                let line = line.strip_prefix("- ").unwrap_or(line);
                line.starts_with(&label)
            })
        })
        .collect()
}
