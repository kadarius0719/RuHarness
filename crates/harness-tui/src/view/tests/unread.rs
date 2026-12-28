//! While the project cannot be read: a mistake saved in `harness.toml`, or a
//! damaged plan file, and the read after it fails for real. One standing
//! line on every screen, one Next step everywhere, the `i` card with the
//! whole reason, `g` from every card, the last run's report, the chat's
//! context, the Project view; and a good read takes all of it away. What
//! must not start is in `unread_starts.rs`. Set `RUHARNESS_SHOW_DRAWINGS=1`
//! to print the drawings.

use super::project::{cockpit, project};
use super::recheck_here::made_elsewhere;
use super::setup_chain::{accepted, ID};
use super::start_screen::{live, live_app, screen, show, up};
use super::*;
use crate::app::asks::tests::{ask, press, said, transcript};
use crate::app::plan_report::{self, Ended, Outcome, Piece, Record};
use crate::app::recheck_run::RecheckRun;
use crate::app::start_view::{PIECES_TITLE, RUN_ACCEPTS, RUN_STOPS_ON};
use crate::app::unread::part_of;
use crate::app::LoadWhy;
use crate::menu::Action;
use crate::testutil::TmpDir;
use serde_json::json;

const ZOPFLI: &str = "targets/zopfli";
pub(super) const PANES: &str =
    "Cannot read the project: shown as last read. i says why, g reads again.";
const NEXT: &str = "Next: Read the project again — press Space";

/// A file of the project, saved with a mistake; its text before.
pub(crate) struct Mistake(PathBuf, String);

