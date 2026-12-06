//! The architecture guardrail (ticket #123, ADR-0053): the engine core has no dependency and does
//! no I/O. Two tests of the root crate read the engine's `Cargo.toml` and `src/` (read only: tests
//! read files, never write them) and fail, naming the culprit, when
//!
//! - the engine gains a `[dependencies]` entry (also `[build-dependencies]`, a
//!   `[target.*.dependencies]` table, or a `[dependencies.<name>]` table; `[dev-dependencies]` are
//!   allowed): Phase I's invariant is that the engine has no serde, no hash and no YAML;
//! - a source file of `src/` names `std::fs`, `std::net`, `std::process` or `std::io`, however it
//!   is written: a path, a `::std::` path, or an item of a grouped import such as
//!   `use std::{fmt, io}`, on one line or several.
//!
//! Both are pure functions over `&str`, each tested on fixed texts, then applied to the real files.
//! A mention in a `//` comment (doc comments included) is not a use; a string literal or a block
//! comment naming `std::io` is flagged too: deliberate, the check stays simple and conservative.

use std::fs;
use std::path::{Path, PathBuf};

/// The dependency entries of a `Cargo.toml` text, each as `<table>: <name>`, in file order. A
/// `[dev-dependencies]` table (also under `[target.*]`) has none that count.
fn dependency_entries(cargo_toml: &str) -> Vec<String> {
    let mut found = Vec::new();
    // The table whose keys are dependencies, by the header text, when the current table is one.
    let mut dependency_table: Option<String> = None;
    for line in cargo_toml.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_start_matches('[');
            let header = header
                .split(']')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            dependency_table = None;
            match dependency_table_of(&header) {
                Some(Table::Keys) => dependency_table = Some(header),
                Some(Table::Named(name)) => found.push(format!("{header}: {name}")),
                None => {}
            }
            continue;
        }
        if let Some(table) = &dependency_table {
            if let Some((key, _)) = line.split_once('=') {
                let name = key.trim().trim_matches('"');
                let name = name.split('.').next().unwrap_or(name);
                found.push(format!("{table}: {name}"));
            }
        }
    }
    found
}

/// What a table header is, as far as dependencies go.
enum Table {
    /// `[dependencies]`: each key is a dependency.
    Keys,
    /// `[dependencies.serde]`: the table is one dependency, named by the last segment.
    Named(String),
}

/// `header` is the text of a table header. A dependency table is `dependencies`,
/// `build-dependencies`, or `target.<cfg>.dependencies` / `target.<cfg>.build-dependencies`, or any
/// of them followed by `.<name>`; `dev-dependencies` and `workspace.dependencies` are not.
fn dependency_table_of(header: &str) -> Option<Table> {
    const KINDS: [&str; 2] = ["dependencies", "build-dependencies"];
    let after_target = match header.strip_prefix("target.") {
        // The cfg or triple may contain dots: the kind follows the last `]`-free dot-separated tail.
        Some(rest) => KINDS
            .iter()
            .filter_map(|kind| rest.rfind(&format!(".{kind}")).map(|at| &rest[at + 1..]))
            .next()?,
        None => header,
    };
    for kind in KINDS {
        if after_target == kind {
            return Some(Table::Keys);
        }
        if let Some(name) = after_target.strip_prefix(&format!("{kind}.")) {
            return Some(Table::Named(name.trim_matches('"').to_string()));
        }
    }
    None
}

/// The forbidden `std` modules.
const FORBIDDEN: [&str; 4] = ["fs", "net", "process", "io"];

/// `source` without its `//` comments, line breaks kept so that line numbers stay.
fn without_line_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The `(line, path)` of every name of `std::fs`, `std::net`, `std::process` or `std::io` in
/// `source`, lines counted from 1, in source order: a direct path (`std::io::Error`, `::std::fs`),
/// or an item of a grouped import (`use std::{fmt, io::Read}`), the group on one line or several.
fn forbidden_std_uses(source: &str) -> Vec<(usize, String)> {
    let text: Vec<char> = without_line_comments(source).chars().collect();
    let line_of = |at: usize| 1 + text.iter().take(at).filter(|c| **c == '\n').count();
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let is_std = text[at..].starts_with(&['s', 't', 'd', ':', ':'])
            && (at == 0 || !is_identifier_char(text[at - 1]));
        if !is_std {
            at += 1;
            continue;
        }
        let mut cursor = at + 5;
        skip_whitespace(&text, &mut cursor);
        if text.get(cursor) == Some(&'{') {
            // A group: its items are split at the commas of depth 1; each item's first segment.
            let mut depth = 0usize;
            let mut item_start = Some(cursor + 1);
            let mut index = cursor;
            while index < text.len() {
                match text[index] {
                    '{' => depth += 1,
                    '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            check_item(&text, item_start.take(), &line_of, &mut found);
                            break;
                        }
                    }
                    ',' if depth == 1 => {
                        check_item(&text, item_start.take(), &line_of, &mut found);
                        item_start = Some(index + 1);
                    }
                    _ => {}
                }
                index += 1;
            }
            at = index;
        } else {
            check_item(&text, Some(cursor), &line_of, &mut found);
            at = cursor;
        }
    }
    found
}

