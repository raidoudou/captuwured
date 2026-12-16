//! Guard: no French text left in the code. English is the source language
//! and French lives in `app/locales/fr.json`, so a string literal with a
//! French accented letter in a non-test source file is a string that
//! escaped the catalogs.
//!
//! Scanned: `app/src` (`.ts`, `.js`, `.svelte`), `app/src-tauri/src` and
//! `crates/*/src` (`.rs`). Left out: comments, test files (`*.test.ts`,
//! `*.spec.ts`), Rust items under `#[cfg(test)]` (and the files of
//! `#[cfg(test)] mod x;`), the catalogs (JSON is not scanned) and
//! [`ALLOWED`]. In a `.svelte` file the markup counts as a literal: text
//! there is shown as it is.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The French literals kept on purpose: (file from the repository root,
/// the literal, why). Keep it short: a new entry needs a reason that is
/// not « UI text » (that goes to the catalogs).
const ALLOWED: &[(&str, &str, &str)] = &[
    // Copies exported before Plan 11 are named « … (édité).mp4 »: they are
    // still recognised as edited copies (scan, assign, plan stems).
    (
        "crates/clipper-core/src/library.rs",
        "édité",
        "legacy edited-copy suffix on disk",
    ),
];

/// French letters with a diacritic (Latin-1 and the ligatures).
fn is_french_accent(c: char) -> bool {
    "àâäçéèêëîïôöùûüÿœæÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ".contains(c)
}

/// A literal found in a source: where it starts in the code left once
/// comments are dropped, its line, its text.
#[derive(Debug)]
struct Lit {
    pos: usize,
    line: usize,
    text: String,
}

/// Rust source → (code without comments, string contents replaced by `""`;
/// the string and char literals).
fn lex_rust(src: &str) -> (String, Vec<Lit>) {
    let s: Vec<char> = src.chars().collect();
    let (mut code, mut lits) = (String::new(), Vec::new());
    let (mut i, mut line) = (0, 1);
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < s.len() {
                if s[i] == '/' && s.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    line += usize::from(s[i] == '\n');
                    i += 1;
                }
            }
            continue;
        }
        // Raw string: r"…", r#"…"#, br"…", cr#"…"# (not a raw identifier).
        let raw_prefix = i == 0
            || !ident(s[i - 1])
            || (matches!(s[i - 1], 'b' | 'c') && (i < 2 || !ident(s[i - 2])));
        if c == 'r' && raw_prefix {
            let mut j = i + 1;
            while s.get(j) == Some(&'#') {
                j += 1;
            }
            if s.get(j) == Some(&'"') {
                let hashes = j - i - 1;
                let (start, at) = (line, code.len());
                let mut text = String::new();
                j += 1;
                while j < s.len() {
                    if s[j] == '"' && (0..hashes).all(|k| s.get(j + 1 + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    line += usize::from(s[j] == '\n');
                    text.push(s[j]);
                    j += 1;
                }
                code.push_str("\"\"");
                lits.push(Lit {
                    pos: at,
                    line: start,
                    text,
                });
                i = j;
                continue;
            }
        }
        if c == '"' {
            let (start, at) = (line, code.len());
            let mut text = String::new();
            i += 1;
            while i < s.len() && s[i] != '"' {
                if s[i] == '\\' {
                    text.push(s[i]);
                    i += 1;
                }
                if let Some(&ch) = s.get(i) {
                    line += usize::from(ch == '\n');
                    text.push(ch);
                }
                i += 1;
            }
            i += 1;
            code.push_str("\"\"");
            lits.push(Lit {
                pos: at,
                line: start,
                text,
            });
            continue;
        }
        if c == '\'' {
            // A char literal ('x', '\n', '\u{e9}'), or a lifetime ('a).
            let end = if next == Some('\\') {
                (i + 3..s.len()).find(|&k| s[k] == '\'')
            } else if s.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            if let Some(end) = end {
                let text: String = s[i + 1..end].iter().collect();
                lits.push(Lit {
                    pos: code.len(),
                    line,
                    text,
                });
                code.push_str("' '");
                i = end + 1;
                continue;
            }
        }
        line += usize::from(c == '\n');
        code.push(c);
        i += 1;
    }
    (code, lits)
}