impl Mistake {
    /// The person's own settings file, an open bracket at its end.
    pub(crate) fn in_config(app: &App) -> Mistake {
        let path = app.config.config_file();
        let good = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{good}\n[oracle\n")).unwrap();
        Mistake(path, good)
    }

    /// The plan file, the first piece's status without its closing quote.
    pub(crate) fn in_plan(app: &App) -> Mistake {
        let path = app.config.ledger().plan_path();
        let good = std::fs::read_to_string(&path).unwrap();
        let at = good.find("status = \"").unwrap();
        let end = at + good[at..].find("\"\n").unwrap();
        std::fs::write(&path, format!("{}{}", &good[..end], &good[end + 1..])).unwrap();
        Mistake(path, good)
    }

    /// Put right.
    pub(crate) fn mend(self) {
        std::fs::write(self.0, self.1).unwrap();
    }
}

/// The next read, for `why`, fails.
pub(crate) fn fails(app: &mut App, why: LoadWhy) {
    app.request_load(why);
    assert!(!app.load_now(), "the read fails");
    assert!(app.unread().is_some());
}

/// The next read, by itself (the 2 s tick's), lands.
pub(crate) fn lands(app: &mut App) {
    app.request_load(LoadWhy::Tick);
    assert!(app.load_now(), "the read lands: {:?}", app.unread());
    assert!(app.unread().is_none());
}

/// `app` whose `harness.toml` was saved with a mistake, read, and the first
/// alert gone.
pub(super) fn unread(app: &mut App) -> Mistake {
    let mistake = Mistake::in_config(app);
    fails(app, LoadWhy::Tick);
    app.notice = None;
    mistake
}

/// The status row under the first (the notice, the standing line).
pub(crate) fn row_two(app: &mut App, width: u16) -> String {
    row_two_of(app, width, 24)
}

fn row_two_of(app: &mut App, width: u16, height: u16) -> String {
    let s = text(&render(app, width, height));
    let at = usize::from(height) - 2;
    s.lines().nth(at).unwrap().trim().to_string()
}

/// A screen's words, its frames taken out, one space between them.
pub(super) fn words(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || "│┌┐└┘─".contains(c))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The right-hand pane's words.
fn view_words(s: &str) -> String {
    let right: Vec<&str> = s
        .lines()
        .filter_map(|l| l.split_once("││").map(|(_, v)| v))
        .collect();
    words(&right.join(" "))
}

/// The open card's title and lines.
pub(super) fn card(app: &App) -> (String, Vec<String>) {
    match &app.mode {
        Mode::Explain { title, lines, .. } => (title.clone(), lines.clone()),
        other => panic!("no card: {other:?} ({})", said(app)),
    }
}

fn menu_of(app: &App) -> &Menu {
    match &app.mode {
        Mode::Menu(m) => m,
        other => panic!("no menu: {other:?}"),
    }
}

// The reason, on one line and whole.

/// The first alert at 80 columns: the file by its name in the project, and
/// the line. True: that file was just saved with a mistake on that line.
/// The many-line reason of a damaged plan file shows its first line, "…"
/// after it, and no line break drawn as `?`; so too in a mapped tool, whose
/// files lie deeper.
#[test]
fn the_first_alert_names_the_file_and_the_line() {
    let mut app = app_of(ZOPFLI, "unread-alert-config");
    let lines = std::fs::read_to_string(app.config.config_file())
        .unwrap()
        .lines()
        .count();
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    let row = row_two(&mut app, 80);
    show("the first alert, harness.toml", &row);
    let at = format!(
        "unreadable: parse error in harness.toml: line {}, column 8:",
        lines + 2
    );
    assert!(row.starts_with(&at), "{row}");
    let mut app = app_of(ZOPFLI, "unread-alert-plan");
    let _m = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    let line = app.unread_line().unwrap();
    assert!(
        line.starts_with("parse error in migration/plan.toml: line ") && line.ends_with('…'),
        "{line}"
    );
    let row = row_two(&mut app, 80);
    show("the first alert, the plan", &row);
    assert!(
        row.starts_with("unreadable: parse error in migration/plan.toml: line "),
        "{row}"
    );
    assert!(!row.contains('?') && !row.contains('|'), "{row}");
    // A mapped tool's two files.
    let (_tmp, _root, mut app) = tool("unread-alert-tool");
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    let row = row_two(&mut app, 80);
    show("the first alert, a tool's harness.toml", &row);
    let text = std::fs::read_to_string(app.config.config_file()).unwrap();
    let at = format!(
        "unreadable: parse error in migration/tools/t-unlzg/harness.toml: line {}",
        text.lines().count()
    );
    assert!(row.starts_with(&at), "{row}");
}

/// The `i` card of a row: its own title; at its head that the last read
/// failed, the whole reason, path and all, each of its lines on its own
/// with its spaces (the caret under the column it means), and that the
/// screen shows the last read; then what the card says at other times, then
/// the one Next line. Each is true: the read failed for that reason, and the
/// row is still drawn as last read.
#[test]
fn a_rows_card_has_the_reason_whole_before_its_own_lines() {
    let mut app = app_of(ZOPFLI, "unread-card");
    let rows = [Selection::Project, Selection::Unit("u-hash".into())];
    let before = rows.clone().map(|sel| {
        app.select(sel.clone());
        crate::explain::explain(&app, &sel)
    });
    let _m = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    let why = app.unread().unwrap().to_string();
    assert!(why.lines().count() >= 5, "{why}");
    assert!(why.contains(&app.config.ledger().plan_path().display().to_string()));
    for (sel, before) in rows.into_iter().zip(before) {
        app.select(sel);
        press(&mut app, KeyCode::Char('i'));
        let (title, lines) = card(&app);
        assert_eq!(title, before.title);
        let part = part_of(&lines);
        assert_eq!(part[0], "The last read of the project failed:");
        let said: Vec<&str> = part.iter().filter_map(|l| l.strip_prefix("  ")).collect();
        assert_eq!(said, why.trim_end().lines().collect::<Vec<_>>());
        assert_eq!(
            part.last().unwrap(),
            "The list and the views show the project as it was last read. Put that right, then \
             read it again."
        );
        assert_eq!(part.len(), said.len() + 2);
        assert_eq!(&lines[part.len()..lines.len() - 1], as_read(&before.card));
        assert_eq!(lines.last().unwrap(), NEXT);
        let s = text(&render(&mut app, 80, 44));
        show("the card at 80 by 44", &s);
        // The excerpt's lines are drawn as they are; the card's own after.
        for l in why.trim_end().lines().skip(1) {
            assert!(s.contains(&format!("│  {l} ")), "{l:?}\n{s}");
        }
        assert!(words(&s).contains(&words(&before.card[0])), "{s}");
        assert!(s.contains("g read again"), "{s}");
        press(&mut app, KeyCode::Char('i'));
        assert_eq!(app.mode, Mode::Normal);
    }
}

/// Every line of `card`, made while the project was read, as the card keeps
/// it while it cannot be: the same, but for what Space does no more. Its Next
/// line is a fact under "Step as last read", without the key: that was the
/// row's step when the project was last read, and Space reads again now.
fn as_read(card: &[String]) -> Vec<String> {
    let endings = [
        crate::next::SPACE_SUFFIX,
        crate::next::SPACE_SUFFIX_CHAT,
        crate::next::SPACE_SUFFIX_SEND,
    ];
    let line = |l: &String| match l.strip_prefix("Next: ") {
        Some(step) => {
            let bare = endings.iter().find_map(|e| step.strip_suffix(e));
            format!("Step as last read: {}", bare.unwrap_or(step))
        }
        None => l.clone(),
    };
    card.iter().map(line).collect()
}

/// A line of a card that names a key for a step of the project.
fn names_the_key(line: &str) -> bool {
    line.contains("Space") || line.contains("press Enter")
}

/// No card stays with a head that is no longer so. The same mistake read
/// again: it stays (its head is still true). Another mistake: it closes, and
/// `i` opens it with the new reason. A good read: it closes. A card opened
/// before the read failed has no such head: it stays as it is through both.
#[test]
fn a_card_whose_reason_is_no_longer_so_closes() {
    let mut app = app_of(ZOPFLI, "unread-card-closes");
    app.select(Selection::Unit("u-hash".into()));
    press(&mut app, KeyCode::Char('i'));
    let earlier = card(&app);
    let config = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(card(&app), earlier);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('i'));
    let first = card(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(card(&app), first, "the same reason");
    config.mend();
    let plan = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(app.mode, Mode::Normal, "another reason");
    press(&mut app, KeyCode::Char('i'));
    let second = card(&app).1;
    assert_ne!(part_of(&second), part_of(&first.1));
    assert!(part_of(&second)[1].contains("migration/plan.toml"));
    plan.mend();
    lands(&mut app);
    assert_eq!(app.mode, Mode::Normal, "a good read");
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(card(&app), earlier);
    lands(&mut app);
    assert_eq!(card(&app), earlier);
}

/// A line drawn as last read that names `i` for another card is true in this
/// state too: the View's "press i to read" of the writers' notes, and the
/// notes are on the card `i` opens, under the reason.
#[test]
fn a_line_that_names_i_still_leads_to_what_it_says() {
    use harness_core::writer_notes::{Said, Written};
    let mut app = app_of(ZOPFLI, "unread-names-i");
    let id = "u001-katajainen";
    let of = |u: &&mut crate::model::UnitView| u.unit.id == id;
    app.snapshot.units.iter_mut().find(of).unwrap().writers_said = vec![Said {
        of: Written::Rust,
        earlier: false,
        words: "guessed the version it prints".into(),
    }];
    app.select(Selection::Unit(id.into()));
    let _m = unread(&mut app);
    let s = text(&render(&mut app, 120, 40));
    assert!(view_words(&s).contains("(press i to read)"), "{s}");
    press(&mut app, KeyCode::Char('i'));
    let lines = card(&app).1;
    let note = "guessed the version it prints";
    assert!(
        lines[part_of(&lines).len()..]
            .iter()
            .any(|l| l.contains(note)),
        "{lines:#?}"
    );
    assert!(!part_of(&lines).is_empty());
}

/// What the lines still on the screen promise of a piece's card is on it:
/// a kept piece's says what stands in the way and what judges its Rust, a
/// try started on the command line where its answer goes. These lines came
/// with the row's step, which is not offered now; both are of the piece's
/// files, which the mistake in the plan did not touch.
#[test]
fn a_card_keeps_what_came_with_its_step() {
    let mut app = app_of(ZOPFLI, "unread-kept");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let unit = Selection::Unit("u-cache".into());
    app.select(unit.clone());
    let id = "a-000000000001";
    waiting_try(&app, "u-cache", id, false);
    assert!(app.reload(true));
    let check = |app: &mut App, promised: [&str; 2]| {
        let before = crate::explain::explain(app, &unit).card;
        let mistake = Mistake::in_plan(app);
        fails(app, LoadWhy::Tick);
        press(app, KeyCode::Char('i'));
        let lines = card(app).1;
        let part = part_of(&lines).len();
        let (next, mine) = lines[part..].split_last().unwrap();
        assert_eq!(mine, as_read(&before));
        assert_eq!(next, NEXT);
        assert!(!mine.iter().any(|l| names_the_key(l)), "{mine:#?}");
        for want in promised {
            assert!(mine.iter().any(|l| l.contains(want)), "{want}\n{mine:#?}");
        }
        let s = text(&render(app, 80, 50));
        show("a card that keeps its step's lines", &s);
        assert!(s.contains("Step as last read"), "{s}");
        press(app, KeyCode::Esc);
        mistake.mend();
        lands(app);
    };
    check(
        &mut app,
        [
            "Step as last read: A try started on the command line waits for an answer you write",
            "Its answer goes in ",
        ],
    );
    let ledger = app.config.ledger();
    let asked = ledger.unit_dir("u-cache").join("traces");
    std::fs::remove_file(asked.join("0badf00d.request.json")).unwrap();
    keep_answer(&app, "u-cache", id, "the C alone\nprints otherwise");
    assert!(app.reload(true));
    check(
        &mut app,
        [
            "Step as last read: Its Rust is kept, not judged yet: `i` says what stands in the \
             way; once that is done, `harness migrate u-cache ",
            "the C alone prints otherwise",
        ],
    );
}

/// A request typed into the chat, then a read that fails: Enter there still
/// sends the request, but the one step is to read again, so its line names
/// the way to Space, never Enter. The same when the person went to the list,
/// read again in vain and came back; and for a request typed meanwhile from
/// the row's menu. After a good read that request is the row's step again,
/// and Enter sends it.
#[test]
fn a_request_typed_before_the_read_failed_is_not_the_step() {
    let send = "— press Enter to send it";
    let list = "Next: Read the project again — Tab to the list, then Space";
    let view = |app: &mut App| {
        let s = text(&render(app, 220, 40));
        let mid = s.lines().filter_map(|l| l.split("││").nth(1));
        words(&mid.collect::<Vec<_>>().join(" "))
    };
    let piece = Selection::Unit("u-cache".into());
    for from_the_menu in [false, true] {
        let mut app = app_of(ZOPFLI, &format!("unread-typed-{from_the_menu}"));
        super::project::with_chat(&mut app);
        app.chat_column = true;
        app.select(piece.clone());
        app.focus = Focus::Files;
        let mistake;
        if from_the_menu {
            mistake = Mistake::in_config(&app);
            fails(&mut app, LoadWhy::Tick);
            app.open_menu();
            let items = menu_of(&app).items.iter();
            let it = items.clone().find(|i| i.action == Action::GenDriver);
            let it = it.expect("the request's item").clone();
            app.mode = Mode::Normal;
            app.choose(&it);
        } else {
            let _ = app.space();
            assert!(view(&mut app).contains(send));
            mistake = Mistake::in_config(&app);
            fails(&mut app, LoadWhy::Tick);
        }
        assert_eq!(app.focus, Focus::Chat, "{:?}", app.mode);
        assert_eq!(app.chat.input.text, "Make the test program for u-cache");
        let s = view(&mut app);
        assert!(s.contains(list) && !s.contains(send), "{s}");
        app.focus = Focus::Files;
        assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
        fails(&mut app, LoadWhy::Key);
        assert!(view(&mut app).contains(NEXT));
        app.focus = Focus::Chat;
        let s = view(&mut app);
        assert!(s.contains(list) && !s.contains(send), "{s}");
        mistake.mend();
        lands(&mut app);
        assert!(view(&mut app).contains(send), "{from_the_menu}");
    }
}

/// Taking a hand edit up is refused while the project cannot be read, in
/// words that name the file from the project: what the harness knows of the
/// Rust is of the read before.
#[test]
fn a_hand_edit_is_refused_with_the_reason_on_one_line() {
    let mut app = crate::app::tests::app("unread-hand-edit");
    app.select(Selection::Crate("u-lib".into()));
    let greyed = |app: &App| {
        let mut items = app.menu_items().into_iter();
        items.find(|i| i.action == Action::HandEdit).unwrap().greyed
    };
    assert_eq!(greyed(&app), None);
    let _m = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    let why = app.unread_line().unwrap();
    assert!(why.starts_with("parse error in migration/plan.toml: line "));
    assert_eq!(
        greyed(&app).unwrap(),
        format!("the project could not be read ({why}) — nothing is edited until it reads")
    );
}

// The standing line.

/// Its forms, by where the keyboard is, each whole at 80 columns: the
/// project cannot be read in every one of them, and each names keys that
/// work from there (`i` and `g` are text in the chat; a box takes the keys;
/// a card takes `g`; while typing, leaving would lose the words, so no way
/// is named). Narrower, a shorter form, never one cut. Drawn 120 rows tall:
/// a card or a help page as tall as its window covers the status rows, as
/// it covers all they say, until it is closed.
#[test]
fn the_standing_line_has_a_form_for_each_place_whole_at_80_columns() {
    let mut app = app_of(ZOPFLI, "unread-forms");
    app.chat_on = true;
    let _m = unread(&mut app);
    let note = || Mode::Note {
        input: "try".into(),
        unit: "u-hash".into(),
        attempt: "a-0123456789ab".into(),
    };
    let diff = || Mode::Diff {
        scroll: 0,
        lines: vec!["+a".into()],
        title: "t".into(),
    };
    let log = || Mode::Log {
        scroll: 0,
        follow: true,
        raw: false,
    };
    let details = || Mode::Details { scroll: 0 };
    let help = || Mode::Help { scroll: 0 };
    let card = || Mode::Explain {
        title: "t".into(),
        lines: vec!["a line".into(); 40],
        scroll: 0,
        back: None,
    };
    let forms: [(&str, Focus, Mode, &str); 12] = [
        (
            "the list",
            Focus::Files,
            Mode::Normal,
            "i says why, g reads again.",
        ),
        (
            "the View",
            Focus::View,
            Mode::Normal,
            "i says why, g reads again.",
        ),
        (
            "the details",
            Focus::Files,
            details(),
            "i says why, g reads again.",
        ),
        (
            "the chat",
            Focus::Chat,
            Mode::Normal,
            "Tab to the list, then i or g.",
        ),
        ("the log", Focus::Files, log(), "Esc, then i or g."),
        (
            "the log over the chat",
            Focus::Chat,
            log(),
            "Esc, Tab to the list, then i or g.",
        ),
        (
            "the details over the chat",
            Focus::Chat,
            details(),
            "Esc, Tab to the list, then i or g.",
        ),
        ("help", Focus::Files, help(), "g reads again."),
        ("help over the chat", Focus::Chat, help(), "g reads again."),
        ("a card", Focus::Files, card(), "g reads again."),
        ("a diff", Focus::Files, diff(), "g reads again."),
        ("a note", Focus::Files, note(), ""),
    ];
    let long = "Cannot read the project: shown as last read.";
    let short = "Cannot read the project.";
    for (what, focus, mode, way) in forms {
        app.focus = focus;
        app.mode = mode.clone();
        let whole = format!("{long} {way}").trim_end().to_string();
        assert!(whole.chars().count() < 80, "{what}: {whole}");
        assert_eq!(row_two_of(&mut app, 80, 120), whole, "{what}");
        for width in 30..80 {
            app.focus = focus;
            app.mode = mode.clone();
            let row = row_two_of(&mut app, width, 120);
            let shorter = format!("{short} {way}").trim_end().to_string();
            let mut want = [whole.as_str(), &shorter, "Cannot read the project"].into_iter();
            let fits = want.find(|t| t.chars().count() < usize::from(width));
            assert_eq!(Some(row.as_str()), fits, "{what} at {width}");
        }
    }
    // A menu and a dialog the person opened: a real one of each.
    app.focus = Focus::Files;
    app.mode = Mode::Normal;
    app.select(Selection::Project);
    press(&mut app, KeyCode::Enter);
    menu_of(&app);
    let form = "Cannot read the project: shown as last read. Esc, then i or g.";
    let s = text(&render(&mut app, 80, 30));
    show("under a menu", &s);
    assert!(s.contains(&format!("\n {form}\n")), "{s}");
    press(&mut app, KeyCode::Esc);
    app.running = true;
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    assert_eq!(row_two(&mut app, 80), form);
}

/// In the warning's tone; it outlasts the first alert and stays through
/// reads that fail again (said once, not at every tick), whatever row is
/// chosen: the project cannot be read all that while.
#[test]
fn it_outlasts_the_notice_and_stays_until_a_good_read() {
    let mut app = app_of(ZOPFLI, "unread-outlasts");
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert!(row_two(&mut app, 80).starts_with("unreadable: "));
    app.expire_notice(Instant::now() + Duration::from_secs(60));
    assert_eq!(row_two(&mut app, 80), PANES);
    let buffer = render(&mut app, 80, 24);
    assert_eq!(buffer[(1, 22)].style().fg, attention().fg);
    for _ in 0..3 {
        fails(&mut app, LoadWhy::Tick);
        assert_eq!(app.notice, None, "said once");
        press(&mut app, KeyCode::Down);
        assert_eq!(row_two(&mut app, 80), PANES);
    }
    // `g` answers each time.
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    fails(&mut app, LoadWhy::Key);
    assert!(row_two(&mut app, 80).starts_with("unreadable: "));
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.notice, None, "the alert goes with the read");
    assert!(!row_two(&mut app, 80).contains("Cannot read"));
}

