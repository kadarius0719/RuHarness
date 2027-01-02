//! How is <program> run?: after an accept that left the whole-program
//! check off, the Next step asks for the flags the program takes before
//! its input file, in a small dialog of one typed line, and Enter accepts
//! it again with them (the cJSON run, 2026-12-14). The accept's ending
//! words say what its trial found. Each state drawn at 80 columns. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::project::{cockpit, project};
use super::*;
use crate::app::tests::{strs, HARNESS};
use crate::app::typed_ask::Asked;
use crate::app::{Act, Pending};
use crate::menu::Action;
use crate::project::tests::{map_text, write_map};
use crate::spawn::ChildMsg;
use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::time::{Duration, Instant};

const ID: &str = "t-unlzg";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// Words no drawing of the dialog may hold: a command, a file of ours.
fn plain_words(screen: &str) {
    for w in [
        "harness project",
        "harness.toml",
        "migration/",
        "--run-with",
        "oracle",
    ] {
        assert!(!screen.contains(w), "{w}:\n{screen}");
    }
}

/// A key pressed once the dialog's quiet time is over.
fn later(app: &mut App, code: KeyCode) -> Command {
    app.on_key(
        KeyEvent::from(code),
        Instant::now() + crate::dialog::ARM_QUIET + Duration::from_millis(10),
    )
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        later(app, KeyCode::Char(c));
    }
}

fn dialog(app: &App) -> &crate::app::typed_ask::Typed {
    match &app.mode {
        Mode::Typed(t) => t,
        other => panic!("no typed dialog: {other:?} (notice {:?})", app.notice),
    }
}

/// The dialog's box at 80 columns, cut to its frame.
fn drawn(app: &mut App) -> String {
    let screen = text(&render(app, 80, 24));
    let lines: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let top = lines
        .iter()
        .position(|l| l.iter().collect::<String>().contains("How is t-unlzg run?"))
        .unwrap_or_else(|| panic!("no title:\n{screen}"));
    let left = lines[top].iter().position(|c| *c == '┌').unwrap();
    let right = lines[top].iter().rposition(|c| *c == '┐').unwrap();
    let bottom = lines[top..]
        .iter()
        .position(|l| l.get(left) == Some(&'└'))
        .unwrap_or_else(|| panic!("no bottom:\n{screen}"))
        + top;
    lines[top..=bottom]
        .iter()
        .map(|l| l[left..=right].iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn words(box80: &str) -> String {
    box80
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// t-unlzg accepted under the run name `unlzg2`, keeping src/mini.c of
/// its held set, with its whole-program check `whole` (none: off).
fn accepted(root: &Path, whole: &str) {
    write_map(root, &map_text("stated", false));
    for f in ["tools/unlzg.c", "src/mini.c"] {
        std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
        std::fs::write(root.join(f), "int x;\n").unwrap();
    }
    let dir = harness_core::config::tool_dir(root, ID);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("harness.toml"),
        format!(
            "schema_version = 2\n[target]\nname = \"unlzg2\"\nfiles = [\n\
             {{ path = \"tools/unlzg.c\", include_dirs = [] }},\n\
             {{ path = \"src/mini.c\", include_dirs = [] }},\n]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [] }}\n\
             picks = [{{ definers = [\"src/decode.c\", \"src/mini.c\"], keep = \"src/mini.c\", \
             by = \"person\" }}]\n{whole}"
        ),
    )
    .unwrap();
}

/// The accept the cockpit ran, ended as `harness --json project accept`
/// ends it: its trial's event, its trial line and its closing line as
/// messages, then exit 0.
fn accept_ran(app: &mut App, argv: &[&str], trial: &str) {
    let p = Pending {
        act: Act::ProjectAccept,
        argv: argv.iter().map(OsString::from).collect(),
        label: format!("Accept {ID}"),
        unit: Some(ID.into()),
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
        stdin: None,
    };
    // Spawned with the events stream on; shown and offered again without.
    assert_eq!(
        crate::app::spawn_argv(&p)[..2],
        [OsString::from(HARNESS), OsString::from("--json")]
    );
    app.on_spawned(&p);
    for line in [
        r#"{"k":"header","schema":"ruharness-events","schema_version":1}"#.to_string(),
        trial.to_string(),
        r#"{"k":"message","text":"project accept t-unlzg: the trial line, in words"}"#.into(),
        r#"{"k":"message","text":"project accept: wrote the tool's build configuration"}"#.into(),
        r#"{"k":"result","exit":0}"#.into(),
    ] {
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(&line)));
    }
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
    app.load_now();
    // The events are read, never shown: the messages are the lines.
    let lines: Vec<&str> = app
        .run
        .as_ref()
        .unwrap()
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(
        lines,
        [
            "project accept t-unlzg: the trial line, in words",
            "project accept: wrote the tool's build configuration"
        ]
    );
}

