//! What a finished piece's passed checks do not say (DECISIONS 2026-12-14):
//! one line on its card in the View, the long forms on its `i` card, and on
//! the finished program's card how many pieces have something and which.
//! Drawn at 80 columns, with one note and with two. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use harness_core::worth_knowing::{notes, Note};
use std::path::Path;

/// zopfli's finished piece.
const PIECE: &str = "u001-katajainen";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The View pane's words (right of the Files pane), joined with one space.
fn view_words(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split_once("││").map(|(_, v)| v.trim_end_matches('│')))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A popup's words (between its borders), joined with one space.
fn popup_words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Kept memory at two places in `logic.rs`.
fn memory() -> Vec<Note> {
    notes(&[(
        "logic.rs".to_string(),
        "\n\nfn a() { Box::leak(Box::new(1)); }\n\nfn b(v: Vec<u8>) { std::mem::forget(v); }\n"
            .to_string(),
    )])
}

/// Kept memory and state per thread.
fn both() -> Vec<Note> {
    notes(&[(
        "logic.rs".to_string(),
        "thread_local! {}\n\nfn a() { Box::leak(Box::new(1)); }\n\n\
         fn b(v: Vec<u8>) { std::mem::forget(v); }\n"
            .to_string(),
    )])
}

/// zopfli with its finished piece's Rust holding `notes`, the piece
/// without the memory grant (its C calls `malloc`, so the read model gives
/// it the grant: taken away here, as for a piece whose C does not).
fn with_notes(tag: &str, notes: Vec<Note>) -> App {
    with_notes_granted(tag, notes, false)
}

/// The same, the piece with the memory grant or without.
fn with_notes_granted(tag: &str, notes: Vec<Note>, grant: bool) -> App {
    let mut app = app_of("targets/zopfli", tag);
    let at = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == PIECE)
        .unwrap();
    app.snapshot.units[at].worth_knowing = notes;
    app.snapshot.units[at].memory_grant = grant;
    app
}

/// The piece's View at 80 columns.
fn view_at_80(app: &mut App) -> String {
    app.select(Selection::Unit(PIECE.into()));
    app.focus = Focus::View;
    text(&render(app, 80, 40))
}

/// The piece's card (`i`) at 80 columns.
fn card_at_80(app: &mut App) -> String {
    app.select(Selection::Unit(PIECE.into()));
    key(app, 'i');
    let screen = text(&render(app, 80, 40));
    code(app, KeyCode::Esc);
    screen
}

/// The View's row holding `words`, its index and its text.
fn row_of(screen: &str, words: &str) -> (usize, String) {
    screen
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains(words))
        .map(|(y, l)| (y, l.to_string()))
        .unwrap_or_else(|| panic!("no {words}:\n{screen}"))
}

#[test]
fn a_finished_piece_says_one_line_and_its_card_the_long_forms() {
    // One note.
    let mut app = with_notes("wk-one", memory());
    let screen = view_at_80(&mut app);
    show("View, one note", &screen);
    // Under Where it stands, after the features, wrapped in the narrow
    // View at 80 columns.
    assert!(
        view_words(&screen).contains(
            "see Features Worth knowing: keeps some memory until the program ends Tries:"
        ),
        "{screen}"
    );
    let (y, _) = row_of(&screen, "Worth knowing:");
    // Plain words: no state colour on it.
    let buffer = render(&mut app, 80, 40);
    for row in [y, y + 1] {
        for r in runs(&buffer, row as u16) {
            if ["Worth", "keeps", "ends"]
                .iter()
                .any(|w| r.text.contains(w))
            {
                assert_eq!(r.fg, Color::Reset, "{}", r.text);
            }
        }
    }
    let card = card_at_80(&mut app);
    show("card (i), one note", &card);
    let all = popup_words(&card);
    assert!(
        all.contains(
            "Worth knowing Some memory this Rust takes may never be given back while the program \
             runs (`Box::leak` at logic.rs:3 and `mem::forget` at logic.rs:5). C code usually \
             gives memory back with `free`. A program that runs and ends will not notice; one \
             that runs for hours can grow. The tool offers no revision for this yet: under its \
             rules the Rust cannot give memory back the way C does. The judge compares the C \
             and the Rust from outside, so it cannot see this."
        ),
        "{all}"
    );

    // Two notes: one line, both short forms.
    let mut app = with_notes("wk-two", both());
    let screen = view_at_80(&mut app);
    show("View, two notes", &screen);
    let all = view_words(&screen);
    assert!(
        all.contains(
            "Worth knowing: keeps some memory until the program ends; keeps some state per thread"
        ),
        "{all}"
    );
    let (y, _) = row_of(&screen, "Worth knowing:");
    let next = screen.lines().nth(y + 1).unwrap_or("");
    assert!(next.contains("state per thread"), "{screen}");
    let card = card_at_80(&mut app);
    show("card (i), two notes", &card);
    let all = popup_words(&card);
    assert!(
        all.contains(
            "the way C does. Some state in this Rust is kept once per thread (`thread_local!` at \
             logic.rs:1). C keeps one copy for the whole program. With one thread there is no \
             difference; with several, each thread sees its own. The judge compares the C and \
             the Rust from outside, so it cannot see this."
        ),
        "{all}"
    );

    // A piece with the memory grant: the card's long form does not say
    // that no revision of the memory is offered; the rest is the same.
    let mut app = with_notes_granted("wk-granted", both(), true);
    let card = card_at_80(&mut app);
    show("card (i), two notes, the memory grant", &card);
    let all = popup_words(&card);
    assert!(
        all.contains(
            "Worth knowing Some memory this Rust takes may never be given back while the program \
             runs (`Box::leak` at logic.rs:3 and `mem::forget` at logic.rs:5). C code usually \
             gives memory back with `free`. A program that runs and ends will not notice; one \
             that runs for hours can grow. Some state in this Rust is kept once per thread \
             (`thread_local!` at logic.rs:1)."
        ),
        "{all}"
    );
    assert!(!all.contains("offers no revision"), "{all}");

    // Nothing worth knowing: no line.
    let mut app = with_notes("wk-none", Vec::new());
    let screen = view_at_80(&mut app);
    assert!(!screen.contains("Worth knowing"), "{screen}");
    assert!(!card_at_80(&mut app).contains("Worth knowing"));
}