/// Every view the suite builds, each in every state it has: the standing
/// line, the one Next step on the View, in the card and the menu, Space
/// reading again; the card has the reason first and then its own lines, as
/// before the mistake. True of each: the file they all go by was saved with
/// a mistake and the read failed.
#[test]
fn every_view_says_so_and_its_one_step_is_to_read_again() {
    let mut views = std::collections::BTreeSet::new();
    super::space::each_fixture("unread-views", |app, label| {
        let before = app.unread_line();
        assert_eq!(before, None);
        let rows = super::space::rows_of(app);
        // Each as `i` opens it: of the row selected.
        let cards = rows.iter().map(|sel| {
            app.select(sel.clone());
            crate::explain::explain(app, sel)
        });
        let cards: Vec<_> = cards.collect();
        let states = |app: &App| -> Vec<UnitState> {
            app.files.units.iter().map(|i| i.state.clone()).collect()
        };
        let were = states(app);
        let mistake = unread(app);
        assert_eq!(super::space::rows_of(app), rows, "{label}");
        for (sel, before) in rows.into_iter().zip(cards) {
            app.select(sel.clone());
            app.focus = Focus::Files;
            let at = format!("{label}, {sel:?}");
            views.insert(
                format!("{sel:?}")
                    .split('(')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            );
            let next = app.pane_next(&sel).unwrap_or_else(|| panic!("{at}: none"));
            assert_eq!(next.text, "Read the project again", "{at}");
            assert_eq!(next.action, Some(Action::Reread), "{at}");
            let e = crate::explain::explain(app, &sel);
            let (part, rest) = e.card.split_at(part_of(&e.card).len());
            assert_eq!(Some(part), app.unread_part().as_deref(), "{at}");
            assert_eq!(e.title, before.title, "{at}");
            let (next, mine) = rest.split_last().unwrap();
            // One state is the fixture's own word, with no chat behind it:
            // the app takes it back by itself at some later key.
            if states(app) == were {
                assert_eq!(mine, as_read(&before.card), "{at}");
            } else {
                assert!(label.contains("ChatAnswering"), "{at}");
            }
            // Space reads again, whatever the row's step was.
            assert!(!mine.iter().any(|l| names_the_key(l)), "{at}: {mine:#?}");
            assert_eq!(next, NEXT, "{at}");
            let s = text(&render(app, 160, 40));
            assert!(s.contains(PANES), "{at}\n{s}");
            assert!(view_words(&s).contains(NEXT), "{at}\n{s}");
            assert!(s.contains(" i what is this? "), "{at}\n{s}");
            assert_eq!(key(app, ' '), Command::Reload, "{at}: {}", said(app));
            assert_eq!(app.mode, Mode::Normal, "{at}");
            app.open_menu();
            let m = menu_of(app);
            assert_eq!(m.items[0].action, Action::Reread, "{at}");
            assert_eq!(
                m.reason.as_deref(),
                Some("the project cannot be read"),
                "{at}"
            );
            for i in &m.items {
                assert!(
                    !matches!(i.action, Action::RunPlan | Action::RecheckHere),
                    "{at}: {}",
                    i.label
                );
            }
            app.mode = Mode::Normal;
        }
        mistake.mend();
        lands(app);
    });
    println!("the kinds of row: {views:?}");
    for kind in [
        "Project", "Units", "Unit", "Crate", "Attempt", "Features", "Feature", "Speed", "Dir",
        "File", "Function",
    ] {
        assert!(views.contains(kind), "no {kind} in {views:?}");
    }
}

