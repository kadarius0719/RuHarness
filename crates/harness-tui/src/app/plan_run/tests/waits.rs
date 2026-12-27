//! A run of the plan while the project cannot be read (`harness.toml` saved
//! with a mistake, a damaged plan): it waits. It decides nothing by the
//! project as last read, starts and sends nothing, and writes nothing; what
//! comes meanwhile is kept as it came; with the first read that succeeds it
//! goes on by the project as it then is. Only the person's stop ends it
//! before that, and then it says what its own command said, and no more.

use super::*;
use crate::view::tests::unread::{fails, lands, Mistake};

mod orders;
mod says;

/// What the run's own line says while it waits.
const WAITS: &str = "The plan run waits until the project can be read · Esc stops it";

/// A place in a run at which a read of the project fails.
struct Place {
    name: &'static str,
    /// The run up to there, every read good.
    to: fn(&mut App, &Path),
    /// The command in hand ends: the read after it is the one that fails.
    /// `None`: a read by itself fails.
    ends: Option<fn(&mut App, &Path)>,
    /// What comes after that read.
    comes: fn(&mut App, &Path),
    /// What the next good read finds, where the copy's files do not hold it.
    then: fn(&mut App),
    /// The requests of the chat's that came to nothing yet and are answered
    /// once the run goes on, each with a word of its answer.
    told: &'static [(&'static str, &'static str)],
    /// The command ended with neither its yes nor its no: once the run goes
    /// on, its sentence adds that the project could not be read then.
    neither: bool,
    /// What the run says when the person stops it with Esc while it waits,
    /// between "you pressed Esc. " and "The project could not be read then".
    stop: &'static str,
    /// What came of it is not known then.
    unknown: Option<&'static str>,
}

const NOTHING: Place = Place {
    name: "",
    to: |_, _| {},
    ends: None,
    comes: |_, _| {},
    then: |_| {},
    told: &[],
    neither: false,
    // Nothing decided yet: true of every place before a piece is green.
    stop: "No piece was accepted. ",
    unknown: Some("u-cache"),
};