/// The byte ranges of `code` (from [`lex_rust`]) under `#[cfg(test)]`, and
/// the modules declared there without a body (`#[cfg(test)] mod x;`).
fn test_items(code: &str) -> (Vec<(usize, usize)>, Vec<String>) {
    let (mut ranges, mut modules) = (Vec::new(), Vec::new());
    let b = code.as_bytes();
    let mut from = 0;
    while let Some(found) = code[from..].find("#[cfg(") {
        let start = from + found;
        let Some(close) = code[start..].find(']') else {
            break;
        };
        let attr: String = code[start..start + close + 1]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        from = start + close + 1;
        if attr != "#[cfg(test)]" && !attr.starts_with("#[cfg(all(test,") {
            continue;
        }
        let mut depth = 0i32;
        let mut end = b.len();
        for (k, &ch) in b.iter().enumerate().skip(from) {
            match ch {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 && ch == b'}' {
                        end = k + 1;
                        break;
                    }
                }
                b';' if depth == 0 => {
                    end = k + 1;
                    break;
                }
                _ => {}
            }
        }
        let item = &code[from..end];
        if !item.contains('{')
            && let Some(at) = item.find("mod ")
        {
            let name: String = item[at + 4..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            modules.push(name);
        }
        ranges.push((start, end));
        from = end;
    }
    (ranges, modules)
}

/// The file of module `name` declared in `file`.
fn module_files(file: &Path, name: &str) -> [PathBuf; 2] {
    let dir = file.parent().unwrap();
    let stem = file.file_stem().unwrap().to_string_lossy();
    let base = if matches!(&*stem, "mod" | "lib" | "main") {
        dir.to_path_buf()
    } else {
        dir.join(&*stem)
    };
    [
        base.join(format!("{name}.rs")),
        base.join(name).join("mod.rs"),
    ]
}

/// TypeScript or JavaScript → the string literals and template texts,
/// with their lines. Comments and regular expressions are skipped.
fn lex_script(src: &str, first_line: usize) -> Vec<Lit> {
    let s: Vec<char> = src.chars().collect();
    let mut lits = Vec::new();
    let (mut i, mut line) = (0, first_line);
    lex_code(&s, &mut i, &mut line, false, &mut lits);
    lits
}