/// The menu's last item keeps its words and opens the card `i` opens: what
/// it says of the card is still so, the reason coming first.
#[test]
fn the_menus_item_and_i_open_the_one_card() {
    let mut app = app_of(ZOPFLI, "unread-menu-item");
    app.select(Selection::Unit("u-hash".into()));
    app.open_menu();
    let before = menu_of(&app).items.last().unwrap().clone();
    assert_eq!(before.label, "What is this?");
    app.mode = Mode::Normal;
    let _m = unread(&mut app);
    press(&mut app, KeyCode::Char('i'));
    let by_key = card(&app);
    assert_eq!(by_key.0, "u-hash");
    assert!(!part_of(&by_key.1).is_empty());
    press(&mut app, KeyCode::Esc);
    app.open_menu();
    assert_eq!(menu_of(&app).items.last().unwrap(), &before);
    // `i` on an item with no card of its own, and the item itself.
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(card(&app), by_key);
    press(&mut app, KeyCode::Esc);
    app.open_menu();
    press(&mut app, KeyCode::End);
    show("the menu", &text(&render(&mut app, 80, 30)));
    press(&mut app, KeyCode::Enter);
    assert_eq!(card(&app), by_key);
}

/// A good read, and everything is as if the project had never failed to be
/// read: beside a cockpit that never saw the mistake, each row draws the
/// same screen and has the same step and menu, and the start screen is the
/// same; the card is closed, its note and the alert gone.
#[test]
fn a_good_read_takes_all_of_it_away() {
    for plan in [false, true] {
        let mut app = app_of(ZOPFLI, &format!("unread-good-{plan}"));
        app.start.motion = false;
        let mut beside = crate::app::tests::app_of_path(&app.config.target);
        beside.start.motion = false;
        let mistake = if plan {
            Mistake::in_plan(&app)
        } else {
            Mistake::in_config(&app)
        };
        app.start_open(Instant::now());
        app.request_load(LoadWhy::Key);
        assert!(!app.load_now());
        assert!(app.start.note.is_some());
        press(&mut app, KeyCode::Char('i'));
        assert!(!part_of(&card(&app).1).is_empty());
        mistake.mend();
        lands(&mut app);
        assert_eq!(app.mode, Mode::Normal, "the card closed");
        assert_eq!(app.start.note, None);
        assert_eq!(app.notice, None);
        beside.start_open(Instant::now());
        assert_eq!(
            text(&render(&mut app, 80, 24)),
            text(&render(&mut beside, 80, 24))
        );
        app.start_close();
        beside.start_close();
        for sel in super::space::rows_of(&beside) {
            app.select(sel.clone());
            beside.select(sel.clone());
            assert_eq!(
                text(&render(&mut app, 100, 30)),
                text(&render(&mut beside, 100, 30)),
                "{sel:?}"
            );
            assert_eq!(app.pane_next(&sel), beside.pane_next(&sel), "{sel:?}");
            app.open_menu();
            beside.open_menu();
            assert_eq!(app.mode, beside.mode, "{sel:?}");
            app.mode = Mode::Normal;
            beside.mode = Mode::Normal;
        }
    }
}