/// A crate holding the harness's memory module, its Rust giving memory
/// back with it at five places (four in `ffi.rs`, one in `logic.rs`), and
/// with state per thread too when `threads`.
pub(super) fn releases(threads: bool) -> Vec<Note> {
    let mut files = vec![
        ("cmem.rs".to_string(), "pub fn finish() {}\n".to_string()),
        (
            "ffi.rs".to_string(),
            "use crate::cmem;\n\
             pub extern \"C\" fn a() -> i32 { cmem::finish(logic::a()) }\n\
             pub extern \"C\" fn b() -> i32 { cmem::finish(logic::b()) }\n\
             pub extern \"C\" fn c() -> i32 { cmem::finish(logic::c()) }\n\
             pub extern \"C\" fn d() -> i32 { cmem::finish(logic::d()) }\n"
                .to_string(),
        ),
        (
            "logic.rs".to_string(),
            "use crate::cmem;\n\npub fn e(f: &F) { cmem::release_text(&f.t, Allocator::C); }\n"
                .to_string(),
        ),
    ];
    if threads {
        files.push(("state.rs".to_string(), "thread_local! {}\n".to_string()));
    }
    notes(&files)
}

/// Memory given back by the Rust itself, alone and beside state per
/// thread: one line in the View, the long forms on the card; the closing
/// sentence only beside the other kind, right after that kind's long form
/// and before this one, whose own last sentence says what the judge did.
#[test]
fn memory_given_back_is_said_on_the_line_and_the_card() {
    let long = "This Rust takes memory from C's allocator and gives it back itself \
                (`cmem::finish` at ffi.rs:2, `cmem::finish` at ffi.rs:3, `cmem::finish` at \
                ffi.rs:4 and 2 more). The compiler cannot check that each release is right. The \
                judge ran the test program under a memory checker with this Rust linked, which \
                sees what that program does and no more.";
    // Alone.
    let mut app = with_notes_granted("wk-releases", releases(false), true);
    let screen = view_at_80(&mut app);
    show("View, memory given back alone", &screen);
    assert!(
        view_words(&screen).contains(
            "Worth knowing: gives memory back itself, which the compiler cannot check Tries:"
        ),
        "{screen}"
    );
    let (y, _) = row_of(&screen, "Worth knowing:");
    let buffer = render(&mut app, 80, 40);
    for row in [y, y + 1] {
        for r in runs(&buffer, row as u16) {
            if ["Worth", "gives", "check"]
                .iter()
                .any(|w| r.text.contains(w))
            {
                assert_eq!(r.fg, Color::Reset, "{}", r.text);
            }
        }
    }
    let card = card_at_80(&mut app);
    show("card (i), memory given back alone", &card);
    let all = popup_words(&card);
    assert!(all.contains(&format!("Worth knowing {long}")), "{all}");
    assert!(!all.contains("cannot see this"), "{all}");

    // Beside state per thread.
    let mut app = with_notes_granted("wk-releases-threads", releases(true), true);
    let screen = view_at_80(&mut app);
    show("View, memory given back beside state per thread", &screen);
    assert!(
        view_words(&screen).contains(
            "Worth knowing: keeps some state per thread; gives memory back itself, which the \
             compiler cannot check"
        ),
        "{screen}"
    );
    let card = card_at_80(&mut app);
    show("card (i), memory given back beside state per thread", &card);
    let all = popup_words(&card);
    assert!(
        all.contains(&format!(
            "Worth knowing Some state in this Rust is kept once per thread (`thread_local!` at \
             state.rs:1). C keeps one copy for the whole program. With one thread there is no \
             difference; with several, each thread sees its own. The judge compares the C and \
             the Rust from outside, so it cannot see this. {long}"
        )),
        "{all}"
    );
}

