//! Explain anything (docs/COCKPIT-WRAPPER-DESIGN.md §9.5): for every row
//! the person can select, one sentence for the hint line under the panes
//! and a short card (`i`, or **What is this?**, the last item of every
//! Enter menu) — both written here, from the same facts, so the line and
//! the card never disagree.
//!
//! The words say what a thing is and what to do with it, in the person's
//! terms: never the harness's own names for its files and states (the
//! build configuration's file name only on a tool's card, its path line).

use crate::app::{Act, App};
use crate::featmap::Group as FeatureGroup;
use crate::files::{Cause, FileState, UnitState};
use crate::model::{short_id, ProvenanceView, UnitView};
use crate::project::State;
use crate::speed::Group as SpeedGroup;
use crate::tree::Selection;
use std::path::Path;

/// A hint sentence is at most this many characters (a test holds every row
/// to it): it must fit one status line.
pub const HINT_MAX: usize = 159;

/// What a row is: its hint sentence and its card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explained {
    /// The card's title: the row's name.
    pub title: String,
    /// One sentence: what the row is.
    pub hint: String,
    /// Shorter forms of the same sentence, longest first, for a narrow
    /// status line.
    pub shorter: Vec<String>,
    /// Three to eight short lines: what it is, where it came from, why it
    /// is there, what to do next, where its files live.
    pub card: Vec<String>,
}

/// The selected row's hint sentence (drawn every frame: no menu is built
/// for it).
pub fn hint(app: &App, sel: &Selection) -> String {
    explained(app, sel).hint
}

/// The selected row's hint sentence in `width` columns: the longest form
/// that fits whole (the shortest when none does; the status line cuts it).
pub fn hint_in(app: &App, sel: &Selection, width: usize) -> String {
    let e = explained(app, sel);
    let fits = |h: &String| h.chars().count() <= width;
    std::iter::once(&e.hint)
        .chain(e.shorter.iter())
        .find(|h| fits(h))
        .or(e.shorter.last())
        .unwrap_or(&e.hint)
        .clone()
}

/// What `sel` is, for its card: its own lines, then the View pane's Next
/// line, word for word. While the project cannot be read, why comes first
/// ([`App::unread_part`]), then everything the card held as last read, its
/// step's words among it ([`AS_READ`]), and last the one step there is.
pub fn explain(app: &App, sel: &Selection) -> Explained {
    let mut e = explained(app, sel);
    let next = app.pane_next(sel);
    if let Some(mut part) = app.unread_part() {
        if let Some(step) = app.pane_next_as_read(sel) {
            e.card.truncate(7);
            // A run that is going has its own line, last.
            if next.as_ref().is_none_or(|n| n.text != step.text) {
                let line = step.line();
                let words = line.strip_prefix("Next: ").unwrap_or(&line);
                e.card.push(format!("{AS_READ}{words}"));
            }
            e.card.extend(beside(&step));
        }
        part.append(&mut e.card);
        e.card = part;
        if let Some(next) = next {
            e.card.push(next_line(app, &next));
        }
    } else if let Some(next) = next {
        e.card.truncate(7);
        e.card.push(next_line(app, &next));
        e.card.extend(beside(&next));
    }
    e
}

/// A card's Next line: the pane's, with its ending.
fn next_line(app: &App, next: &crate::next::Advice) -> String {
    let suffix = if app.space_does(next) {
        app.space_suffix()
    } else {
        ""
    };
    format!("{}{suffix}", next.line())
}

/// What a step's line leaves to the card: its command for a terminal, when
/// the chat cannot take it now, in this one place (never on the Next line or
/// in a menu); then a file's full path, a command run elsewhere, a reason.
fn beside(next: &crate::next::Advice) -> Vec<String> {
    let command = (next.terminal.as_ref()).map(|c| format!("{TERMINAL_LEAD}{c}"));
    command.into_iter().chain(next.card.clone()).collect()
}

/// The lead of a card's line that keeps, while the project cannot be read,
/// the words of the step the row had as last read. It names no key: Space
/// then reads the project again.
pub const AS_READ: &str = "Step as last read: ";

/// The lead of the `i` card's line that gives a model step's command for
/// a terminal, while the chat cannot take it.
pub const TERMINAL_LEAD: &str = "To do it in a terminal instead, run: ";

/// What `sel` is: its hint and its card's own lines.
fn explained(app: &App, sel: &Selection) -> Explained {
    let mut e = match sel {
        Selection::Project => project(app),
        Selection::Dir(d) => dir(app, d),
        Selection::File(p) => file(app, p),
        Selection::Function(p, name) => function(app, p, name),
        Selection::Units => units(app),
        Selection::Unit(id) => unit(app, id),
        Selection::Crate(id) => crate_row(app, id),
        Selection::Attempt(u, a) => attempt(app, u, a),
        Selection::Features => features(app),
        Selection::Feature(id) => feature(app, id),
        Selection::Speed => speed(app),
        Selection::Inputs => inputs(app),
        Selection::RustProgram => rust_program(app),
        Selection::MapProject => map_row(app),
        Selection::Program(id) => program(app, id),
        Selection::Tool(id) => tool(app, id),
        Selection::NotCompiled(path) => not_compiled(app, path),
        Selection::ProjectHome => home(app),
        Selection::ProjectGroup(g) => group(app, *g),
    };
    // A row in a folded group says so, right after what it is.
    if let Some(line) = crate::view::project_pane::in_group_line(app, sel) {
        e.card.insert(1.min(e.card.len()), line);
    }
    // `fit` keeps its shorter forms behind the sentence.
    let all = std::mem::take(&mut e.hint);
    let mut forms = all.split(FORMS).map(str::to_string);
    e.hint = forms.next().unwrap_or_default();
    e.shorter = forms.collect();
    e.card.truncate(8);
    e
}

/// Between a sentence and its shorter forms, inside `fit`'s result.
const FORMS: char = '\u{1f}';

/// The candidates that fit [`HINT_MAX`], longest first, joined by
/// [`FORMS`] (the last one, cut, when none does): the sentence and its
/// shorter forms.
fn fit(candidates: &[String]) -> String {
    let fitting: Vec<&str> = candidates
        .iter()
        .filter(|c| c.chars().count() <= HINT_MAX)
        .map(String::as_str)
        .collect();
    if !fitting.is_empty() {
        return fitting.join(&FORMS.to_string());
    }
    let last = candidates.last().cloned().unwrap_or_default();
    let mut cut: String = last.chars().take(HINT_MAX - 1).collect();
    cut.push('…');
    cut
}

/// A path under the target, relative to its root, `/`-joined.
fn rel(app: &App, path: &Path) -> String {
    path.strip_prefix(&app.snapshot.root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The last part of a path.
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The tool's name, or the project's folder.
fn program_name(app: &App) -> String {
    match &app.config.tool {
        Some(id) => id.clone(),
        None => folder(app),
    }
}

fn folder(app: &App) -> String {
    app.config
        .target
        .file_name()
        .map_or_else(|| "project".into(), |n| n.to_string_lossy().into_owned())
}

/// The unit's state, as the Files pane has it.
fn state_of<'a>(app: &'a App, id: &str) -> Option<&'a UnitState> {
    let i = app.snapshot.units.iter().position(|u| u.unit.id == id)?;
    app.files.units.get(i).map(|i| &i.state)
}

/// The counts the tool's summary uses: pieces that can move (blocked, the
/// piece holding main and a piece no test program can check left out — a
/// piece that calls others can move), of them done; pieces that stay C.
pub(crate) fn piece_counts(app: &App) -> (usize, usize, usize) {
    piece_counts_of(app, |_| true)
}

/// [`piece_counts`] over the pieces `of` picks, by index (a folder's).
pub(crate) fn piece_counts_of(app: &App, of: impl Fn(usize) -> bool) -> (usize, usize, usize) {
    let (mut pieces, mut done, mut stay) = (0, 0, 0);
    for (_, info) in app.files.units.iter().enumerate().filter(|(i, _)| of(*i)) {
        match &info.state {
            UnitState::Blocked => {}
            UnitState::MovesLast | UnitState::NoTestPossible => stay += 1,
            UnitState::Migrated(_) | UnitState::OriginUnknown | UnitState::RecheckDue(_) => {
                pieces += 1;
                done += 1;
            }
            _ => pieces += 1,
        }
    }
    (pieces, done, stay)
}

/// Piece `i`'s Rust is in use and its last check green, but that check was
/// made elsewhere (an adopted folder): in Rust, not checked here.
pub(crate) fn in_rust_not_checked_here(app: &App, i: usize) -> bool {
    app.files.units.get(i).is_some_and(|info| {
        matches!(
            info.state,
            UnitState::Attention(Cause::MadeElsewhere { .. })
        )
    }) && app.snapshot.units.get(i).is_some_and(|u| {
        matches!(u.report.status.as_str(), "verified" | "merged")
            && u.report.verdict.green == Some(true)
    })
}

/// How many pieces are in Rust but not checked on this computer.
pub(crate) fn not_checked_here(app: &App) -> usize {
    (0..app.files.units.len())
        .filter(|i| in_rust_not_checked_here(app, *i))
        .count()
}

/// The one sentence about moving with what this computer has checked (fix
/// 5 of the newcomer walk): [`moved_words`], except that pieces in Rust
/// whose last check was made elsewhere count as in Rust, said
/// so — `8 in Rust — none checked on this computer yet`.
pub(crate) fn moved_words_of(app: &App) -> String {
    let (pieces, done, _) = piece_counts(app);
    let elsewhere = not_checked_here(app);
    if elsewhere == 0 {
        return moved_words(done, pieces);
    }
    let in_rust = done + elsewhere;
    let head = if in_rust >= pieces {
        format!("{in_rust} in Rust")
    } else {
        format!("{in_rust} of the {pieces} that can move in Rust")
    };
    if done == 0 {
        format!("{head} — none checked on this computer yet")
    } else {
        format!("{head} — {elsewhere} not checked on this computer yet")
    }
}

/// `text` with its first letter capitalised.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The one sentence about moving, wherever the cockpit says how far a
/// program is: the pieces that can move are its denominator — "1 of the 2
/// that can move is in Rust" (the whole-journey check, item 4: the title,
/// the row, the Next step, the hint and the journey each counted their own
/// way). The Project view's card keeps the full breakdown.
pub(crate) fn moved_words(done: usize, movable: usize) -> String {
    match (movable, done) {
        (0, _) => crate::journey::NOTHING_MOVES.to_string(),
        (1, 1) => "its one piece that can move is in Rust".into(),
        (1, _) => "its one piece that can move is not in Rust yet".into(),
        (m, 0) => format!("none of the {m} that can move is in Rust yet"),
        (m, d) if d >= m => format!("all {m} that can move are in Rust"),
        (m, d) => format!(
            "{d} of the {m} that can move {} in Rust",
            if d == 1 { "is" } else { "are" }
        ),
    }
}

// ----- the tool's screen ------------------------------------------------------