// `g`, from where it is named.

/// `g` with a card open: the card closes, as any other key closes it, and
/// the read is made. With the project read, `g` only closes it.
#[test]
fn g_on_a_card_closes_it_and_reads_again() {
    let mut app = app_of(ZOPFLI, "unread-g-card");
    app.select(Selection::Unit("u-hash".into()));
    let diff = Mode::Diff {
        scroll: 0,
        lines: vec!["+a".into()],
        title: "t".into(),
    };
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::None);
    assert_eq!(app.mode, Mode::Normal);
    let _m = unread(&mut app);
    press(&mut app, KeyCode::Char('i'));
    let why = std::mem::replace(&mut app.mode, Mode::Normal);
    for open in [why, Mode::Help { scroll: 0 }, diff] {
        app.mode = open.clone();
        assert_eq!(
            press(&mut app, KeyCode::Char('g')),
            Command::Reload,
            "{open:?}"
        );
        assert_eq!(app.mode, Mode::Normal, "{open:?}");
    }
}

/// `g` on a card opened from a dialog: the card closes, the dialog is there
/// again as after any other key, and the read is made.
#[test]
fn g_on_a_dialogs_card_goes_back_to_it_and_reads_again() {
    let mut app = app_of(ZOPFLI, "unread-g-dialog");
    app.select(Selection::Project);
    let _m = unread(&mut app);
    app.open_menu();
    let items = menu_of(&app).items.iter();
    let scan = items.clone().find(|i| i.action == Action::Act(Act::Scan));
    let scan = scan.unwrap().clone();
    app.mode = Mode::Normal;
    app.choose(&scan);
    let title = |app: &App| match &app.mode {
        Mode::Dialog(c) => c.title.clone(),
        other => panic!("no dialog: {other:?} ({})", said(app)),
    };
    let dialog = title(&app);
    press(&mut app, KeyCode::Char('i'));
    // The act's card, not a row's: no part at its head.
    assert!(part_of(&card(&app).1).is_empty());
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    assert_eq!(title(&app), dialog);
    fails(&mut app, LoadWhy::Key);
    assert_eq!(title(&app), dialog, "it stays through the read");
}

/// `g` with the checks open, a piece's own: they close and the read is made.
#[test]
fn g_on_the_checks_closes_them_and_reads_again() {
    let mut app = crate::app::tests::app("unread-g-checks");
    app.select(Selection::Unit("u-lib".into()));
    let _m = unread(&mut app);
    press(&mut app, KeyCode::Char('v'));
    assert!(matches!(app.mode, Mode::Verdict { .. }), "{:?}", app.mode);
    assert_eq!(
        row_two_of(&mut app, 80, 120),
        "Cannot read the project: shown as last read. g reads again."
    );
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    assert_eq!(app.mode, Mode::Normal);
}

/// From the Details, whose line names both keys: `g` reads again and they
/// stay open; `i` opens the row's card, the reason first.
#[test]
fn i_and_g_work_from_the_details() {
    let mut app = app_of(ZOPFLI, "unread-details");
    app.select(Selection::Unit("u-hash".into()));
    let _m = unread(&mut app);
    app.mode = Mode::Details { scroll: 0 };
    assert_eq!(row_two(&mut app, 80), PANES);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    assert!(matches!(app.mode, Mode::Details { .. }), "{:?}", app.mode);
    press(&mut app, KeyCode::Char('i'));
    let (title, lines) = card(&app);
    assert_eq!(title, "u-hash");
    assert!(!part_of(&lines).is_empty());
}

// The start screen.

