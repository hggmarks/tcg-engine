//! Guardrail #131 over the readers of `tcg-wire` (ticket #127): a first-error-wins chain of checks
//! is tested with a row for each adjacent pair of its checks, both failing, so that swapping two
//! adjacent checks fails a test. (`cargo mutants` would not: it replaces bodies, operators and match
//! arms, and never swaps two statements.)
//!
//! The documents are the committed goldens: the eight Golden Records, each of their Actions as an
//! Action document, the 52 Golden Observed Steps of `duel-flip-ambush`, and each of their Observed
//! Legal Actions as an Observed Action document, and the Observed Steps that `self_play_observed`
//! hands over for a few measured Seeds of each of the four rulesets (the steps that reach a kind of
//! Observed Event or value the goldens do not hold). The text is canonical (ADR-0055): one member per
//! line, a fixed indent, the members in the declared order. So a line-based helper corrupts the
//! copy of a document in memory (never a golden file): it replaces the value of a member or array
//! item, from its line through the line that closes it, with `true` (with `"corrupt"` for a
//! boolean), a shape error that no field accepts.
//!
//! - Stage 1 (generated): for every container of every document, each adjacent pair (a, b) of its
//!   children in written order, which is declared order. The oracle: the error with both
//!   corrupted is the error with only a corrupted, which is not the error with only b corrupted
//!   (b alone does fail). Rows are deduplicated by the shape of the container (its path without
//!   array indices, and its `kind` if it is tagged) and the index of the pair (for an array, the
//!   first three pairs stand for all: its items are read by one loop); each document type pins its
//!   row count.
//! - The chain inside one object (generated, one row set per shape of object): a `kind` that is
//!   wrong, then a duplicate field, then an unknown field, then a missing field, then the first
//!   value, each adjacent pair both failing.
//! - The Session Error (ticket #142, ADR-0060): one document per kind, once with a `path` and once
//!   with a `null` one, through the same two generated tables. Its reader has one object and no
//!   stage 2.
//! - Stage 2 of the Game Record and of the Observed Step, pair by pair, and stage 1 before stage 2.
//! - Replay's identity checks (ADR-0054), in `crates/tcg-selfplay/tests/selfplay/record_and_replay.rs`,
//!   and the catalog's `from_item_below` pass (ADR-0053), in `tests/card_catalog.rs`
//!   (`the_first_undeclared_from_item_below_in_card_effect_param_order_is_the_error`).

#[path = "common/wire_goldens.rs"]
mod wire_goldens;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use tcg_engine::deck_list::DeckList;
use tcg_engine::random::Seed;
use tcg_loader::load_deck_list;
use tcg_selfplay::self_play_observed;
use tcg_wire::{
    read_action, read_game_record, read_observed_action, read_observed_step, read_session_error,
    write_action, write_observed_action, write_observed_step, write_session_error, SessionError,
    SessionErrorKind, WireError, WireErrorKind,
};
use wire_goldens::{golden_records, GOLDEN_DIR};

// ---- the line tree of a canonical document

/// One segment of the path to a member or an item.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seg {
    Key(String),
    Index(usize),
}

/// A member, an array item or the root, as the lines it spans.
#[derive(Debug, Clone)]
struct Part {
    /// The member name; `None` for an array item and the root.
    key: Option<String>,
    /// The first and the last line, inclusive.
    first: usize,
    last: usize,
    body: Body,
}

#[derive(Debug, Clone)]
enum Body {
    /// One line: a scalar, or an empty `[]`/`{}`.
    Scalar(String),
    Object(Vec<Part>),
    Array(Vec<Part>),
}

impl Part {
    fn children(&self) -> &[Part] {
        match &self.body {
            Body::Object(children) | Body::Array(children) => children,
            Body::Scalar(_) => &[],
        }
    }

    fn is_object(&self) -> bool {
        matches!(self.body, Body::Object(_))
    }

    /// The `kind` of a tagged object.
    fn tag(&self) -> Option<&str> {
        if !self.is_object() {
            return None;
        }
        self.children().iter().find_map(|child| {
            let Body::Scalar(text) = &child.body else {
                return None;
            };
            (child.key.as_deref() == Some("kind"))
                .then(|| text.trim_matches('"'))
                .filter(|_| text.starts_with('"'))
        })
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The members or items of the container opened on line `open`, and the line that closes it.
fn parse_container(lines: &[&str], open: usize) -> (Vec<Part>, usize) {
    let opener = lines[open].trim_end().trim_end_matches(',');
    let in_object = opener.ends_with('{');
    let indent = indent_of(lines[open]);
    let mut children = Vec::new();
    let mut at = open + 1;
    loop {
        let line = lines[at];
        let trimmed = line.trim_start();
        if indent_of(line) == indent && (trimmed.starts_with('}') || trimmed.starts_with(']')) {
            return (children, at);
        }
        let (key, value) = match in_object.then(|| trimmed.split_once("\": ")).flatten() {
            Some((key, value)) => (Some(key.trim_start_matches('"').to_owned()), value),
            None => (None, trimmed),
        };
        let value = value.trim_end().trim_end_matches(',');
        let part = if value == "{" || value == "[" {
            let (grandchildren, close) = parse_container(lines, at);
            Part {
                key,
                first: at,
                last: close,
                body: if value == "{" {
                    Body::Object(grandchildren)
                } else {
                    Body::Array(grandchildren)
                },
            }
        } else {
            Part {
                key,
                first: at,
                last: at,
                body: Body::Scalar(value.to_owned()),
            }
        };
        at = part.last + 1;
        children.push(part);
    }
}

fn parse(text: &str) -> Part {
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.first(),
        Some(&"{"),
        "a canonical document opens with {{"
    );
    let (children, close) = parse_container(&lines, 0);
    Part {
        key: None,
        first: 0,
        last: close,
        body: Body::Object(children),
    }
}

fn find<'a>(root: &'a Part, path: &[Seg]) -> &'a Part {
    let mut part = root;
    for seg in path {
        part = match seg {
            Seg::Key(key) => part
                .children()
                .iter()
                .find(|child| child.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("no member `{key}` at {path:?}")),
            Seg::Index(index) => part
                .children()
                .get(*index)
                .unwrap_or_else(|| panic!("no item {index} at {path:?}")),
        };
    }
    part
}