fn project(app: &App) -> Explained {
    let (_, _, stay) = piece_counts(app);
    let name = program_name(app);
    let title = match &app.config.tool {
        Some(id) => format!("{} · tool {id}", folder(app)),
        None => folder(app),
    };
    let rust = if app.snapshot.units.is_empty() {
        // Said of what is still to do: after the scan, only the plan (the
        // whole-journey check, item 16).
        if app.snapshot.facts.is_some() {
            "it is not cut into pieces yet (make the plan first)".to_string()
        } else {
            "it is not cut into pieces yet (scan and plan it first)".to_string()
        }
    } else {
        moved_words_of(app)
    };
    let hint = match &app.config.tool {
        Some(id) => fit(&[
            format!(
                "{id} is one program of {}, built from the files below; {rust}.",
                folder(app)
            ),
            format!("{id} is one program of the project; {rust}."),
            format!("{id}: {rust}."),
        ]),
        None => fit(&[
            format!("{name}: the C project moving to Rust, its files below; {rust}."),
            format!("The C project moving to Rust; {rust}."),
            format!("The project: {rust}."),
        ]),
    };
    let ledger = app.snapshot.ledger_rel();
    let mut card = vec![match &app.config.tool {
        Some(id) => format!(
            "{id} is one program of the project {}: the C files it is built from, below.",
            folder(app)
        ),
        None => format!(
            "The C project in {}: its files are listed below.",
            folder(app)
        ),
    }];
    if app.snapshot.units.is_empty() {
        card.push(if app.snapshot.facts.is_some() {
            "It is not cut into pieces yet: make the plan.".into()
        } else {
            "It is not cut into pieces yet: scan it, then make the plan.".into()
        });
    } else {
        let mut text = moved_words_of(app);
        let untestable = app
            .files
            .units
            .iter()
            .filter(|i| i.state == UnitState::NoTestPossible)
            .count();
        let main = stay - untestable;
        if main > 0 {
            text.push_str(&format!(
                "; {} other pieces and {} C",
                plural(main, "calls", "call"),
                if main == 1 { "stays" } else { "stay" }
            ));
        }
        if untestable > 0 {
            text.push_str(&format!(
                "; {} C: no test program can check {}",
                plural(untestable, "stays", "stay"),
                if untestable == 1 { "it" } else { "them" }
            ));
        }
        card.push(format!("Its pieces: {text}."));
    }
    card.push("Your C files: never changed; each piece's Rust is written beside them.".into());
    if app.config.tool.is_some() {
        card.push(format!(
            "Its build configuration: {ledger}/{}",
            harness_core::config::CONFIG_FILE
        ));
    }
    card.push(format!("Its records: {ledger}/"));
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn dir(app: &App, d: &str) -> Explained {
    let prefix = format!("{d}/");
    let under: Vec<_> = app
        .files
        .files
        .iter()
        .filter(|f| f.path.starts_with(&prefix))
        .collect();
    let n = under.len();
    let outside = under
        .iter()
        .filter(|f| f.state == FileState::NotInTool)
        .count();
    let owned = under
        .iter()
        .filter(|f| matches!(f.state, FileState::Owned(_)))
        .count();
    let tool = program_name(app);
    let hint = if outside == n && n > 0 {
        fit(&[format!(
            "{prefix}: none of its {} is part of {tool}.",
            plural(n, "file", "files")
        )])
    } else if outside > 0 {
        fit(&[
            format!(
                "{prefix}: {} of its {n} files {} part of {tool}; the rest are not.",
                n - outside,
                if n - outside == 1 { "is" } else { "are" }
            ),
            format!(
                "A folder: {} of its {n} files are part of {tool}.",
                n - outside
            ),
        ])
    } else {
        fit(&[
            match (n, owned) {
                (_, 0) => format!(
                    "{prefix}: a folder of {}; none holds the C of a piece.",
                    plural(n, "file", "files")
                ),
                (1, _) => format!("{prefix}: a folder of 1 file, which holds the C of a piece."),
                (_, o) if o == n => {
                    format!("{prefix}: a folder of {n} files; each holds the C of a piece.")
                }
                (_, 1) => {
                    format!("{prefix}: a folder of {n} files; 1 of them holds the C of a piece.")
                }
                (_, o) => {
                    format!("{prefix}: a folder of {n} files; {o} of them hold the C of a piece.")
                }
            },
            format!("A folder of {}.", plural(n, "file", "files")),
        ])
    };
    let rollup = crate::view::dir_rollup(app, d).words();
    let mut card = vec![format!(
        "A folder of the project: {}.",
        plural(n, "file", "files")
    )];
    if outside > 0 {
        card.push(format!(
            "{} not part of {tool}: the program never reaches them.",
            plural(outside, "file is", "files are")
        ));
    }
    if !rollup.is_empty() {
        card.push(format!("Where it stands: {rollup}."));
    }
    if outside < n {
        card.push(format!(
            "{} the C of a piece; the rest have nothing to move on their own.",
            plural(owned, "file holds", "files hold")
        ));
    }
    card.push("→ opens it, ← folds it; Enter shows what you can do with it.".into());
    Explained {
        title: prefix.clone(),
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The file holding the program's `main`, from the scan's facts.
fn main_file(app: &App) -> Option<String> {
    let facts = app.snapshot.facts.as_ref()?;
    facts
        .symbols
        .iter()
        .find(|s| s.name == "main")
        .map(|s| s.file.clone())
}

fn file(app: &App, p: &str) -> Explained {
    let name = base(p).to_string();
    let title = name.clone();
    let Some(f) = app.files.file(p) else {
        return Explained {
            title,
            hint: format!("{name}: a file of the project."),
            shorter: Vec::new(),
            card: vec![
                format!("{p}: a file of the project."),
                "It is not in the last read of the folder.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let tool = program_name(app);
    let (hint, mut card) = match &f.state {
        FileState::Owned(u) => {
            let unit = app.snapshot.units.get(*u);
            let id = unit.map_or("its piece", |u| u.unit.id.as_str());
            let state = app.files.units.get(*u).map(|i| &i.state);
            let words = state.map(unit_state_clause).unwrap_or_default();
            let mut card = vec![
                format!("{p}: C code of {tool}."),
                format!(
                    "Its functions belong to the piece {id}: they move to Rust together, as one."
                ),
            ];
            if let Some(u) = unit.filter(|u| u.crate_dir.is_some()) {
                card.push(format!(
                    "This C: stays as it is; the Rust is a separate copy, in {}/.",
                    rel(app, u.crate_dir.as_deref().expect("filtered"))
                ));
                card.push("The judge builds both and compares their outputs.".into());
            } else {
                card.push("This file: never changed; the Rust is written beside it.".into());
            }
            (
                fit(&[
                    format!("{name} is the C of the piece {id}; {words}."),
                    format!("The C of the piece {id}; {words}."),
                    format!("The C of the piece {id}."),
                ]),
                card,
            )
        }
        FileState::Header => (
            "A header: declarations only; nothing to move.".to_string(),
            vec![
                format!("{p}: a header."),
                "It declares what other files define: types, constants, function names.".into(),
                "It holds no code of its own to move, so it is not a piece.".into(),
            ],
        ),
        FileState::NotInTool => {
            // "what lzg.c links", "what the program's own files link".
            let (from, links) = match main_file(app) {
                Some(m) => (base(&m).to_string(), "links"),
                None => ("the program's own files".to_string(), "link"),
            };
            (
                fit(&[
                    format!(
                        "{name} is in the project, but {tool} never calls into it: the map \
                         followed what {from} {links} and this file is not reached."
                    ),
                    format!(
                        "{name} is in the project, but {tool} never reaches it, so it is not \
                         part of this tool."
                    ),
                ]),
                vec![
                    format!("{p}: a file of the project, not of {tool}."),
                    format!(
                        "The map followed what {from} {links}; nothing linked reaches this file."
                    ),
                    "Nothing here acts on it. Another program of the project may use it: see \
                     the project view."
                        .into(),
                ],
            )
        }
        FileState::NoExports => (
            fit(&[format!(
                "{name} has no functions other files call, so it is not a piece of its own."
            )]),
            vec![
                format!("{p}: C code with no exported functions."),
                "A piece is a group of functions other code calls; this file has none.".into(),
                "Its code moves with whatever uses it, if anything does.".into(),
            ],
        ),
        FileState::NotInPlan => (
            fit(&[format!(
                "{name} has functions, but no piece holds it yet: Refresh the plan to cut it \
                 into pieces."
            )]),
            vec![
                format!("{p}: C code not in the plan yet."),
                "The plan cuts the C into pieces; this file came after the last cut.".into(),
                "Refresh the plan (Enter on the project row) to give it a piece.".into(),
            ],
        ),
        FileState::Changed => (
            fit(&[format!(
                "{name} changed since the last scan: Scan the project to note what changed."
            )]),
            vec![
                format!("{p}: changed since the last scan."),
                "What is known about its functions may be out of date.".into(),
                "Scan the project, then Refresh the plan.".into(),
            ],
        ),
        // Before any scan nothing is "new since the last scan" (the
        // whole-journey check, item 16).
        FileState::New if app.snapshot.facts.is_none() => (
            fit(&[format!(
                "{name} is not scanned yet: Scan the project to read it."
            )]),
            vec![
                format!("{p}: not scanned yet."),
                "Nothing is known about it until the project is scanned.".into(),
                "Scan the project to read it.".into(),
            ],
        ),
        FileState::New => (
            fit(&[format!(
                "{name} is new since the last scan: Scan the project to read it."
            )]),
            vec![
                format!("{p}: not scanned yet."),
                "It was added after the last scan, so nothing is known about it.".into(),
                "Scan the project to read it.".into(),
            ],
        ),
        FileState::Missing => (
            fit(&[format!(
                "{name} was scanned before but is gone from the folder now."
            )]),
            vec![
                format!("{p}: missing."),
                "The last scan read it; it is not in the folder any more.".into(),
                "Scan the project and Refresh the plan to catch up.".into(),
            ],
        ),
    };
    if card.len() < 3 {
        card.push("Enter shows what you can do with it.".into());
    }
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn function(app: &App, p: &str, name: &str) -> Explained {
    let short = crate::view::short_symbol(name).to_string();
    let title = format!("{short}()");
    let f = app.files.file(p);
    let info = f.and_then(|f| f.functions.iter().find(|x| x.name == name));
    let line = info.map_or(1, |x| x.line);
    let owner = f
        .and_then(|f| f.owner)
        .and_then(|u| app.snapshot.units.get(u));
    let in_unit = info.is_some_and(|x| x.in_unit);
    let (hint, mut card) = match (in_unit, owner) {
        (true, Some(u)) => {
            let n = u.unit.symbols.len();
            (
                fit(&[
                    format!(
                        "{short}() is one of the {} of {}; it moves to Rust with them.",
                        plural(n, "function", "functions"),
                        u.unit.id
                    ),
                    format!("{short}(): a function of the piece {}.", u.unit.id),
                ]),
                vec![
                    format!("{short}(), at line {line} of {}.", base(p)),
                    format!(
                        "Other code calls it, so it belongs to the piece {}: it moves to Rust \
                         with the piece's other functions.",
                        u.unit.id
                    ),
                ],
            )
        }
        (_, Some(u)) => (
            fit(&[
                format!(
                    "{short}() is used only inside {}: it goes with its file's piece, {}, \
                     never on its own.",
                    base(p),
                    u.unit.id
                ),
                format!("{short}(): used only inside its file."),
            ]),
            vec![
                format!("{short}(), at line {line} of {}.", base(p)),
                "Only its own file calls it, so it is not one of the piece's functions.".into(),
                format!("It goes wherever its file's piece, {}, goes.", u.unit.id),
            ],
        ),
        (_, None) => (
            fit(&[
                format!(
                    "{short}() is used only inside {}; no piece holds it.",
                    base(p)
                ),
                format!("{short}(): a function of {}.", base(p)),
            ]),
            vec![
                format!("{short}(), at line {line} of {}.", base(p)),
                "No piece of the plan holds its file.".into(),
            ],
        ),
    };
    card.push("Its code shows in the middle pane; Enter shows what you can do with it.".into());
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The card's "Now:" of a piece no test program can check.
const NO_TEST_POSSIBLE_NOW: &str = "it stays in C — asked for its test program, the model \
                                    answered that none can check this piece";

/// The card's way out for it, while the chat answers the cockpit's questions
/// itself (the hand-off): asking again replays the recorded answer while the
/// question and the chat's model are what they were (a try at the test
/// program asked in chat is re-verified from its traces first).
const NO_TEST_POSSIBLE_AGAIN: &str = "To ask again: Make the test program — the same model, \
                                      asked in the chat before, gives its recorded answer back \
                                      at no cost; another model, a changed piece, or a question \
                                      first put on the command line is asked anew.";

/// The same with a model connected directly: a finished try asked again is a
/// new sample of its question.
const NO_TEST_POSSIBLE_CALLED_AGAIN: &str = "To ask again: Make the test program — a new call to \
                                             the model, also when nothing changed.";

/// The question about another test program that is open on a piece which goes
/// on without its answer ([`crate::model::UnitView::held_up_by`]): where the
/// answer goes, or how to be rid of it. No other line of such a piece says
/// that it is there, and Scan and Refresh the plan wait for it.
fn open_question_lines(app: &App, u: &UnitView) -> Vec<String> {
    let drop = Act::DropTry.label();
    let holds_up = |id: &str| u.held_up_by().any(|w| w.record.id == id);
    (u.waiting.iter())
        .filter(|w| w.is_driver() && !holds_up(&w.record.id))
        .map(|w| {
            let by_hand = w.record.provider_kind == harness_core::attempts::EXTERNAL_KIND;
            let chats = w.record.requester.is_some();
            let again = format!(
                "`{}` in a terminal",
                w.goes_on_with(app.config.tool.as_deref())
            );
            match w.response_path().filter(|_| by_hand) {
                Some(_)
                    if app.chat_can_answer(&u.unit.id, &w.record.id)
                        && app.chat.turn
                        && !app.chat.stopping() =>
                {
                    // Its reply goes on, held by something that waits for the
                    // person: once it is wholly the chat's, nothing is said.
                    "The chat asked for another test program and has not answered its question \
                     yet: its reply still goes on, so there is no need to ask it, and the piece \
                     goes on without it."
                        .into()
                }
                Some(_) if app.chat_can_answer(&u.unit.id, &w.record.id) => format!(
                    "The chat asked for another test program and has not answered its question \
                     yet; the piece goes on without it. Ask the chat to answer it. Or {drop}, on \
                     this piece's menu."
                ),
                Some(_) if chats => format!(
                    "An earlier chat left a question about another test program open. The piece \
                     goes on without it, and nobody answers it now: {drop}, on this piece's menu, \
                     ends it."
                ),
                Some(path) => format!(
                    "A question about another test program is open, and the piece goes on without \
                     it. Its answer goes in {}: write it there, then run {again}. Or {drop}, on \
                     this piece's menu.",
                    rel(app, &path)
                ),
                None if by_hand && !chats => format!(
                    "A try at another test program has not finished, and the piece goes on \
                     without it. If its answer is written, run {again}. Or {drop}, on this \
                     piece's menu."
                ),
                None => format!(
                    "A try at another test program has not finished, and the piece goes on \
                     without it: it may still be running elsewhere. {drop}, on this piece's menu, \
                     ends it."
                ),
            }
        })
        .collect()
}

fn units(app: &App) -> Explained {
    let (_, _, stay) = piece_counts(app);
    let n = app.snapshot.piece_count();
    let all = format!(
        "The program's pieces: {}, each a group of C functions that move to Rust together.",
        plural(n, "piece", "pieces")
    );
    // Why one does not move is said here, not on the Next line.
    let main: Vec<String> = app
        .snapshot
        .units
        .iter()
        .zip(&app.files.units)
        .filter(|(_, i)| i.state == UnitState::MovesLast)
        .map(|(u, _)| u.unit.id.clone())
        .collect();
    let untestable: Vec<String> = app
        .snapshot
        .units
        .iter()
        .zip(&app.files.units)
        .filter(|(_, i)| i.state == UnitState::NoTestPossible)
        .map(|(u, _)| u.unit.id.clone())
        .collect();
    let mut stays: Vec<String> = Vec::new();
    match main.as_slice() {
        [] => {}
        [one] => stays.push(format!(
            "{one} holds the program's start, which moves last, when every other piece is in Rust"
        )),
        many => stays.push(format!(
            "{} hold the program's start, which moves last, when every other piece is in Rust",
            and_list(many)
        )),
    }
    match untestable.as_slice() {
        [] => {}
        [one] => stays.push(format!(
            "{one} stays C: no test program can check it, the model answered"
        )),
        many => stays.push(format!(
            "{} stay C: no test program can check them, the model answered",
            and_list(many)
        )),
    }
    let holds = stays.join("; ");
    let hint = if stay > 0 {
        fit(&[
            format!("The program's pieces: {}; {holds}.", moved_words_of(app)),
            all,
        ])
    } else {
        fit(&[all])
    };
    let mut card = vec![
        "The plan cuts the C into pieces: files that call each other in a circle move together, \
         unless they are too large for one question."
            .into(),
        format!("{}.", capitalised(&moved_words_of(app))),
    ];
    if stay > 0 {
        card.push(format!("{}.", capitalised(&holds)));
    }
    card.push(
        "They move in the plan's order: a piece that calls others moves after them, checked \
         with them as the program stands."
            .into(),
    );
    card.push("Each piece's steps: a test program, then its Rust, then your Accept.".into());
    if app
        .snapshot
        .units
        .iter()
        .any(|u| u.program_start().is_some())
    {
        card.push(
            "The piece holding the program's start moves last and has no test program: its Rust \
             is checked as the whole program."
                .into(),
        );
    }
    Explained {
        title: format!("Pieces ({n})"),
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The piece holding `main` while it cannot move, as a clause (fix 22 of
/// the newcomer walk).
pub const MOVES_LAST_CLAUSE: &str =
    "it holds the program's start, which moves last, when every other piece is in Rust";

/// The piece holding `main` once it can move, as a clause.
pub const LAST_READY_CLAUSE: &str =
    "it holds the program's start, the last piece: its Rust can be made, checked as the whole \
     program";

/// A piece whose question the chat is answering, as such a clause.
pub(crate) const CHAT_ANSWERING_CLAUSE: &str = "the chat is answering its question";
/// The same while its question waits for the project.
pub(crate) const WAITS_FOR_PROJECT_CLAUSE: &str =
    "its question waits until the project can be read";
/// The same between the person's stop of the run and its end.
pub(crate) const RUN_STOPS_CLAUSE: &str = "its question waits while the plan run is stopping";

/// A unit's state as a clause after "; ".
fn unit_state_clause(s: &UnitState) -> String {
    match s {
        // Its reason is the plan's, said where the snapshot is at hand
        // ([`crate::files::set_aside_reason`]).
        UnitState::Blocked => "it is set aside".into(),
        UnitState::Busy(b) => b.now().into(),
        UnitState::Attention(cause) => format!("it needs attention: {}", cause_words(cause)),
        UnitState::Failing => "its Rust failed the judge's last check".into(),
        UnitState::Migrated(_) | UnitState::OriginUnknown => {
            "its Rust is done and passed the judge's check".into()
        }
        UnitState::RecheckDue(changed) => format!(
            "in Rust and accepted. Its last check is out of date: {} — Re-check brings it up to \
             date",
            crate::files::callee_changed(changed)
        ),
        UnitState::Waiting => "a try stopped to wait for your answer".into(),
        UnitState::Kept => "its Rust is kept, and the judge could say nothing of it yet".into(),
        UnitState::ChatAnswering => CHAT_ANSWERING_CLAUSE.into(),
        UnitState::WaitsForProject => WAITS_FOR_PROJECT_CLAUSE.into(),
        UnitState::RunStops => RUN_STOPS_CLAUSE.into(),
        UnitState::MovesLast => MOVES_LAST_CLAUSE.into(),
        UnitState::LastReady => LAST_READY_CLAUSE.into(),
        UnitState::NoTestPossible => NO_TEST_POSSIBLE_NOW.into(),
        UnitState::RustGreen => "a try passed every check and waits for your Accept".into(),
        UnitState::RustTried => "a model tried its Rust; no try has passed every check".into(),
        UnitState::TestProgramReady => "its test program is ready, so its Rust can be made".into(),
        UnitState::TestProgramStale => {
            "its test program is out of date, and comes before its Rust".into()
        }
        UnitState::NoTestProgram => "it has no test program yet".into(),
        UnitState::Other(w) => format!("its state is {}", w.replace('-', " ")),
    }
}

/// What `harness override` is for, in two sentences (§9.8): on the card of
/// a row whose Next line or greyed items name it.
pub const OVERRIDE_WORDS: &str = "`harness override`, run in a terminal, records Rust changed \
                                  outside the cockpit as your own hand edit, so the judge can \
                                  check it. Restoring its Rust from git instead throws that \
                                  change away.";

/// A piece whose way out is `harness override` or a restore: its Rust
/// changed outside the harness, or its last check's record is missing.
fn needs_override(s: &UnitState) -> bool {
    matches!(
        s,
        UnitState::Attention(Cause::ChangedOutside | Cause::NoEvidence)
    )
}

/// A cause in plain words (never the harness's own name for the judge's
/// record).
fn cause_words(c: &Cause) -> String {
    match c {
        Cause::Contradiction => "its status and the judge's check disagree".into(),
        Cause::PromotionInterrupted { .. } => "an Accept was interrupted".into(),
        Cause::SourceChanged => "its C changed since it was planned".into(),
        Cause::PartOutOfDate(part) => part.why.clone(),
        Cause::StaleVerdict => "the judge's check is out of date".into(),
        Cause::NotJudged { why, .. } => why.clone(),
        Cause::OnlyCutOff => crate::files::ONLY_CUT_OFF.into(),
        Cause::TestProgramCheck { why, .. } => {
            format!("its test program is out of date: {why}")
        }
        Cause::CalleeChanged(changed) => format!(
            "the judge's check is out of date: {}",
            crate::files::callee_changed(changed)
        ),
        Cause::ExportsChanged { gained: true } => {
            "the plan now lists a shared variable the judge's check never looked at".into()
        }
        Cause::ExportsChanged { gained: false } => {
            "the plan no longer lists a shared variable the judge's check expected".into()
        }
        Cause::ChangedOutside => "its Rust was changed outside the cockpit".into(),
        Cause::NoEvidence => "the judge's check of its Rust is missing".into(),
        Cause::MadeElsewhere { .. } => {
            "the judge's check was made elsewhere, not in this folder on this computer".into()
        }
    }
}

/// "Calls: u-checksum — this piece's test program and Rust are checked with
/// it as the program stands (u-checksum's Rust once accepted, else its C)"
/// (docs/BEYOND-LEAVES-DESIGN.md §5), for a piece that calls others; the
/// pieces it is checked with named when they are more than those it calls.
/// "This piece's" and the called piece's name, not "its": in the card's
/// label column the sentence follows the called piece's name, and a bare
/// "its" would read as that piece's.
pub(crate) fn calls_words(u: &UnitView) -> Option<String> {
    if u.unit.depends_on.is_empty() {
        return None;
    }
    // The program's start has no test program: its Rust is the whole
    // program, built with every other piece's Rust.
    if u.program_start().is_some() {
        return Some(format!(
            "Calls: {} — this piece's Rust is checked as the whole program, built with every \
             other piece's Rust",
            and_list(&u.unit.depends_on),
        ));
    }
    let with = if u.callees.is_empty() {
        &u.unit.depends_on
    } else {
        &u.callees
    };
    let its = if with.len() == 1 {
        format!("{}'s Rust once accepted, else its C", with[0])
    } else {
        "each one's Rust once accepted, else its C".to_string()
    };
    let checked_with = if with == &u.unit.depends_on {
        if with.len() == 1 {
            "it".to_string()
        } else {
            "them".to_string()
        }
    } else {
        and_list(with)
    };
    Some(format!(
        "Calls: {} — this piece's test program and Rust are checked with {checked_with} as the \
         program stands ({its})",
        and_list(&u.unit.depends_on),
    ))
}

/// Where a unit's functions are: "src/a.c", "src/a.c and src/b.c", "3
/// files".
fn files_words(u: &UnitView) -> String {
    match u.unit.files.as_slice() {
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        many => plural(many.len(), "file", "files"),
    }
}

fn unit(app: &App, id: &str) -> Explained {
    let title = id.to_string();
    let Some(u) = app.snapshot.unit(id) else {
        return Explained {
            title,
            hint: format!("{id}: a piece of the program."),
            shorter: Vec::new(),
            card: vec![
                format!("{id}: a piece of the program."),
                "It is not in the last read of the plan.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let state = state_of(app, id)
        .cloned()
        .unwrap_or(UnitState::Other(String::new()));
    let n = u.unit.symbols.len();
    let funcs = plural(n, "function", "functions");
    let moves = if n == 1 {
        "that moves to Rust"
    } else {
        "that move to Rust together"
    };
    // A callee whose own check is out of date: said with the state (the
    // live proof's first gap).
    let unsure_ids = crate::files::unsure_callees(&u.stale_callees, &state);
    // Listed as needing attention, though it is done: why, said there too.
    let not_measured = (app.snapshot.units.iter())
        .position(|x| x.unit.id == id)
        .and_then(|i| app.files.units.get(i))
        .is_some_and(|i| i.not_measured);
    let unsure = crate::files::stale_callees_words(&unsure_ids)
        .or_else(|| not_measured.then(|| crate::files::NOT_MEASURED.to_string()));
    let hint = match &state {
        UnitState::Blocked if !u.is_piece() => fit(&[
            format!(
                "{id} is no piece of the program any more: {}.",
                crate::files::set_aside_reason(&app.snapshot, id)
            ),
            format!("{id} is no piece of the program any more."),
        ]),
        UnitState::MovesLast => fit(&[
            format!(
                "{id} holds the program's start: it moves last, when every other piece is in Rust{}.",
                u.program_start()
                    .and_then(crate::model::ProgramStart::still_c_count)
                    .map_or_else(String::new, |c| format!(" ({c})"))
            ),
            format!("{id} holds the program's start: it moves last."),
            format!("{id}: moves last."),
        ]),
        UnitState::NoTestPossible => fit(&[
            format!("{id} stays in C: asked for its test program, the model answered that none can check this piece."),
            format!("{id} stays in C: no test program can check it."),
        ]),
        // In Rust and accepted, its check out of date only because a piece
        // it is checked with changed: the facts and the Re-check, in one
        // line, which piece kept before the shortest form drops it.
        UnitState::RecheckDue(changed) => {
            let which = crate::files::callee_changed(changed);
            fit(&[
                format!(
                    "{id} is in Rust and accepted; its last check is out of date: {which} — \
                     Re-check brings it up to date."
                ),
                format!("{id} is in Rust and accepted; its last check is out of date: {which}."),
                format!("{id}: in Rust; re-check due — {which}."),
                format!(
                    "{id}: {} ({}).",
                    state.word(),
                    match changed.as_slice() {
                        [] => "a piece it is checked with changed".to_string(),
                        [one] if one == harness_core::status::ONE_RUN => {
                            "its test program was run only once".to_string()
                        }
                        [one] if one == "driver" => "its test program was replaced".to_string(),
                        some if some
                            .iter()
                            .any(|c| crate::fence::STALE_INPUTS.contains(&c.as_str())) =>
                        {
                            "what it was checked on changed".to_string()
                        }
                        names => format!("{} changed", names.join(", ")),
                    }
                ),
                format!("{id}: {}.", state.word()),
            ])
        }
        s => {
            let clause = match &unsure {
                Some(more) => format!("{}; {more}", unit_state_clause(s)),
                None => unit_state_clause(s),
            };
            let mut forms = vec![
                format!(
                    "{id} is one piece of the program: {funcs} in {} {moves}; {clause}.",
                    files_words(u)
                ),
                format!(
                    "{id} is one piece of the program: {funcs} {moves}; \
                     {clause}."
                ),
                format!("{id}: one piece of the program; {clause}."),
            ];
            // Which piece it is checked with changed, or is out of date
            // itself, is kept before the shortest form drops it (§5: the
            // hint says which).
            if unsure.is_some() || matches!(s, UnitState::Attention(Cause::CalleeChanged(_))) {
                forms.push(format!("{id}: {clause}."));
            }
            forms.push(format!("{id}: one piece of the program; {}.", s.word()));
            fit(&forms)
        }
    };
    let state_clause = match &unsure {
        Some(more) if state != UnitState::MovesLast => {
            format!("{}; {more}", unit_state_clause(&state))
        }
        _ if state == UnitState::Blocked => format!(
            "it is set aside — {}",
            crate::files::set_aside_reason(&app.snapshot, id)
        ),
        _ => unit_state_clause(&state),
    };
    let mut card = vec![
        match u.is_piece() {
            true => format!(
                "One piece of the program: {funcs} in {} {moves}.",
                files_words(u)
            ),
            false => format!(
                "No piece of the program any more: it was {funcs} in {}. The plan keeps it, and \
                 nothing waits for it.",
                files_words(u)
            ),
        },
        format!("Now: {state_clause}."),
    ];
    // Set aside: how it comes back, or what a person can do about it.
    if let Some(way) = &u.report.way_on {
        card.push(format!("What to know: {way}."));
    }
    // Only a terminal clears it: its own line says how, whole.
    // What was seen, as the check said it.
    if let (UnitState::Attention(Cause::NotJudged { .. }), Some(n)) = (&state, &u.report.not_judged)
    {
        let seen = harness_core::text::safe_line(&n.why.replace('\n', " "));
        card.push(format!("What was seen: {seen}"));
        if n.cut_off.is_some() {
            let to_do = n.to_do(app.config.tool.as_deref());
            card.push(format!("What to do, in a terminal: {to_do}."));
        }
    }
    if let UnitState::Attention(Cause::TestProgramCheck {
        way_out,
        measure: false,
        ..
    }) = &state
    {
        card.push(format!("What to do, in a terminal: {way_out}."));
    }
    if let UnitState::Attention(Cause::PartOutOfDate(part)) = &state {
        if part.kept {
            card.push(format!("What to do: {}.", part.way_out));
        }
    }
    let read = app.unread().is_none();
    // The Now line already says it holds the program's start: the card
    // adds only what is in its way, or that it has no test program.
    card.extend(
        crate::files::program_start_lines(u, &state, app.open_tool_run_off().as_deref(), read)
            .into_iter()
            .filter(|l| l != crate::files::MOVES_LAST_WHY)
            .map(|l| {
                if l == crate::files::LAST_READY_WHY {
                    "Its judge: the whole program, against the C program — it has no test \
                     program."
                        .to_string()
                } else {
                    l
                }
            }),
    );
    if state == UnitState::NoTestPossible {
        if let Some(reason) = &u.no_test_reason {
            card.push(format!("The model's reason: {reason}"));
        }
        card.push("Nothing else is affected: the program runs it in C as before.".into());
        // The recorded answer is found again only by the way it was asked.
        let replays = u.no_test_by_hand_off
            && (app.config.providers.first())
                .is_some_and(|p| p == harness_core::attempts::EXTERNAL_KIND);
        card.push(match replays {
            true => NO_TEST_POSSIBLE_AGAIN.into(),
            false => NO_TEST_POSSIBLE_CALLED_AGAIN.into(),
        });
    }
    if !app.chat_answering(id) && !matches!(state, UnitState::Busy(_)) {
        card.extend(open_question_lines(app, u));
    }
    if needs_override(&state) {
        card.push(OVERRIDE_WORDS.into());
    }
    if let Some(calls) = calls_words(u) {
        card.push(format!("{calls}."));
    }
    if !unsure_ids.is_empty() {
        card.push(format!(
            "Re-check {}: this piece was checked with {}, which the judge has not checked as it \
             is now.",
            and_list(&unsure_ids),
            if unsure_ids.len() == 1 {
                "its Rust"
            } else {
                "their Rust"
            }
        ));
    }
    match &u.crate_dir {
        Some(dir) => {
            card.push(match origin_words(u) {
                Some(o) => format!("Its Rust: {o}, kept in {}/.", rel(app, dir)),
                None => format!(
                    "Its Rust: kept in {}/ (where it came from is not recorded).",
                    rel(app, dir)
                ),
            });
            card.push(
                "The C: stays as it is; the judge builds both and compares their outputs.".into(),
            );
            if let Some(line) = worth_knowing_card_line(u) {
                card.push(line);
            }
            card.extend(harness_core::writer_notes::lines(&u.writers_said));
        }
        None if !u.attempts.is_empty() => card.push(format!(
            "Its tries: {}; none is its Rust yet.",
            u.attempts.len()
        )),
        None => {}
    }
    // Its newest try ended blocked: the model said why it cannot write it.
    if let Some(reason) = u
        .tries_newest_first()
        .first()
        .filter(|a| a.record.outcome == "blocked")
        .and_then(|a| a.blocked_reason.as_ref())
    {
        card.push(format!("The model's reason: {reason}"));
    }
    // Its newest try at its Rust (or, before any, at its test program) was
    // cut short: what to do, and where.
    let cut = match u.tries_newest_first().first() {
        Some(a) if a.record.outcome == "truncated" => Some((a.record.clone(), false)),
        Some(_) => None,
        None => {
            harness_core::status::newest_driver_attempt(&app.snapshot.ledger(), &u.driver_attempts)
                .filter(|d| d.outcome == "truncated")
                .map(|d| (d.clone(), true))
        }
    };
    if let Some((a, driver)) = cut {
        // The command line's own sentence when it was kept (it says the
        // same, and what to do); else the words, then what to do.
        match app.cut_short_said(&a) {
            Some(said) => card.push(format!(
                "Its last try ({}): {}{}",
                short_id(&a.id),
                said[..1].to_lowercase(),
                &said[1..]
            )),
            None => {
                card.push(format!(
                    "Its last try ({}): {}.",
                    short_id(&a.id),
                    crate::app::CUT_SHORT_WORDS
                ));
                card.push(app.cut_short_card(&a, driver));
            }
        }
    }
    if let Some(driver) = u
        .unit
        .oracle_param_str("driver")
        .filter(|_| u.driver != crate::model::DriverState::None)
    {
        card.push(format!(
            "Its test program: {driver}, a small C program the judge runs on the C and the Rust."
        ));
        if let Some(words) = &u.report.test_program_not_ended {
            card.push(format!(
                "About its test program: {}.",
                harness_core::text::safe_line(words)
            ));
        }
        // How strong it is: the planted bugs it caught, from the record of
        // the test program in place only (the read model's rule).
        if let Some(line) = u.test_program_strength.as_ref().and_then(strength_words) {
            card.push(line);
            if not_measured {
                card.push(
                    "Measure its test program again, on its menu, tries once more: a newer \
                     harness may be able to."
                        .into(),
                );
            }
            if u.test_program_measured_the_old_way {
                card.push(old_measure_words(&u.unit.id));
            }
        }
    }
    // Its speed against the budget, in harness-core's words; a raised one
    // not while a changed try waits for its Accept (the line below is the
    // choice made).
    if let Some(s) = app.speed.standing(id).filter(|s| {
        s.standing != harness_core::perf::budget::Standing::Raised || u.changed_try().is_none()
    }) {
        let percent = app.speed.assessment.as_ref().and_then(|a| a.percent);
        let words = harness_core::perf::budget::standing_words(s, percent, true);
        card.push(match s.standing {
            harness_core::perf::budget::Standing::Accepted => {
                format!("Its speed: {words} — Stop accepting its speed, on its menu, undoes it.")
            }
            harness_core::perf::budget::Standing::Raised => format!(
                "Its speed: {words}, not accepted — accept it as it is, or change its Rust."
            ),
            _ => format!("Its speed: {words}."),
        });
    } else if let Some(line) = within_budget_words(app, id) {
        card.push(line);
    }
    // The last round to make it faster (docs/SPEED-BUDGET-DESIGN.md §4).
    if let Some(a) = u.changed_try() {
        card.push(format!(
            "Its {} try {} passed every check and waits for your Accept; then re-check the \
             pieces that call it and measure its speed again.",
            if harness_core::attempts::speed_note_by(&a.record) {
                "faster"
            } else {
                "changed"
            },
            short_id(&a.record.id)
        ));
    } else if let Some(f) = u.failed_speed_try() {
        card.push(format!(
            "Its faster try {}: {}.",
            short_id(&f.record.id),
            crate::app::faster::FASTER_FAILED
        ));
    }
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The most missed bugs the card names by file and line.
const MISSED_NAMED: usize = 3;

/// The card's sentence of how strong a piece's test program is, from the
/// planted-bug counts of its record: `Its test program caught 12 of 13
/// small bugs planted in copies of the C. It missed: src/blocks.c line
/// 114.`, at most [`MISSED_NAMED`] missed ones named, then how many more;
/// then the headers of its code no bug could be planted in, which the count
/// says nothing of; when nothing could be planted, that the strength could
/// not be measured and why. `None` when the counts say nothing (no bug counted, for a
/// reason the record does not give).
pub(crate) fn strength_words(m: &harness_core::driver::MutationStats) -> Option<String> {
    const UNMEASURED: &str = "How strong its test program is could not be measured:";
    if let Some(why) = &m.could_not_be_measured {
        const SAID: &str = "the strength of its test program could not be measured: ";
        let why = why.strip_prefix(SAID).unwrap_or(why);
        return Some(format!("{UNMEASURED} {why}."));
    }
    if m.sites == 0 {
        return Some(format!(
            "{UNMEASURED} its C has no place where a small bug could be planted."
        ));
    }
    if m.compiled == 0 {
        return (m.equivalent > 0).then(|| {
            format!(
                "{UNMEASURED} every small bug planted in copies of its C built the very same \
                 machine code as the C, so no test could tell them apart."
            )
        });
    }
    let caught = match (m.killed, m.compiled) {
        (1, 1) => "the one small bug planted in a copy of the C".to_string(),
        (k, n) if k == n => format!("all {n} small bugs planted in copies of the C"),
        (k, 1) => format!("{k} of 1 small bug planted in a copy of the C"),
        (k, n) => format!("{k} of {n} small bugs planted in copies of the C"),
    };
    let mut line = format!("Its test program caught {caught}.");
    if !m.survivors.is_empty() {
        // Grouped by file, in the record's order (file, then line).
        let mut named: Vec<String> = Vec::new();
        let mut last_file: Option<&str> = None;
        for s in m.survivors.iter().take(MISSED_NAMED) {
            if last_file == Some(s.file.as_str()) {
                named.push(format!("line {}", s.line));
            } else {
                named.push(format!(
                    "{} line {}",
                    harness_core::text::safe_line(&s.file),
                    s.line
                ));
                last_file = Some(s.file.as_str());
            }
        }
        let more = m.survivors.len().saturating_sub(MISSED_NAMED);
        line.push_str(&format!(" It missed: {}", named.join(", ")));
        if more > 0 {
            line.push_str(&format!(", and {more} more"));
        }
        line.push('.');
    }
    if !m.headers_left_out.is_empty() {
        let files: Vec<String> = (m.headers_left_out.iter())
            .map(|h| harness_core::text::safe_line(&h.file))
            .collect();
        line.push_str(&format!(
            " Its code in {} got no bug, so how well that code is tested is not known.",
            files.join(", ")
        ));
    }
    Some(line)
}

/// The card's sentence under the strength of a test program measured
/// before 2026-12-19: what that count is, that it still counts, and how to
/// measure it again (no model asked).
pub(crate) fn old_measure_words(id: &str) -> String {
    format!(
        "That was counted before bugs were also planted inside #if blocks and drawn until 24 \
         changed the machine code; it still counts. `harness gen-driver {} --measure-again`, \
         run in a terminal, measures it again.",
        harness_core::text::safe_line(id)
    )
}

/// A piece slower than the C, not accepted, that asks nothing because the
/// program is within the budget (fix 16 of the newcomer walk): `Its speed:
/// 17 % slower on hc9-big — within your budget of 20 %`. `None` without a
/// budget, or when it is not surely slower anywhere today.
pub fn within_budget_words(app: &App, id: &str) -> Option<String> {
    let a = app.speed.assessment.as_ref()?;
    let percent = a.percent?;
    let within = !a.workloads.is_empty()
        && a.workloads
            .iter()
            .all(|w| w.reading == harness_core::perf::budget::Reading::Within);
    if !within || app.speed.standing(id).is_some() {
        return None;
    }
    let (w, x) = app.speed.slower_today(id).into_iter().next()?;
    let figure = harness_core::perf::budget::estimate_words(x);
    let slower = if figure.ends_with("as slow") {
        ""
    } else {
        " slower"
    };
    Some(format!(
        "Its speed: {figure}{slower} on {w} — within your budget of {}",
        harness_core::perf::budget::amount(percent)
    ))
}

/// The card's line of what a piece's passed checks do not say: `Worth
/// knowing:` and the long forms with their places, then the closing
/// sentence ([`harness_core::worth_knowing::long_lines`]); `None` when its
/// Rust in use has nothing.
pub(crate) fn worth_knowing_card_line(u: &UnitView) -> Option<String> {
    (!u.worth_knowing.is_empty()).then(|| {
        format!(
            "Worth knowing: {}",
            harness_core::worth_knowing::long_lines(&u.worth_knowing, u.memory_grant).join(" ")
        )
    })
}

/// Where the unit's Rust came from, in words: "written by try a-fbbe
/// (asked in chat)".
/// `None` when no record says.
fn origin_words(u: &UnitView) -> Option<String> {
    Some(match &u.provenance {
        ProvenanceView::None => return None,
        ProvenanceView::Pipeline(a) => format!("written by try {}", short_id(a)),
        // The tree's row says only `done` (fix 7 of the newcomer walk):
        // where the Rust came from is said here.
        ProvenanceView::Chat(a) => crate::app::chat_try_words(u, a),
        ProvenanceView::Steered(a) if u.made_faster() => format!(
            "from try {}, made in a speed round (changed with a note from the Speed measurement)",
            short_id(a)
        ),
        ProvenanceView::Steered(a) => {
            format!("from try {}, changed with a note", short_id(a))
        }
        ProvenanceView::Ambiguous(ids) => {
            format!("written by one of {} tries alike", ids.len())
        }
        ProvenanceView::Human { attempt, origin } if attempt == origin => {
            format!("your hand edit {}", short_id(origin))
        }
        ProvenanceView::Human { attempt, origin } => format!(
            "try {}, your hand edit {} changed with a note",
            short_id(attempt),
            short_id(origin)
        ),
    })
}

fn crate_row(app: &App, id: &str) -> Explained {
    let title = format!("{id}'s Rust");
    let Some(u) = app.snapshot.unit(id) else {
        return Explained {
            title,
            hint: format!("The Rust of {id}."),
            shorter: Vec::new(),
            card: vec![
                format!("The Rust of {id}."),
                "It is not in the last read of the plan.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let Some(dir) = &u.crate_dir else {
        return Explained {
            title,
            hint: fit(&[format!(
                "The Rust of {id}: none yet; it appears once a try of it is accepted."
            )]),
            shorter: Vec::new(),
            card: vec![
                format!("The Rust of {id}: none yet."),
                "A try writes Rust in its own folder; Accept makes it this piece's Rust.".into(),
                "Your C files are never changed.".into(),
            ],
        };
    };
    let origin = origin_words(u);
    let plain =
        format!("The Rust for {id}; the C stays beside it so the judge can compare the two.");
    let hint = match &origin {
        Some(o) => fit(&[
            format!(
                "The Rust for {id}, {o}; the C stays beside it so the judge can compare the two."
            ),
            plain,
        ]),
        None => plain,
    };
    let promoted = matches!(
        u.provenance,
        ProvenanceView::Pipeline(_)
            | ProvenanceView::Chat(_)
            | ProvenanceView::Steered(_)
            | ProvenanceView::Human { .. }
    );
    let mut card = vec![
        format!("The Rust of {id}: kept in {}/.", rel(app, dir)),
        match (&origin, promoted) {
            (Some(o), true) => {
                format!("Where it came from: {o}; Accept copied it here from the try's folder.")
            }
            (Some(o), false) => format!("Where it came from: {o}."),
            (None, _) => "Where it came from: not recorded; no recorded try made it.".into(),
        },
        "Why the C stays: the judge builds the C and this Rust and compares their outputs; \
         your C files are never changed."
            .into(),
        "The program itself: keeps its C; the Rust is linked in its place only in the judge's, \
         the features' and Speed's own builds."
            .into(),
    ];
    if let Some(line) = worth_knowing_card_line(u) {
        card.push(line);
    }
    card.extend(harness_core::writer_notes::lines(&u.writers_said));
    if let Some(s) = state_of(app, id) {
        if needs_override(s) {
            card.push(OVERRIDE_WORDS.into());
        }
        card.push(format!("Now: {}.", unit_state_clause(s)));
    }
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// What a try's outcome means, as a clause.
fn outcome_clause(outcome: &str) -> &'static str {
    match outcome {
        "green" => "green means every check passed",
        "red" => "red means a check failed",
        "in-progress" => "it stopped to wait for an answer",
        "truncated" => crate::app::CUT_SHORT_WORDS,
        "format" => "the model's answer was not in the form asked for",
        "blocked" => "it was stopped before it finished",
        _ => "it did not finish",
    }
}

fn attempt(app: &App, unit_id: &str, a: &str) -> Explained {
    let title = format!("Try {}", short_id(a));
    let Some((u, at)) = app
        .snapshot
        .unit(unit_id)
        .and_then(|u| u.attempt(a).map(|at| (u, at)))
    else {
        return Explained {
            title,
            hint: format!("A try at {unit_id}'s Rust."),
            shorter: Vec::new(),
            card: vec![
                format!("A try at {unit_id}'s Rust."),
                "It is not in the last read of the records.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let tags = crate::app::attempt_tags(u, at);
    let human = at.is_human();
    let chat = at.record.requester.is_some();
    let who = if human {
        format!("A hand edit: your own Rust for {unit_id}")
    } else if chat {
        format!("A try: the Rust a model wrote for {unit_id} (asked in chat)")
    } else {
        // The command line's external answer may be the person's own
        // (the whole-journey check, item 16).
        format!("A try: the Rust a model or you wrote for {unit_id}")
    };
    let outcome = outcome_clause(&at.record.outcome);
    let tag_clause = if tags.iter().any(|t| t.starts_with("in use")) {
        Some("in use means it is the piece's Rust now")
    } else if tags.iter().any(|t| t == "superseded") {
        Some("superseded means a later try replaced it")
    } else if tags.iter().any(|t| t == "of older C") {
        Some("of older C means the C changed since it ran")
    } else if tags.iter().any(|t| t == "of an older plan") {
        Some("of an older plan means the plan's shared variables changed since it was checked")
    } else {
        None
    };
    let hint = fit(&[
        match tag_clause {
            Some(t) => format!("{who}; {outcome}; {t}."),
            None => format!("{who}; {outcome}."),
        },
        format!("{who}; {outcome}."),
    ]);
    let turns = at.record.turns.len();
    let dir = harness_core::attempts::attempt_dir(&app.snapshot.ledger(), unit_id, a);
    let waiting = at.record.outcome == "in-progress";
    let mut card = vec![if human {
        format!("Your hand edit of {unit_id}'s Rust, checked by the judge.")
    } else if waiting {
        // Not "in 0 turns": it stopped for an answer (item 6).
        format!(
            "A try at {unit_id}'s Rust by the model {}.",
            at.record.model
        )
    } else {
        format!(
            "A try at {unit_id}'s Rust by the model {}, with {} from it.",
            at.record.model,
            plural(turns, "answer", "answers")
        )
    }];
    card.push(if chat {
        "Asked in chat.".into()
    } else if human {
        "Recorded from the cockpit's Hand edit or the command line.".into()
    } else {
        "Asked from the cockpit or the command line.".into()
    });
    let outcome_line = outcome.to_string();
    // Cut short: the command line's own sentence, which says it and what to
    // do, when it was kept; else the outcome, then where the setting is.
    if at.record.outcome == "truncated" && app.cut_short_said(&at.record).is_some() {
        card.push(app.cut_short_card(&at.record, false));
    } else {
        card.push(format!(
            "{}{}.",
            outcome_line[..1].to_uppercase(),
            &outcome_line[1..]
        ));
        if at.record.outcome == "truncated" {
            card.push(app.cut_short_card(&at.record, false));
        }
    }
    if let Some(t) = tag_clause {
        card.push(format!("{}{}.", t[..1].to_uppercase(), &t[1..]));
    }
    // A speed try (docs/SPEED-BUDGET-DESIGN.md §4), and an earlier Rust of
    // the piece.
    // Its "from …" tag, in one sentence (fix 7 of the newcomer walk).
    if let Some(seed) = &at.record.seeded_from {
        let seed = short_id(seed);
        card.push(if harness_core::attempts::speed_note_by(&at.record) {
            format!(
                "From {seed}, a speed round: a model changed try {seed} to make it faster, \
                 following a note the harness wrote from the Speed measurement."
            )
        } else {
            format!("From {seed}, with a note: a model changed try {seed} following a note.")
        });
    }
    if u.failed_speed_try().is_some_and(|f| f.record.id == a) {
        card.push(format!(
            "{}.",
            capitalised(crate::app::faster::FASTER_FAILED)
        ));
        if let Some(reason) = &at.blocked_reason {
            card.push(format!("The model's reason: {reason}"));
        }
    }
    if u.earlier_rust(at) {
        card.push(format!(
            "An earlier Rust of this piece: accepted once, replaced since. Go back to {} puts it \
             in use again: {}",
            short_id(a),
            crate::app::GO_BACK_COSTS.trim_start_matches("It costs: ")
        ));
    }
    card.push(format!(
        "Why its own folder: each try keeps its Rust apart, in {}/, so tries can be compared; \
         Accept copies the one you choose into the piece's Rust.",
        rel(app, &dir)
    ));
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn features(app: &App) -> Explained {
    let path = rel(
        app,
        &harness_core::features::features_path(&app.snapshot.ledger()),
    );
    let (title, hint) = match &app.features.group {
        FeatureGroup::NoFile => (
            "Features (none yet)".to_string(),
            "Your own checks of what the program must keep doing; none written yet.".to_string(),
        ),
        FeatureGroup::Invalid(_) => (
            "Features (error)".to_string(),
            "Your own checks of what the program must keep doing; the file has an error to fix."
                .to_string(),
        ),
        FeatureGroup::Valid => {
            let n = app.features.features.len();
            (
                format!("Features ({n})"),
                fit(&[
                    format!(
                        "Your own checks of what the program must keep doing: {}, run on every \
                     check of a piece.",
                        plural(n, "feature", "features")
                    ),
                    format!(
                        "Your own checks of the program: {}.",
                        plural(n, "feature", "features")
                    ),
                ]),
            )
        }
    };
    let card = vec![
        "Your features: what a person notices the program do, in your own words.".into(),
        "Each is one or more runs of the whole program (its flags, an input).".into(),
        "Every check of a piece then runs them on the C and on the program with that piece's \
         Rust, and compares what a person would see."
            .into(),
        MAP_FEATURES_WORDS.into(),
        format!("Their file: {path}"),
    ];
    // The chat's proposal waiting: what Enter opens (§9.6).
    let hint = app
        .proposal_hint(crate::app::features_edit::DraftKind::Features)
        .unwrap_or(hint);
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn feature(app: &App, id: &str) -> Explained {
    let Some(f) = app.features.feature(id) else {
        return Explained {
            title: id.to_string(),
            hint: format!("{id}: one of your features."),
            shorter: Vec::new(),
            card: vec![
                format!("{id}: one of your features."),
                "It is not in the last read of the features file.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let name = crate::display::line(&f.name);
    let runs = plural(f.scenarios.len(), "run", "runs");
    let pieces = plural(f.units.len(), "piece", "pieces");
    // Which pieces it reaches only from a current map (the whole-journey
    // check: "it reaches 0 pieces" was said before any map).
    let mapped = app.features.map.current() && f.scenarios.iter().all(|s| s.record.is_some());
    let reaches = if mapped {
        format!("it reaches {pieces}")
    } else {
        "which pieces it reaches is not known until it is mapped".to_string()
    };
    let hint = fit(&[
        format!(
            "{name}: one of your features, {runs} of the whole program; {reaches}; {}.",
            f.state.word()
        ),
        format!("{name}: one of your features; {}.", f.state.word()),
        format!("One of your features; {}.", f.state.word()),
    ]);
    let card = vec![
        format!("One of your features: {name} (its id: {id})."),
        if mapped {
            format!("It is {runs} of the whole program; the map found it runs {pieces}.")
        } else {
            format!("It is {runs} of the whole program; not mapped yet.")
        },
        // "holds so far · 6 of 7 pieces" said plainly (fix 22 of the
        // newcomer walk).
        match &f.state {
            crate::featmap::FeatureState::HoldsSoFar { rust, of } => format!(
                "Now: {} run when this feature runs; {rust} {} in Rust and it still behaves the \
                 same.",
                plural(*of, "piece", "pieces"),
                if *rust == 1 { "is" } else { "are" }
            ),
            s => format!("Now: {}.", s.word()),
        },
        "Every check of a piece it runs compares it on the C and on that piece's Rust.".into(),
    ];
    Explained {
        title: name,
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// Why a row's percentage need not match its two times (fix 1 of the
/// newcomer walk), on the Speed row's card.
pub const SPEED_COUNT_WORDS: &str = "A row's percentage comes from the processor's own count of \
                                     work, which is steadier than seconds, so it can differ \
                                     slightly from the two times shown (the Rust's, then the \
                                     C's it was compared with).";

fn speed(app: &App) -> Explained {
    let path = rel(
        app,
        &harness_core::perf::workloads::workloads_path(&app.snapshot.ledger()),
    );
    let state = match &app.speed.group {
        SpeedGroup::NoFile => "none named yet".to_string(),
        SpeedGroup::NoWorkload => "the file names no workload yet".into(),
        SpeedGroup::FileError(_) => "the workloads file has an error to fix".into(),
        SpeedGroup::NotYetRun => "nothing measured yet".into(),
        SpeedGroup::COnly => "only the C measured so far".into(),
        SpeedGroup::Units { measured, of } => {
            format!("{measured} of the {of} pieces in Rust measured")
        }
    };
    let hint = fit(&[
        format!(
            "How fast the program runs with its Rust against the C, on workloads you name; \
         {state}."
        ),
        format!("Speed of the Rust against the C: {state}."),
    ]);
    // With workloads named, the budget there is now (Set the speed budget
    // is on this row's menu then).
    let named = !matches!(
        app.speed.group,
        SpeedGroup::NoFile | SpeedGroup::NoWorkload | SpeedGroup::FileError(_)
    );
    let now = match app.speed.budget.as_ref().ok().map(|b| b.percent) {
        Some(p) if named => format!(
            "Now: {state}; {}.",
            harness_core::perf::budget::budget_line(p)
        ),
        None if named => format!("Now: {state}; the budget file cannot be read."),
        _ => format!("Now: {state}."),
    };
    let card: Vec<String> = vec![
        "Speed: the program's run time with its Rust, against the C alone, on workloads you \
         name — runs of the program with its flags and an input."
            .into(),
        "Each is run on the C, with each piece's Rust in its place, and as the program as it \
         stands: the program with every accepted piece in Rust; your C is not changed."
            .into(),
        now,
        format!(
            "{SPEED_COUNT_WORDS} Each row names the computer and compilers it was measured with \
             (the computer and compilers are not re-checked each time the cockpit opens)."
        ),
        "The speed budget: how much slower than the C the Rust may be; above it each piece that \
         costs the time asks for a decision (Set the speed budget, on this row's menu)."
            .into(),
        "A slower piece can also be accepted as it is: it asks again only if its Rust \
         changes or it measures clearly worse (beyond the run-to-run noise)."
            .into(),
        format!("The workloads file: {path}"),
    ];
    let hint = app
        .proposal_hint(crate::app::features_edit::DraftKind::Workloads)
        .unwrap_or(hint);
    Explained {
        title: app.speed.label(),
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The Inputs row: what is run, what is compared, what a skip is, and
/// what it does not prove (docs/topics/judge.md "Many real inputs").
fn inputs(app: &App) -> Explained {
    let read = &app.snapshot.inputs;
    let state = read.state_words();
    let mut forms = vec![
        format!(
            "The whole program, as C and with your Rust pieces in it, run on many real files and \
             compared; {state}."
        ),
        format!("Your program as C and with your Rust in it, on real files: {state}."),
        format!("Real inputs: {state}."),
    ];
    // What is said of a report is said whole or not at all: never cut. Of one
    // from elsewhere, or an old one that found nothing, the card does not say
    // what it came to. While the check cannot run, the card says why.
    if matches!(read.row(), crate::inputs::Row::NotYet(_)) {
        forms.push("Real inputs: not yet; i says why.".into());
    } else if read.said.is_some() {
        forms.push("Real inputs: i says how the last check stands.".into());
    }
    let hint = fit(&forms);
    let card = vec![
        "Real inputs: the program is built twice, all C and with your accepted pieces' Rust in \
         it, and both are run on the same files; accepted pieces whose C was used all the same \
         are named, past six only counted."
            .into(),
        format!(
            "The files: three built-in samples, then your own inputs ({}), then the project's \
             files, up to {}; they are run in the ways your program is set up to run.",
            app.inputs_dir(),
            harness_core::inputs_check::thousands(harness_core::inputs_check::MAX_INPUTS as u64)
        ),
        "Compared: everything each prints, how it ends and the files it leaves.".into(),
        "A skip: a run on which the C program itself gives no steady answer (it crashes, does \
         not finish, prints too much, or differs between two runs), or whose input or a file \
         beside it could not be read, is left out, never counted as agreeing."
            .into(),
        "What it does not prove: it compares with the C, so it shows where your Rust differs \
         from the C, never whether the C itself is right; and it runs only the ways your \
         program is set up to run."
            .into(),
        format!("Now: {state}."),
    ];
    Explained {
        title: "Real inputs".into(),
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// The Program row: what writing the finished program does, where it
/// goes, what "changed" means, and what it is not.
fn rust_program(app: &App) -> Explained {
    use crate::rust_program::Row;
    let row = app.rust_program_row();
    let state = match row {
        Row::NotYet => "not yet: the program is not finished".to_string(),
        Row::ToWrite => "every piece is in Rust; not written yet".into(),
        Row::Written => "written, and up to date".into(),
        Row::Changed => "written; a piece's Rust changed since".into(),
    };
    let hint = fit(&[
        format!(
            "The finished Rust program, written to a folder of its own that builds with cargo \
             alone; {state}."
        ),
        format!("The Rust program in a folder of its own: {state}."),
        format!("The Rust program: {state}."),
    ]);
    let card = vec![
        "The Rust program: once every piece and the program's start are in Rust, the program \
         can be written to a folder of its own, outside this project, that builds with cargo \
         alone — no C compiler, no harness."
            .into(),
        "Writing it builds it first and compares it with the C program on the judge's three \
         samples; only when they match is the folder written, with a README that says what was \
         checked. Nothing in your project changes."
            .into(),
        "Written again, it replaces the files the earlier write put in that folder; any other \
         file there stays. Changed: a piece's Rust changed since it was written, so the folder \
         is behind — write it again."
            .into(),
        "What it does not prove: it is checked on three samples; the real-inputs check (the \
         Inputs row) is the wider comparison."
            .into(),
        format!("Now: {state}."),
    ];
    Explained {
        title: crate::rust_program::TITLE.into(),
        hint,
        shorter: Vec::new(),
        card,
    }
}

// ----- the Project view ---------------------------------------------------------

/// The two maps told apart (§9.8): Map the features, on its card.
pub const MAP_FEATURES_WORDS: &str = "Map the features finds which pieces each feature runs; Map \
                                      the project, on the project view, finds the programs it \
                                      builds.";

/// The two maps told apart (§9.8): Map the project, on its card.
pub const MAP_PROJECT_WORDS: &str = "Map the project finds which programs the project builds; Map \
                                     the features, on a tool's Features row, finds which pieces \
                                     each feature runs.";

fn map_row(app: &App) -> Explained {
    let again = app.project_map().is_some();
    let title = if again {
        "Map the project again".to_string()
    } else {
        "Map the project".to_string()
    };
    let hint = if again {
        "Map the project again: read its programs and files once more, with its build \
         configuration as it is now."
            .to_string()
    } else {
        "Map the project: find its programs and libraries, the files each needs, and whether \
         each program links."
            .to_string()
    };
    let card = vec![
        "Mapping reads the project's C files and finds its programs (each file with a main) \
         and its libraries."
            .into(),
        "It compiles them in the sandbox to see what each program needs and whether it links; \
         it runs nothing."
            .into(),
        "Its map: migration/map/project-map.json; your files are not changed.".into(),
        MAP_PROJECT_WORDS.into(),
    ];
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn program(app: &App, id: &str) -> Explained {
    let title = id.to_string();
    let Some(o) = app.project_offered(id) else {
        return Explained {
            title,
            hint: format!("{id}: a program of the project."),
            shorter: Vec::new(),
            card: vec![
                format!("{id}: a program of the project."),
                "It is not in the last read of the map.".into(),
                "g reads the project again.".into(),
            ],
        };
    };
    let accepted = app.project_tools().iter().any(|t| t == id);
    let path = o.path.clone();
    let found = if o.kind == "library" {
        format!("a library the map found (from {path})")
    } else {
        format!("a program the map found ({path} has a main)")
    };
    let state = if accepted {
        "it is accepted: a tool you can open".to_string()
    } else {
        match o.state {
            State::Linked => "it links, so it can be accepted".into(),
            State::Held => "it needs a decision before it can be accepted".into(),
            State::DidNotCompile => "it did not compile; its build likely needs more flags".into(),
            State::DidNotLink => "it did not link; its build likely needs more flags".into(),
            State::Incomplete => "the map could not tell every file it needs".into(),
            State::Fuzzer | State::Driver => "a fuzzer, not a tool".into(),
            State::Compiles => "its files compile, so it can be accepted".into(),
        }
    };
    let hint = fit(&[
        format!("{id}: {found}; {state}."),
        format!("{id}: a {} of the project; {state}.", o.noun()),
    ]);
    let mut card = vec![format!("{path} · {}.", o.what()), format!("Now: {state}.")];
    let as_it_builds = !accepted
        && app
            .project_map()
            .is_some_and(|m| m.unstated() && app.builds_as_it_is(m, o));
    if as_it_builds {
        card.push(crate::app::ACCEPT_AS_IT_BUILDS.into());
    }
    if !accepted {
        if !o.held.is_empty() {
            card.push("Two files define the same functions: Accept asks which one to keep.".into());
        }
        if !o.problem.is_empty() {
            card.push(format!("What failed: {}", o.problem));
        }
        card.push(
            "Accepting it: makes it a tool; you then scan it, plan it and move its pieces.".into(),
        );
    } else if let Some(p) = app.project.as_ref().and_then(|p| p.progress.get(id)) {
        card.push(format!("Its progress: {}.", p.words()));
    }
    card.push("The project's map: migration/map/project-map.json".into());
    Explained {
        title,
        hint,
        shorter: Vec::new(),
        card,
    }
}

/// A file holding a `main` that did not compile: why, and the way out —
/// the pane's words, in the card's shape.
fn not_compiled(app: &App, path: &str) -> Explained {
    let shown = harness_core::text::safe_line(path);
    let m = app.project_map();
    let failure = m.and_then(|m| m.failure(path)).cloned().unwrap_or_default();
    let why = if failure.reason.is_empty() {
        "The map does not say why.".to_string()
    } else {
        failure.words()
    };
    let mut card = vec![
        format!("{shown} · a program file (it has a main) that did not compile."),
        format!("Why: {why}"),
    ];
    let way = m
        .map(|m| m.way_out(&failure, &app.build_step()))
        .unwrap_or_default();
    let last = way.len().saturating_sub(1);
    for (i, l) in way.iter().enumerate() {
        let label = match (failure.not_in_project, i) {
            (true, 0) => "What to do: ",
            (true, i) if i == last => "Then: ",
            (false, i) if i == last => "What to do: ",
            _ => "",
        };
        card.push(format!("{label}{l}"));
    }
    card.push("The project's map: migration/map/project-map.json".into());
    let short = match (&failure.header, failure.not_in_project) {
        (Some(h), true) => format!("{} is not in the project", harness_core::text::safe_line(h)),
        _ => "the build likely needs more flags".into(),
    };
    Explained {
        title: shown.clone(),
        hint: fit(&[
            format!("{shown}: a program file that did not compile — {short}; i says what to do."),
            format!("{shown}: it did not compile — {short}."),
            format!("{shown}: it did not compile."),
        ]),
        shorter: Vec::new(),
        card,
    }
}

/// A folded group of the Project view: what is in it, and that it can be
/// left alone.
fn group(app: &App, g: crate::project::Group) -> Explained {
    let sel = Selection::ProjectGroup(g);
    let title = crate::view::project_pane::node_name(app, &sel);
    let kind = g.folder_kind();
    let mut card = Vec::new();
    if app.project_open_group() == Some(g) {
        card.push(crate::view::project_pane::LOOKS_LIKE_A_LIBRARY.to_string());
    }
    if let Some(m) = app.project_map() {
        let view = m.group(g);
        card.push(format!(
            "The rows in {kind} folders ({}): {}.",
            view.folders(),
            app.group_counts(&view, 0, true).join(", ")
        ));
    }
    card.push(
        "The map guesses from a file's first folder; leave them alone unless one is the program \
         you want to move."
            .into(),
    );
    card.push("Enter opens or folds the list; → opens it, ← folds it.".into());
    card.push("The project's map: migration/map/project-map.json".into());
    let hint = if app.expansion.is_open(&sel) {
        format!(
            "{title}: the project's {}; Enter folds the list.",
            g.plural()
        )
    } else {
        format!(
            "{title}: the project's {}, folded; Enter opens the list.",
            g.plural()
        )
    };
    Explained {
        hint: fit(&[hint, format!("{title}: the project's {}.", g.plural())]),
        title,
        shorter: Vec::new(),
        card,
    }
}

fn tool(app: &App, id: &str) -> Explained {
    let progress = app
        .project
        .as_ref()
        .and_then(|p| p.progress.get(id))
        .map(|p| p.words());
    let hint = fit(&[
        match &progress {
            Some(p) => format!("{id}: an accepted program of the project, a tool; {p}."),
            None => format!("{id}: an accepted program of the project, a tool."),
        },
        format!("{id}: an accepted tool; Space opens it."),
    ]);
    let mut card = vec![format!(
        "{id}: a program of the project, accepted as a tool."
    )];
    if let Some(p) = progress {
        card.push(format!("Its progress: {p}."));
    }
    // Fix 13 of the newcomer walk: Space opens it; Enter is the menu.
    card.push(
        "Open it to scan it, plan it and move its pieces to Rust: Space opens it; Enter shows \
         what else can be done with it."
            .into(),
    );
    card.push(format!(
        "Its build configuration: migration/tools/{id}/{}",
        harness_core::config::CONFIG_FILE
    ));
    Explained {
        title: id.to_string(),
        hint,
        shorter: Vec::new(),
        card,
    }
}

fn home(app: &App) -> Explained {
    let tool = app
        .config
        .tool
        .clone()
        .unwrap_or_else(|| "this tool".into());
    Explained {
        title: "Back to the project view".into(),
        hint: "The project's other programs and their decisions.".into(),
        shorter: Vec::new(),
        card: vec![
            format!("{tool} is one program of the project {}.", folder(app)),
            "The project view lists every program and library the map found.".into(),
            "From there you map the project again, accept another program, or open another \
             tool."
                .into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, app_of, HARNESS};
    use crate::app::{Config, LayoutMode};
    use crate::testutil::{file_list_tool, TmpDir, LZG_TOOL};
    use std::path::PathBuf;

    /// The words a person must never meet (§9.3, §9.5): the harness's own
    /// names. The build configuration's file name only on a card's path
    /// line.
    pub(crate) fn banned(text: &str, path_line_ok: bool) -> Option<&'static str> {
        let lower = text.to_lowercase();
        // A card may name it where it says a setting to change in it: its
        // build configuration, or the length limit (max_tokens).
        if lower.contains("harness.toml")
            && !(path_line_ok
                && (text.starts_with("Its build configuration: ") || text.contains("max_tokens")))
        {
            return Some("harness.toml");
        }
        [
            "stated",
            "held",
            "choice d1",
            "d1.1",
            "d1.2",
            "ledger",
            "oracle",
            "verdict",
            "alternative-implementation",
            "cannot-tell",
        ]
        .into_iter()
        .find(|w| lower.contains(w))
    }

    /// Every hint under the limit, every card three to eight lines, none
    /// holding a banned name.
    fn check(app: &App, sel: &Selection) {
        let e = explain(app, sel);
        eprintln!("DBG {sel:?}\n  H: {}\n  {}", e.hint, e.card.join("\n  "));
        assert!(!e.hint.is_empty(), "{sel:?}: no hint");
        assert!(
            e.hint.chars().count() < 160,
            "{sel:?}: {} characters: {}",
            e.hint.chars().count(),
            e.hint
        );
        assert!(!e.hint.contains('…'), "{sel:?}: cut: {}", e.hint);
        assert_eq!(banned(&e.hint, false), None, "{sel:?}: {}", e.hint);
        assert!(
            (3..=8).contains(&e.card.len()),
            "{sel:?}: {} card lines: {:#?}",
            e.card.len(),
            e.card
        );
        for line in &e.card {
            assert_eq!(banned(line, true), None, "{sel:?}: {line}");
        }
        assert!(!e.title.is_empty(), "{sel:?}: no title");
    }

    /// Every node a tool's screen can show: the project, the groups, each
    /// unit with its crate and tries, each feature, Speed, every folder,
    /// file and function.
    fn every_row(app: &App) -> Vec<Selection> {
        let mut all = vec![
            Selection::Project,
            Selection::Units,
            Selection::Features,
            Selection::Speed,
        ];
        for u in &app.snapshot.units {
            let id = u.unit.id.clone();
            all.push(Selection::Unit(id.clone()));
            // A crate row is shown only when its Rust exists.
            if u.crate_dir.is_some() {
                all.push(Selection::Crate(id.clone()));
            }
            for a in &u.attempts {
                all.push(Selection::Attempt(id.clone(), a.record.id.clone()));
            }
        }
        for f in &app.features.features {
            all.push(Selection::Feature(f.id.clone()));
        }
        let mut dirs = std::collections::BTreeSet::new();
        for f in &app.files.files {
            let mut at = 0;
            while let Some(i) = f.path[at..].find('/') {
                dirs.insert(f.path[..at + i].to_string());
                at += i + 1;
            }
            all.push(Selection::File(f.path.clone()));
            for func in &f.functions {
                all.push(Selection::Function(f.path.clone(), func.name.clone()));
            }
        }
        all.extend(dirs.into_iter().map(Selection::Dir));
        all
    }

    #[test]
    fn every_row_of_zopfli_and_the_tractor_case_is_explained() {
        for app in [
            app_of("targets/zopfli", "explain-zopfli"),
            app("explain-tractor"),
        ] {
            let rows = every_row(&app);
            assert!(rows.len() > 10, "{rows:?}");
            for sel in &rows {
                check(&app, sel);
            }
        }
    }

    /// The crate row is shown only for a unit whose Rust exists — never
    /// "no Rust yet", never under a piece that stays C.
    #[test]
    fn a_crate_row_only_when_its_rust_exists() {
        let mut app = app_of("targets/zopfli", "explain-crate-row");
        for id in ["u001-katajainen", "u-lz77", "u-cache"] {
            app.expansion.set(&Selection::Unit(id.into()), true);
        }
        app.rebuild_rows();
        let crates: Vec<Selection> = app
            .rows
            .iter()
            .filter_map(|r| r.selection().cloned())
            .filter(|s| matches!(s, Selection::Crate(_)))
            .collect();
        assert_eq!(crates, [Selection::Crate("u001-katajainen".into())]);
        assert!(!crate::tree::exists(
            &app.snapshot,
            &app.files,
            &app.features,
            &Selection::Crate("u-lz77".into())
        ));
    }

    #[test]
    fn a_file_list_tools_rows_and_the_way_back_are_explained() {
        let dir = file_list_tool("explain-file-list");
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
        let mut app = App::new(
            Config {
                target: dir.0.clone(),
                tool: Some(LZG_TOOL.into()),
                harness: Some(PathBuf::from(HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        );
        app.join_project();
        let mut rows = every_row(&app);
        rows.push(Selection::ProjectHome);
        for sel in &rows {
            check(&app, sel);
        }
        // A file the program never reaches says why, with the file the map
        // followed.
        assert_eq!(
            hint(&app, &Selection::File("src/other/decode.c".into())),
            "decode.c is in the project, but t-lzg never calls into it: the map followed what \
             lzg.c links and this file is not reached."
        );
        assert_eq!(
            hint(&app, &Selection::File("src/include/lzg.h".into())),
            "A header: declarations only; nothing to move."
        );
        // The tool's card names its build configuration on its path line.
        let card = explain(&app, &Selection::Project).card;
        assert!(
            card.contains(&"Its build configuration: migration/tools/t-lzg/harness.toml".into()),
            "{card:#?}"
        );
    }

    /// A piece that calls others says what it is checked with, which
    /// callee changed when its verdict is out of date for it, and a callee
    /// out of date itself (docs/BEYOND-LEAVES-DESIGN.md §5; the live
    /// proof's first gap) — on the hint, the card and the View's state
    /// line.
    #[test]
    fn a_caller_says_what_it_calls_and_which_changed() {
        let mut app = app_of(crate::testutil::READ_SCALEFACTORS, "explain-caller");
        let sel = Selection::Unit("u-lib".into());
        {
            let u = &mut app.snapshot.units[0];
            u.unit.depends_on = vec!["u-checksum".into()];
            u.callees = vec!["u-checksum".into()];
            u.stale_callees = vec!["u-checksum".into()];
        }
        let h = hint(&app, &sel);
        assert!(
            h.ends_with("; a piece it calls is out of date itself (u-checksum)."),
            "{h}"
        );
        let card = explain(&app, &sel).card;
        assert!(
            card.contains(
                &"Calls: u-checksum — this piece's test program and Rust are checked with it as \
                  the program stands (u-checksum's Rust once accepted, else its C)."
                    .to_string()
            ),
            "{card:#?}"
        );
        assert!(
            card[1].ends_with("; a piece it calls is out of date itself (u-checksum)."),
            "{card:#?}"
        );
        assert!(
            card.iter()
                .any(|l| l.starts_with("Re-check u-checksum: this piece was checked with its Rust")),
            "{card:#?}"
        );
        app.select(sel.clone());
        let screen = crate::view::tests::text(&crate::view::tests::render(&mut app, 160, 40));
        assert!(
            screen.contains("a piece it calls is out of date itself (u-checksum)"),
            "{screen}"
        );
        // Out of date because the callee changed: which one, on the hint
        // and the card.
        app.files.units[0].state =
            UnitState::Attention(crate::files::Cause::CalleeChanged(
                vec!["u-checksum".into()],
            ));
        // The callee it names as changed is not named twice.
        assert!(crate::files::unsure_callees(
            &app.snapshot.units[0].stale_callees,
            &app.files.units[0].state
        )
        .is_empty());
        let h = hint(&app, &sel);
        assert!(
            h.contains(
                "the judge's check is out of date: a piece it is checked with changed: u-checksum"
            ),
            "{h}"
        );
        let card = explain(&app, &sel).card;
        assert_eq!(
            card[1],
            "Now: it needs attention: the judge's check is out of date: a piece it is checked \
             with changed: u-checksum."
        );
    }

    /// A piece in Rust and accepted whose check is out of date only because
    /// a piece it is checked with changed: calm words on the hint, the card
    /// and its Next line — the facts and the Re-check that already exists.
    #[test]
    fn a_piece_due_a_recheck_is_said_calmly() {
        let mut app = app_of(crate::testutil::READ_SCALEFACTORS, "explain-recheck-due");
        let sel = Selection::Unit("u-lib".into());
        app.files.units[0].state = UnitState::RecheckDue(vec!["u-html".into()]);
        assert_eq!(
            hint(&app, &sel),
            "u-lib is in Rust and accepted; its last check is out of date: a piece it is checked \
             with changed: u-html — Re-check brings it up to date."
        );
        let card = explain(&app, &sel).card;
        assert_eq!(
            card[1],
            "Now: in Rust and accepted. Its last check is out of date: a piece it is checked \
             with changed: u-html — Re-check brings it up to date."
        );
        assert!(
            !card.iter().any(|l| l.contains("needs attention")),
            "{card:#?}"
        );
        let next = app.unit_advice(0).expect("a Next line");
        assert_eq!(
            next.text,
            "in Rust and accepted; its last check is out of date: a piece it is checked with \
             changed: u-html — Re-check it"
        );
        assert_eq!(
            next.action,
            Some(crate::menu::Action::Act(crate::app::Act::Verify))
        );
        // Two of them, named.
        app.files.units[0].state = UnitState::RecheckDue(vec!["u-html".into(), "u-utf8".into()]);
        assert!(explain(&app, &sel).card[1].contains(
            "pieces it is checked with changed: u-html, u-utf8 — Re-check brings it up to date."
        ));
    }

    #[test]
    fn the_sentences_say_what_a_row_is() {
        let app = app_of("targets/zopfli", "explain-words");
        assert_eq!(
            hint(&app, &Selection::Unit("u-zopfli_bin".into())),
            "u-zopfli_bin holds the program's start: it moves last, when every other piece is \
             in Rust (9 pieces are still C)."
        );
        // A piece that calls others moves: its card says what it is checked
        // with (docs/BEYOND-LEAVES-DESIGN.md §5).
        let card = explain(&app, &Selection::Unit("u-lz77".into())).card;
        assert!(
            card.contains(
                &"Calls: u-cache and u-hash — this piece's test program and Rust are checked with \
                  them as the program stands (each one's Rust once accepted, else its C)."
                    .to_string()
            ),
            "{card:#?}"
        );
        assert_eq!(card[1], "Now: it has no test program yet.", "{card:#?}");
        // No record says which try made it: the sentence leaves it out.
        assert_eq!(
            hint(&app, &Selection::Crate("u001-katajainen".into())),
            "The Rust for u001-katajainen; the C stays beside it so the judge can compare the \
             two."
        );
        let card = explain(&app, &Selection::Crate("u001-katajainen".into())).card;
        assert!(
            card[0].starts_with("The Rust of u001-katajainen: kept in migration/units/"),
            "{card:#?}"
        );
        assert!(
            card.iter().any(|l| l.starts_with("Why the C stays: ")),
            "{card:#?}"
        );
        let speed = hint(&app, &Selection::Speed);
        assert!(
            speed.starts_with(
                "How fast the program runs with its Rust against the C, on workloads you name"
            ),
            "{speed}"
        );
        // A try says what its words mean.
        let tractor = crate::app::tests::app("explain-try");
        assert_eq!(
            hint(
                &tractor,
                &Selection::Attempt("u-lib".into(), crate::app::tests::PROVENANCE.into()),
            ),
            "A try: the Rust a model or you wrote for u-lib; green means every check passed; in use \
             means it is the piece's Rust now."
        );
        assert_eq!(
            hint(&tractor, &Selection::Crate("u-lib".into())),
            "The Rust for u-lib, written by try a-13c9; the C stays beside it so the judge can \
             compare the two."
        );
    }

    #[test]
    fn every_row_of_the_project_view_is_explained() {
        use crate::project::tests::{map_text, write_map};
        let tmp = TmpDir::new("explain-project");
        let root = tmp.0.join("liblzg");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.c"), "int main(void) { return 0; }\n").unwrap();
        let config = Config {
            target: root.clone(),
            tool: None,
            harness: Some(PathBuf::from(HARNESS)),
            allow_unsandboxed: false,
            layout: LayoutMode::Auto,
            providers: vec!["external".into()],
        };
        // Before a map: the one row.
        let app = App::new_project(config.clone());
        check(&app, &Selection::MapProject);
        // After a map with a decision, and one program accepted.
        write_map(&root, &map_text("stated", false));
        let tool = harness_core::config::tool_dir(&root, "t-lzg");
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::write(tool.join("harness.toml"), "schema_version = 2\n").unwrap();
        let app = App::new_project(config);
        let rows: Vec<Selection> = app
            .project_rows()
            .iter()
            .filter_map(|r| r.selection().cloned())
            .collect();
        assert!(rows.len() >= 5, "{rows:?}");
        for sel in rows.iter().chain([&Selection::Tool("t-lzg".into())]) {
            check(&app, sel);
        }
        assert_eq!(
            hint(&app, &Selection::Program("t-unlzg".into())),
            "t-unlzg: a program the map found (tools/unlzg.c has a main); it needs a decision \
             before it can be accepted."
        );
    }
}