/// The start screen stays drawn as last read; where the action was, the
/// standing line with Space in place of `g`, the reason's one line under
/// it; `i` keeps its name there, the pieces, and its card has the reason
/// first and then the pieces; Space and `g` both read again and `i` opens the
/// card over it; after a `g` that failed again, it says so. True: Space
/// starts nothing here while the project cannot be read.
#[test]
fn the_start_screen_says_so_and_only_reads_again() {
    let tmp = TmpDir::new("unread-start");
    let mut app = live("unread-start", &tmp);
    let before = screen(&mut app, "before");
    assert!(
        before.contains("▶  press Space to go on with the run"),
        "{before}"
    );
    press(&mut app, KeyCode::Char('i'));
    let pieces = card(&app);
    assert_eq!(pieces.0, PIECES_TITLE);
    press(&mut app, KeyCode::Esc);
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    let s = screen(&mut app, "the start screen");
    let action = "▶  Cannot read the project: shown as last read. i says why, Space reads again.";
    assert!(s.contains(action), "{s}");
    assert!(
        s.contains("parse error in harness.toml: line "),
        "the reason: {s}"
    );
    assert!(s.contains("i  the pieces") && !s.contains("i  why"), "{s}");
    assert!(!s.contains("press Space"), "{s}");
    // The body is the last read's, without what a run does: Space starts none
    // now.
    let run = |l: &str| l.contains(RUN_ACCEPTS) || l.contains(RUN_STOPS_ON);
    assert_eq!(before.lines().filter(|l| run(l)).count(), 2, "{before}");
    assert!(!s.lines().any(run), "{s}");
    let body = |s: &str| {
        s.lines()
            .take_while(|l| !l.contains('▶'))
            .filter(|l| !l.is_empty() && !run(l))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(body(&s), body(&before));
    for k in [' ', 'g'] {
        assert_eq!(press(&mut app, KeyCode::Char(k)), Command::Reload, "{k:?}");
        assert!(app.start.up && app.plan_run.is_none());
        assert_eq!(app.mode, Mode::Normal);
    }
    fails(&mut app, LoadWhy::Key);
    let s = screen(&mut app, "read again");
    assert!(
        words(&s).contains(
            "Read again, and it still cannot be read: parse error in harness.toml: line "
        ),
        "{s}"
    );
    press(&mut app, KeyCode::Char('i'));
    let (title, lines) = card(&app);
    let part = part_of(&lines);
    assert_eq!(Some(part), app.unread_part().as_deref());
    assert_eq!((title, lines[part.len()..].to_vec()), pieces);
    screen(&mut app, "the start screen, i");
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    assert!(app.start.up && app.mode == Mode::Normal);
    // Narrower: a shorter action, whole.
    for (width, want) in [
        (
            70,
            "▶  Cannot read the project. i says why, Space reads again.",
        ),
        (50, "▶  Cannot read the project: Space reads again."),
    ] {
        render(&mut app, width, 30);
        let s = text(&render(&mut app, width, 30));
        assert!(s.contains(want), "{width}\n{s}");
    }
}

/// Before a program is cut into pieces the start screen names no `i`, though
/// the key opens the pieces' card, which says so. While the project cannot be
/// read the same card has the reason first, and the key is named "why". With
/// the project read again, as before. True: the plan, which cuts it, is gone.
#[test]
fn before_the_pieces_the_start_screens_card_has_the_reason_too() {
    let mut app = app_of(ZOPFLI, "unread-start-none");
    std::fs::remove_file(app.config.ledger().plan_path()).unwrap();
    lands(&mut app);
    assert!(app.snapshot.units.is_empty());
    let mut app = up(app);
    let s = screen(&mut app, "no pieces yet");
    assert!(!s.contains("i  "), "{s}");
    press(&mut app, KeyCode::Char('i'));
    let before = card(&app);
    let none = vec!["It is not cut into pieces yet.".to_string()];
    assert_eq!(before, (PIECES_TITLE.to_string(), none));
    press(&mut app, KeyCode::Esc);
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    let s = screen(&mut app, "no pieces yet, unread");
    assert!(s.contains("i  why"), "{s}");
    press(&mut app, KeyCode::Char('i'));
    let (title, lines) = card(&app);
    let part = part_of(&lines);
    assert_eq!(Some(part), app.unread_part().as_deref());
    assert_eq!((title, lines[part.len()..].to_vec()), before);
    screen(&mut app, "no pieces yet, i");
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.mode, Mode::Normal);
    let s = screen(&mut app, "no pieces yet, read again");
    assert!(!s.contains("i  why"), "{s}");
}

/// The start screen's "and N more: i shows them", in both its places, stays
/// true: `i` shows every piece the line counts, after the reason. The pieces
/// are failing as last read; nothing of them changed since.
#[test]
fn and_more_is_still_shown_by_i() {
    for (all, listed) in [(true, 6), (false, 3)] {
        let tmp = TmpDir::new("unread-more");
        let mut app = live(&format!("unread-more-{all}"), &tmp);
        let mut failing: Vec<String> = Vec::new();
        let ids: Vec<String> = app
            .snapshot
            .units
            .iter()
            .map(|u| u.unit.id.clone())
            .collect();
        for (info, id) in app.files.units.iter_mut().zip(ids) {
            if info.state == UnitState::NoTestProgram && (all || failing.len() < 5) {
                info.state = UnitState::Failing;
                failing.push(id);
            }
        }
        assert!(failing.len() >= 5, "{failing:?}");
        let _m = unread(&mut app);
        let s = screen(&mut app, "and more");
        let line = s.lines().find(|l| l.contains("more: i shows them"));
        let line = line.unwrap_or_else(|| panic!("no such line\n{s}"));
        let n: usize = line.split_whitespace().nth(1).unwrap().parse().unwrap();
        assert!(n >= failing.len() - listed, "{n} {failing:?}\n{s}");
        press(&mut app, KeyCode::Char('i'));
        let (title, lines) = card(&app);
        assert_eq!(title, PIECES_TITLE);
        let part = part_of(&lines).len();
        assert!(part > 0);
        for id in &failing {
            let want = format!("{id} — left as it is: the judge said no at its last check");
            assert!(lines[part..].contains(&want), "{want}\n{lines:#?}");
        }
    }
}

/// While something is going on the start screen (here the re-check of
/// pieces made elsewhere) there is no action to stand in: its body's first
/// row says it. On the tool's screen the standing line goes before the
/// re-check's own line, and says too that the re-check waits. True: the read
/// failed, and no command runs: it does nothing until a read succeeds.
#[test]
fn while_something_is_going_the_start_screen_and_the_tool_say_so_too() {
    let (mut app, ids) = made_elsewhere("unread-going", 3);
    let pieces = ids.iter().map(|i| (i.clone(), "d".into())).collect();
    app.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
    assert!(row_two(&mut app, 80).starts_with("Re-checking: piece 1 of 3"));
    let mut app = up(app);
    let mistake = unread(&mut app);
    let s = screen(&mut app, "the re-check going");
    assert!(
        words(&s)
            .contains("Project ⚠ cannot be read: shown as last read. i says why, g reads again."),
        "{s}"
    );
    let now = format!(
        "Now piece 1 of 3: {} waits until the project can be read",
        ids[0]
    );
    assert!(words(&s).contains(&now), "{s}");
    assert!(!s.contains('▶'), "{s}");
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    // Space starts nothing: it says that the re-check waits.
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::None);
    assert!(words(&screen(&mut app, "Space"))
        .contains("It waits until the project can be read: Esc stops it, d shows every step"));
    app.start_close();
    app.notice = None;
    assert_eq!(
        row_two(&mut app, 80),
        "Cannot read the project. i says why, g reads again. The re-check waits."
    );
    mistake.mend();
    lands(&mut app);
    assert!(row_two(&mut app, 80).starts_with("Re-checking: piece 1 of 3"));
}

/// The same with the run of the plan going: its start screen says it in
/// its first row, above what the run does now.
#[test]
fn while_the_plan_runs_the_start_screen_says_so_too() {
    let tmp = TmpDir::new("unread-going-run");
    let mut app = live("unread-going-run", &tmp);
    press(&mut app, KeyCode::Char(' '));
    if matches!(app.mode, Mode::Dialog(_)) {
        arm(&mut app);
        press(&mut app, KeyCode::Char('y'));
    }
    assert!(app.plan_run.is_some(), "{:?} {}", app.mode, said(&app));
    let _m = unread(&mut app);
    let s = screen(&mut app, "the plan run going");
    assert!(
        words(&s)
            .contains("Project ⚠ cannot be read: shown as last read. i says why, g reads again."),
        "{s}"
    );
    assert!(!s.contains('▶'), "{s}");
}

// The chat.