fn comma_of(lines: &[&str], part: &Part) -> &'static str {
    if lines[part.last].trim_end().ends_with(',') {
        ","
    } else {
        ""
    }
}

fn join(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

/// `text` with the value at `path` replaced by the JSON `value`, key and comma kept.
fn replace_with(text: &str, path: &[Seg], value: &str) -> String {
    let root = parse(text);
    let part = find(&root, path);
    let lines: Vec<&str> = text.lines().collect();
    let indent = " ".repeat(indent_of(lines[part.first]));
    let key = part
        .key
        .as_ref()
        .map(|key| format!("\"{key}\": "))
        .unwrap_or_default();
    let line = format!("{indent}{key}{value}{}", comma_of(&lines, part));
    let mut out = owned(&lines[..part.first]);
    out.push(line);
    out.extend(owned(&lines[part.last + 1..]));
    join(&out)
}

/// `text` with the value at `path` replaced by one no reader accepts.
fn corrupt(text: &str, path: &[Seg]) -> String {
    let root = parse(text);
    let part = find(&root, path);
    let replacement = match &part.body {
        Body::Scalar(value) if value == "true" || value == "false" => "\"corrupt\"",
        _ => "true",
    };
    replace_with(text, path, replacement)
}

/// `text` without the member or item at `path`.
fn remove(text: &str, path: &[Seg]) -> String {
    let root = parse(text);
    let part = find(&root, path);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = owned(&lines[..part.first]);
    out.extend(owned(&lines[part.last + 1..]));
    if comma_of(&lines, part).is_empty() {
        // It was the last one: the one before it is now the last, without a comma.
        let before = &mut out[part.first - 1];
        if before.ends_with(',') {
            before.pop();
        }
    }
    join(&out)
}

/// `text` with the member at `path` written twice, one after the other.
fn duplicate(text: &str, path: &[Seg]) -> String {
    let root = parse(text);
    let part = find(&root, path);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = owned(&lines[..part.last]);
    let mut closing = lines[part.last].trim_end().trim_end_matches(',').to_owned();
    closing.push(',');
    out.push(closing);
    out.extend(owned(&lines[part.first..part.last]));
    out.push(lines[part.last].to_owned());
    out.extend(owned(&lines[part.last + 1..]));
    join(&out)
}

/// `text` with the member `"zz_unknown": 1` appended to the object at `path`.
fn append_unknown(text: &str, path: &[Seg]) -> String {
    let root = parse(text);
    let object = find(&root, path);
    let lines: Vec<&str> = text.lines().collect();
    let last = object.children().last().expect("an object with a member");
    let indent = " ".repeat(indent_of(lines[last.first]));
    let mut out = owned(&lines[..=last.last]);
    out[last.last].push(',');
    out.push(format!("{indent}\"zz_unknown\": 1"));
    out.extend(owned(&lines[last.last + 1..]));
    join(&out)
}

// ---- the oracle

/// What a reader says of a text: nothing is kept of a value that was read.
type Reading<'a> = &'a dyn Fn(&str) -> Result<(), WireError>;

/// A row of a table: where, and the three texts of the oracle.
struct Row {
    what: String,
    /// The `kind` of the tagged object the pair is in, if it is tagged.
    tag: Option<String>,
    /// The text with both checks failing, the text with only the earlier one, and the text with
    /// only the later one.
    both: String,
    earlier: String,
    later: String,
}

impl Row {
    /// What is wrong with the row, or `None`: both fail, the earlier check's error is the one
    /// reported, and it is not the later check's.
    fn wrong(&self, read: Reading) -> Option<String> {
        let (both, earlier, later) = (read(&self.both), read(&self.earlier), read(&self.later));
        let (Err(both), Err(earlier), Err(later)) = (both, earlier, later) else {
            return Some(format!("{}: each of the three texts must fail", self.what));
        };
        if both != earlier {
            return Some(format!(
                "{}: both failing reports `{both}` at {:?}, not the earlier check's `{earlier}`",
                self.what, both.path
            ));
        }
        if earlier == later {
            return Some(format!(
                "{}: the two checks report the same error `{earlier}`",
                self.what
            ));
        }
        None
    }
}

/// Runs `rows` and returns the lines of the rows that are wrong, naming the first of them.
fn failures(rows: &[Row], read: Reading) -> Vec<String> {
    rows.iter().filter_map(|row| row.wrong(read)).collect()
}

// ---- the generated rows

/// The shape of a container: its path with the array indices removed, and its `kind` if it is
/// tagged.
fn shape_of(path: &[Seg], container: &Part) -> String {
    let mut shape: Vec<String> = path
        .iter()
        .map(|seg| match seg {
            Seg::Key(key) => key.clone(),
            Seg::Index(_) => "[]".to_owned(),
        })
        .collect();
    if let Some(tag) = container.tag() {
        shape.push(format!("<{tag}>"));
    }
    format!("/{}", shape.join("/"))
}

fn child_path(path: &[Seg], index: usize, child: &Part) -> Vec<Seg> {
    let mut path = path.to_vec();
    path.push(match &child.key {
        Some(key) => Seg::Key(key.clone()),
        None => Seg::Index(index),
    });
    path
}

/// Every container of `part` with its path, the outermost first.
fn containers<'a>(part: &'a Part, path: &mut Vec<Seg>, into: &mut Vec<(Vec<Seg>, &'a Part)>) {
    if part.children().is_empty() {
        return;
    }
    into.push((path.clone(), part));
    for (index, child) in part.children().iter().enumerate() {
        path.push(match &child.key {
            Some(key) => Seg::Key(key.clone()),
            None => Seg::Index(index),
        });
        containers(child, path, into);
        path.pop();
    }
}

/// The documents, the shortest first: a row is made once for each shape, from the first document
/// that has it, and a short document makes it cheaper than a long one.
fn smallest_first(documents: &[(String, String)]) -> Vec<&(String, String)> {
    let mut order: Vec<&(String, String)> = documents.iter().collect();
    order.sort_by_key(|(_, text)| text.len());
    order
}

/// The stage 1 rows of a set of documents: each adjacent pair of children of each container, once
/// for each shape of container and index of the pair.
fn stage_1_rows(documents: &[(String, String)]) -> Vec<Row> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (name, text) in smallest_first(documents) {
        let root = parse(text);
        let mut all = Vec::new();
        containers(&root, &mut Vec::new(), &mut all);
        for (path, container) in all {
            let shape = shape_of(&path, container);
            for (index, pair) in container.children().windows(2).enumerate() {
                // The items of an array are read by one loop: its first three pairs stand for all.
                let place = match container.body {
                    Body::Array(_) => index.min(2),
                    _ => index,
                };
                if !seen.insert((shape.clone(), place)) {
                    continue;
                }
                let a = child_path(&path, index, &pair[0]);
                let b = child_path(&path, index + 1, &pair[1]);
                rows.push(Row {
                    what: format!("{name}: {shape} children {index} and {}", index + 1),
                    tag: container.tag().map(str::to_owned),
                    both: corrupt(&corrupt(text, &a), &b),
                    earlier: corrupt(text, &a),
                    later: corrupt(text, &b),
                });
            }
        }
    }
    rows
}