/// The notes come from the piece's Rust in use when the project is read:
/// an accepted piece's crate is read, a piece not accepted is not.
#[test]
fn the_notes_are_read_with_the_project() {
    let root = crate::testutil::scratch_target("targets/zopfli", "wk-read");
    let src = root.join("migration/units/u001-katajainen/katajainen_rs/src");
    let logic = std::fs::read_dir(&src)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "rs"))
        .unwrap();
    let text = std::fs::read_to_string(&logic).unwrap();
    std::fs::write(&logic, format!("{text}\nthread_local! {{}}\n")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    let unit = app.snapshot.unit(PIECE).unwrap();
    // Its C calls `malloc` and `free`, and it does not hold `main`: the
    // memory grant, read from the same facts.
    assert!(unit.memory_grant);
    assert!(app
        .snapshot
        .units
        .iter()
        .any(|u| u.unit.id == "u-zopfli_lib" && !u.memory_grant));
    assert_eq!(unit.worth_knowing.len(), 1, "{:?}", unit.worth_knowing);
    assert_eq!(
        unit.worth_knowing[0].kind,
        harness_core::worth_knowing::Kind::PerThread
    );
    // Not accepted: nothing read.
    harness_core::plan::set_status(
        &harness_core::ledger::Ledger::new(&root).plan_path(),
        PIECE,
        harness_core::plan::UnitStatus::InProgress,
    )
    .unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert!(app.snapshot.unit(PIECE).unwrap().worth_knowing.is_empty());
}

/// The finished program's card says how many pieces have something worth
/// knowing and names three at most; nothing while none has, and nothing
/// while the program is not finished.
#[test]
fn the_finished_programs_card_counts_them() {
    let finished = |tag: &str| -> App {
        let root = crate::testutil::scratch_target("targets/zopfli", tag);
        super::rust_program::accept_start(&root);
        let app = crate::app::tests::app_of_path(&root);
        let mut app = super::inputs::with_report(&app, |_| {});
        super::rust_program::all_in_rust(&mut app);
        app.home = root.parent().map(Path::to_path_buf);
        app
    };
    let program_at_80 = |app: &mut App| -> String {
        app.select(Selection::RustProgram);
        app.focus = Focus::View;
        text(&render(app, 80, 30))
    };
    let mut app = finished("wk-program-none");
    let screen = program_at_80(&mut app);
    assert!(!screen.contains("worth knowing"), "{screen}");

    let mut app = finished("wk-program-one");
    let at = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == PIECE)
        .unwrap();
    app.snapshot.units[at].worth_knowing = both();
    let screen = program_at_80(&mut app);
    show("the finished program, one piece worth knowing", &screen);
    assert!(
        view_words(&screen).contains(
            "1 piece has something worth knowing: u001-katajainen — select it to see what."
        ),
        "{screen}"
    );

    // Not finished: not said.
    let mut app = app_of("targets/zopfli", "wk-program-notyet");
    app.snapshot.units[at].worth_knowing = both();
    let screen = program_at_80(&mut app);
    assert!(!screen.contains("worth knowing"), "{screen}");

    assert_eq!(crate::rust_program::worth_knowing_words(&[]), None);
    let ids = |n: usize| (0..n).map(|i| format!("u-{i}")).collect::<Vec<_>>();
    assert_eq!(
        crate::rust_program::worth_knowing_words(&ids(2)).as_deref(),
        Some("2 pieces have something worth knowing: u-0 and u-1 — select one to see what.")
    );
    assert_eq!(
        crate::rust_program::worth_knowing_words(&ids(3)).as_deref(),
        Some(
            "3 pieces have something worth knowing: u-0, u-1 and u-2 — select one to see \
             what."
        )
    );
    assert_eq!(
        crate::rust_program::worth_knowing_words(&ids(5)).as_deref(),
        Some(
            "5 pieces have something worth knowing: u-0, u-1, u-2 and 2 more — select one to \
             see what."
        )
    );
}