/// Code until the end, or (`in_template`) the `}` closing a `${`.
fn lex_code(s: &[char], i: &mut usize, line: &mut usize, in_template: bool, lits: &mut Vec<Lit>) {
    let mut braces = 0;
    // The last significant thing seen: decides whether `/` starts a regex.
    let mut last = String::new();
    while *i < s.len() {
        let c = s[*i];
        let next = s.get(*i + 1).copied();
        if c == '\n' {
            *line += 1;
            *i += 1;
            continue;
        }
        if c.is_whitespace() {
            *i += 1;
            continue;
        }
        if c == '/' && next == Some('/') {
            while *i < s.len() && s[*i] != '\n' {
                *i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            *i += 2;
            while *i < s.len() && !(s[*i] == '*' && s.get(*i + 1) == Some(&'/')) {
                *line += usize::from(s[*i] == '\n');
                *i += 1;
            }
            *i += 2;
            continue;
        }
        if c == '\'' || c == '"' {
            let (start, mut text) = (*line, String::new());
            *i += 1;
            while *i < s.len() && s[*i] != c && s[*i] != '\n' {
                if s[*i] == '\\' {
                    text.push(s[*i]);
                    *i += 1;
                }
                if let Some(&ch) = s.get(*i) {
                    text.push(ch);
                }
                *i += 1;
            }
            *i += 1;
            lits.push(Lit {
                pos: 0,
                line: start,
                text,
            });
            last = "\"".into();
            continue;
        }
        if c == '`' {
            *i += 1;
            let (mut start, mut text) = (*line, String::new());
            while *i < s.len() && s[*i] != '`' {
                if s[*i] == '\\' {
                    text.push(s[*i]);
                    *i += 1;
                } else if s[*i] == '$' && s.get(*i + 1) == Some(&'{') {
                    lits.push(Lit {
                        pos: 0,
                        line: start,
                        text: std::mem::take(&mut text),
                    });
                    *i += 2;
                    lex_code(s, i, line, true, lits);
                    start = *line;
                    continue;
                }
                if let Some(&ch) = s.get(*i) {
                    *line += usize::from(ch == '\n');
                    text.push(ch);
                }
                *i += 1;
            }
            *i += 1;
            lits.push(Lit {
                pos: 0,
                line: start,
                text,
            });
            last = "\"".into();
            continue;
        }
        if c == '/' {
            let keyword = matches!(
                last.as_str(),
                "return"
                    | "typeof"
                    | "case"
                    | "do"
                    | "else"
                    | "in"
                    | "of"
                    | "new"
                    | "delete"
                    | "void"
                    | "throw"
                    | "yield"
                    | "await"
            );
            let after_operator = last.len() == 1 && "(,=:[!&|?{};+-*%<>~^".contains(last.as_str());
            if last.is_empty() || keyword || after_operator {
                *i += 1;
                let mut class = false;
                while *i < s.len() && s[*i] != '\n' && (class || s[*i] != '/') {
                    match s[*i] {
                        '\\' => *i += 1,
                        '[' => class = true,
                        ']' => class = false,
                        _ => {}
                    }
                    *i += 1;
                }
                *i += 1;
                while *i < s.len() && s[*i].is_alphabetic() {
                    *i += 1;
                }
                last = "/re/".into();
                continue;
            }
        }
        if c.is_alphanumeric() || c == '_' || c == '$' {
            let mut word = String::new();
            while *i < s.len() && (s[*i].is_alphanumeric() || s[*i] == '_' || s[*i] == '$') {
                word.push(s[*i]);
                *i += 1;
            }
            last = word;
            continue;
        }
        if c == '{' {
            braces += 1;
        } else if c == '}' {
            if in_template && braces == 0 {
                *i += 1;
                return;
            }
            braces -= 1;
        }
        last = c.to_string();
        *i += 1;
    }
}

/// The literals of a `.svelte` file: those of its scripts, and its markup
/// (outside `<!-- -->` and `<style>`) line by line.
fn lex_svelte(src: &str) -> Vec<Lit> {
    let mut lits = Vec::new();
    let mut rest = src;
    let mut line = 1;
    while !rest.is_empty() {
        let script = rest.find("<script");
        let style = rest.find("<style");
        let comment = rest.find("<!--");
        let next = [script, style, comment].into_iter().flatten().min();
        let markup = &rest[..next.unwrap_or(rest.len())];
        for (k, text) in markup.split('\n').enumerate() {
            lits.push(Lit {
                pos: 0,
                line: line + k,
                text: text.to_owned(),
            });
        }
        line += markup.matches('\n').count();
        let Some(at) = next else { break };
        rest = &rest[at..];
        let close = if Some(at) == comment {
            "-->"
        } else if Some(at) == script {
            "</script>"
        } else {
            "</style>"
        };
        let end = rest.find(close).map_or(rest.len(), |k| k + close.len());
        if Some(at) == script {
            let body_from = rest.find('>').map_or(rest.len(), |k| k + 1);
            let body_end = rest.find(close).unwrap_or(rest.len());
            let body_line = line + rest[..body_from].matches('\n').count();
            lits.extend(lex_script(&rest[body_from..body_end], body_line));
        }
        line += rest[..end].matches('\n').count();
        rest = &rest[end..];
    }
    lits
}

/// Every source file under `dir` with one of `exts`.
fn sources(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, exts, out);
        } else if path
            .extension()
            .is_some_and(|e| exts.iter().any(|x| e == *x))
        {
            out.push(path);
        }
    }
}