/// The rows of the chain inside one object, for each shape of object of the documents: a wrong
/// `kind` (tagged objects), a duplicate field, an unknown field, a missing field, the first value.
fn chain_rows(documents: &[(String, String)]) -> Vec<Row> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (name, text) in smallest_first(documents) {
        let root = parse(text);
        let mut all = Vec::new();
        containers(&root, &mut Vec::new(), &mut all);
        for (path, object) in all.into_iter().filter(|(_, part)| part.is_object()) {
            let shape = shape_of(&path, object);
            if !seen.insert(shape.clone()) {
                continue;
            }
            // The members the chain plays with: never `kind`, which has its own place, nor
            // `format_version`, which is read before the rest of the document.
            let fields: Vec<&Part> = object
                .children()
                .iter()
                .filter(|child| !matches!(child.key.as_deref(), Some("kind" | "format_version")))
                .collect();
            let at = |part: &Part| {
                let mut at = path.clone();
                at.push(Seg::Key(part.key.clone().expect("a member")));
                at
            };
            let at_kind = {
                let mut at = path.clone();
                at.push(Seg::Key("kind".to_owned()));
                at
            };
            // An object of one member has no pair to play with: removing the member leaves it empty.
            let (Some(&first), Some(&last)) = (fields.first(), fields.last()) else {
                continue;
            };
            if object.children().len() < 2 {
                continue;
            }
            let tag = object.tag().map(str::to_owned);
            let mut row = |pair: &str, both: String, earlier: String, later: String| {
                rows.push(Row {
                    what: format!("{name}: {shape} {pair}"),
                    tag: tag.clone(),
                    both,
                    earlier,
                    later,
                });
            };
            let duplicated = duplicate(text, &at(first));
            let unknown = append_unknown(text, &path);
            let missing = remove(text, &at(last));
            if object.tag().is_some() {
                let wrong_kind = corrupt(text, &at_kind);
                row(
                    "kind error, duplicate field",
                    duplicate(&wrong_kind, &at(first)),
                    wrong_kind,
                    duplicated.clone(),
                );
            }
            row(
                "duplicate field, unknown field",
                append_unknown(&duplicated, &path),
                duplicated.clone(),
                unknown.clone(),
            );
            row(
                "unknown field, missing field",
                append_unknown(&missing, &path),
                unknown,
                missing.clone(),
            );
            if fields.len() >= 2 {
                row(
                    "missing field, first value",
                    corrupt(&missing, &at(first)),
                    missing,
                    corrupt(text, &at(first)),
                );
            }
        }
    }
    rows
}

// ---- the documents

/// The text of each Golden Record, by name. A shape error is found before the Deck Lists are
/// validated, so the tables of stage 1 read every record with the ruleset of the first one.
fn record_documents() -> Vec<(String, String)> {
    golden_records()
        .into_iter()
        .map(|golden| (golden.name.to_owned(), golden.text))
        .collect()
}

fn reading_ruleset() -> tcg_engine::declarative::DeclarativeRuleset {
    golden_records()
        .into_iter()
        .next()
        .expect("a Golden Record")
        .ruleset
}

fn action_documents() -> Vec<(String, String)> {
    let mut documents = Vec::new();
    for golden in golden_records() {
        let record = read_game_record(&golden.text, &golden.ruleset).expect("a Golden Record");
        for (index, action) in record.actions().iter().enumerate() {
            documents.push((
                format!("{} action {index}", golden.name),
                write_action(action),
            ));
        }
    }
    documents
}

const OBSERVED_STEPS: &str = "duel-flip-ambush.observed-steps";

const SMALL_DECKS: [&str; 2] = [
    include_str!("../../../rulesets/small-ruleset/decks/deck-a.yaml"),
    include_str!("../../../rulesets/small-ruleset/decks/deck-b.yaml"),
];
const EFFECTS_DECKS: [&str; 2] = [
    include_str!("../../../rulesets/effects-ruleset/decks/deck-a.yaml"),
    include_str!("../../../rulesets/effects-ruleset/decks/deck-b.yaml"),
];
const RESPONSE_DECKS: [&str; 2] = [
    include_str!("../../../rulesets/response-ruleset/decks/deck-a.yaml"),
    include_str!("../../../rulesets/response-ruleset/decks/deck-b.yaml"),
];
const DUEL_DECKS: [&str; 2] = [
    include_str!("../../../rulesets/duel-ruleset/decks/deck-a.yaml"),
    include_str!("../../../rulesets/duel-ruleset/decks/deck-b.yaml"),
];