/// What the writers said is quoted on the piece's card, counted on its View
/// in one line, and named on the finished program's; it is never counted
/// among what is worth knowing, and offers no revision.
#[test]
fn what_the_writers_said_is_quoted_on_the_card() {
    use harness_core::writer_notes::{Said, Written, CLOSING};
    let said = |of, words: &str| Said {
        of,
        earlier: false,
        words: words.into(),
    };
    let mut app = with_notes("wk-writers", Vec::new());
    let at = (app.snapshot.units.iter())
        .position(|u| u.unit.id == PIECE)
        .unwrap();
    assert!(!view_at_80(&mut app).contains("Worth knowing"));
    app.snapshot.units[at].writers_said = vec![
        said(Written::Rust, "guessed the version it prints"),
        said(Written::TestProgram, "never calls close_all"),
    ];
    let screen = view_at_80(&mut app);
    show("View, two writers' notes", &screen);
    assert!(
        view_words(&screen).contains(
            "Worth knowing: the writers of its Rust and its test program left 2 notes (press i \
             to read) Tries:"
        ),
        "{screen}"
    );
    let card = card_at_80(&mut app);
    show("card (i), two writers' notes", &card);
    let all = popup_words(&card);
    assert!(
        all.contains(&format!(
            "The writer of this Rust said: guessed the version it prints The writer of its test \
             program said: never calls close_all {CLOSING}"
        )),
        "{all}"
    );
    let ids = [PIECE.to_string()];
    assert_eq!(
        crate::rust_program::writers_said_words(&ids).as_deref(),
        Some("1 piece has notes of its writer: u001-katajainen — select it to read them.")
    );
    assert_eq!(crate::rust_program::writers_said_words(&[]), None);
}

/// The card's inner rows on `screen` (between its side borders, from its
/// title row to its bottom border), each trimmed at its end.
fn card_rows(screen: &str) -> Vec<String> {
    let lines: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let title = format!("┌ {PIECE} ─");
    let top = lines
        .iter()
        .position(|l| l.iter().collect::<String>().contains(&title))
        .expect("the card's title row");
    let left = lines[top].iter().position(|c| *c == '┌').unwrap();
    let right = left
        + 1
        + lines[top][left + 1..]
            .iter()
            .position(|c| *c == '┐')
            .unwrap();
    let mut rows = Vec::new();
    for l in &lines[top + 1..] {
        if l.get(left) != Some(&'│') {
            break;
        }
        let text: String = l[left + 1..right].iter().collect();
        rows.push(text.trim_end().to_string());
    }
    rows
}

/// The `i` card of a piece with long Worth knowing notes is never cut: at
/// 80×24 and 80×30 (and around them) it either fits whole or says "↓ more
/// below" on its bottom edge and scrolls with ↓ to its last line — every
/// row of the card seen, in order, none lost.
#[test]
fn a_long_card_scrolls_and_never_cuts_its_last_line() {
    let mut app = with_notes("wk-card-scroll", both());
    app.select(Selection::Unit(PIECE.into()));
    key(&mut app, 'i');
    // The whole card, drawn where it fits.
    let tall = text(&render(&mut app, 80, 80));
    let whole = card_rows(&tall);
    assert!(
        whole.iter().any(|r| r.starts_with("Next:")),
        "the card ends with its Next line:\n{tall}"
    );
    for height in [20u16, 24, 26, 28, 30, 32, 36] {
        code(&mut app, KeyCode::Esc);
        key(&mut app, 'i');
        let first = text(&render(&mut app, 80, height));
        if height == 24 || height == 30 {
            show(&format!("card (i), long notes, 80×{height}"), &first);
        }
        let shown = card_rows(&first);
        let fits = shown.len() >= whole.len();
        assert_eq!(
            first.contains("↓ more below"),
            !fits,
            "80×{height}: says more below exactly when it does not fit\n{first}"
        );
        // Scroll one row at a time to the end: what was seen, in order,
        // is the whole card.
        let mut seen: Vec<String> = shown.clone();
        for _ in 0..whole.len() {
            key(&mut app, 'j');
            let rows = card_rows(&text(&render(&mut app, 80, height)));
            if let Some(last) = rows.last() {
                if seen.last() != Some(last) || rows.len() < 2 {
                    seen.push(last.clone());
                }
            }
        }
        let last = text(&render(&mut app, 80, height));
        if height == 24 {
            show("card (i), long notes, 80×24, scrolled to its end", &last);
        }
        assert!(!last.contains("↓ more below"), "80×{height}\n{last}");
        assert_eq!(
            card_rows(&last).last(),
            whole.last(),
            "80×{height}: its last line\n{last}"
        );
        let mut dedup = seen.clone();
        dedup.dedup();
        assert!(
            whole.iter().all(|r| r.is_empty() || dedup.contains(r)),
            "80×{height}: a row never seen\nwhole: {whole:#?}\nseen: {dedup:#?}"
        );
    }
}