/// The French literals of the project: `file:line: literal`, with the
/// allow-list entries that matched.
fn scan(root: &Path) -> (Vec<String>, BTreeSet<usize>) {
    let mut found = Vec::new();
    let mut used = BTreeSet::new();
    let rel = |p: &Path| {
        p.strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    };
    let mut report = |path: &Path, lits: Vec<Lit>| {
        let file = rel(path);
        for lit in lits
            .into_iter()
            .filter(|l| l.text.chars().any(is_french_accent))
        {
            let allowed = ALLOWED
                .iter()
                .position(|(f, text, _)| *f == file && *text == lit.text);
            match allowed {
                Some(k) => {
                    used.insert(k);
                }
                None => found.push(format!("{file}:{}: {}", lit.line, lit.text.trim())),
            }
        }
    };

    // The front.
    let mut front = Vec::new();
    sources(&root.join("app/src"), &["ts", "js", "svelte"], &mut front);
    for path in front {
        let name = path.file_name().unwrap().to_string_lossy();
        if name.contains(".test.") || name.contains(".spec.") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let lits = if name.ends_with(".svelte") {
            lex_svelte(&text)
        } else {
            lex_script(&text, 1)
        };
        report(&path, lits);
    }

    // The Rust: the app and the crates.
    let mut rust = Vec::new();
    sources(&root.join("app/src-tauri/src"), &["rs"], &mut rust);
    for krate in std::fs::read_dir(root.join("crates")).unwrap() {
        sources(&krate.unwrap().path().join("src"), &["rs"], &mut rust);
    }
    let mut lexed = Vec::new();
    let mut test_files = BTreeSet::new();
    for path in rust {
        let text = std::fs::read_to_string(&path).unwrap();
        let (code, lits) = lex_rust(&text);
        let (ranges, modules) = test_items(&code);
        for name in modules {
            test_files.extend(module_files(&path, &name));
        }
        let whole_file = code.contains("#![cfg(test)]");
        lexed.push((path, lits, ranges, whole_file));
    }
    for (path, lits, ranges, whole_file) in lexed {
        if whole_file || test_files.contains(&path) {
            continue;
        }
        let lits = lits
            .into_iter()
            .filter(|l| !ranges.iter().any(|&(a, b)| (a..b).contains(&l.pos)))
            .collect();
        report(&path, lits);
    }
    (found, used)
}

#[test]
fn no_french_literal_outside_the_catalogs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let (found, used) = scan(&root);
    assert!(
        found.is_empty(),
        "French text in the code: move it to app/locales (en.json, fr.json) and use tr / t, \
         or, if it must stay (a name on disk, not UI text), add it to ALLOWED in \
         app/src-tauri/src/french_guard.rs with the reason:\n{}",
        found.join("\n")
    );
    let stale: Vec<_> = ALLOWED
        .iter()
        .enumerate()
        .filter(|(k, _)| !used.contains(k))
        .map(|(_, e)| e)
        .collect();
    assert!(
        stale.is_empty(),
        "ALLOWED entries no longer found, remove them: {stale:?}"
    );
}

#[test]
fn rust_comments_and_test_items_are_left_out() {
    let src = r##"
        // « Réglages »
        /* « Éditer » /* nested */ */
        /// « Bibliothèque »
        fn f<'a>(x: &'a str) -> char { let _ = r#"raw "é""#; 'é' }
        const A: &str = "keep";
        #[cfg(test)]
        mod tests { fn g() { let _ = "testé"; let _ = '{'; } }
        #[cfg(test)]
        mod more;
        const B: &str = "après";
    "##;
    let (code, lits) = lex_rust(src);
    let (ranges, modules) = test_items(&code);
    let kept: Vec<_> = lits
        .iter()
        .filter(|l| !ranges.iter().any(|&(a, b)| (a..b).contains(&l.pos)))
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(kept, [r#"raw "é""#, "é", "keep", "après"]);
    assert_eq!(modules, ["more"]);
    assert_eq!(lits.iter().find(|l| l.text == "après").unwrap().line, 11);
}

#[test]
fn script_comments_and_regexes_are_left_out() {
    let src = "// « Réglages »\n/* « Éditer » */\nconst a = 'été', b = \"x\";\nconst r = /[\"']é/g;\nconst t = `a ${f('ç')} b`;\nconst d = x / 2 / 'à';\n";
    let texts: Vec<_> = lex_script(src, 1)
        .into_iter()
        .map(|l| (l.line, l.text))
        .collect();
    assert_eq!(
        texts,
        [
            (3, "été".to_owned()),
            (3, "x".to_owned()),
            (5, "a ".to_owned()),
            (5, "ç".to_owned()),
            (5, " b".to_owned()),
            (6, "à".to_owned()),
        ]
    );
}

#[test]
fn svelte_markup_counts_but_not_its_comments_or_style() {
    let src = "<script lang=\"ts\">\n  // « Réglages »\n  const a = 'é';\n</script>\n\n<!-- « Éditer » -->\n<p>Bibliothèque</p>\n<style>\n  /* « Réglages » */\n</style>\n";
    let french: Vec<_> = lex_svelte(src)
        .into_iter()
        .filter(|l| l.text.chars().any(is_french_accent))
        .map(|l| (l.line, l.text))
        .collect();
    assert_eq!(
        french,
        [(3, "é".to_owned()), (7, "<p>Bibliothèque</p>".to_owned())]
    );
}