/// The step cap of the self-played Games: far above the longest Game of these Seeds.
const MAX_STEPS: usize = 1_000;

/// The Observed Steps self-play hands over for the Seeds `seeds` of a ruleset, written in memory:
/// the Golden Observed Steps are all of one Duel Game, so the kinds that Game does not reach come
/// from these. `golden` names the Golden Record whose ruleset it is.
fn self_play_step_documents(
    ruleset: &str,
    golden: &str,
    decks: [&str; 2],
    seeds: &[u64],
) -> Vec<(String, String)> {
    let golden = golden_records()
        .into_iter()
        .find(|record| record.name == golden)
        .expect("a Golden Record");
    let decks: Vec<DeckList> = decks
        .iter()
        .map(|yaml| {
            load_deck_list(golden.ruleset.definition(), golden.ruleset.catalog(), yaml)
                .expect("a sample deck")
        })
        .collect();
    let mut documents = Vec::new();
    for seed in seeds {
        let mut step = 0usize;
        let mut each_step = |observed: &tcg_engine::declarative::ObservedStep| {
            documents.push((
                format!("{ruleset} seed {seed} observed step {step}"),
                write_observed_step(observed),
            ));
            step += 1;
        };
        self_play_observed(
            &golden.ruleset,
            &decks,
            Seed(*seed),
            MAX_STEPS,
            &mut each_step,
        )
        .unwrap_or_else(|failure| panic!("{failure}"));
    }
    documents
}

/// The Seeds of self-play whose Observed Steps join the goldens, by ruleset. Measured (see
/// ADR-0057): the fewest Seeds of `0..40` that reach the most kinds of Observed Step.
const SELF_PLAY_SEEDS: [(&str, &[u64]); 4] = [
    ("small", &[0]),
    ("effects", &[3]),
    ("response", &[3]),
    ("duel", &[0]),
];

fn self_play_documents() -> Vec<(String, String)> {
    let mut documents = Vec::new();
    for (ruleset, seeds) in SELF_PLAY_SEEDS {
        let (golden, decks) = match ruleset {
            "small" => ("small-deck-out", SMALL_DECKS),
            "effects" => ("effects-leader-kill", EFFECTS_DECKS),
            "response" => ("response-fizzle", RESPONSE_DECKS),
            _ => ("duel-direct-kill", DUEL_DECKS),
        };
        documents.extend(self_play_step_documents(ruleset, golden, decks, seeds));
    }
    documents
}

/// The places of the document at which a `kind` is written: its indent and its value.
fn kind_places(text: &str) -> BTreeSet<(usize, String)> {
    text.lines()
        .filter_map(|line| {
            let value = line.trim_start().strip_prefix("\"kind\": \"")?;
            Some((
                indent_of(line),
                value.trim_end_matches([',', '"']).to_owned(),
            ))
        })
        .collect()
}

/// The Golden Observed Steps and the self-played ones.
fn observed_step_documents() -> Vec<(String, String)> {
    static DOCUMENTS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    DOCUMENTS
        .get_or_init(|| {
            let mut documents = golden_observed_step_documents();
            // A self-played step is kept only if it shows a kind at an indent (a place in the
            // document) that no step kept so far shows: the others add no shape, and a long Game
            // writes thousands of long documents.
            let mut seen: BTreeSet<(usize, String)> = documents
                .iter()
                .flat_map(|(_, text)| kind_places(text))
                .collect();
            for (name, text) in self_play_documents() {
                let places = kind_places(&text);
                if !places.is_subset(&seen) {
                    seen.extend(places);
                    documents.push((name, text));
                }
            }
            documents
        })
        .clone()
}

fn golden_observed_step_documents() -> Vec<(String, String)> {
    let mut documents = Vec::new();
    for seat in 0..2 {
        for step in 0..26 {
            let path = format!("{GOLDEN_DIR}/{OBSERVED_STEPS}/player-{seat}/{step:02}.json");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{path} cannot be read: {error}"));
            documents.push((format!("player {seat} step {step}"), text));
        }
    }
    documents
}

fn observed_action_documents() -> Vec<(String, String)> {
    let mut documents = Vec::new();
    for (what, text) in observed_step_documents() {
        let step = read_observed_step(&text).expect("a Golden Observed Step");
        for (index, action) in step.legal_actions.iter().enumerate() {
            documents.push((
                format!("{what} legal action {index}"),
                write_observed_action(action),
            ));
        }
    }
    documents
}