fn skip_whitespace(text: &[char], cursor: &mut usize) {
    while text.get(*cursor).is_some_and(|c| c.is_whitespace()) {
        *cursor += 1;
    }
}

/// If the path that starts at `start` begins with a forbidden module, records it.
fn check_item(
    text: &[char],
    start: Option<usize>,
    line_of: &dyn Fn(usize) -> usize,
    found: &mut Vec<(usize, String)>,
) {
    let Some(mut cursor) = start else { return };
    skip_whitespace(text, &mut cursor);
    let first = cursor;
    let segment: String = text
        .iter()
        .skip(first)
        .take_while(|c| is_identifier_char(**c))
        .collect();
    if FORBIDDEN.contains(&segment.as_str()) {
        found.push((line_of(first), format!("std::{segment}")));
    }
}

#[test]
fn a_dependency_of_any_kind_is_named() {
    let text = r#"
[package]
name = "tcg-engine"

[dependencies]
serde = { version = "1", features = ["derive"] }
sha2.workspace = true

[build-dependencies]
cc = "1"

[target.'cfg(unix)'.dependencies]
libc = "0.2"

[dependencies.serde_yaml]
version = "0.9"

[dev-dependencies]
proptest = "1"

[target.'cfg(unix)'.dev-dependencies]
tempfile = "3"

[workspace.dependencies]
shared = "1"

[lints]
workspace = true
"#;
    assert_eq!(
        dependency_entries(text),
        vec![
            "dependencies: serde",
            "dependencies: sha2",
            "build-dependencies: cc",
            "target.'cfg(unix)'.dependencies: libc",
            "dependencies.serde_yaml: serde_yaml",
        ]
    );
}

#[test]
fn a_manifest_without_dependencies_has_no_entry() {
    let text = "[package]\nname = \"tcg-engine\"\n\n# [dependencies]\n# serde = \"1\"\n\n[dev-dependencies]\nx = \"1\"\n\n[lints]\nworkspace = true\n";
    assert!(dependency_entries(text).is_empty());
}

#[test]
fn std_fs_net_process_and_io_are_named_where_they_are_written() {
    let source = "use std::fs;\nfn f() -> ::std::net::TcpStream { todo }\nlet x = std::process::id();\nuse std::io::Error;\n";
    assert_eq!(
        forbidden_std_uses(source),
        vec![
            (1, "std::fs".to_string()),
            (2, "std::net".to_string()),
            (3, "std::process".to_string()),
            (4, "std::io".to_string()),
        ]
    );
}

#[test]
fn a_grouped_import_naming_std_io_is_named_on_one_line_or_several() {
    assert_eq!(
        forbidden_std_uses("use std::{fmt, io::Read};"),
        vec![(1, "std::io".to_string())]
    );
    let several = "use std::{\n    collections::BTreeMap,\n    fmt,\n    io,\n    sync::{Arc, OnceLock},\n};\n";
    assert_eq!(
        forbidden_std_uses(several),
        vec![(4, "std::io".to_string())]
    );
    let nested = "use std::{fmt::{self, Write}, fs::{self, File}};";
    assert_eq!(forbidden_std_uses(nested), vec![(1, "std::fs".to_string())]);
}

#[test]
fn a_string_literal_or_a_block_comment_naming_std_io_is_flagged_too() {
    // Deliberate: the check is simple and conservative, and does not parse Rust.
    assert_eq!(
        forbidden_std_uses("let text = \"std::io::Error\";"),
        vec![(1, "std::io".to_string())]
    );
    assert_eq!(
        forbidden_std_uses("/* see std::fs */ fn f() {}"),
        vec![(1, "std::fs".to_string())]
    );
}

#[test]
fn other_std_modules_comments_and_look_alikes_are_not_named() {
    let source = "use std::collections::BTreeMap;\nuse std::{fmt, sync::Arc};\n// std::fs is not used here\nuse std::iter::once;\nlet nostd::io = 1;\nuse std::ops::Range; // std::net\nlet io = 1;\nlet std_fs = 2;\n";
    assert!(forbidden_std_uses(source).is_empty());
}

fn engine_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `directory`, recursively, in path order.
fn rust_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(directory)
        .expect("a source directory is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_engine_has_no_dependency() {
    let manifest = fs::read_to_string(engine_root().join("Cargo.toml")).expect("Cargo.toml");
    let entries = dependency_entries(&manifest);
    assert!(
        entries.is_empty(),
        "the engine core has no dependency (no serde, no hash, no YAML), but Cargo.toml has: {}",
        entries.join(", ")
    );
}

#[test]
fn the_engine_source_names_no_std_io() {
    let files = rust_files(&engine_root().join("src"));
    assert!(files.len() >= 20, "src/ holds the engine: {}", files.len());
    let mut culprits = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("a source file is readable");
        for (line, path) in forbidden_std_uses(&source) {
            culprits.push(format!("{}:{line} names {path}", file.display()));
        }
    }
    assert!(
        culprits.is_empty(),
        "the engine core does no I/O (no std::fs, std::net, std::process or std::io): {}",
        culprits.join("; ")
    );
}