/// A request of the chat's that was waiting when the read failed waits on:
/// its line goes before the standing line (it waits for the person's key),
/// it can be answered (here declined), and then the standing line shows. A
/// new request is refused meanwhile, the file named from the project.
#[test]
fn a_request_of_the_chat_already_waiting_goes_first_and_can_be_answered() {
    let tmp = TmpDir::new("unread-request");
    let mut app = live_app("unread-request", &tmp);
    app.focus = Focus::Files;
    ask(
        &mut app,
        "r1",
        "harness_gen_driver",
        json!({"unit": "u-hash"}),
    );
    let _m = unread(&mut app);
    assert!(app.asks.shown().is_some(), "it still waits");
    let row = row_two(&mut app, 80);
    show("the chat's request", &row);
    assert!(
        row.starts_with("The chat asks: Make u-hash's test"),
        "{row}"
    );
    // In the chat its own line shows there, and the standing line here.
    app.focus = Focus::Chat;
    let s = text(&render(&mut app, 120, 30));
    show("in the chat", &s);
    assert!(s.contains("Make u-hash's test program"), "{s}");
    assert!(
        s.contains("Cannot read the project: shown as last read. Tab to the list, then i or g."),
        "{s}"
    );
    if let Some(r) = app.asks.requests.front_mut() {
        r.shown_at = Some(Instant::now() - Duration::from_secs(60));
    }
    press(&mut app, KeyCode::Esc);
    assert!(app.asks.shown().is_none(), "{}", said(&app));
    assert!(transcript(&mut app).contains("✗ declined"));
    app.focus = Focus::Files;
    app.notice = None;
    assert_eq!(row_two(&mut app, 80), PANES);
    ask(
        &mut app,
        "r2",
        "harness_gen_driver",
        json!({"unit": "u-hash"}),
    );
    assert!(app.asks.shown().is_none());
    let t = transcript(&mut app);
    assert!(
        t.contains("could not be re-read (parse error in harness.toml: line "),
        "{t}"
    );
}

/// The same request, Enter pressed on it instead of Esc: what the review
/// would show goes by the plan, which cannot be read, so the request is kept
/// and the person told why, with the way out; the chat is told nothing, and
/// none of the pane's lines says that Enter reviews it. Read again, Enter
/// opens the review.
#[test]
fn a_waiting_request_is_kept_when_it_cannot_be_reviewed() {
    for plan in [true, false] {
        let tmp = TmpDir::new("unread-request-run");
        let mut app = live_app(&format!("unread-request-run-{plan}"), &tmp);
        ask(
            &mut app,
            "r1",
            "harness_gen_driver",
            json!({"unit": "u-hash"}),
        );
        let mistake = if plan {
            Mistake::in_plan(&app)
        } else {
            Mistake::in_config(&app)
        };
        fails(&mut app, LoadWhy::Tick);
        app.focus = Focus::Chat;
        app.asks.requests.front_mut().unwrap().shown_at =
            Some(Instant::now() - Duration::from_secs(60));
        let before = transcript(&mut app);
        assert_eq!(press(&mut app, KeyCode::Enter), Command::None);
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.asks.shown().is_some(), "it is kept");
        assert_eq!(transcript(&mut app), before, "nothing is refused");
        assert_eq!(
            said(&app),
            "The request waits: the project cannot be read. Tab to the list, then i or g."
        );
        app.notice = None;
        let s = text(&render(&mut app, 120, 30));
        show("the request kept", &s);
        assert!(s.contains("[Review — later]"), "{s}");
        assert!(s.contains("the request waits — or type"), "{s}");
        assert!(
            !s.contains("Enter reviews") && !s.contains("[Review Enter]"),
            "{s}"
        );
        assert!(!s.contains("Enter review"), "the keys' row: {s}");
        mistake.mend();
        lands(&mut app);
        app.asks.requests.front_mut().unwrap().shown_at =
            Some(Instant::now() - Duration::from_secs(60));
        let s = text(&render(&mut app, 120, 30));
        assert!(s.contains("Enter reviews the request — or type"), "{s}");
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Dialog(_)), "{}", said(&app));
    }
}

/// Its review already open when the read failed, and then Run: nothing is
/// started, whichever file cannot be read, and the request is kept on its
/// line. Read again, its review and Run start it. True: the command was not
/// spawned, and what the dialog showed was of the read before.
#[test]
fn a_waiting_requests_open_review_starts_nothing_meanwhile() {
    for plan in [true, false] {
        let tmp = TmpDir::new("unread-request-open");
        let mut app = live_app(&format!("unread-request-open-{plan}"), &tmp);
        ask(
            &mut app,
            "r1",
            "harness_gen_driver",
            json!({"unit": "u-hash"}),
        );
        app.focus = Focus::Chat;
        app.asks.requests.front_mut().unwrap().shown_at =
            Some(Instant::now() - Duration::from_secs(60));
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Dialog(_)), "{}", said(&app));
        let mistake = if plan {
            Mistake::in_plan(&app)
        } else {
            Mistake::in_config(&app)
        };
        fails(&mut app, LoadWhy::Tick);
        let run = |app: &mut App| {
            arm(app);
            press(app, KeyCode::Right);
            press(app, KeyCode::Enter)
        };
        assert_eq!(run(&mut app), Command::None);
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(
            said(&app),
            "Nothing was started: the project cannot be read. Tab to the list, then i or g."
        );
        assert!(app.asks.shown().is_some(), "it is kept");
        assert!(!transcript(&mut app).contains("refused"));
        mistake.mend();
        lands(&mut app);
        app.asks.requests.front_mut().unwrap().shown_at =
            Some(Instant::now() - Duration::from_secs(60));
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Dialog(_)), "{}", said(&app));
        let done = run(&mut app);
        assert!(matches!(done, Command::Spawn(_)), "{done:?} {}", said(&app));
    }
}

/// What a message to the chat carries: no state of a piece and no outcome
/// of a try (they are of the read before), that the project cannot be read,
/// and the reason's line; with the project read, the state again.
#[test]
fn the_chats_context_gives_no_state_and_says_why() {
    let mut app = crate::app::tests::app("unread-context");
    let of = |app: &mut App, sel: Selection| {
        app.select(sel);
        app.context_block()
    };
    let unit = Selection::Unit("u-lib".into());
    let tried = Selection::Attempt("u-lib".into(), PROVENANCE.into());
    let read = [of(&mut app, unit.clone()), of(&mut app, tried.clone())];
    assert!(read[0].contains("the piece u-lib ("), "{read:?}");
    assert!(read[1].contains(&format!("the try {PROVENANCE} (green)")));
    let mistake = unread(&mut app);
    let why = app.unread_line().unwrap();
    assert!(why.starts_with("parse error in harness.toml: line "));
    let end = format!("The project cannot be read now ({why}), so no state is given.");
    assert_eq!(
        of(&mut app, unit.clone()),
        format!("[cockpit context] About: the piece u-lib. {end}")
    );
    assert_eq!(
        of(&mut app, tried.clone()),
        format!("[cockpit context] About: the try {PROVENANCE} of the piece u-lib. {end}")
    );
    mistake.mend();
    lands(&mut app);
    assert_eq!([of(&mut app, unit), of(&mut app, tried)], read);
}