/// A `whole-program-trial` event of t-unlzg: by `by`, with `flags`, three
/// runs that each ended `ended`, printed `bytes` and said `said`.
fn trial(by: &str, flags: &str, ended: &str, bytes: u64, said: &str, on: bool) -> String {
    let said = if said.is_empty() {
        String::new()
    } else {
        format!(r#","stderr_first_line":"{said}""#)
    };
    let run = |sample: &str| {
        format!(r#"{{"sample":"{sample}","ended":"{ended}","stdout_bytes":{bytes}{said}}}"#)
    };
    format!(
        r#"{{"k":"whole-program-trial","id":"t-unlzg","flags":[{flags}],"by":"{by}","tried":true,"runs":[{},{},{}],"on":{on},"changed":true}}"#,
        run("empty"),
        run("text"),
        run("binary")
    )
}

/// Right after an accept that left the check off: its ending words say
/// what the trial found, with no command; the Next step is the run
/// dialog, which shows the trial's evidence. Typed flags: Enter accepts it
/// again exactly as before, with `--run-with=<flags>` added.
#[test]
fn after_an_accept_with_the_check_off_the_next_step_asks_how_it_is_run() {
    let (_tmp, root) = project("rd-session");
    accepted(&root, "");
    let mut app = cockpit(&root);
    let target = root.to_str().unwrap().to_string();
    let first = [
        HARNESS, "project", "accept", ID, "--target", &target, "--keep", "d1=d1.2",
    ];
    accept_ran(&mut app, &first, &trial("accept", "", "well", 0, "", false));
    let last = app.last.clone().unwrap_or_default();
    assert!(last.starts_with("Accept t-unlzg — done ("), "{last}");
    assert!(
        last.ends_with(
            "): its whole-program check is off: it printed nothing on the samples; c for details"
        ),
        "{last}"
    );
    let next = app.project_next().unwrap();
    assert_eq!(next.text, "Say how t-unlzg is run");
    assert_eq!(next.action, Some(Action::RunWith(ID.into())));
    let screen = text(&render(&mut app, 120, 34));
    assert!(
        screen.contains("Next: Say how t-unlzg is run — press Space"),
        "{screen}"
    );
    // Its row's menu leads with it, saying why.
    code(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    assert_eq!(m.items[0].label, "Say how t-unlzg is run…");
    assert_eq!(m.items[1].label, "Open tool t-unlzg");
    assert_eq!(m.reason.as_deref(), Some("its whole-program check is off"));
    code(&mut app, KeyCode::Esc);
    app.space();
    assert_eq!(dialog(&app).asked, Asked::RunWith(ID.into()));
    let box80 = drawn(&mut app);
    show(
        "the run dialog after an accept, empty, at 80 columns",
        &box80,
    );
    plain_words(&box80);
    let flat = words(&box80);
    for want in [
        "Tried on the sample files with no flags, the program ended well each time but printed \
         nothing on any sample (the check compares what the program prints), so its \
         whole-program check is off.",
        "Type the flags it takes before its input file, such as -c or -c -9. Leave this empty \
         if it takes only the input file. This check reads what the program prints: one that \
         writes a file beside its input needs the flag that prints instead.",
        "Flags: ▏",
        "Enter accepts it again with these flags",
        "Enter try it · Esc not now",
    ] {
        assert!(flat.contains(want), "{want}:\n{box80}");
    }
    typed(&mut app, "-d");
    let box80 = drawn(&mut app);
    show("the run dialog, with flags typed, at 80 columns", &box80);
    assert!(box80.contains("Flags: -d▏"), "{box80}");
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no spawn: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(p.act, Act::ProjectAccept);
    // Made anew from the configuration: the file chosen by its path, never by
    // the number that accept gave it.
    let want = [
        HARNESS,
        "project",
        "accept",
        ID,
        "--target",
        &target,
        "--keep",
        "d1=src/mini.c",
        "--run-name",
        "unlzg2",
        "--run-with=-d",
    ];
    assert_eq!(strs(&p.argv), want);
}

/// A program that printed the same for every file: with no flags its check
/// stays off, and the ending words and the dialog say why; with the person's
/// flags the check is on, the ending words say it once, the step moves on and
/// the dialog opened again says only how the program is run.
#[test]
fn the_same_output_for_every_file_is_said_and_stops_nothing() {
    let same = |e: String| e.replace(r#""tried":true"#, r#""tried":true,"same_output":true"#);
    let (_tmp, root) = project("rd-same");
    accepted(&root, "");
    let mut app = cockpit(&root);
    let target = root.to_str().unwrap().to_string();
    let mut argv = vec![HARNESS, "project", "accept", ID, "--target", &target];
    let event = same(trial("accept", "", "well", 32, "", false));
    accept_ran(&mut app, &argv, &event);
    let last = app.last.clone().unwrap_or_default();
    let ending = "): its whole-program check is off: it printed the same for each sample; c for \
                  details";
    assert!(last.ends_with(ending), "{last}");
    app.space();
    let box80 = drawn(&mut app);
    show(
        "the run dialog after the same output, at 80 columns",
        &box80,
    );
    plain_words(&box80);
    let line = "Tried on the sample files with no flags, the program printed the same for each of \
                the three different files: this does not show that it reads its input (it may \
                have printed its help), so its whole-program check is off.";
    assert!(words(&box80).contains(line), "{box80}");
    app.mode = Mode::Normal;

    accepted(&root, "[oracle.whole_program]\nargs = [\"-h\"]\n");
    argv.push("--run-with=-h");
    let event = same(trial("person", r#""-h""#, "well", 32, "", true));
    accept_ran(&mut app, &argv, &event);
    let last = app.last.clone().unwrap_or_default();
    let ending = "): its whole-program check is on, the program run with -h before its input \
                  file; it printed the same for each sample; c for details";
    assert!(last.ends_with(ending), "{last}");
    assert_eq!(app.project_next().unwrap().text, "Open tool t-unlzg");
    app.choose(&crate::menu::item("", Action::RunWith(ID.into()), None));
    let box80 = drawn(&mut app);
    assert!(
        words(&box80)
            .contains("Its whole-program check is on: it is run with -h before its input file."),
        "{box80}"
    );
    assert!(!box80.contains("the same"), "{box80}");
}

/// Flags the person typed that give the check nothing to compare (the
/// liblzg walk, 2026-12-15: `--bogus`, or an empty line): the ending words
/// lead with that, the Next step is still the run dialog, and the dialog
/// reopened says the same, its line holding the flags as they are.
#[test]
fn flags_that_compare_nothing_are_said_so_and_the_step_stays() {
    for (ended, said, ending, line) in [
        (
            "well",
            "",
            "nothing to compare yet: run this way the program printed \
             nothing on the samples",
            "Its whole-program check is on as you said, but it compares nothing yet: run with \
             --bogus, the program ended well each time but printed nothing on any sample.",
        ),
        (
            "error",
            "unlzg: unknown option --bogus",
            "every check will fail: run this way the program ended with an error \
             on the samples (it said: \"unlzg: unknown option --bogus\")",
            "Its whole-program check is on as you said, but every check of it will fail: run \
             with --bogus, the program ended with an error on the samples (it said: \"unlzg: \
             unknown option --bogus\").",
        ),
    ] {
        let (_tmp, root) = project(&format!("rd-vain-{ended}"));
        accepted(&root, "[oracle.whole_program]\nargs = [\"--bogus\"]\n");
        let mut app = cockpit(&root);
        let target = root.to_str().unwrap().to_string();
        let argv = [
            HARNESS,
            "project",
            "accept",
            ID,
            "--target",
            &target,
            "--run-with=--bogus",
        ];
        let event = trial("person", r#""--bogus""#, ended, 0, said, true);
        accept_ran(&mut app, &argv, &event);
        let last = app.last.clone().unwrap_or_default();
        assert!(
            last.ends_with(&format!("): {ending}; c for details")),
            "{last}"
        );
        let next = app.project_next().unwrap();
        assert_eq!(next.text, "Say how t-unlzg is run");
        assert_eq!(
            next.reason.as_deref(),
            Some("its whole-program check compares nothing yet")
        );
        let screen = text(&render(&mut app, 80, 24));
        show(
            &format!("the project view after --bogus ({ended}), at 80 columns"),
            &screen,
        );
        app.space();
        assert_eq!(dialog(&app).input, "--bogus");
        let box80 = drawn(&mut app);
        show(
            &format!("the run dialog reopened after --bogus ({ended}), at 80 columns"),
            &box80,
        );
        plain_words(&box80);
        let flat = words(&box80);
        assert!(flat.contains(line), "{line}:\n{box80}");
        assert!(box80.contains("Flags: --bogus▏"), "{box80}");
    }
}

/// After a restart (no trial seen this session): the dialog says the check
/// is off in a plain line; the accept again keeps the person's pick and
/// run name from the tool's configuration. A word that is not a flag is
/// refused in the dialog, the line kept; an empty line is "the input file
/// alone".
#[test]
fn after_a_restart_the_accept_again_keeps_the_picks_and_the_run_name() {
    let (_tmp, root) = project("rd-restart");
    accepted(&root, "");
    let mut app = cockpit(&root);
    // Its row's menu: the dialog is there whenever the tool is read.
    app.select(Selection::Program(ID.into()));
    code(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    let it = m
        .items
        .iter()
        .find(|i| i.action == Action::RunWith(ID.into()))
        .cloned()
        .unwrap_or_else(|| panic!("no run item: {:?}", m.items));
    app.choose(&it);
    let box80 = drawn(&mut app);
    show(
        "the run dialog after a restart, empty, at 80 columns",
        &box80,
    );
    plain_words(&box80);
    assert!(
        words(&box80)
            .contains("Its whole-program check is off until you say how the program is run."),
        "{box80}"
    );
    typed(&mut app, "-c input.txt");
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let t = dialog(&app);
    assert_eq!(t.input, "-c input.txt");
    assert!(
        t.problem
            .as_deref()
            .is_some_and(|p| p.starts_with("`input.txt` is not a flag")),
        "{:?}",
        t.problem
    );
    let box80 = drawn(&mut app);
    show("the run dialog, after a refusal, at 80 columns", &box80);
    plain_words(&box80);
    assert!(
        box80.contains("Not run: `input.txt` is not a flag"),
        "{box80}"
    );
    for _ in 0.."-c input.txt".len() {
        later(&mut app, KeyCode::Backspace);
    }
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no spawn: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(
        strs(&p.argv),
        [
            HARNESS,
            "project",
            "accept",
            ID,
            "--target",
            root.to_str().unwrap(),
            "--keep",
            "d1=src/mini.c",
            "--run-name",
            "unlzg2",
            "--run-with=",
        ]
    );
}

/// The program's menu offers the dialog at any time, the check on or off;
/// with it on, the dialog says how it is run, and the Next step is the
/// tool again.
#[test]
fn the_programs_menu_offers_it_and_says_how_it_runs_now() {
    let (_tmp, root) = project("rd-menu");
    accepted(&root, "[oracle.whole_program]\nargs = [\"-d\"]\n");
    let mut app = cockpit(&root);
    app.project.as_mut().unwrap().just_accepted = Some(ID.into());
    assert_eq!(app.project_next().unwrap().text, "Open tool t-unlzg");
    app.select(Selection::Program(ID.into()));
    code(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    let it = m
        .items
        .iter()
        .find(|i| i.action == Action::RunWith(ID.into()))
        .unwrap_or_else(|| panic!("no run item: {:?}", m.items));
    assert_eq!(it.label, "Say how t-unlzg is run…");
    let it = it.clone();
    app.choose(&it);
    let box80 = drawn(&mut app);
    show("the run dialog with the check on, at 80 columns", &box80);
    assert!(
        words(&box80)
            .contains("Its whole-program check is on: it is run with -d before its input file."),
        "{box80}"
    );
    // It opens with the flags it runs with now, to change or keep.
    assert_eq!(dialog(&app).input, "-d");
    assert!(box80.contains("Flags: -d▏"), "{box80}");
}

/// On the tool's screen, the CLI's way out (a command) is said as the
/// run dialog's name.
#[test]
fn a_check_not_run_names_the_dialog_not_the_command() {
    let why = crate::narrate::not_run_why(
        "whole-program",
        true,
        harness_oracle::WHOLE_PROGRAM_NOT_CONFIGURED,
        Some(ID),
    )
    .unwrap();
    assert_eq!(
        why,
        "not configured for this target (turn it on: Say how t-unlzg is run)"
    );
    assert_eq!(
        crate::model::judge_off_line_mapped(ID, true),
        "It cannot move yet: its judge, the whole-program check, is not set up for this \
         program. Say how t-unlzg is run: press Space (it is also in this piece's menu)."
    );
}
