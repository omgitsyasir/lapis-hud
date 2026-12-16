//! The out-of-line `mod name;` declarations of one Rust source file. Std only.
//!
//! A small lexer drops comments (doc comments too), string, char and raw-string literals, so
//! a `mod` in a comment or a string never counts, while the value of `#[path = "..."]`
//! survives. Every other attribute, `cfg` included, is ignored on purpose.

/// One `mod name;`, with the value of its `#[path]` attribute if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub name: String,
    pub path: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Str(String),
    Punct(char),
}

/// The declarations in `text`, and a problem (`line N: ...`) for each one it can't resolve.
pub fn decls(text: &str) -> (Vec<Decl>, Vec<String>) {
    let tokens = lex(text);
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut depth = 0usize;
    let mut inline: Vec<usize> = Vec::new();
    let mut pending_path: Option<String> = None;
    let mut k = 0;
    while k < tokens.len() {
        let (tok, line) = &tokens[k];
        match tok {
            Tok::Punct('#') => {
                if let Some(path) = path_attribute(&tokens[k + 1..]) {
                    pending_path = Some(path);
                }
            }
            Tok::Ident(word) if word == "mod" => {
                let name = match tokens.get(k + 1) {
                    Some((Tok::Ident(name), _)) => name.clone(),
                    _ => {
                        k += 1;
                        continue;
                    }
                };
                match tokens.get(k + 2) {
                    Some((Tok::Punct(';'), _)) => {
                        if inline.is_empty() {
                            found.push(Decl {
                                name,
                                path: pending_path.take(),
                                line: *line,
                            });
                        } else {
                            problems.push(format!(
                                "line {line}: mod {name}; inside an inline module is not supported"
                            ));
                        }
                        pending_path = None;
                        k += 3;
                        continue;
                    }
                    Some((Tok::Punct('{'), _)) => {
                        depth += 1;
                        inline.push(depth);
                        pending_path = None;
                        k += 3;
                        continue;
                    }
                    _ => {}
                }
            }
            Tok::Punct('{') => {
                depth += 1;
                pending_path = None;
            }
            Tok::Punct('}') => {
                if inline.last() == Some(&depth) {
                    inline.pop();
                }
                depth = depth.saturating_sub(1);
                pending_path = None;
            }
            Tok::Punct(';') => pending_path = None,
            _ => {}
        }
        k += 1;
    }
    (found, problems)
}

/// The value of `[path = "..."]` (or `![...]`) at the start of `rest`, the tokens after a `#`.
fn path_attribute(rest: &[(Tok, usize)]) -> Option<String> {
    let rest = match rest.first() {
        Some((Tok::Punct('!'), _)) => &rest[1..],
        _ => rest,
    };
    match rest {
        [(Tok::Punct('['), _), (Tok::Ident(key), _), (Tok::Punct('='), _), (Tok::Str(value), _), (Tok::Punct(']'), _), ..]
            if key == "path" =>
        {
            Some(value.clone())
        }
        _ => None,
    }
}

/// Identifiers, string literals and punctuation of `text`, each with its line.
fn lex(text: &str) -> Vec<(Tok, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '/' && at(i + 1) == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            i = block_comment(&chars, i, &mut line);
        } else if c == '"' {
            let start = line;
            let (value, next) = string(&chars, i + 1, &mut line);
            tokens.push((Tok::Str(value), start));
            i = next;
        } else if c == '\'' {
            i = char_or_lifetime(&chars, i, &mut line);
        } else if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            i = after_word(&chars, word, i, &mut line, &mut tokens);
        } else {
            tokens.push((Tok::Punct(c), line));
            i += 1;
        }
    }
    tokens
}

/// Handles a word ending before `i`: a string prefix (`b"`, `r#"`, ...), a raw identifier
/// (`r#mod`) or a plain identifier. Returns where lexing continues.
fn after_word(
    chars: &[char],
    word: String,
    i: usize,
    line: &mut usize,
    tokens: &mut Vec<(Tok, usize)>,
) -> usize {
    let at = |j: usize| chars.get(j).copied().unwrap_or('\0');
    let start = *line;
    if matches!(word.as_str(), "b" | "c") && at(i) == '"' {
        let (value, next) = string(chars, i + 1, line);
        tokens.push((Tok::Str(value), start));
        return next;
    }
    if matches!(word.as_str(), "r" | "br" | "cr") && matches!(at(i), '"' | '#') {
        let hashes = chars[i..].iter().take_while(|c| **c == '#').count();
        if at(i + hashes) == '"' {
            let (value, next) = raw_string(chars, i + hashes + 1, hashes, line);
            tokens.push((Tok::Str(value), start));
            return next;
        }
        if word == "r" && hashes == 1 {
            // A raw identifier (`r#mod` is a name, not the keyword).
            let end = i
                + 1
                + chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_alphanumeric() || **c == '_')
                    .count();
            let raw: String = chars[i + 1..end].iter().collect();
            tokens.push((Tok::Ident(format!("r#{raw}")), start));
            return end;
        }
    }
    tokens.push((Tok::Ident(word), start));
    i
}

fn block_comment(chars: &[char], mut i: usize, line: &mut usize) -> usize {
    let mut nesting = 0usize;
    while i < chars.len() {
        let (c, next) = (chars[i], chars.get(i + 1).copied().unwrap_or('\0'));
        if c == '/' && next == '*' {
            nesting += 1;
            i += 2;
        } else if c == '*' && next == '/' {
            nesting -= 1;
            i += 2;
            if nesting == 0 {
                return i;
            }
        } else {
            if c == '\n' {
                *line += 1;
            }
            i += 1;
        }
    }
    i
}

/// The content of a string literal whose body starts at `i`, and the index after it.
fn string(chars: &[char], mut i: usize, line: &mut usize) -> (String, usize) {
    let mut value = String::new();
    while i < chars.len() {
        match chars[i] {
            '"' => return (value, i + 1),
            '\\' => {
                value.push('\\');
                if let Some(next) = chars.get(i + 1) {
                    if *next == '\n' {
                        *line += 1;
                    }
                    value.push(*next);
                }
                i += 2;
            }
            c => {
                if c == '\n' {
                    *line += 1;
                }
                value.push(c);
                i += 1;
            }
        }
    }
    (value, i)
}

fn raw_string(chars: &[char], mut i: usize, hashes: usize, line: &mut usize) -> (String, usize) {
    let mut value = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '"'
            && chars[i + 1..]
                .iter()
                .take(hashes)
                .filter(|c| **c == '#')
                .count()
                == hashes
        {
            return (value, i + 1 + hashes);
        }
        if c == '\n' {
            *line += 1;
        }
        value.push(c);
        i += 1;
    }
    (value, i)
}

/// Skips a char literal (`'x'`, `'\n'`) at `i`, or just the quote of a lifetime or label.
fn char_or_lifetime(chars: &[char], i: usize, line: &mut usize) -> usize {
    let at = |j: usize| chars.get(j).copied().unwrap_or('\0');
    if at(i + 1) == '\\' {
        let mut j = i + 3;
        while j < chars.len() && chars[j] != '\'' && chars[j] != '\n' {
            j += 1;
        }
        return j + 1;
    }
    if at(i + 2) == '\'' {
        if at(i + 1) == '\n' {
            *line += 1;
        }
        return i + 3;
    }
    i + 1
}