// The last run's report.

/// A run's record: `ids` with the outcome of each.
pub(super) fn record(pieces: &[(&str, Outcome, Option<&str>)]) -> Record {
    Record {
        schema: plan_report::SCHEMA.into(),
        version: plan_report::VERSION,
        tool: None,
        started: "2026-09-21T09:47:10.000Z".into(),
        accepting: true,
        pieces: pieces
            .iter()
            .map(|(id, outcome, reason)| Piece {
                id: (*id).into(),
                outcome: *outcome,
                reason: reason.map(str::to_string),
                secs: Some(60.0),
                usd: None,
                not_known: false,
            })
            .collect(),
        ended: Some(Ended {
            at: "2026-09-21T10:53:40.000Z".into(),
            stopped: false,
            words: "The plan run is done.".into(),
            end: Vec::new(),
        }),
    }
}

/// The report open when the read fails is drawn again at once, and again
/// when one lands: the standing line at its head, a piece's Next line the
/// one step, no line that offers a new run; its rows, "What needs you" and
/// the rest as before. `g` keeps it open and reads. Then as it was.
#[test]
fn the_open_report_is_drawn_again_when_a_read_fails_or_lands() {
    let tmp = TmpDir::new("unread-report");
    let mut app = live_app("unread-report", &tmp);
    app.focus = Focus::Files;
    app.plan_report = Some(record(&[
        ("u-cache", Outcome::Accepted, None),
        (
            "u-hash",
            Outcome::NotMoved,
            Some("its Rust did not pass the checks"),
        ),
    ]));
    app.open_plan_report();
    let (title, before) = card(&app);
    assert_eq!(title, plan_report::TITLE);
    let new_run = "Space on the tool row starts a new run over what is left.";
    assert!(before.iter().any(|l| l.contains(new_run)), "{before:#?}");
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    let (title, lines) = card(&app);
    assert_eq!(title, plan_report::TITLE, "it stays open");
    // True: it was read before the mistake, and `g` works on this card.
    assert_eq!(
        lines[0],
        "Cannot read the project: shown as last read. g reads again."
    );
    let nexts = |lines: &[String]| -> Vec<String> {
        let next = lines.iter().map(|l| l.trim_start());
        next.filter(|l| l.starts_with("Next: "))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(nexts(&before).len(), 1);
    assert_eq!(nexts(&lines).len(), 1, "{lines:#?}");
    assert!(
        nexts(&lines)[0].starts_with("Next: Read the project again"),
        "{lines:#?}"
    );
    assert!(!lines.iter().any(|l| l.contains("new run")), "{lines:#?}");
    // Every other line stands.
    for l in before
        .iter()
        .filter(|l| !l.contains("Next: ") && !l.contains(new_run))
    {
        assert!(lines.contains(l), "{l:?} went: {lines:#?}");
    }
    let s = text(&render(&mut app, 80, 30));
    show("the report", &s);
    assert!(
        s.contains("│Cannot read the project: shown as last read. g reads again."),
        "{s}"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Command::Reload);
    fails(&mut app, LoadWhy::Key);
    assert!(matches!(&app.mode, Mode::Explain { scroll: 1, .. }));
    mistake.mend();
    lands(&mut app);
    assert_eq!(card(&app), (plan_report::TITLE.to_string(), before));
}

/// A run that left nothing to do: while the project cannot be read the
/// report does not say "Nothing needs you", since the file does.
#[test]
fn a_report_with_nothing_left_says_the_file_needs_the_person() {
    let mut app = app_of(ZOPFLI, "unread-report-nothing");
    app.plan_report = Some(record(&[("u001-katajainen", Outcome::Accepted, None)]));
    let needs = |app: &App| {
        let lines = card(app).1;
        let at = lines.iter().position(|l| l == "What needs you").unwrap();
        lines[at + 1].clone()
    };
    app.open_plan_report();
    assert!(needs(&app).starts_with("  Nothing needs you: "));
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(
        needs(&app),
        "  The project cannot be read: put that right, then press g."
    );
    show("nothing left", &text(&render(&mut app, 80, 24)));
    // Opened now, the same.
    press(&mut app, KeyCode::Esc);
    app.open_plan_report();
    assert!(needs(&app).starts_with("  The project cannot be read"));
    mistake.mend();
    lands(&mut app);
    assert!(needs(&app).starts_with("  Nothing needs you: "));
}

// A tool of a project, and the Project view.

/// t-unlzg, a tool of a mapped project, opened from the Project view.
fn tool(tag: &str) -> (TmpDir, PathBuf, App) {
    let (tmp, root) = project(tag);
    accepted(&root);
    let mut app = cockpit(&root);
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    app.notice = None;
    (tmp, root, app)
}

/// The row "Back to the project view" has the one step too, and Space does
/// it there; Enter still goes back. Leaving clears the reason: the Project
/// view reads only its map, so nothing on it says that a project cannot be
/// read; it shows the tool as its map and folder have it. The tool cannot
/// be opened again until the file is put right, and it says so.
#[test]
fn back_to_the_project_view_and_its_own_screen() {
    let (_tmp, root, mut app) = tool("unread-back");
    let mistake = unread(&mut app);
    app.select(Selection::ProjectHome);
    let next = app.pane_next(&Selection::ProjectHome).unwrap();
    assert_eq!(next.action, Some(Action::Reread));
    let s = text(&render(&mut app, 80, 24));
    show("the row back", &s);
    assert!(view_words(&s).contains(NEXT), "{s}");
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::Reload);
    assert!(!app.in_project_view());
    press(&mut app, KeyCode::Enter);
    assert!(app.in_project_view(), "{:?}", app.mode);
    assert_eq!(app.unread(), None);
    let s = text(&render(&mut app, 80, 24));
    show("the Project view", &s);
    assert!(
        !s.contains("Cannot read") && !s.contains("cannot be read"),
        "{s}"
    );
    assert!(s.contains("t-unlzg"), "{s}");
    assert_ne!(
        app.pane_next(&app.selection).and_then(|n| n.action),
        Some(Action::Reread)
    );
    // Opening it: refused in words, the Project view stays.
    let why = crate::load::read_tool(&root, Some(ID)).err().unwrap();
    app.tool_not_opened(ID, &why);
    let row = row_two(&mut app, 80);
    show("not opened", &row);
    assert!(
        row.starts_with("Open tool t-unlzg: parse error in migration/tools/t-unlzg/harness.toml:"),
        "{row}"
    );
    assert!(app.in_project_view());
    mistake.mend();
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    assert_eq!(app.unread(), None);
}