fn assert_no_failure(failures: Vec<String>) {
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn read_record(text: &str) -> Result<(), WireError> {
    thread_local! {
        static RULESET: tcg_engine::declarative::DeclarativeRuleset = reading_ruleset();
    }
    RULESET.with(|ruleset| read_game_record(text, ruleset).map(|_| ()))
}

fn read_an_action(text: &str) -> Result<(), WireError> {
    read_action(text).map(|_| ())
}

fn read_a_step(text: &str) -> Result<(), WireError> {
    read_observed_step(text).map(|_| ())
}

fn read_an_observed_action(text: &str) -> Result<(), WireError> {
    read_observed_action(text).map(|_| ())
}

fn read_a_session_error(text: &str) -> Result<(), WireError> {
    read_session_error(text).map(|_| ())
}

/// One Session Error document for each kind, with a `path` or with a `null` one. The tables
/// deduplicate by the shape of a container, which includes its `kind`, so the two variants are
/// played separately.
fn session_error_documents(with_path: bool) -> Vec<(String, String)> {
    SessionErrorKind::ALL
        .iter()
        .map(|kind| {
            let error = SessionError {
                kind: *kind,
                path: with_path.then(|| "decks[1].inputs[0]".to_owned()),
                message: "a message".to_owned(),
            };
            (
                format!(
                    "session error {} with {} path",
                    kind.as_str(),
                    if with_path { "a" } else { "a null" }
                ),
                write_session_error(&error),
            )
        })
        .collect()
}

// ---- stage 1, pair by pair

/// The row counts are pinned: a golden that gains a shape, or a reader that gains a field, changes
/// them on purpose, and the new row is read and understood before the pin moves.
const GAME_RECORD_STAGE_1_ROWS: usize = 34;
const ACTION_STAGE_1_ROWS: usize = 15;
const OBSERVED_STEP_STAGE_1_ROWS: usize = 189;
const OBSERVED_ACTION_STAGE_1_ROWS: usize = 13;

#[test]
fn stage_1_of_a_game_record_reports_the_earlier_of_each_adjacent_pair_of_children() {
    let rows = stage_1_rows(&record_documents());
    assert_eq!(rows.len(), GAME_RECORD_STAGE_1_ROWS, "the Game Record rows");
    assert_no_failure(failures(&rows, &read_record));
}

#[test]
fn stage_1_of_an_action_reports_the_earlier_of_each_adjacent_pair_of_children() {
    let rows = stage_1_rows(&action_documents());
    assert_eq!(rows.len(), ACTION_STAGE_1_ROWS, "the Action rows");
    assert_no_failure(failures(&rows, &read_an_action));
}

#[test]
fn stage_1_of_an_observed_step_reports_the_earlier_of_each_adjacent_pair_of_children() {
    let rows = stage_1_rows(&observed_step_documents());
    assert_eq!(
        rows.len(),
        OBSERVED_STEP_STAGE_1_ROWS,
        "the Observed Step rows"
    );
    assert_no_failure(failures(&rows, &read_a_step));
}

#[test]
fn stage_1_of_an_observed_action_reports_the_earlier_of_each_adjacent_pair_of_children() {
    let rows = stage_1_rows(&observed_action_documents());
    assert_eq!(
        rows.len(),
        OBSERVED_ACTION_STAGE_1_ROWS,
        "the Observed Action rows"
    );
    assert_no_failure(failures(&rows, &read_an_observed_action));
}

/// Per variant of the `path` (a string, `null`): one row for each of the three adjacent pairs of the
/// four members, for each of the twelve kinds.
const SESSION_ERROR_STAGE_1_ROWS: usize = 36;

#[test]
fn stage_1_of_a_session_error_reports_the_earlier_of_each_adjacent_pair_of_children() {
    for with_path in [true, false] {
        let rows = stage_1_rows(&session_error_documents(with_path));
        assert_eq!(
            rows.len(),
            SESSION_ERROR_STAGE_1_ROWS,
            "the Session Error rows, path {with_path}"
        );
        assert_no_failure(failures(&rows, &read_a_session_error));
    }
}

// ---- the chain inside one object

const GAME_RECORD_CHAIN_ROWS: usize = 39;
const ACTION_CHAIN_ROWS: usize = 26;
const OBSERVED_STEP_CHAIN_ROWS: usize = 256;
const OBSERVED_ACTION_CHAIN_ROWS: usize = 23;

#[test]
fn an_object_of_a_game_record_reports_kind_then_duplicate_then_unknown_then_missing_then_values() {
    let rows = chain_rows(&record_documents());
    assert_eq!(
        rows.len(),
        GAME_RECORD_CHAIN_ROWS,
        "the Game Record chain rows"
    );
    assert_no_failure(failures(&rows, &read_record));
}

#[test]
fn an_object_of_an_action_reports_kind_then_duplicate_then_unknown_then_missing_then_values() {
    let rows = chain_rows(&action_documents());
    assert_eq!(rows.len(), ACTION_CHAIN_ROWS, "the Action chain rows");
    assert_no_failure(failures(&rows, &read_an_action));
}

#[test]
fn an_object_of_an_observed_step_reports_kind_then_duplicate_then_unknown_then_missing_then_values()
{
    let rows = chain_rows(&observed_step_documents());
    assert_eq!(
        rows.len(),
        OBSERVED_STEP_CHAIN_ROWS,
        "the Observed Step chain rows"
    );
    assert_no_failure(failures(&rows, &read_a_step));
}

#[test]
fn an_object_of_an_observed_action_reports_kind_then_duplicate_then_unknown_then_missing_then_values(
) {
    let rows = chain_rows(&observed_action_documents());
    assert_eq!(
        rows.len(),
        OBSERVED_ACTION_CHAIN_ROWS,
        "the Observed Action chain rows"
    );
    assert_no_failure(failures(&rows, &read_an_observed_action));
}

/// Per variant of the `path`: for each of the twelve kinds, the four rows of the chain (a wrong
/// `kind` and a duplicate field, a duplicate and an unknown field, an unknown and a missing field, a
/// missing field and the first value).
const SESSION_ERROR_CHAIN_ROWS: usize = 48;

#[test]
fn an_object_of_a_session_error_reports_kind_then_duplicate_then_unknown_then_missing_then_values()
{
    for with_path in [true, false] {
        let rows = chain_rows(&session_error_documents(with_path));
        assert_eq!(
            rows.len(),
            SESSION_ERROR_CHAIN_ROWS,
            "the Session Error chain rows, path {with_path}"
        );
        assert_no_failure(failures(&rows, &read_a_session_error));
    }
}

// ---- stage 2, and stage 1 before stage 2

/// A place where a document can fail an engine check (stage 2), the JSON that makes it fail, and
/// what the error is.
struct Site {
    path: Vec<Seg>,
    replacement: &'static str,
    /// The error the site alone gives, named by its `Debug` prefix.
    error: &'static str,
}

fn site(path: &str, replacement: &'static str, error: &'static str) -> Site {
    let path = path
        .split('.')
        .map(|segment| match segment.parse::<usize>() {
            Ok(index) => Seg::Index(index),
            Err(_) => Seg::Key(segment.to_owned()),
        })
        .collect();
    Site {
        path,
        replacement,
        error,
    }
}

const BAD_IDENTIFIER: &str = "\"Bad Id\"";

/// The rows for each adjacent pair of `sites`, listed in the order of the stage 2 checks, plus one
/// row for each of `shape_errors`, a place made to fail at stage 1, against the first site.
fn stage_2_rows(
    name: &str,
    text: &str,
    sites: &[Site],
    shape_errors: &[&str],
    read: Reading,
) -> Vec<Row> {
    let broken = |text: &str, site: &Site| replace_with(text, &site.path, site.replacement);
    // Each site alone fails with its own error, so that a row cannot pass on another one.
    for site in sites {
        let error = read(&broken(text, site)).expect_err("the site fails");
        assert!(
            format!("{:?}", error.kind).starts_with(site.error),
            "{name}: {:?} alone gives {error:?}, not a {}",
            site.path,
            site.error
        );
    }
    let mut rows: Vec<Row> = sites
        .windows(2)
        .map(|pair| Row {
            what: format!("{name}: {:?} then {:?}", pair[0].path, pair[1].path),
            tag: None,
            both: broken(&broken(text, &pair[0]), &pair[1]),
            earlier: broken(text, &pair[0]),
            later: broken(text, &pair[1]),
        })
        .collect();
    // A shape error anywhere, even after the site, is reported before any engine check.
    for shape_error in shape_errors {
        let path: Vec<Seg> = shape_error
            .split('.')
            .map(|segment| match segment.parse::<usize>() {
                Ok(index) => Seg::Index(index),
                Err(_) => Seg::Key(segment.to_owned()),
            })
            .collect();
        let first = sites.first().expect("a site");
        rows.push(Row {
            tag: None,
            what: format!(
                "{name}: shape error at {shape_error} before {:?}",
                first.path
            ),
            both: broken(&corrupt(text, &path), first),
            earlier: corrupt(text, &path),
            later: broken(text, first),
        });
    }
    rows
}

#[test]
fn stage_2_of_a_game_record_reports_the_earlier_of_each_adjacent_pair_of_checks() {
    // The identifier of the ruleset, the one of the catalog's ruleset, the Deck Lists in seat order,
    // then the identifier of each Declared Action, in order.
    let golden = golden_records()
        .into_iter()
        .find(|golden| golden.name == "small-deck-out")
        .expect("a Golden Record");
    let root = parse(&golden.text);
    let declared: Vec<usize> = find(&root, &[Seg::Key("actions".to_owned())])
        .children()
        .iter()
        .enumerate()
        .filter(|(_, action)| action.tag() == Some("declared"))
        .map(|(index, _)| index)
        .collect();
    assert!(declared.len() >= 2, "two Declared Actions");
    let (first, second) = (declared[0], declared[1]);
    let last = find(&root, &[Seg::Key("actions".to_owned())])
        .children()
        .len()
        - 1;
    let action_at = |index: usize| format!("actions.{index}.action");
    let sites = [
        site("ruleset.id", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("catalog.ruleset", BAD_IDENTIFIER, "InvalidIdentifier"),
        site(
            "decks.0.inputs.0.cards.0.card",
            "\"ghost\"",
            "InvalidDeckList",
        ),
        site(
            "decks.1.inputs.0.cards.0.card",
            "\"ghost\"",
            "InvalidDeckList",
        ),
        site(&action_at(first), BAD_IDENTIFIER, "InvalidIdentifier"),
        site(&action_at(second), BAD_IDENTIFIER, "InvalidIdentifier"),
    ];
    let read = |text: &str| read_game_record(text, &golden.ruleset).map(|_| ());
    let rows = stage_2_rows(
        golden.name,
        &golden.text,
        &sites,
        &["seed", &format!("actions.{last}.kind")],
        &read,
    );
    assert_eq!(rows.len(), 7, "five pairs and two shape errors");
    assert_no_failure(failures(&rows, &read));
}

#[test]
fn stage_2_of_an_observed_step_reports_the_earlier_of_each_adjacent_pair_of_checks() {
    // The identifiers of the events, of the Taken Action, the Player Order, the phase, the Terminal
    // Outcome, then the identifiers of the Player states, zones and cards of the state, of the
    // Derived Reads and of the Legal Actions, in the order the document is written.
    let path = format!("{GOLDEN_DIR}/{OBSERVED_STEPS}/player-0/01.json");
    let text = std::fs::read_to_string(&path).expect("a Golden Observed Step");
    let sites = [
        site("events.0.from", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("events.0.to", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("events.1.state", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("events.2.state", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("taken.action", BAD_IDENTIFIER, "InvalidIdentifier"),
        site("state.players", "[]", "InvalidPlayerOrder"),
        site("state.phase", BAD_IDENTIFIER, "InvalidIdentifier"),
        site(
            "state.outcome",
            "{\"losses\": []}",
            "InvalidTerminalOutcome",
        ),
        site(
            "state.player_state.0.states.0.state",
            BAD_IDENTIFIER,
            "InvalidIdentifier",
        ),
        site(
            "state.zones.0.zones.0.zone",
            BAD_IDENTIFIER,
            "InvalidIdentifier",
        ),
        site(
            "state.cards.0.definition",
            BAD_IDENTIFIER,
            "InvalidIdentifier",
        ),
        site("derived_reads.0.field", BAD_IDENTIFIER, "InvalidIdentifier"),
        site(
            "legal_actions.0.action",
            BAD_IDENTIFIER,
            "InvalidIdentifier",
        ),
    ];
    let rows = stage_2_rows(
        "player 0 step 1",
        &text,
        &sites,
        &["legal_actions.0.player", "state.concealed"],
        &read_a_step,
    );
    assert_eq!(rows.len(), 14, "twelve pairs and two shape errors");
    assert_no_failure(failures(&rows, &read_a_step));
}

#[test]
fn the_outcome_is_checked_against_the_players_so_an_invalid_player_order_hides_it() {
    // A Terminal Outcome is rebuilt from the Player Order: with none, the outcome has nothing to be
    // checked against, and the Player Order is the one error of the two.
    let path = format!("{GOLDEN_DIR}/{OBSERVED_STEPS}/player-0/01.json");
    let text = std::fs::read_to_string(&path).expect("a Golden Observed Step");
    let both = replace_with(
        &replace_with(
            &text,
            &[Seg::Key("state".to_owned()), Seg::Key("players".to_owned())],
            "[]",
        ),
        &[Seg::Key("state".to_owned()), Seg::Key("outcome".to_owned())],
        "{\"losses\": []}",
    );
    let error = read_observed_step(&both).expect_err("the Player Order is invalid");
    assert!(matches!(
        error.kind,
        WireErrorKind::InvalidPlayerOrder { .. }
    ));
}

// ---- which kinds the generated rows reach

/// Every `kind` the writer can emit in a Game Record or an Action document (`rulesets/formats.md`,
/// `write.rs`): the Actions, the card Argument and the Answers.
const GAME_RECORD_KINDS: &[&str] = &["declared", "answer", "pass", "activate", "card", "option"];

/// Every `kind` the writer can emit in an Observed Action document (`rulesets/formats.md`,
/// `observed_write.rs`): the Observed Actions, their Arguments and their Answers.
const OBSERVED_ACTION_KINDS: &[&str] = &[
    "declared",
    "answer",
    "pass",
    "activate",
    "card",
    "hidden_card",
    "option",
];

/// Every `kind` the writer can emit in an Observed Step document: the Viewer, the Observed Events,
/// the Taken Action, the field values, the Stack Items' sources, the zones, and what an Observed
/// Action holds. (`unsupported`, a Viewer kind the reader rejects, has no shape to read.)
const OBSERVED_STEP_KINDS: &[&str] = &[
    "player",
    "card_created",
    "unseen_card_created",
    "card_moved",
    "card_moved_into_sight",
    "card_moved_out_of_sight",
    "unseen_card_moved",
    "card_moved_face_down",
    "card_moved_face_down_into_sight",
    "concealed_card_moved_into_sight",
    "card_moved_face_down_concealed",
    "card_turned",
    "card_turned_concealed",
    "concealed_card_turned_face_up",
    "concealed_card_moved_face_up",
    "zone_shuffled",
    "unseen_zone_shuffled",
    "card_state_changed",
    "player_state_changed",
    "turn_began",
    "phase_began",
    "draw_from_empty_zone",
    "game_ended",
    "decision_pending",
    "decision_answered",
    "item_pushed",
    "item_resolved",
    "item_fizzled",
    "int",
    "bool",
    "text",
    "declared",
    "answer",
    "pass",
    "activate",
    "card",
    "hidden_card",
    "option",
    "action",
    "ability",
    "seen",
    "unseen",
];

/// Every `kind` the writer can emit in a Session Error document (`rulesets/formats.md`,
/// `session_error.rs`): the twelve Session Error kinds.
const SESSION_ERROR_KINDS: &[&str] = &[
    "wire",
    "load",
    "deck",
    "creation",
    "unknown_seat",
    "not_your_decision",
    "other_seat",
    "unseen_card",
    "rejected",
    "game_over",
    "record_unavailable",
    "engine_fault",
];

/// The kinds that no generated row reaches, and the test that pins the order of their fields
/// instead (a test of `tcg-wire` or of this crate, found by name). A kind is listed only if no
/// row reaches it: when one does, the entry is stale and the test says so.
const KINDS_PINNED_ELSEWHERE: &[(&str, &str)] = &[
    // Events the Uniform Random Policy does not reach in Seeds 0..40 of any ruleset (no Game there
    // shuffles a seen zone, turns a Concealed Card face-down or moves one face-down into sight).
    (
        "card_moved_face_down_into_sight",
        "the_first_error_of_an_observed_event_follows_the_declared_order_of_its_fields",
    ),
    (
        "card_moved_face_down_concealed",
        "the_first_error_of_an_observed_event_follows_the_declared_order_of_its_fields",
    ),
    (
        "card_turned_concealed",
        "the_first_error_of_an_observed_event_follows_the_declared_order_of_its_fields",
    ),
    (
        "zone_shuffled",
        "the_first_error_of_an_observed_event_follows_the_declared_order_of_its_fields",
    ),
    // An object of one member, its `kind`: it has no pair of fields to order, and no row can be
    // made of it. The test reads it as an argument and an answer and rejects it where the reader
    // must.
    (
        "hidden_card",
        "an_observed_step_with_an_unknown_kind_is_rejected",
    ),
];

/// The `kind`s of the tagged objects that the rows of `documents` play with.
fn kinds_reached(documents: &[(String, String)]) -> BTreeSet<String> {
    stage_1_rows(documents)
        .into_iter()
        .chain(chain_rows(documents))
        .filter_map(|row| row.tag)
        .collect()
}

/// The body of the function `name` in `text`: from its declaration to the first closing brace at
/// the start of a line.
fn body_of<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let declaration = format!("fn {name}(");
    let (_, after) = text.split_once(&declaration)?;
    after.split("\n}\n").next()
}

/// Whether `body` names `kind` in code: as the quoted string `"kind"` on a line that is not a
/// comment (so `unseen_zone_shuffled` or a `// zone_shuffled` does not name `zone_shuffled`).
fn names_in_code(body: &str, kind: &str) -> bool {
    let quoted = format!("\"{kind}\"");
    body.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| line.contains(&quoted))
}

#[test]
fn the_body_of_a_function_runs_to_the_first_closing_brace_at_the_start_of_a_line() {
    // The fixture of `body_of` (guardrail #159, ADR-0065): a literal text, exact results.
    let text =
        "fn one() {\n    \"a\"\n}\n\nfn two(x: u32) {\n    if x == 0 {\n        \"b\"\n    }\n}\n";
    assert_eq!(body_of(text, "one"), Some(") {\n    \"a\""));
    // The body of `two` holds the indented block and stops at the unindented brace.
    assert_eq!(
        body_of(text, "two"),
        Some("x: u32) {\n    if x == 0 {\n        \"b\"\n    }")
    );
    assert_eq!(body_of(text, "three"), None);
    // `fn one(` is not found inside `fn not_one(`.
    assert_eq!(body_of("fn not_one() {\n    \"a\"\n}\n", "one"), None);
}

#[test]
fn a_kind_is_named_in_code_only_as_the_quoted_string_on_a_line_that_is_not_a_comment() {
    // The fixture of `names_in_code` (guardrail #159, ADR-0065).
    assert!(names_in_code(
        "let kinds = [\"zone_shuffled\"];",
        "zone_shuffled"
    ));
    assert!(names_in_code(
        "// a comment\n    row(\"zone_shuffled\", 1);",
        "zone_shuffled"
    ));
    // A comment, a longer identifier, an unquoted word and another kind do not name it.
    assert!(!names_in_code("    // \"zone_shuffled\"", "zone_shuffled"));
    assert!(!names_in_code("    /// \"zone_shuffled\"", "zone_shuffled"));
    assert!(!names_in_code(
        "[\"unseen_zone_shuffled\"]",
        "zone_shuffled"
    ));
    assert!(!names_in_code("let zone_shuffled = 1;", "zone_shuffled"));
    assert!(!names_in_code("[\"zone_shuffled_twice\"]", "zone_shuffled"));
}

/// Whether a test function of that name is in the tests of `tcg-wire` or `tcg-loader` and *names*
/// `kind` in code in its body or in the body of a function of the same file that it calls (a test
/// over a table of shapes names its kinds in the table's function). This is all it proves: that the
/// entry names a test that mentions the kind, so a typo or a deleted test fails here; that the test
/// pins the field order of the kind is for review.
fn is_a_test_naming(name: &str, kind: &str) -> bool {
    ["tcg-wire", "tcg-loader"].iter().any(|krate| {
        let directory = format!("{}/../{krate}/tests", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_dir(directory)
            .expect("a tests directory")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "rs"))
            .any(|entry| {
                std::fs::read_to_string(entry.path()).is_ok_and(|text| {
                    let Some(body) = body_of(&text, name) else {
                        return false;
                    };
                    names_in_code(body, kind)
                        || text.lines().any(|line| {
                            line.strip_prefix("fn ")
                                .and_then(|rest| rest.split_once('('))
                                .is_some_and(|(callee, _)| {
                                    body.contains(&format!("{callee}("))
                                        && body_of(&text, callee)
                                            .is_some_and(|callee| names_in_code(callee, kind))
                                })
                        })
                })
            })
    })
}

/// Every listed kind is reached by a generated row or pinned elsewhere, none is both, and no row
/// reaches a kind that is not listed, so that neither list can go stale.
fn assert_kinds_covered(what: &str, listed: &[&str], reached: &BTreeSet<String>) {
    let mut wrong = Vec::new();
    for kind in reached {
        if !listed.contains(&kind.as_str()) {
            wrong.push(format!(
                "{what}: a generated row reaches the kind `{kind}`, which the list of kinds lacks"
            ));
        }
    }
    for kind in listed {
        let pinned = KINDS_PINNED_ELSEWHERE
            .iter()
            .find(|(pinned, _)| pinned == kind);
        match (reached.contains(*kind), pinned) {
            (false, None) => wrong.push(format!(
                "{what}: no generated row reaches `{kind}` and no test pins it elsewhere: add self-play Seeds that reach it, or name its test in KINDS_PINNED_ELSEWHERE"
            )),
            (true, Some((_, test))) => wrong.push(format!(
                "{what}: `{kind}` is reached by a generated row, so `{test}` is no longer needed for it: remove the entry"
            )),
            (false, Some((_, test))) if !is_a_test_naming(test, kind) => wrong.push(format!(
                "{what}: `{kind}` is pinned by `{test}`, which is no test of tcg-wire or tcg-loader whose body names `{kind}`"
            )),
            _ => {}
        }
    }
    for (kind, _) in KINDS_PINNED_ELSEWHERE {
        let known = GAME_RECORD_KINDS
            .iter()
            .chain(OBSERVED_ACTION_KINDS)
            .chain(OBSERVED_STEP_KINDS)
            .chain(SESSION_ERROR_KINDS)
            .any(|listed| listed == kind);
        if !known {
            wrong.push(format!(
                "KINDS_PINNED_ELSEWHERE names `{kind}`, which no list has"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_kind_of_a_game_record_and_an_action_is_reached_by_a_generated_row_or_pinned_elsewhere() {
    let mut documents = record_documents();
    documents.extend(action_documents());
    assert_kinds_covered(
        "Game Record and Action",
        GAME_RECORD_KINDS,
        &kinds_reached(&documents),
    );
}

#[test]
fn every_kind_of_an_observed_step_is_reached_by_a_generated_row_or_pinned_elsewhere() {
    assert_kinds_covered(
        "Observed Step",
        OBSERVED_STEP_KINDS,
        &kinds_reached(&observed_step_documents()),
    );
}

#[test]
fn every_kind_of_an_observed_action_is_reached_by_a_generated_row_or_pinned_elsewhere() {
    assert_kinds_covered(
        "Observed Action",
        OBSERVED_ACTION_KINDS,
        &kinds_reached(&observed_action_documents()),
    );
}

#[test]
fn every_kind_of_a_session_error_is_reached_by_a_generated_row_or_pinned_elsewhere() {
    let mut documents = session_error_documents(true);
    documents.extend(session_error_documents(false));
    assert_kinds_covered(
        "Session Error",
        SESSION_ERROR_KINDS,
        &kinds_reached(&documents),
    );
}