/// The command in hand says its end, its yes (0) or its no (10), and ends; the
/// read after it is asked for, not made.
fn says_and_exits(a: &mut App, code: i32) {
    event(a, &format!(r#"{{"k":"result","exit":{code}}}"#));
    exits(a, code);
}

/// The command in hand ends by itself with `code`; the read after it is asked
/// for, not made.
fn exits(a: &mut App, code: i32) {
    let _ = a.on_child_exit(ExitStatus::from_raw(code << 8));
}

fn message(a: &mut App) {
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
}

/// u-cache's test program is being made.
fn at_the_test_program(a: &mut App, _log: &Path) {
    message(a);
    ask(a, "r1", "harness_gen_driver", "u-cache");
    assert_eq!(spawned(a).act, Act::GenDriver);
}

/// It is made.
fn test_program_made(a: &mut App, _log: &Path) {
    attempt_event(a, "u-cache", "d-0123456789ab", "green");
    crate::app::asks::tests::test_program_files(a, "u-cache");
    exits(a, 0);
}

/// u-cache's Rust is being made.
fn at_the_rust(a: &mut App, log: &Path) {
    message(a);
    test_program_step(a, log, "r1", "u-cache", "green");
    ask(a, "r2", "harness_migrate", "u-cache");
    assert_eq!(spawned(a).act, Act::Migrate);
}

/// What a command writes that read the settings before the mistake was saved
/// in them: `writes`, the mistake away for that moment.
fn read_before(a: &mut App, writes: impl FnOnce(&mut App)) {
    let toml = a.config.config_file();
    let now = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, now.replace("\n[oracle\n", "")).unwrap();
    writes(a);
    std::fs::write(&toml, now).unwrap();
}

/// Its Rust goes green.
fn rust_made(a: &mut App, _log: &Path) {
    read_before(a, |a| rust_try(a, "u-cache", TRY, "green"));
    attempt_event(a, "u-cache", TRY, "green");
    exits(a, 0);
}

/// Its Rust waits for the chat's answer, which the run may go on with.
fn at_the_answer(a: &mut App, log: &Path) {
    at_the_rust(a, log);
    rust_try(a, "u-cache", TRY, "in-progress");
    event(
        a,
        &format!(
            r#"{{"k":"turn-start","unit":"u-cache","attempt":"{TRY}","index":1,"kind":"translate","request_key":"0123abcd"}}"#
        ),
    );
    event(
        a,
        &format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/units/u-cache/traces/chat/0123abcd.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
    );
    event(a, r#"{"k":"error","kind":"awaiting","message":"waiting"}"#);
    reaped(a, 1);
    assert!(told(log, "r2", "awaiting"));
    let gen = a.chat.gen;
    a.chat
        .keys_read
        .insert((gen, TRY.into(), "0123abcd".into()));
}

/// The chat answers it.
fn answers(a: &mut App, _log: &Path) {
    let gen = a.chat.gen;
    ask_in(
        a,
        gen,
        "r3",
        "harness_answer",
        json!({"unit": "u-cache", "attempt": TRY, "request_key": "0123abcd", "text": "t"}),
    );
}

/// u-cache is green and its Accept is the run's next step.
fn at_the_accept(a: &mut App, log: &Path) {
    green_piece(a, log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.as_ref().unwrap().accepting.is_some());
}

fn accepting(a: &mut App, log: &Path) {
    at_the_accept(a, log);
    assert_eq!(spawned(a).act, Act::Accept);
}

/// The program finished but for u001-katajainen's re-check, as the read after
/// the Accept finds it.
fn one_to_re_check(a: &mut App) {
    finished_now(a);
    u001_behind(a);
}

/// The last re-check is the run's next step.
fn at_the_recheck(a: &mut App, log: &Path) {
    green_piece(a, log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(a, "u-cache", true);
    one_to_re_check(a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.as_ref().unwrap().recheck.is_some());
}

fn rechecking(a: &mut App, log: &Path) {
    at_the_recheck(a, log);
    assert_eq!(spawned(a).act, Act::RecheckBehind);
}

/// The check on real inputs is the run's next step.
fn at_the_inputs(a: &mut App, log: &Path) {
    to_the_last_recheck(a, log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.as_ref().unwrap().finishing.is_some());
}

fn checking_inputs(a: &mut App, log: &Path) {
    at_the_inputs(a, log);
    assert_eq!(spawned(a).act, Act::CheckInputs);
}

/// The check ends: its report, its own line with the counts, its exit.
fn inputs_checked(a: &mut App, different: u64) {
    read_before(a, |a| {
        let _ = with_report(a, |r| {
            r.counts.identical = 831 - different;
            r.counts.different = different;
        });
    });
    event(
        a,
        &format!(
            r#"{{"k":"inputs-check","runs":831,"identical":{},"identical_both_error":0,"skipped":0,"different":{different},"linked":true,"path":"x"}}"#,
            831 - different
        ),
    );
    says_and_exits(a, if different == 0 { 0 } else { 10 });
}

/// The write is the run's next step.
fn at_the_write(a: &mut App, log: &Path) {
    checking_inputs(a, log);
    inputs_end(a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
}

fn writing(a: &mut App, log: &Path) {
    at_the_write(a, log);
    assert_eq!(spawned(a).act, Act::WriteProgram);
}

/// Every place at which a run goes by the project, and every kind of thing
/// that can come while it waits.
fn places() -> Vec<Place> {
    vec![
        Place {
            name: "before a piece's message",
            // Nothing was asked of the chat: nothing came of the piece.
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the chat asks for its test program",
            to: |a, _| message(a),
            comes: |a, _| ask(a, "r1", "harness_gen_driver", "u-cache"),
            ..NOTHING
        },
        Place {
            name: "its test program is made",
            to: at_the_test_program,
            ends: Some(test_program_made),
            told: &[("r1", "\"outcome\":\"green\"")],
            ..NOTHING
        },
        Place {
            name: "its test program is made, and the chat asks for its Rust",
            to: at_the_test_program,
            ends: Some(test_program_made),
            comes: |a, _| ask(a, "r2", "harness_migrate", "u-cache"),
            told: &[("r1", "\"outcome\":\"green\"")],
            ..NOTHING
        },
        Place {
            name: "its test program could not be made",
            to: at_the_test_program,
            ends: Some(|a, _| exits(a, 1)),
            comes: |a, _| turn_ends(a),
            told: &[("r1", "\"outcome\":\"failed\"")],
            neither: true,
            ..NOTHING
        },
        Place {
            name: "its Rust is green and the chat's turn ends",
            to: at_the_rust,
            ends: Some(rust_made),
            comes: |a, _| turn_ends(a),
            told: &[("r2", "\"outcome\":\"green\"")],
            ..NOTHING
        },
        Place {
            name: "the chat answers its Rust's request",
            to: at_the_answer,
            comes: answers,
            ..NOTHING
        },
        Place {
            name: "the chat's answer is about to be judged",
            to: |a, log| {
                at_the_answer(a, log);
                answers(a, log);
                assert!(a.asks.waiting.is_some());
            },
            ..NOTHING
        },
        Place {
            name: "the chat asks for what the run does not do",
            to: |a, _| message(a),
            comes: |a, _| {
                ask(a, "x1", "harness_gen_driver", "u-hash");
                turn_ends(a);
            },
            told: &[("x1", DECLINED_BY_RUN)],
            ..NOTHING
        },
        Place {
            name: "the chat asks, and withdraws it",
            to: |a, _| message(a),
            comes: |a, _| {
                ask(a, "x1", "harness_gen_driver", "u-cache");
                let gen = a.chat.gen;
                a.on_chat_event(
                    ChatEvent::Withdrawn {
                        gen,
                        request_id: "x1".into(),
                    },
                    Instant::now(),
                );
                // As the chat module drops it.
                a.chat.held.remove("x1");
                turn_ends(a);
            },
            ..NOTHING
        },
        Place {
            name: "the chat's turn ends in an error",
            to: |a, _| message(a),
            comes: |a, _| turn_ends_in(a, "the turn failed: API Error: overloaded", false),
            ..NOTHING
        },
        Place {
            name: "the turn ends in the account's error, nothing green",
            to: |a, _| message(a),
            comes: |a, _| turn_ends_in(a, "claude is not signed in", true),
            ..NOTHING
        },
        Place {
            name: "the turn ends in the account's error, its Rust green",
            to: at_the_rust,
            ends: Some(rust_made),
            comes: |a, _| turn_ends_in(a, "claude is not signed in", true),
            told: &[("r2", "\"outcome\":\"green\"")],
            ..NOTHING
        },
        Place {
            name: "the usage limit, its reset near",
            to: |a, _| {
                at_wall(a, Some(0));
                message(a);
            },
            comes: |a, _| turn_ends_at_limit(a, Some(WALL + 3600), None),
            ..NOTHING
        },
        Place {
            name: "the chat ends by itself",
            to: |a, _| message(a),
            comes: |a, _| {
                a.chat.turn = false;
                dies_by_itself(a);
            },
            ..NOTHING
        },
        Place {
            name: "the chat cannot be used",
            to: |a, _| message(a),
            comes: |a, _| {
                let gen = a.chat.gen;
                let _ = a
                    .chat
                    .end(Instant::now(), Duration::ZERO, Duration::from_millis(300));
                let problem = Problem {
                    trouble: Trouble::Stopped,
                    seen: "the harness tools did not start: harness-mcp is failed — the chat is \
                           off"
                        .into(),
                    fix: None,
                };
                a.chat.problem = Some(problem.clone());
                a.on_chat_event(ChatEvent::Ended { gen }, Instant::now());
                a.on_chat_event(ChatEvent::Unavailable { problem }, Instant::now());
            },
            ..NOTHING
        },
        Place {
            name: "a message the cockpit did not send",
            to: |a, _| message(a),
            comes: |a, _| runtime_says(a, FOREIGN_LINE),
            ..NOTHING
        },
        Place {
            name: "before its Accept",
            to: at_the_accept,
            // Decided green at a good read, before this one.
            stop: "No piece was accepted. u-cache went green and waits for your Accept. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "its Accept holds",
            to: accepting,
            ends: Some(|a, _| {
                promoted(a, "u-cache", TRY);
                says_and_exits(a, 0);
            }),
            then: one_to_re_check,
            // The Accept ended with exit 0: that is its yes.
            stop: "1 piece was accepted. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "its Accept does not hold",
            to: accepting,
            ends: Some(|a, _| exits(a, 3)),
            neither: true,
            ..NOTHING
        },
        Place {
            name: "before the last re-check",
            to: at_the_recheck,
            then: one_to_re_check,
            stop: "1 piece was accepted. The last re-check was not started. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the last re-check is green",
            to: rechecking,
            ends: Some(|a, _| says_and_exits(a, 0)),
            then: finished_now,
            // Exit 0 is its yes; the piece is the one the run started it for.
            stop: "1 piece was accepted. The last re-check was green for u001-katajainen. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the last re-check is red, and names the piece",
            to: rechecking,
            ends: Some(|a, _| {
                event(
                    a,
                    r#"{"k":"message","text":"verify: u001-katajainen (1 of 1)"}"#,
                );
                says_and_exits(a, 10);
            }),
            then: one_to_re_check,
            // Exit 10 is its no, and its own line named the piece it was at.
            stop: "1 piece was accepted. The last re-check found u001-katajainen red. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the last re-check is red, and names none",
            to: rechecking,
            ends: Some(|a, _| says_and_exits(a, 10)),
            then: one_to_re_check,
            // Exit 10 says that a piece is red, not which.
            stop: "1 piece was accepted. The last re-check found a piece red: read the log (L). ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the last re-check does not finish",
            to: rechecking,
            ends: Some(|a, _| exits(a, 1)),
            then: one_to_re_check,
            neither: true,
            // Exit 1 is neither.
            stop: "1 piece was accepted. ",
            unknown: Some("the last re-check"),
            ..NOTHING
        },
        Place {
            name: "before the check on real inputs",
            to: at_the_inputs,
            then: finished_now,
            // The re-check was decided at a good read. The dialog named a folder.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. The program was not written. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the real inputs agree",
            to: checking_inputs,
            ends: Some(|a, _| inputs_checked(a, 0)),
            then: finished_now,
            // The counts of the command's own line.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. On real inputs, 831 runs agree. The program was not written. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the real inputs differ",
            to: checking_inputs,
            ends: Some(|a, _| inputs_checked(a, 3)),
            then: finished_now,
            // The counts of the command's own line.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. On real inputs, 3 of 831 runs differ. The program was not written. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the check on real inputs does not finish",
            to: checking_inputs,
            ends: Some(|a, _| exits(a, 1)),
            then: finished_now,
            neither: true,
            // Exit 1 and no line with counts.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. The program was not written. ",
            unknown: Some("the check on real inputs"),
            ..NOTHING
        },
        Place {
            name: "before the write",
            to: at_the_write,
            then: finished_now,
            // The check was decided at a good read.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. 831 real-input runs agree with the C. The program was not written. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the program is written",
            to: writing,
            ends: Some(|a, _| {
                let root = a.config.target.clone();
                for e in written_events(&beside(&root)) {
                    event(a, &e);
                }
                write_marker(&beside(&root), "zopfli_bin");
                write_record(&root, &beside(&root), "zopfli_bin", false, 0);
                says_and_exits(a, 0);
            }),
            then: finished_now,
            // The write's own words: where it wrote.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. 831 real-input runs agree with the C. The program is written to FOLDER: build it there with cargo build --release. ",
            unknown: None,
            ..NOTHING
        },
        Place {
            name: "the write fails",
            to: writing,
            ends: Some(|a, _| exits(a, 1)),
            then: finished_now,
            neither: true,
            // The write's own words: how it ended.
            stop: "1 piece was accepted. The last re-check is green: u001-katajainen is checked on the program as it now stands. 831 real-input runs agree with the C. The program was not written: exit 1. ",
            unknown: None,
            ..NOTHING
        },
    ]
}

/// `text` without the names that differ between two copies of the project.
fn plain(a: &App, tag: &str, text: &str) -> String {
    let real = a.config.target.canonicalize().unwrap();
    // A turn cut short says how long it took: here a second or two.
    let mut text = text.to_string();
    for n in 1..=9 {
        text = text
            .replace(&format!(" in {n} s:"), ":")
            .replace(&format!(" ({n} s)"), "");
    }
    text.replace(real.to_str().unwrap(), "HERE")
        .replace(a.config.target.to_str().unwrap(), "HERE")
        .replace(tag, "TAG")
}

/// All that the run has decided and written: what it holds, its record on
/// disk, the diary, and what is asked of the person.
fn decided(a: &App) -> String {
    let run = a.plan_run.as_ref().expect("the run stands");
    format!(
        "{} {:?} {:?} {:?} {:?} {:?} {} {}\n{}\n{:#?}\n{:?} {:?} {}",
        run.at,
        run.green,
        run.accepted,
        run.not_moved,
        run.in_a_row,
        run.accepting.as_ref().map(|a| a.started),
        run.recheck.is_some(),
        run.finishing.is_some(),
        record_file(a),
        a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>(),
        a.last,
        a.asks.requests.iter().map(|r| &r.words).collect::<Vec<_>>(),
        a.chat.gen,
    )
}

/// The run waits: for as long as it is asked, whatever the project as last
/// read says, nothing starts, nothing is sent, and what it has decided and
/// written is as it was. Reads that fail meanwhile end nothing.
fn stands(a: &mut App, log: &Path, what: &str) {
    let before = decided(a);
    // What was sent before is written by the chat's own process, in its time.
    let mut sent_before = sent(log, 0).len();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let now = sent(log, 0).len();
        if now == sent_before {
            break;
        }
        sent_before = now;
    }
    // Projects that would each have led the run elsewhere.
    let older: [fn(&mut App); 4] = [
        |_| {},
        all_in_rust,
        |a| {
            for u in &mut a.snapshot.units {
                u.report.verdict.green = Some(false);
            }
        },
        |a| {
            a.snapshot.units.clear();
            a.files.units.clear();
            a.snapshot.inputs = crate::inputs::InputsRead::default();
        },
    ];
    for (i, change) in older.iter().enumerate() {
        change(a);
        let now = quiet() + Duration::from_secs(3 * i as u64);
        assert_eq!(a.chat_step(now), Command::None, "{what}");
        assert_eq!(a.plan_run_step(now), Command::None, "{what}");
        assert_eq!(decided(a), before, "{what}: older project {i}");
        // What the screens say of it. A run that waits for the usage limit
        // too says that; no other place here has one.
        let line = status(a);
        assert_eq!(line, WAITS, "{what}");
        let row = a.unread_standing(100).unwrap();
        assert!(row.ends_with("The plan run waits."), "{what}: {row}");
        // The next read by itself, about two seconds later: it fails too.
        assert!(a.load_request.is_none(), "{what}");
        a.tick();
        assert_eq!(a.load_request, Some(LoadWhy::Tick), "{what}");
        assert!(!a.load_now(), "{what}");
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(sent(log, 0).len(), sent_before, "{what}: nothing sent");
}

/// What the run does from here, step by step, up to the command it starts
/// or four steps; then the diary's rows of it.
fn goes_on(a: &mut App, tag: &str) -> Vec<String> {
    let mut did = Vec::new();
    for _ in 0..4 {
        let now = quiet();
        let c = match a.chat_step(now) {
            Command::None => a.plan_run_step(now),
            c => c,
        };
        match c {
            Command::None => {}
            Command::Spawn(p) => {
                let argv = crate::app::tests::strs(&p.argv);
                did.push(plain(a, tag, &format!("starts {:?} {argv:?}", p.act)));
                break;
            }
            c => panic!("{c:?}"),
        }
        let said = match a.plan_run.as_ref() {
            Some(r) => format!(
                "{} {:?} {:?} {:?} {}",
                r.at,
                r.green,
                r.accepted,
                r.not_moved,
                status(a)
            ),
            None => format!("{} {} {}", last(a), a.last_good, a.last_bad),
        };
        did.push(plain(a, tag, &said));
    }
    let diary: Vec<String> = (a.runlog.events.iter())
        .filter(|e| e.words.starts_with("the plan run"))
        .map(|e| plain(a, tag, &format!("{:?} {}", e.tone, e.words)))
        .collect();
    did.extend(diary);
    did
}

/// A run of one piece and the program's end, up to `place`; the read there
/// good, or (`Some`) one that fails and the mistake that makes it fail.
fn at(place: &Place, tag: &str, tmp: &TmpDir, bad: bool) -> (App, PathBuf, Option<Mistake>) {
    let (mut a, log) = finishing_run(tag, tmp, RunChoice::Accept);
    (place.to)(&mut a, &log);
    let mistake = bad.then(|| Mistake::in_config(&a));
    match place.ends {
        Some(ends) => ends(&mut a, &log),
        None => a.request_load(LoadWhy::Tick),
    }
    assert_eq!(a.load_now(), !bad, "{}", place.name);
    if !bad {
        (place.then)(&mut a);
    }
    (place.comes)(&mut a, &log);
    (a, log, mistake)
}

/// At every place of a run, with everything that can come there: a read that
/// fails ends nothing. The run stands still for as long as the project cannot
/// be read, and once it can be read it does, says and writes what it does
/// when every read succeeds: the same steps, the same command, the same rows
/// in the diary, the chat told the same.
#[test]
fn a_run_waits_at_every_place_and_then_goes_on_as_if_every_read_had_succeeded() {
    for (i, place) in places().iter().enumerate() {
        let what = place.name;
        let tag = format!("plan-waits-{i:02}-a");
        let tmp = TmpDir::new(&tag);
        let (mut a, log, _) = at(place, &tag, &tmp, false);
        let good = goes_on(&mut a, &tag);
        let told: Vec<String> = (place.told.iter())
            .map(|(id, _)| plain(&a, &tag, &wait_denial(&log, id)))
            .collect();
        for ((_, word), told) in place.told.iter().zip(&told) {
            assert!(told.contains(word), "{what}: {told}");
        }

        let tag = format!("plan-waits-{i:02}-b");
        let tmp = TmpDir::new(&tag);
        let (mut b, log, mistake) = at(place, &tag, &tmp, true);
        for (id, _) in place.told {
            assert!(no_denial(&log, id), "{what}: {id} waits");
        }
        stands(&mut b, &log, what);
        mistake.unwrap().mend();
        // The read by itself is what sets it going.
        b.tick();
        assert!(b.load_now(), "{what}");
        assert!(b.unread().is_none());
        (place.then)(&mut b);
        let mut after = goes_on(&mut b, &tag);
        show(what, &after.join("\n"));
        if place.neither {
            let adds = "; the project could not be read when it ended";
            assert!(after.iter().any(|l| l.contains(adds)), "{what}: {after:#?}");
            for l in &mut after {
                *l = l.replace(adds, "");
            }
        }
        assert_eq!(after, good, "{what}");
        let told_after: Vec<String> = (place.told.iter())
            .map(|(id, _)| plain(&b, &tag, &wait_denial(&log, id)))
            .collect();
        assert_eq!(told_after, told, "{what}");
        assert!(
            b.asks.later.is_empty() && b.asks.outcome.is_empty(),
            "{what}"
        );
        assert!(!b.asks.reaped_unread, "{what}");
    }
}

/// The run's record says of u-cache that what came of it was not known.
fn recorded_not_known(a: &App) -> bool {
    record_file(a)["pieces"][0]["not_known"] == json!(true)
}

/// The person presses Esc while the run waits: it ends at its next step, says
/// so, that the project could not be read then and why, and of the step in
/// hand only what its own command said; else that what came of it was not
/// known. That does not depend on what the project was last read to be;
/// nothing is started, and the chat hears how its command ended.
#[test]
fn esc_ends_a_run_that_waits_saying_only_what_the_run_itself_holds() {
    for (i, place) in places().iter().enumerate() {
        for older in [false, true] {
            let what = format!("{}, an older project: {older}", place.name);
            let tag = format!("plan-waits-esc-{i:02}-{older}");
            let tmp = TmpDir::new(&tag);
            let (mut a, log, mistake) = at(place, &tag, &tmp, true);
            if older {
                all_in_rust(&mut a);
                a.snapshot.inputs = crate::inputs::InputsRead::default();
            }
            a.focus = Focus::Files;
            press(&mut a, KeyCode::Esc);
            assert_eq!(a.plan_run_step(quiet()), Command::None, "{what}");
            assert!(a.plan_run.is_none(), "{what}");
            let why = a.unread_line().unwrap();
            assert!(why.starts_with("parse error in harness.toml: line "));
            let unknown = (place.unknown)
                .map_or_else(String::new, |w| format!("; what came of {w} was not known"));
            let want = format!(
                "The plan run stopped at u-cache: you pressed Esc. {}The project could not be \
                 read then ({why}){unknown}.",
                place.stop.replace("FOLDER", &shown_folder(&a))
            );
            assert_eq!(last(&a), want, "{what}");
            // The status line has it whole; no notice over the standing line.
            assert!(a.notice.is_none(), "{what}: {}", said(&a));
            // Its colour is the finding's it tells of: a program written, real
            // inputs that differ; else that of any stop.
            let written = place.name == "the program is written";
            let differ = place.name == "the real inputs differ";
            assert_eq!((a.last_good, a.last_bad), (written, differ), "{what}");

            // The record, and the piece's card for as long as it is so.
            let piece = place.unknown == Some("u-cache");
            assert_eq!(recorded_not_known(&a), piece, "{what}");
            assert!(a.last_not_moved.is_empty(), "{what}");
            let on_card = a.plan_run_not_known_line("u-cache");
            assert_eq!(on_card.is_some(), piece, "{what}");
            let ended = record_file(&a)["ended"].clone();
            assert_eq!(ended["words"], last(&a), "{what}");

            // A command the chat asked for: how it ended, and that the
            // project could not be read after it. A request that waited
            // waits on.
            for (id, word) in place.told {
                if word.contains("outcome") {
                    let told = wait_denial(&log, id);
                    assert!(told.contains(word), "{what}: {told}");
                    assert!(told.contains("could not be re-read"), "{what}: {told}");
                } else {
                    assert!(no_denial(&log, id), "{what}");
                    assert_eq!(a.asks.later.len(), 1, "{what}");
                }
            }
            assert_eq!(a.plan_run_step(quiet()), Command::None, "{what}");
            assert_eq!(a.chat_step(quiet()), Command::None, "{what}");

            // Read again: the project says what came of the piece.
            mistake.unwrap().mend();
            lands(&mut a);
            assert!(a.plan_run.is_none() && a.asks.later.is_empty(), "{what}");
            assert_eq!(a.plan_run_not_known_line("u-cache"), None, "{what}");
            assert_eq!(last(&a), want, "{what}: it says what was so then");
        }
    }
}

/// Everything else that ends a run while it waits: the person's own words to
/// the chat, New chat, leaving the tool's screen, quitting, stopping the
/// chat. Its own sentence first, without what Space does at other times; then
/// the same.
#[test]
fn every_other_stop_while_a_run_waits_says_its_own_sentence_first() {
    type Stops = fn(&mut App);
    /// The dialog that says the run stops, answered with its second button.
    fn yes(a: &mut App) {
        match &a.mode {
            Mode::Dialog(c) => assert!(c.body.iter().any(|l| l == "The plan run stops.")),
            other => panic!("{other:?} ({})", said(a)),
        }
        arm(a);
        press(a, KeyCode::Right);
        press(a, KeyCode::Enter);
    }
    let stops: [(&str, Stops, &str); 5] = [
        (
            "you-wrote",
            |a| {
                a.chat.input.insert("wait");
                a.chat_send(Instant::now());
            },
            "you sent the chat a message",
        ),
        (
            "new-chat",
            |a| {
                a.chat_ask_new();
                yes(a);
            },
            "you started a new chat",
        ),
        (
            "quit",
            |a| {
                press(a, KeyCode::Char('q'));
                yes(a);
            },
            "you quit",
        ),
        (
            "left",
            |a| {
                a.choose(&crate::menu::item("Back", Action::BackToProject, None));
                yes(a);
            },
            "you left the tool's screen",
        ),
        (
            "stopped",
            |a| a.plan_run_stop(Stop::ChatStopped),
            "you stopped the chat",
        ),
    ];
    for (name, stop, says) in stops {
        let tag = format!("plan-waits-stop-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, _log) = started(&tag, &tmp);
        message(&mut a);
        let _mistake = Mistake::in_config(&a);
        fails(&mut a, LoadWhy::Tick);
        a.focus = Focus::Files;
        let why = a.unread_line().unwrap();
        stop(&mut a);
        assert!(a.plan_run.is_none(), "{name}: {}", said(&a));
        show(name, &last(&a));
        assert!(
            last(&a).starts_with(&format!("The plan run stopped at u-cache: {says}")),
            "{name}: {}",
            last(&a)
        );
        assert!(
            last(&a).ends_with(&format!(
                " No piece went green. The project could not be read then ({why}); what came of \
                 u-cache was not known."
            )),
            "{name}: {}",
            last(&a)
        );
        assert!(!last(&a).contains("Space"), "{name}: {}", last(&a));
        assert!(recorded_not_known(&a), "{name}");
    }
}

/// A run whose dialog named no folder was never to write the program: stopped
/// while it waits, it does not say that the program was not written.
#[test]
fn a_run_that_was_not_to_write_does_not_say_that_it_did_not() {
    for (i, consent) in [Consent::NotOffered, Consent::NoName]
        .into_iter()
        .enumerate()
    {
        let tag = format!("plan-waits-no-folder-{i}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        a.plan_run.as_mut().unwrap().finish = consent;
        checking_inputs(&mut a, &log);
        let _mistake = Mistake::in_config(&a);
        inputs_checked(&mut a, 0);
        assert!(!a.load_now());
        a.focus = Focus::Files;
        press(&mut a, KeyCode::Esc);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(
            last(&a).contains("On real inputs, 831 runs agree. The project could not be read"),
            "{}",
            last(&a)
        );
        assert!(!last(&a).contains("written"), "{}", last(&a));
    }
}

/// The check on real inputs ended with its yes, and its line with the counts
/// did not reach the run: it agreed, and no count is said. The report on disk
/// has 831 runs; the run does not hold them.
#[test]
fn a_check_whose_counts_the_run_does_not_hold_says_no_count() {
    let tmp = TmpDir::new("plan-waits-no-counts");
    let (mut a, log) = finishing_run("plan-waits-no-counts", &tmp, RunChoice::Accept);
    checking_inputs(&mut a, &log);
    let _ = with_report(&a, |_| {});
    let _mistake = Mistake::in_config(&a);
    says_and_exits(&mut a, 0);
    assert!(!a.load_now());
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(
        last(&a).contains("The check on real inputs agreed. The program was not written."),
        "{}",
        last(&a)
    );
    assert!(!last(&a).contains("831"), "{}", last(&a));
}

/// The clocks. A run that only waited for the project does not use up the
/// piece's hour; the chat's own reply does, and so does its silence: both are
/// looked at when the run goes on, never while it waits.
#[test]
fn the_wait_is_not_the_pieces_time_and_the_chats_reply_is() {
    let hours = Duration::from_secs(2 * 60 * 60);
    // (the chat replies meanwhile, it was heard just now, what is said)
    let cases = [
        ("idle", false, true, None),
        (
            "replying",
            true,
            true,
            Some("it took longer than 60 minutes"),
        ),
        (
            "silent",
            true,
            false,
            Some("the chat said nothing for 15 minutes"),
        ),
    ];
    for (name, turn, heard, cut) in cases {
        let tag = format!("plan-waits-clock-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, _log) = started(&tag, &tmp);
        let t0 = quiet();
        assert_eq!(a.plan_run_step(t0), Command::None, "the message");
        a.chat.turn = turn;
        a.chat.heard_at(t0);
        let mistake = Mistake::in_config(&a);
        fails(&mut a, LoadWhy::Tick);
        // The loop looks many times a minute; here, every ten.
        for i in 0..=12u32 {
            let now = t0 + hours / 12 * i;
            if heard {
                a.chat.heard_at(now);
            }
            assert_eq!(a.plan_run_step(now), Command::None);
            assert!(a.chat.alive(), "{name}: not cut while it waits");
            assert!(a.plan_run.as_ref().unwrap().not_moved.is_empty(), "{name}");
        }
        mistake.mend();
        lands(&mut a);
        assert_eq!(a.plan_run_step(t0 + hours), Command::None);
        let run = a.plan_run.as_ref().unwrap();
        match cut {
            None => assert!(run.not_moved.is_empty(), "{name}: {:?}", run.not_moved),
            Some(why) => {
                assert!(
                    run.not_moved[0].1.starts_with(why),
                    "{name}: {:?}",
                    run.not_moved
                );
            }
        }
        if cut.is_none() {
            // Its time goes on from where it was.
            a.chat.turn = true;
            let end = t0 + hours + PIECE_LIMIT;
            a.chat.heard_at(end);
            assert_eq!(a.plan_run_step(end), Command::None);
            assert_eq!(a.plan_run.as_ref().unwrap().not_moved.len(), 1);
        }
    }
}

/// The usage limit's pause while the project cannot be read: the pause is
/// said and counts down, and that the run goes on once the project can be
/// read too; its time over, it waits for the project alone; read again, it
/// goes on at once.
#[test]
fn a_paused_run_that_cannot_read_waits_for_both() {
    let tmp = TmpDir::new("plan-waits-pause");
    let (mut a, log) = started("plan-waits-pause", &tmp);
    at_wall(&mut a, None);
    message(&mut a);
    turn_ends_at_limit(&mut a, Some(WALL + 2 * 3600), None);
    let t0 = quiet();
    a.plan_run_step(t0);
    assert!(status(&a).contains("the run goes on in 2 h 1 min · Esc ends it"));
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    a.plan_run_step(t0 + Duration::from_secs(61 * 60));
    assert_eq!(
        status(&a),
        "Paused: your Claude subscription's usage limit is reached — the run goes on in 1 h, once \
         the project can be read · Esc ends it"
    );
    // The log's live row says both: neither alone lets the run go on.
    assert_eq!(
        crate::view::log_now_row(&a).unwrap().1,
        "waiting for your Claude usage limit's reset, and until the project can be read"
    );
    // The pause is over by the wall clock too: only the project is waited for.
    a.runlog.set_wall_clock(Some(
        std::time::UNIX_EPOCH + Duration::from_secs(WALL as u64 + 3 * 3600),
    ));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(status(&a), WAITS);
    assert_eq!(
        crate::view::log_now_row(&a).unwrap().1,
        "waiting until the project can be read"
    );
    assert_eq!(messages(&log, 1).len(), 1, "nothing more is sent");
    mistake.mend();
    lands(&mut a);
    for _ in 0..2 {
        assert_eq!(a.plan_run_step(quiet()), Command::None);
    }
    let m = messages(&log, 2);
    assert!(
        m.len() == 2 && m[1].starts_with("Migrate u-cache."),
        "{m:?}"
    );
}

/// What is decided when the run goes on goes by the project as it then is,
/// not as it was before the wait, nor as the command left it: the try went
/// green, and was dropped before the project could be read again. The run
/// does not call the piece green.
#[test]
fn the_run_goes_on_by_the_project_as_it_then_is() {
    let tmp = TmpDir::new("plan-waits-then");
    let (mut a, log) = finishing_run("plan-waits-then", &tmp, RunChoice::Accept);
    at_the_rust(&mut a, &log);
    let mistake = Mistake::in_config(&a);
    rust_made(&mut a, &log);
    assert!(!a.load_now());
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let ledger = Ledger::new(&a.config.target);
    let of = attempts::attempt_dir(&ledger, "u-cache", TRY);
    std::fs::rename(&of, tmp.0.join("dropped")).unwrap();
    mistake.mend();
    lands(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "no Accept");
    assert!(
        last(&a).contains("1 was not moved (u-cache)"),
        "{}",
        last(&a)
    );
}

/// The check on real inputs found that every run agrees, and the read after it
/// fails: the row on screen still tells of the project before the check (no
/// report, one of older Rust, one that differed, one that agreed). The run
/// goes by none of it while it waits, and by the check's own report after: it
/// goes on to the write.
#[test]
fn real_inputs_are_decided_by_the_next_good_read_whatever_the_row_said_before() {
    use crate::inputs::Row;
    use harness_core::inputs_check::Report;
    type Change = fn(&mut Report);
    // The report there before, its row, and whether the run makes the check.
    let before: [(&str, Change, Row, bool); 3] = [
        (
            "older",
            |r| r.pieces[0].rust = "blake3:before".into(),
            Row::RunAgain,
            true,
        ),
        (
            "differ",
            |r| (r.counts.identical, r.counts.different) = (828, 3),
            Row::Differ,
            true,
        ),
        ("agree", |_| {}, Row::Agree, false),
    ];
    for (name, change, row, checks) in before {
        let tag = format!("plan-waits-row-{name}");
        let tmp = TmpDir::new(&tag);
        let mut a = to_the_end_with(&tag, &tmp, change);
        assert_eq!(a.snapshot.inputs.row(), row, "{name}");
        if checks {
            assert_eq!(a.plan_run_step(quiet()), Command::None);
            assert_eq!(spawned(&mut a).act, Act::CheckInputs, "{name}");
        }
        let mistake = Mistake::in_config(&a);
        if checks {
            inputs_checked(&mut a, 0);
        } else {
            a.request_load(LoadWhy::Reaped);
        }
        assert!(!a.load_now(), "{name}");
        assert_eq!(a.snapshot.inputs.row(), row, "{name}: as before");
        for _ in 0..3 {
            assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
            assert_eq!(status(&a), WAITS, "{name}");
        }
        assert!(!beside(&a.config.target).exists(), "{name}");
        mistake.mend();
        lands(&mut a);
        finished_now(&mut a);
        assert_eq!(a.snapshot.inputs.row(), Row::Agree, "{name}");
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
        let p = spawned(&mut a);
        assert_write_argv(&a, &p);
    }
}

/// A read that fails once, in the moment an Accept swaps the piece's folders,
/// and then succeeds: the run ends nothing and says nothing of it, on screen,
/// in its record or in the diary.
#[test]
fn one_failed_read_leaves_no_trace_in_the_run() {
    let tmp = TmpDir::new("plan-waits-once");
    let (mut a, log) = started_with("plan-waits-once", &tmp, RunChoice::Accept);
    accepting(&mut a, &log);
    promoted(&a, "u-cache", TRY);
    let mistake = Mistake::in_config(&a);
    says_and_exits(&mut a, 0);
    assert!(!a.load_now());
    a.log_waits(Instant::now());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    a.log_waits(Instant::now() + Duration::from_secs(2));
    mistake.mend();
    a.tick();
    assert!(a.load_now());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(
        (run.accepted.as_slice(), run.at),
        (["u-cache".to_string()].as_slice(), 1)
    );
    assert!(run.not_moved.is_empty());
    let all = format!("{}{:?}{}", record_file(&a), a.runlog.events, status(&a));
    assert!(
        !all.contains("the plan run waits") && !all.contains("not be read then"),
        "{all}"
    );
    assert_eq!(a.unread_standing(100), None);
}

/// Which reads the cockpit makes by itself, about every two seconds: while a
/// run waits, with no command running; once it was stopped, while a request
/// of the chat's still waits; and none after that.
#[test]
fn the_reading_by_itself_lasts_as_long_as_something_waits() {
    let tmp = TmpDir::new("plan-waits-tick");
    let (mut a, log) = started("plan-waits-tick", &tmp);
    message(&mut a);
    a.tick();
    assert!(a.load_request.is_none(), "nothing waits");
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    ask(&mut a, "x1", "harness_gen_driver", "u-hash");
    assert!(transcript(&mut a)
        .contains("asks for something — kept, as the project could not be read when it asked"));
    let again = |a: &mut App| {
        a.tick();
        let asked = a.load_request.is_some();
        assert!(!a.load_now());
        asked
    };
    assert!(again(&mut a), "the run waits");
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(a.asks.later.len(), 1);
    assert!(again(&mut a), "the chat's request waits");
    // One behind it once the project can be read: it waits for its turn.
    let why = a.last_load_error.take();
    ask(&mut a, "x2", "harness_gen_driver", "u-lz77");
    assert!(transcript(&mut a)
        .contains("asks for something — kept: its turn comes after the request before it"));
    a.asks.later.pop_back();
    a.last_load_error = why;
    assert!(no_denial(&log, "x1"));
    // Read: the request is taken as if it came now, and it is the person's.
    mistake.mend();
    a.tick();
    assert!(a.load_now());
    assert!(a.asks.later.is_empty() && a.asks.shown().is_some());
    let _mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    assert!(!again(&mut a), "nothing waits for the project");
}

/// Every end of a run says what Space does, and none of them says it while
/// the project cannot be read, when Space reads it again: every stop, the
/// refused write, the re-checks' end. What a run said that ends in none of
/// these is left as it is.
#[test]
fn no_end_names_space_while_the_project_cannot_be_read() {
    let three = || ["u-a".to_string(), "u-b".into(), "u-c".into()];
    let kept = |k: [KeptFor; 3]| {
        let [a, b, c] = three();
        let [x, y, z] = k;
        Stop::ThreeNotJudged([(a, x), (b, y), (c, z)])
    };
    let stops = vec![
        Stop::Asked("Retry".into()),
        Stop::Refused("x".into()),
        Stop::Error("failed (exit 10)".into()),
        Stop::Unavailable("not signed in".into()),
        Stop::Stale("1 C file changed".into()),
        Stop::ThreeInARow(three()),
        kept([KeptFor::TheMemoryChecker, KeptFor::TheC, KeptFor::TheRust]),
        kept([
            KeptFor::TheMemoryChecker,
            KeptFor::TheMemoryChecker,
            KeptFor::TheMemoryChecker,
        ]),
        Stop::Esc,
        Stop::ChatStopped,
        Stop::Cancelled,
        Stop::YouWrote,
        Stop::NewChat,
        Stop::Quit,
        Stop::LeftScreen,
        Stop::UsageLimit(Some("3 days 2 h".into())),
        Stop::UsageLimit(None),
    ];
    // Every kind there is: a new one does not compile here before it is in
    // the list above.
    for s in &stops {
        match s {
            Stop::Asked(_)
            | Stop::Refused(_)
            | Stop::Error(_)
            | Stop::Unavailable(_)
            | Stop::Stale(_)
            | Stop::ThreeInARow(_)
            | Stop::ThreeNotJudged(_)
            | Stop::Esc
            | Stop::ChatStopped
            | Stop::Cancelled
            | Stop::YouWrote
            | Stop::NewChat
            | Stop::Quit
            | Stop::LeftScreen
            | Stop::UsageLimit(_) => {}
        }
        let whole = s.sentence();
        let left = without_space_endings(&whole);
        show("a stop, unread", &left);
        assert!(!left.contains("Space"), "{left}");
        assert!(whole.contains("Space") || left == whole, "{whole}");
        let first = whole
            .split(" — ")
            .next()
            .unwrap()
            .split("; ")
            .next()
            .unwrap();
        assert!(left.starts_with(first), "{left} / {whole}");
    }
    let write = format!(
        "The program was not written: it exists — {}",
        finish::ANOTHER_FOLDER
    );
    assert_eq!(
        without_space_endings(&write),
        "The program was not written: it exists"
    );
    let rest = "2 checked ✓, 1 not re-checked yet; Space re-checks the rest";
    assert_eq!(
        without_space_endings(rest),
        "2 checked ✓, 1 not re-checked yet"
    );
    // The words of a cockpit this one does not know.
    for other in ["The plan run stopped: Space starts it again.", ""] {
        assert_eq!(without_space_endings(other), other);
    }
}

/// A run that ended before a write that was held back, looked at while the
/// project cannot be read: why the program was not written stays, and neither the
/// way to write it nor the command that runs the tests again is offered.
#[test]
fn a_held_back_write_is_not_offered_while_the_project_cannot_be_read() {
    let tag = "plan-waits-held";
    let tmp = TmpDir::new(tag);
    let (mut a, log) = finishing_run(tag, &tmp, RunChoice::Accept);
    write_own_tests(&a.config.target, "rust-does-not-pass", true);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    a.log_pass();
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let report = |a: &mut App| {
        a.open_plan_report();
        let lines = report_open(a).join("\n");
        report_closed(a);
        lines
    };
    let why = format!("{FOUND}: the program was not written.");
    let ways = [TO_WRITE, "own-tests run", "yours to decide"];
    let lines = report(&mut a);
    assert!(lines.contains(&why), "{lines}");
    assert!(ways.iter().all(|w| lines.contains(w)), "{lines}");
    let mistake = Mistake::in_config(&a);
    a.request_load(LoadWhy::Tick);
    assert!(!a.load_now());
    let lines = report(&mut a);
    assert!(lines.contains(&why), "{lines}");
    assert!(!ways.iter().any(|w| lines.contains(w)), "{lines}");
    mistake.mend();
}

/// The piece in hand when a run was stopped while it waited, afterwards: its
/// card in the View says for as long as the project cannot be read that the
/// run was stopped before it could read what came of it; the report lists it
/// first under what needs you, and never among those not reached; its end
/// words name no Space until the project is read. So too after a restart.
/// Once the piece is in Rust and accepted, the report says both.
#[test]
fn the_piece_in_hand_at_such_a_stop_is_said_on_its_card_and_in_the_report() {
    const LINE: &str = "The last plan run was stopped before it could read what came of it.";
    const ROW: &str = "u-cache — what came of it was not known when the run was stopped";
    let tmp = TmpDir::new("plan-waits-report");
    let (mut a, log) = started("plan-waits-report", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    at_the_rust(&mut a, &log);
    let mistake = Mistake::in_config(&a);
    rust_made(&mut a, &log);
    assert!(!a.load_now());
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    // The green its command reported is not the project's word: in no count.
    assert!(last(&a).contains("No piece went green."), "{}", last(&a));
    assert_eq!(a.selection, Selection::Unit("u-cache".into()));
    let s = screen_of(&mut a, 120, 40);
    show("the card's line", &s);
    assert!(view_words(&s).contains(LINE), "{s}");
    let opened = |a: &mut App| {
        a.open_plan_report();
        let lines = report_open(a);
        report_closed(a);
        lines
    };
    let lines = opened(&mut a);
    show("the report", &lines.join("\n"));
    assert_eq!(lines[0], plan_report::UNREAD_HEAD);
    assert!(!lines.join("\n").contains("Space"), "{lines:#?}");
    let at = |lines: &[String], of: &str| lines.iter().position(|l| l.contains(of));
    let needs = at(&lines, plan_report::NEEDS_YOU).unwrap();
    assert!(lines[needs + 1].contains(ROW), "{lines:#?}");
    let not_reached = at(&lines, plan_report::NOT_REACHED).unwrap();
    assert!(
        !lines[not_reached..].iter().any(|l| l.contains("u-cache")),
        "{lines:#?}"
    );
    assert_eq!(outcomes(&a)[0], ("u-cache".into(), "waiting".into()));

    // Read again: the card's line goes, the report's row stays: it is what
    // was so when the run was stopped.
    mistake.mend();
    lands(&mut a);
    assert!(!view_words(&screen_of(&mut a, 120, 40)).contains(LINE));
    assert!(at(&opened(&mut a), ROW).is_some());

    // The cockpit started again, the project unread once more.
    let target = a.config.target.clone();
    drop(a);
    let mut b = crate::app::tests::app_of_path(&target);
    b.focus = Focus::Files;
    let mistake = Mistake::in_config(&b);
    fails(&mut b, LoadWhy::Tick);
    b.select(Selection::Unit("u-cache".into()));
    assert!(view_words(&screen_of(&mut b, 120, 40)).contains(LINE));
    mistake.mend();

    // The person accepted its Rust since.
    promoted(&b, "u-cache", TRY);
    lands(&mut b);
    all_in_rust(&mut b);
    let lines = opened(&mut b);
    let both = "u-cache is in Rust and accepted; what came of it was not known when the run was \
                stopped.";
    assert!(at(&lines, both).is_some(), "{lines:#?}");
    assert!(at(&lines, ROW).is_none(), "{lines:#?}");
}

/// A record of before this round has no word of a piece not known: it reads
/// as it did, and such a record is written without the field.
#[test]
fn an_older_record_reads_as_before() {
    let tmp = TmpDir::new("plan-waits-older");
    let (mut a, _log) = started("plan-waits-older", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    a.focus = Focus::Files;
    message(&mut a);
    press(&mut a, KeyCode::Esc);
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    let file = a.config.target.join("migration/build/plan-run.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("not_known"), "{text}");
    a.open_plan_report();
    let before = report_open(&a);
    let target = a.config.target.clone();
    drop(a);
    let mut b = crate::app::tests::app_of_path(&target);
    assert_eq!(b.last_not_known, None);
    b.focus = Focus::Files;
    b.open_plan_report();
    assert_eq!(report_open(&b), before);
}

/// The command stopped for the chat's answer and the read after it failed:
/// the chat is told nothing yet, and the status line and the Log view say
/// that it waits for the project, not that it is told. After a good read it
/// is told.
#[test]
fn a_chat_that_owes_an_answer_waits_too_and_the_screens_say_so() {
    let tmp = TmpDir::new("plan-waits-answer");
    let (mut a, log) = started("plan-waits-answer", &tmp);
    at_the_rust(&mut a, &log);
    read_before(&mut a, |a| rust_try(a, "u-cache", TRY, "in-progress"));
    for line in [
        format!(
            r#"{{"k":"turn-start","unit":"u-cache","attempt":"{TRY}","index":1,"kind":"translate","request_key":"0123abcd"}}"#
        ),
        format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/units/u-cache/traces/chat/0123abcd.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
        r#"{"k":"error","kind":"awaiting","message":"waiting"}"#.to_string(),
    ] {
        event(&mut a, &line);
    }
    let mistake = Mistake::in_config(&a);
    a.chat.turn = true;
    exits(&mut a, 1);
    assert!(!a.load_now());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(no_denial(&log, "r2"));
    a.notice = None;
    let row = crate::view::chat_heartbeat(&a).unwrap();
    show("the chat waits too", &screen_of(&mut a, 120, 24));
    assert_eq!(
        row,
        "The chat waits until the project can be read — then turn 1 for u-cache goes on"
    );
    let (piece, now) = crate::view::log_now_row(&a).unwrap();
    assert_eq!(piece.as_deref(), Some("u-cache"));
    assert_eq!(
        now,
        "waiting until the project can be read — then turn 1 goes on"
    );
    mistake.mend();
    a.tick();
    assert!(a.load_now());
    assert!(told(&log, "r2", "awaiting"));
    let row = crate::view::chat_heartbeat(&a).unwrap_or_default();
    assert!(!row.contains("until the project"), "{row}");
}

/// Esc on a run that waits, with a read of the project on its way and another
/// always asked for before it lands (each takes longer than the two seconds
/// between them). The run stops once the read on its way has failed, whatever
/// was asked for after it. Until then every place that says Esc stops it says
/// that it is stopping instead, and no read more is asked for it. It says that
/// a read has to end first: true, since that read's end is what its stop
/// waits for.
#[test]
fn esc_stops_a_run_that_waits_once_the_read_on_its_way_has_failed() {
    const STOPS: &str = "The plan run is stopping · a read of the project has to end first";
    let tmp = TmpDir::new("plan-waits-slow");
    let (mut a, _log) = started("plan-waits-slow", &tmp);
    a.focus = Focus::Files;
    message(&mut a);
    let _mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    let why = a.unread().unwrap().to_string();
    // The next one, taken by the loader: none is asked for on top of it.
    a.tick();
    assert_eq!(a.load_request.take(), Some(LoadWhy::Tick));
    a.loading = true;
    for _ in 0..3 {
        a.tick();
        assert_eq!(a.load_request, None, "reads do not pile up");
        assert_eq!(a.plan_run_step(quiet()), Command::None);
    }
    assert_eq!(status(&a), WAITS);

    press(&mut a, KeyCode::Esc);
    for _ in 0..3 {
        a.tick();
        assert_eq!(a.load_request, None, "none more after Esc");
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(a.plan_run.is_some(), "the read has not ended");
    }
    assert_eq!(
        said(&a),
        "the plan run is stopping — a read of the project has to end first"
    );
    a.notice = None;
    assert_eq!(status(&a), STOPS);
    let row = a.unread_standing(120).unwrap();
    assert!(row.ends_with("The plan run is stopping."), "{row}");
    let s = screen_of(&mut a, 120, 40);
    show("stopping", &s);
    assert!(
        view_words(&s)
            .contains("Next: The plan run is stopping — a read of the project has to end first"),
        "{s}"
    );
    assert!(!s.contains("Esc stops"), "{s}");
    let (_, now) = crate::view::log_now_row(&a).unwrap();
    assert_eq!(now, "stopping: a read of the project has to end first");

    // The person's own g: made after the read on its way, not on top of it.
    press(&mut a, KeyCode::Char('g'));
    a.request_load(LoadWhy::Key);
    assert!(a.read_later(LoadWhy::Key));
    // The one on its way lands; that other is still asked for.
    assert!(!a.on_loaded(Err(why), LoadWhy::Tick));
    assert!(a.load_request.is_some() && a.loading);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none(), "{}", status(&a));
    assert!(
        last(&a).starts_with(
            "The plan run stopped at u-cache: you pressed Esc. No piece went green. The \
             project could not be read then (parse error in harness.toml: line "
        ),
        "{}",
        last(&a)
    );
    assert!(last(&a).ends_with("what came of u-cache was not known."));
    assert!(!a.read_later(LoadWhy::Key), "the person's read goes on now");
}

/// The same, and the read on its way is good: the run stops as at other
/// times, by the project as it then is, and its way out is said again.
#[test]
fn esc_and_then_a_good_read_is_the_ordinary_stop() {
    let tmp = TmpDir::new("plan-waits-slow-good");
    let (mut a, _log) = started("plan-waits-slow-good", &tmp);
    a.focus = Focus::Files;
    message(&mut a);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    a.tick();
    a.loading = true;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    mistake.mend();
    assert!(a.load_now());
    a.loading = false;
    assert!(a.notice.is_none(), "{}", said(&a));
    // No command of the piece is in hand: it stops now, with its own words.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert!(last(&a).contains("you pressed Esc — "), "{}", last(&a));
    assert!(!last(&a).contains("could not be read"), "{}", last(&a));
}

/// The read after a command's end was good, and one asked for right after it,
/// the person's `g`, fails before the run's next step: nothing says that the
/// project could not be read when the command ended, for it could.
#[test]
fn a_later_read_that_fails_is_not_the_one_after_the_commands_end() {
    for good_first in [true, false] {
        let tag = format!("plan-waits-later-{good_first}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        accepting(&mut a, &log);
        if good_first {
            exits(&mut a, 1);
            assert!(a.load_now());
        }
        let mistake = Mistake::in_config(&a);
        if !good_first {
            exits(&mut a, 1);
        }
        fails(&mut a, LoadWhy::Key);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        mistake.mend();
        lands(&mut a);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        // The run's one piece: the run is over.
        let (id, why) = &a.last_not_moved[0];
        assert_eq!(id, "u-cache");
        assert!(why.starts_with("its Accept did not hold"), "{why}");
        assert_eq!(
            why.contains("the project could not be read when it ended"),
            !good_first,
            "{why}"
        );
    }
}

/// The pieces the last re-check was to take were re-checked in a terminal
/// while the run waited: nothing is left to re-check, and the end goes on to
/// its next step, as it does when none was due.
#[test]
fn nothing_left_to_re_check_after_the_wait_is_the_ends_next_step() {
    let tmp = TmpDir::new("plan-waits-rechecked");
    let (mut a, log) = finishing_run("plan-waits-rechecked", &tmp, RunChoice::Accept);
    at_the_recheck(&mut a, &log);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    mistake.mend();
    lands(&mut a);
    finished_now(&mut a);
    assert!(a.behind_pieces().is_empty());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let run = a.plan_run.as_ref().expect("it goes on");
    assert!(run.recheck.is_none() && run.finishing.is_some());
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
}

/// Between Esc and the stop, the reason of the chat's answer that waits to be
/// judged does not say that it goes on once the project can be read: a stop
/// while it cannot be asks the person instead.
#[test]
fn an_answer_that_waits_is_not_said_to_go_on_once_the_run_is_stopping() {
    let tmp = TmpDir::new("plan-waits-continue");
    let (mut a, log) = started("plan-waits-continue", &tmp);
    at_the_answer(&mut a, &log);
    answers(&mut a, &log);
    assert!(a.asks.waiting.is_some());
    let _mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    let why = |a: &App| a.chat_waits_why(quiet());
    assert_eq!(
        why(&a),
        Some("the chat's migration continues once the project can be read")
    );
    a.loading = true;
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(
        why(&a),
        Some("the chat's migration waits while the run is stopping")
    );
    a.loading = false;
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none() && a.asks.waiting.is_none());
    assert_eq!(why(&a), None);
}

/// The rows of the log on what is waited for, from the `from`th event on.
fn wait_rows(a: &App, from: usize) -> Vec<String> {
    let of = [
        "still waiting",
        "waits until",
        "read again",
        "answered turn",
    ];
    (a.runlog.events.iter().skip(from))
        .filter(|e| of.iter().any(|w| e.words.contains(w)))
        .map(|e| e.words.clone())
        .collect()
}

/// The loop's passes from `from` to `to` minutes after `t0`, one a minute.
/// The run steps while it waits.
fn passes(a: &mut App, t0: Instant, from: u64, to: u64) {
    for m in from..=to {
        let now = t0 + Duration::from_secs(m * 60);
        a.set_frame_clock(now);
        a.log_waits(now);
        // The chat's process is not on this clock: the run would find it
        // silent for too long.
        if a.unread().is_some() {
            assert_eq!(a.plan_run_step(now), Command::None);
        }
        a.expire_notice(now);
    }
}

/// Up to [`at_the_answer`], and the read after the command that stopped for
/// the chat's answer fails: the chat is told nothing yet.
fn at_the_answer_unread(a: &mut App, log: &Path) -> Mistake {
    at_the_rust(a, log);
    rust_try(a, "u-cache", TRY, "in-progress");
    for e in [
        format!(
            r#"{{"k":"turn-start","unit":"u-cache","attempt":"{TRY}","index":1,"kind":"translate","request_key":"0123abcd"}}"#
        ),
        format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/units/u-cache/traces/chat/0123abcd.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
        r#"{"k":"error","kind":"awaiting","message":"waiting"}"#.into(),
    ] {
        event(a, &e);
    }
    let mistake = Mistake::in_config(a);
    exits(a, 1);
    assert!(!a.load_now());
    mistake
}

/// The instant the chat was told the question, and a clock of the screen
/// `minutes` after it.
fn told_at(a: &App) -> Instant {
    a.chat_pause.as_ref().unwrap().told.expect("it was told")
}

fn clock(a: &mut App, t0: Instant, minutes: u64) -> Instant {
    let now = t0 + Duration::from_secs(minutes * 60);
    a.set_frame_clock(now);
    now
}

/// The chat's answer starts its command at `minutes`; the rows since `from`.
fn judged(a: &mut App, t0: Instant, minutes: u64, from: usize) -> Vec<String> {
    let now = clock(a, t0, minutes) + Duration::from_secs(5);
    a.log_waits(now);
    let Command::Spawn(p) = a.chat_step(now) else {
        panic!("its answer is judged: {}", said(a))
    };
    a.on_spawned(&p);
    wait_rows(a, from)
}

const RUN_WAITS: &str = "the plan run waits until the project can be read";

/// The chat's time is from when it was told the question to when its answer
/// came. Told at 0; the read fails at 2 min; the answer comes at 7 min and is
/// kept; the good read is at 480 min: the chat took seven minutes, and that
/// the answer was kept is no time of its own. The run waited from 2 min to
/// 480. While it waits, and once the answer is there, no row says that the
/// chat's answer is waited for.
#[test]
fn the_chats_time_ends_when_its_answer_comes() {
    let tmp = TmpDir::new("plan-waits-log");
    let (mut a, log) = started("plan-waits-log", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    let from = a.runlog.events.len();
    passes(&mut a, t0, 1, 2);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    passes(&mut a, t0, 3, 7);
    answers(&mut a, &log);
    // Kept: nothing of the chat's time grows any more, in no place.
    let p = a.chat_pause.clone().unwrap();
    let seven = Duration::from_secs(7 * 60);
    for minutes in [7, 8, 479] {
        let now = t0 + Duration::from_secs(minutes * 60);
        assert_eq!(a.chat_took(&p, now), Some(seven));
    }
    passes(&mut a, t0, 8, 480);
    assert_eq!(wait_rows(&a, from), [RUN_WAITS]);
    let row = |e: &&runlog::Event| e.words == RUN_WAITS;
    let piece = a.runlog.events.iter().find(row).unwrap().piece.clone();
    assert_eq!(piece.as_deref(), Some("u-cache"));
    mistake.mend();
    lands(&mut a);
    assert_eq!(
        judged(&mut a, t0, 481, from),
        [
            RUN_WAITS,
            "the project can be read again: the plan run goes on, after 478 min 0 s of waiting",
            "the chat answered turn 1 after 7 min 0 s",
        ]
    );
}

/// The same, but the answer comes only after the good read, at 490 min: the
/// chat thought for all that time, and a row says how long so far once the
/// run has gone on.
#[test]
fn the_chats_own_thinking_during_a_wait_is_its_time() {
    let tmp = TmpDir::new("plan-waits-log-thinks");
    let (mut a, log) = started("plan-waits-log-thinks", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    let from = a.runlog.events.len();
    passes(&mut a, t0, 1, 2);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    passes(&mut a, t0, 3, 480);
    assert_eq!(wait_rows(&a, from), [RUN_WAITS]);
    mistake.mend();
    lands(&mut a);
    passes(&mut a, t0, 481, 489);
    let heard = t0 + Duration::from_secs(489 * 60);
    a.chat.heard_at(heard);
    clock(&mut a, t0, 490);
    answers(&mut a, &log);
    let rows = judged(&mut a, t0, 491, from);
    assert_eq!(rows.len(), 5, "{rows:#?}");
    assert_eq!(rows[0], RUN_WAITS);
    assert_eq!(
        rows[1],
        "the project can be read again: the plan run goes on, after 478 min 0 s of waiting"
    );
    let still = "still waiting for the chat's answer to turn 1 —";
    assert!(rows[2].starts_with(&format!("{still} 480 min, heard ")));
    assert!(rows[3].starts_with(&format!("{still} 485 min, heard ")));
    assert_eq!(rows[4], "the chat answered turn 1 after 490 min 0 s");
}

/// A part of an answer is no end of the chat's time: the cockpit takes it at
/// once and the chat writes on; the answer has come with its last part.
#[test]
fn a_part_of_an_answer_does_not_stop_the_chats_time() {
    let tmp = TmpDir::new("plan-waits-log-parts");
    let (mut a, log) = started("plan-waits-log-parts", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    let from = a.runlog.events.len();
    clock(&mut a, t0, 2);
    // The first part of an answer: held, and the chat sends the rest.
    let gen = a.chat.gen;
    let part = json!({"unit": "u-cache", "attempt": TRY, "request_key": "0123abcd", "text": "t",
        "part": 1, "more": true});
    ask_in(&mut a, gen, "r3", "harness_answer", part);
    assert!(!a.chat.held.contains("r3"), "answered at once");
    let p = a.chat_pause.clone().unwrap();
    let three = Duration::from_secs(3 * 60);
    assert_eq!(a.chat_took(&p, t0 + three), Some(three), "it runs on");
    clock(&mut a, t0, 4);
    let last = json!({"unit": "u-cache", "attempt": TRY, "request_key": "0123abcd", "text": "u",
        "part": 2});
    ask_in(&mut a, gen, "r4", "harness_answer", last);
    assert_eq!(
        judged(&mut a, t0, 6, from),
        ["the chat answered turn 1 after 4 min 0 s"]
    );
}

/// The chat's time stands still while the cockpit keeps a request of its, and
/// runs on once that is answered. Told at 0; the read fails at 2 min; the
/// first part of its answer comes at 7 min and is kept; the good read at 480
/// min takes it; the chat writes on, and the last part comes at 482 min: it
/// had the question for nine minutes. The same when what was kept is an
/// answer that is then refused.
#[test]
fn the_chats_time_stands_still_while_its_request_is_kept() {
    let answer = |text: &str, key: &str| json!({"unit": "u-cache", "attempt": TRY, "request_key": key, "text": text});
    let part = |text: &str, n: u64, more: bool| {
        let mut v = answer(text, "0123abcd");
        v["part"] = json!(n);
        v["more"] = json!(more);
        v
    };
    for (tag, first, last) in [
        ("parts", part("t", 1, true), part("u", 2, false)),
        ("refused", answer("t", "ffffffff"), answer("t", "0123abcd")),
    ] {
        let tag = format!("plan-waits-log-still-{tag}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        at_the_answer(&mut a, &log);
        let t0 = told_at(&a);
        let from = a.runlog.events.len();
        passes(&mut a, t0, 1, 2);
        let mistake = Mistake::in_config(&a);
        fails(&mut a, LoadWhy::Tick);
        passes(&mut a, t0, 3, 7);
        let gen = a.chat.gen;
        ask_in(&mut a, gen, "r3", "harness_answer", first);
        assert!(a.chat.held.contains("r3"), "kept");
        passes(&mut a, t0, 8, 480);
        mistake.mend();
        lands(&mut a);
        assert!(!a.chat.held.contains("r3"), "answered with the read");
        let now = clock(&mut a, t0, 481);
        a.log_waits(now);
        assert_eq!(a.chat_answering_now().unwrap().1.unwrap().as_secs() / 60, 8);
        a.open_dialog(Purpose::NewChat);
        let Mode::Dialog(c) = &a.mode else {
            panic!("{:?}", a.mode)
        };
        let body = c.body.join(" ");
        assert!(body.contains("question (8 min so far)"), "{body}");
        a.mode = Mode::Normal;
        clock(&mut a, t0, 482);
        ask_in(&mut a, gen, "r4", "harness_answer", last);
        let rows = judged(&mut a, t0, 483, from);
        assert_eq!(rows.len(), 4, "{rows:#?}");
        assert_eq!(rows[0], RUN_WAITS);
        assert_eq!(
            rows[1],
            "the project can be read again: the plan run goes on, after 478 min 0 s of waiting"
        );
        // The mark it had passed before its request came, none of the wait.
        let still = "still waiting for the chat's answer to turn 1 — 5 min, heard ";
        assert!(rows[2].starts_with(still), "{rows:#?}");
        assert_eq!(rows[3], "the chat answered turn 1 after 9 min 0 s");
    }
}

/// What is on the screen of a chat held for the project goes when the chat is
/// held no longer, though the project still cannot be read: its request was
/// withdrawn and it thinks on, or its reply ended with it.
#[test]
fn nothing_said_of_a_held_chat_outlives_that() {
    for ends in [false, true] {
        let tag = format!("plan-waits-held-over-{ends}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        at_the_answer(&mut a, &log);
        let _mistake = Mistake::in_config(&a);
        fails(&mut a, LoadWhy::Tick);
        answers(&mut a, &log);
        a.open_dialog(Purpose::NewChat);
        let body = |a: &App| {
            let Mode::Dialog(c) = &a.mode else {
                panic!("{:?}", a.mode)
            };
            format!("{} {}", c.title, c.body.join(" "))
        };
        let now = Instant::now();
        a.expire_notice(now);
        assert!(body(&a).contains("waits until the project"), "{}", body(&a));
        let gen = a.chat.gen;
        a.chat.held.remove("r3");
        let request_id = "r3".into();
        a.on_chat_event(ChatEvent::Withdrawn { gen, request_id }, now);
        if ends {
            turn_ends(&mut a);
        }
        a.expire_notice(now);
        let said = body(&a);
        assert!(!said.contains("waits "), "{said}");
        // It answers again, or there is nothing of it to lose but the talk.
        assert_eq!(
            said.contains("is answering u-cache's question"),
            !ends,
            "{said}"
        );
        // And once more: a chat that answered when the dialog opened, and whose
        // reply has ended.
        if !ends {
            turn_ends(&mut a);
            a.expire_notice(now);
            assert!(!body(&a).contains("is answering"), "{}", body(&a));
        }
    }
}

/// A command that is over is not said to be at work: the last good read saw it
/// writing the piece's records, and the read after its end failed.
#[test]
fn a_piece_is_not_busy_once_its_command_is_over() {
    use crate::files::{Busy, UnitState};
    let tmp = TmpDir::new("plan-waits-busy");
    let (mut a, log) = finishing_run("plan-waits-busy", &tmp, RunChoice::Accept);
    accepting(&mut a, &log);
    let state = |a: &App| {
        let u = a.snapshot.units.iter().position(|u| u.unit.id == "u-cache");
        a.files.units[u.unwrap()].state.clone()
    };
    // As a read while it runs finds the lock and the piece.
    let lock = Ledger::new(&a.config.target).lock_path();
    let holder = json!({"pid": std::process::id(), "command": format!("promote u-cache {TRY}"),
        "started": "2026-12-27T00:00:00Z"});
    std::fs::write(&lock, format!("{holder}\n")).unwrap();
    a.refresh_holder();
    let at_work = harness_core::status::live_holder(&Ledger::new(&a.config.target)).unwrap();
    for u in &mut a.snapshot.units {
        if u.unit.id == "u-cache" {
            u.report.write_in_flight = at_work.clone();
        }
    }
    a.files = crate::files::build(&a.snapshot, &a.walk);
    let busy = UnitState::Busy(Busy::Accepting {
        attempt: TRY.into(),
    });
    assert_eq!(state(&a), busy);
    // A read that fails while it runs: it still does.
    let _mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    assert_eq!(state(&a), busy);
    // It ends, as a command does: the lock's line is emptied.
    std::fs::write(&lock, "").unwrap();
    exits(&mut a, 3);
    assert!(!a.load_now());
    assert_ne!(state(&a), busy);
    assert!(a.holder.is_none(), "{:?}", a.holder);
}

/// The chat's reply ended without an answer while the run waited: the run
/// settles that at its next step, and no row before it says that the chat's
/// answer is still waited for.
#[test]
fn a_reply_that_ended_is_not_waited_for_in_the_log() {
    let tmp = TmpDir::new("plan-waits-log-over");
    let (mut a, log) = started("plan-waits-log-over", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    let from = a.runlog.events.len();
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    turn_ends(&mut a);
    passes(&mut a, t0, 1, 20);
    mistake.mend();
    lands(&mut a);
    let now = clock(&mut a, t0, 21);
    a.log_waits(now);
    let rows = wait_rows(&a, from);
    assert!(rows.len() == 2 && rows[0] == RUN_WAITS, "{rows:#?}");
    assert!(rows[1].starts_with("the project can be read again"));
}

/// A chat that was never told, and answers all the same (it can read the
/// question by itself): how long it took is not known, and no time is said.
#[test]
fn no_time_is_said_of_a_chat_that_was_not_told() {
    let tmp = TmpDir::new("plan-waits-log-untimed");
    let (mut a, log) = started("plan-waits-log-untimed", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    a.chat_pause.as_mut().unwrap().told = None;
    let from = a.runlog.events.len();
    clock(&mut a, t0, 7);
    answers(&mut a, &log);
    assert_eq!(judged(&mut a, t0, 8, from), ["the chat answered turn 1"]);
}

/// The person stops the chat while its command runs: how that ended goes with
/// their next message, and the chat's time begins there.
#[test]
fn a_chat_told_with_a_later_message_is_timed_from_it() {
    let tmp = TmpDir::new("plan-waits-log-later");
    let (mut a, log) = started("plan-waits-log-later", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = told_at(&a);
    // As it is when a Stop was on its way as the command ended.
    a.chat_pause.as_mut().unwrap().told = None;
    let gen = a.chat.gen;
    a.asks.unsent.push((gen, "OUTCOME".into()));
    let from = a.runlog.events.len();
    let p = a.chat_pause.clone().unwrap();
    let hour = t0 + Duration::from_secs(3600);
    assert_eq!(a.chat_took(&p, hour), None, "not told: no time of its own");
    clock(&mut a, t0, 30);
    a.log_waits(t0 + Duration::from_secs(30 * 60));
    assert_eq!(wait_rows(&a, from), Vec::<String>::new());
    a.chat.input.insert("go on");
    a.chat_send(Instant::now());
    assert_eq!(told_at(&a), t0 + Duration::from_secs(30 * 60));
    assert!(a.asks.unsent.is_empty());
}

/// The second way in: the read right after the command that stopped for the
/// chat's answer fails, so the chat is not even told. Its time begins when it
/// is. A read that fails for one moment leaves no row.
#[test]
fn the_chats_time_begins_once_it_is_told() {
    let tmp = TmpDir::new("plan-waits-log-untold");
    let (mut a, log) = started("plan-waits-log-untold", &tmp);
    let mistake = at_the_answer_unread(&mut a, &log);
    let t0 = a.chat_pause.as_ref().unwrap().since;
    let from = a.runlog.events.len();
    a.log_waits(t0 + Duration::from_secs(2));
    assert_eq!(wait_rows(&a, from), Vec::<String>::new(), "one moment");
    passes(&mut a, t0, 1, 40);
    assert_eq!(
        wait_rows(&a, from),
        ["the plan run waits until the project can be read"]
    );
    mistake.mend();
    lands(&mut a);
    assert!(told(&log, "r2", "awaiting"));
    assert_eq!(told_at(&a), t0 + Duration::from_secs(40 * 60));
    passes(&mut a, t0, 41, 44);
    assert_eq!(wait_rows(&a, from).len(), 2, "{:#?}", wait_rows(&a, from));
    passes(&mut a, t0, 45, 46);
    let rows = wait_rows(&a, from);
    assert!(
        rows[2].starts_with("still waiting for the chat's answer to turn 1 — 5 min, heard"),
        "{rows:#?}"
    );
}

/// A pass that comes late, five minutes of the chat's own time gone just
/// before the wait: no row on the chat's answer while the run waits.
#[test]
fn a_late_pass_says_nothing_of_the_chat_while_the_run_waits() {
    let tmp = TmpDir::new("plan-waits-log-late");
    let (mut a, log) = started("plan-waits-log-late", &tmp);
    at_the_answer(&mut a, &log);
    let t0 = a.chat_pause.as_ref().unwrap().since;
    let from = a.runlog.events.len();
    let _mistake = Mistake::in_config(&a);
    a.set_frame_clock(t0 + Duration::from_secs(6 * 60));
    fails(&mut a, LoadWhy::Tick);
    passes(&mut a, t0, 7, 20);
    assert_eq!(
        wait_rows(&a, from),
        ["the plan run waits until the project can be read"]
    );
}

/// A wait of under five seconds leaves neither row, not the second alone.
#[test]
fn a_wait_of_a_moment_leaves_no_row() {
    let tmp = TmpDir::new("plan-waits-log-moment");
    let (mut a, _log) = started("plan-waits-log-moment", &tmp);
    message(&mut a);
    let from = a.runlog.events.len();
    let t0 = Instant::now();
    clock(&mut a, t0, 0);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    let now = t0 + Duration::from_secs(4);
    a.set_frame_clock(now);
    a.log_waits(now);
    mistake.mend();
    lands(&mut a);
    a.log_waits(now);
    assert_eq!(wait_rows(&a, from), Vec::<String>::new());
}

/// The person stops the run while it waits: the stop's own row says so, and
/// none says that the run goes on. Paused for the usage limit, the run does
/// not wait for the project alone, and the log does not say so.
#[test]
fn a_stopped_run_is_not_said_to_go_on_in_the_log() {
    let tmp = TmpDir::new("plan-waits-log-stop");
    let (mut a, _log) = started("plan-waits-log-stop", &tmp);
    message(&mut a);
    let from = a.runlog.events.len();
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    let t0 = Instant::now();
    passes(&mut a, t0, 1, 3);
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    mistake.mend();
    lands(&mut a);
    assert_eq!(
        wait_rows(&a, from),
        ["the plan run waits until the project can be read"]
    );
}

/// Stopped while a read is on its way, and that read is good: the run waited
/// for the project and ends at its next step. The log says how long it waited
/// and not that it goes on.
#[test]
fn a_run_stopped_before_a_good_read_waited_and_does_not_go_on() {
    let tmp = TmpDir::new("plan-waits-log-esc-good");
    let (mut a, _log) = started("plan-waits-log-esc-good", &tmp);
    message(&mut a);
    let from = a.runlog.events.len();
    let t0 = Instant::now();
    clock(&mut a, t0, 0);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    passes(&mut a, t0, 1, 3);
    a.loading = true;
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "it waits for the read on its way");
    a.loading = false;
    mistake.mend();
    lands(&mut a);
    a.log_waits(a.screen_now());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        wait_rows(&a, from),
        [
            RUN_WAITS,
            "the project can be read again: the plan run waited 3 min 0 s for it",
        ]
    );
}

/// While what the chat asked for is kept until the project can be read, no
/// place says that it is answering, or for how long: the piece's row, its
/// card, its try, the chat's title, the status row, the log's live row, the
/// dialogs that would stop it, an act on the piece. With the read each says
/// again what is so.
#[test]
fn no_place_says_that_a_chat_held_for_the_project_is_answering() {
    use crate::files::UnitState;
    for untold in [false, true] {
        let tag = format!("plan-waits-held-{untold}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        a.chat_pause = None;
        let state = |a: &mut App| {
            a.sync_chat_answering();
            let u = a.snapshot.units.iter().position(|u| u.unit.id == "u-cache");
            a.files.units[u.unwrap()].state.clone()
        };
        let card = |a: &App| {
            let sel = Selection::Unit("u-cache".into());
            crate::explain::explain(a, &sel).card.join("\n")
        };
        let dialogs = |a: &mut App| -> Vec<String> {
            let mut all = Vec::new();
            for p in [
                Purpose::Quit,
                Purpose::NewChat,
                Purpose::Switch(Action::BackToProject),
            ] {
                a.open_dialog(p);
                let Mode::Dialog(c) = &a.mode else {
                    panic!("{:?}", a.mode)
                };
                all.push(format!("{} {}", c.title, c.body.join(" ")));
                a.mode = Mode::Normal;
            }
            all
        };
        let mistake = if untold {
            at_the_answer_unread(&mut a, &log)
        } else {
            at_the_answer(&mut a, &log);
            assert_eq!(state(&mut a), UnitState::ChatAnswering);
            // It thinks while the project cannot be read: that is so. It has
            // had the question for ten minutes, the last eight in the wait.
            let now = Instant::now();
            let ago = |minutes: u64| now - Duration::from_secs(minutes * 60 + 5);
            a.chat_pause.as_mut().unwrap().told = Some(ago(10));
            a.now = ago(8);
            a.set_frame_clock(ago(8));
            let mistake = Mistake::in_config(&a);
            fails(&mut a, LoadWhy::Tick);
            assert_eq!(state(&mut a), UnitState::ChatAnswering);
            assert!(card(&a).contains("the chat is answering its question"));
            for d in dialogs(&mut a) {
                assert!(d.contains("question (10 min so far)"), "{d}");
            }
            // A card and a dialog opened then say what is so later.
            a.select(Selection::Unit("u-cache".into()));
            a.open_explain(None);
            answers(&mut a, &log);
            a.expire_notice(Instant::now());
            let Mode::Explain { lines, .. } = &a.mode else {
                panic!("{:?}", a.mode)
            };
            let open = lines.join("\n");
            assert!(!open.contains("is answering"), "{open}");
            assert!(open.contains("its question waits until the project can be read"));
            a.mode = Mode::Normal;
            assert_eq!(state(&mut a), UnitState::WaitsForProject);
            assert!(!card(&a).contains("is answering"), "{}", card(&a));
            assert_eq!(a.chat_word("u-cache"), Some("waits for the project"));
            for d in dialogs(&mut a) {
                assert!(d.contains("waits for the project?"), "{d}");
                assert!(
                    d.contains(
                        "The chat waits until the project can be read, with u-cache's question. "
                    ),
                    "{d}"
                );
            }
            assert_eq!(
                a.hand_edit_target(),
                Err(crate::menu::CHAT_HELD_PIECE.to_string())
            );
            let why = a.question_open_refusal().unwrap();
            assert!(!why.contains("is answering"), "{why}");
            assert!(
                why.contains("(it waits until the project can be read)"),
                "{why}"
            );
            mistake
        };
        for d in dialogs(&mut a) {
            assert!(!d.contains("answering") && !d.contains("so far)"), "{d}");
        }
        a.mode = Mode::Normal;
        a.chat_column = true;
        a.focus = Focus::Files;
        let now = Instant::now();
        a.set_frame_clock(now);
        assert_eq!(
            crate::view::chat_heartbeat(&a).unwrap(),
            "The chat waits until the project can be read — then turn 1 for u-cache goes on"
        );
        assert_eq!(
            crate::view::log_now_row(&a).unwrap().1,
            "waiting until the project can be read — then turn 1 goes on"
        );
        let s = screen_of(&mut a, 200, 40);
        assert!(s.contains("Chat — waiting for the project"), "{s}");
        assert!(!s.contains("answering") && !s.contains("thinking"), "{s}");
        // An open dialog follows the read.
        a.open_dialog(Purpose::NewChat);
        mistake.mend();
        lands(&mut a);
        a.expire_notice(now);
        let Mode::Dialog(c) = &a.mode else {
            panic!("{:?}", a.mode)
        };
        let body = c.body.join(" ");
        assert!(!body.contains("waits until"), "{body}");
        a.mode = Mode::Normal;
        assert!(!a.piece_waits_for_project("u-cache"));
    }
}

/// The chat's reply ended while the run waits, its question open: that is the
/// run's to settle once it goes on. The row does not say that the piece waits
/// for the person, and the status row and the log's live row say what the run
/// waits for, not that a new chat would help (it would stop the run).
#[test]
fn a_reply_that_ended_while_the_run_waits_is_the_runs() {
    use crate::files::UnitState;
    let tmp = TmpDir::new("plan-waits-reply-over");
    let (mut a, log) = started("plan-waits-reply-over", &tmp);
    at_the_answer(&mut a, &log);
    let _mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    turn_ends(&mut a);
    a.sync_chat_answering();
    let u = a.snapshot.units.iter().position(|u| u.unit.id == "u-cache");
    assert_eq!(a.files.units[u.unwrap()].state, UnitState::WaitsForProject);
    assert_eq!(crate::view::chat_heartbeat(&a).as_deref(), Some(WAITS));
    assert_eq!(
        crate::view::log_now_row(&a).unwrap().1,
        "waiting until the project can be read"
    );
}

/// Leaving the tool's screen stops a run of the plan that has sent nothing
/// yet, with no conversation to ask about: the Project view has no run. It
/// says so there, with what was not known while the project cannot be read.
#[test]
fn leaving_the_tools_screen_stops_a_run_that_sent_nothing() {
    for reads in [true, false] {
        let tag = format!("plan-waits-leave-{reads}");
        let tmp = TmpDir::new(&tag);
        let (mut a, _log) = started(&tag, &tmp);
        a.chat.new_chat(Instant::now());
        assert!(!a.chat.has_conversation());
        a.project = Some(crate::app::project_view::ProjectState {
            shown: false,
            ..crate::app::project_view::ProjectState::read(&a.config.target)
        });
        let _mistake = (!reads).then(|| Mistake::in_config(&a));
        if !reads {
            fails(&mut a, LoadWhy::Tick);
        }
        a.choose(&crate::menu::item("Back", Action::BackToProject, None));
        assert!(a.in_project_view(), "{:?}", a.mode);
        assert!(a.plan_run.is_none());
        let said = said(&a);
        assert!(
            said.starts_with("The plan run stopped at u-cache: you left the tool's screen"),
            "{said}"
        );
        assert_eq!(said.contains("could not be read then"), !reads, "{said}");
        let row = a.runlog.events.iter().rfind(|e| e.words == said);
        assert!(row.is_some(), "the log says it too");
        a.expire_notice(Instant::now());
        assert!(a.notice.is_some(), "it stays its time");
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(!a.chat.has_conversation(), "nothing was sent");
    }
}

/// Leaving the tool's screen with something of the chat's still untold: the
/// screen is left only with that chat ended, so that no chat waits for an
/// outcome where no read would tell it. The command had ended, and the read
/// after its end has failed while the run waits, or is only asked for yet.
#[test]
fn leaving_the_tools_screen_leaves_no_chat_that_waits_to_be_told() {
    for failed in [true, false] {
        let tag = format!("plan-waits-leave-owed-{failed}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        a.project = Some(crate::app::project_view::ProjectState {
            shown: false,
            ..crate::app::project_view::ProjectState::read(&a.config.target)
        });
        at_the_test_program(&mut a, &log);
        // While the command runs the screen is not left.
        a.choose(&crate::menu::item("Back", Action::BackToProject, None));
        assert!(!a.in_project_view() && matches!(a.mode, Mode::Normal));
        exits(&mut a, 1);
        let _mistake = Mistake::in_config(&a);
        if failed {
            fails(&mut a, LoadWhy::Reaped);
        }
        assert!(!a.asks.outcome.is_empty(), "it is owed");
        a.choose(&crate::menu::item("Back", Action::BackToProject, None));
        assert!(!a.in_project_view(), "it asks: the chat ends with it");
        a.leave_tool(true);
        assert!(a.in_project_view() && a.plan_run.is_none());
        assert!(!a.chat.has_conversation(), "no chat waits for it");
    }
}

/// What a command came to is said by a read that began after it ended: a good
/// one that began before leaves the read after the end to be made, and the
/// chat untold.
#[test]
fn a_read_begun_before_the_end_leaves_the_one_after_it_to_be_made() {
    let tmp = TmpDir::new("plan-waits-end-to-read");
    let (mut a, log) = started("plan-waits-end-to-read", &tmp);
    at_the_test_program(&mut a, &log);
    a.loading = true;
    exits(&mut a, 1);
    let good = || crate::load::read(&a.config.target).unwrap();
    let (before, after) = (good(), good());
    assert!(a.on_loaded(Ok(before), LoadWhy::Tick));
    assert!(a.end_to_read && !a.asks.outcome.is_empty());
    assert!(a.on_loaded(Ok(after), LoadWhy::Reaped));
    assert!(!a.end_to_read && a.asks.outcome.is_empty());
}

/// The piece's row while its run is stopping, in a window of 80 columns: the
/// words whole, and after the stop those of what the chat's kept request
/// waits for.
#[test]
fn a_stopping_runs_piece_says_so_whole_in_80_columns() {
    let tmp = TmpDir::new("plan-waits-row");
    let (mut a, log) = started("plan-waits-row", &tmp);
    a.focus = Focus::Files;
    at_the_answer(&mut a, &log);
    let mistake = Mistake::in_config(&a);
    fails(&mut a, LoadWhy::Tick);
    // The chat's answer is kept: nothing goes on before a read is good.
    answers(&mut a, &log);
    let s = screen_of(&mut a, 80, 40);
    assert!(s.contains("⚑ u-cache waits for the project"), "{s}");
    // Esc, a read on its way: whether it goes on at all is not known yet.
    a.loading = true;
    a.plan_run_esc();
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let s = screen_of(&mut a, 80, 40);
    assert!(s.contains("⚑ u-cache the run is stopping"), "{s}");
    // That read has failed and the run is over; the answer is still kept, and
    // is asked of the person's project with the first good read.
    fails(&mut a, LoadWhy::Tick);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none(), "{}", status(&a));
    let s = screen_of(&mut a, 80, 40);
    assert!(s.contains("⚑ u-cache waits for the project"), "{s}");
    mistake.mend();
    lands(&mut a);
    let s = screen_of(&mut a, 80, 40);
    assert!(s.contains("⚑ u-cache the chat is answering"), "{s}");
}

/// The run stopping: its piece's question asked, the project unread, the
/// chat's answer kept, and Esc with a read on its way.
fn stopping_with_an_answer_kept(a: &mut App, log: &Path) -> Mistake {
    a.focus = Focus::Files;
    at_the_answer(a, log);
    // Two tries that the person could accept: the piece's menu offers them.
    for id in ["a-111111111111", "a-222222222222"] {
        rust_try(a, "u-cache", id, "green");
    }
    lands(a);
    let mistake = Mistake::in_config(a);
    fails(a, LoadWhy::Tick);
    answers(a, log);
    a.loading = true;
    a.plan_run_esc();
    assert!(a.run_stops());
    // A frame: the row and the card go by the state it finds.
    a.select(Selection::Unit("u-cache".into()));
    screen_of(a, 120, 40);
    mistake
}

/// What an open menu or card says of the piece while its run is stopping does
/// not outlive that. The menu greys the piece's tries with the question (its
/// other acts with the run itself); once the run is over, or the project is
/// read, the reason is the one that the menu gives when it is opened then. The
/// card stays and is made again once the run is over; a good read closes it,
/// since its head said why the project cannot be read.
#[test]
fn nothing_said_of_a_stopping_runs_piece_outlives_that() {
    const STOPS: &str = "this piece's question waits while the plan run is stopping";
    for good in [false, true] {
        for card in [false, true] {
            let tag = format!("plan-waits-stops-over-{good}-{card}");
            let tmp = TmpDir::new(&tag);
            let (mut a, log) = started(&tag, &tmp);
            let mistake = stopping_with_an_answer_kept(&mut a, &log);
            let tries = |a: &App| {
                let Mode::Menu(m) = &a.mode else {
                    panic!("no menu: {:?}", a.mode)
                };
                let it = |i: &&crate::menu::Item| matches!(i.action, Action::ChooseAttempt(_));
                m.items.iter().find(it).unwrap().greyed.clone()
            };
            let says = |a: &App| match &a.mode {
                Mode::Explain { title, lines, .. } if title == "u-cache" => lines.join("\n"),
                m => panic!("no card: {m:?}"),
            };
            press(
                &mut a,
                if card {
                    KeyCode::Char('i')
                } else {
                    KeyCode::Enter
                },
            );
            a.expire_notice(Instant::now());
            match card {
                // The run is stopping, and what comes of the question waits.
                true => assert!(
                    says(&a).contains("Now: its question waits while"),
                    "{}",
                    says(&a)
                ),
                false => assert!(tries(&a).is_some_and(|why| why.starts_with(STOPS))),
            }
            // The read ends, and the run with it, or goes on to its ordinary
            // stop.
            let _mistake = match good {
                true => {
                    mistake.mend();
                    lands(&mut a);
                    None
                }
                false => {
                    fails(&mut a, LoadWhy::Tick);
                    Some(mistake)
                }
            };
            assert_eq!(a.plan_run_step(quiet()), Command::None);
            assert_eq!(a.plan_run.is_none(), !good);
            a.expire_notice(Instant::now());
            if card && good {
                assert!(matches!(a.mode, Mode::Normal), "{:?}", a.mode);
            } else if card {
                // The answer is still kept: with the first good read it goes on.
                let now = says(&a);
                assert!(
                    now.contains("Now: its question waits until the project"),
                    "{now}"
                );
                assert!(!now.contains("stopping"), "{now}");
            } else {
                let open = tries(&a);
                assert!(
                    !open.as_ref().is_some_and(|why| why.contains("stopping")),
                    "{open:?}"
                );
                press(&mut a, KeyCode::Esc);
                press(&mut a, KeyCode::Enter);
                assert_eq!(open, tries(&a), "as it is offered now");
            }
        }
    }
}

/// How a command of the chat's ended is owed while the run is stopping: the
/// command that posed the piece's question ended, the read after it failed,
/// and Esc came with the next read on its way. Until that has ended the piece
/// is said to wait for the run; then the chat is told at once that the project
/// could not be read, nothing of it is kept, and it is at the question.
#[test]
fn a_chat_told_at_the_stop_is_at_the_question_though_the_project_is_unread() {
    let tmp = TmpDir::new("plan-waits-told-at-stop");
    let (mut a, log) = started("plan-waits-told-at-stop", &tmp);
    a.focus = Focus::Files;
    at_the_rust(&mut a, &log);
    rust_try(&mut a, "u-cache", TRY, "in-progress");
    // The try is on the list before the mistake is saved.
    lands(&mut a);
    for line in [
        format!(
            r#"{{"k":"turn-start","unit":"u-cache","attempt":"{TRY}","index":1,"kind":"translate","request_key":"0123abcd"}}"#
        ),
        format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/units/u-cache/traces/chat/0123abcd.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
        r#"{"k":"error","kind":"awaiting","message":"waiting"}"#.into(),
    ] {
        event(&mut a, &line);
    }
    let _mistake = Mistake::in_config(&a);
    exits(&mut a, 1);
    fails(&mut a, LoadWhy::Reaped);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(!a.asks.outcome.is_empty() && a.plan_run.is_some());
    a.loading = true;
    a.plan_run_esc();
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.run_stops());
    a.select(Selection::Unit("u-cache".into()));
    let places = |a: &mut App| {
        a.expire_notice(Instant::now());
        a.chat_column = true;
        let s = screen_of(a, 220, 50);
        let card = crate::explain::explain(a, &a.selection.clone()).card;
        (s, card.join("\n"))
    };

    // Stopping: the chat waits to be told, and nothing is told before the read
    // has ended.
    let (s, card) = places(&mut a);
    assert!(s.contains("⚑ u-cache the run is stopping"), "{s}");
    assert!(s.contains("Chat — waiting for the project"), "{s}");
    assert!(
        card.contains("Now: its question waits while the plan run is stopping"),
        "{card}"
    );
    assert!(!card.contains("is answering"), "{card}");
    no_denial(&log, "r2");

    // That read failed too: the run is over, and the chat has been told.
    fails(&mut a, LoadWhy::Tick);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none() && a.unread().is_some());
    assert!(a.asks.outcome.is_empty(), "nothing is owed");
    assert!(told(&log, "r2", "awaiting"));
    let (s, card) = places(&mut a);
    assert!(s.contains("⚑ u-cache the chat is answering"), "{s}");
    assert!(s.contains("Chat — thinking"), "{s}");
    assert!(
        card.contains("Now: the chat is answering its question"),
        "{card}"
    );
    assert!(
        !s.contains("the run is stopping") && !card.contains("stopping"),
        "{s}\n{card}"
    );
}

/// A `g` in the pass in which a command ends is answered by the read after
/// that end: the person is told that the project was read again. That read by
/// itself, asked for by the command's end alone, says nothing of the kind.
#[test]
fn a_g_with_a_commands_end_is_told_that_it_read_again() {
    for g in [true, false] {
        let tag = format!("plan-waits-g-at-end-{g}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        at_the_test_program(&mut a, &log);
        exits(&mut a, 1);
        a.notice = None;
        if g {
            a.request_load(LoadWhy::Key);
        }
        let why = a.read_to_start().expect("the read after the end");
        let read = crate::load::read(&a.config.target).unwrap();
        assert!(a.on_loaded(Ok(read), why));
        let told = a.notice.as_ref().is_some_and(|n| n.text == "re-read");
        assert_eq!(told, g, "{}", said(&a));
        assert!(a.asks.outcome.is_empty(), "and the chat heard how it ended");
    }
}
