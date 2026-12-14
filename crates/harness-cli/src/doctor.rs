//! `harness doctor` (docs/SCHEMAS.md "`harness doctor`"): a check-up of
//! this computer. It needs no project, takes no lock, reads no project,
//! changes nothing on the computer and leaves no file behind; it says one
//! plain line per thing a migration needs and one line saying whether this
//! computer is ready. The probes are the oracle's
//! (`harness_oracle::check_computer`); the words and the exit code here are
//! a pure function of what they found ([`words`]).

use crate::{out, report};
use anyhow::Result;
use harness_core::text::safe_line;
use harness_oracle::{CompanionState, DoctorCheck, Finding, Found, Step};
use serde::Serialize;

/// How a check stands, as the screen says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// It is there and works.
    Ok,
    /// A migration needs it and it is missing or broken.
    Missing,
    /// Said, never failing: not available, not checked, or worth knowing.
    Note,
}

impl State {
    /// The fixed word a reader scans for.
    pub(crate) fn word(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Missing => "MISSING",
            State::Note => "note",
        }
    }
}

/// One check's line, before the `doctor: ` prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    /// The check.
    pub(crate) check: DoctorCheck,
    /// How it stands.
    pub(crate) state: State,
    /// The thing in plain words, a dash, and the finding.
    pub(crate) words: String,
}

/// Everything the command says, and its exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words {
    /// One line per check, in order.
    pub(crate) lines: Vec<Line>,
    /// How many things are missing.
    pub(crate) missing: usize,
    /// The last line, after `doctor: `.
    pub(crate) last: String,
    /// 0 when ready, 1 when something is missing.
    pub(crate) exit: u8,
}

/// Most characters of one line of a tool's output shown.
const EXCERPT_LINE: usize = 160;
/// Most lines of a tool's output shown.
const EXCERPT_LINES: usize = 3;

/// The words for `findings`; `mac` picks the way out by system.
pub(crate) fn words(findings: &[Finding], mac: bool) -> Words {
    let lines: Vec<Line> = findings.iter().map(|f| line(f, mac)).collect();
    let missing = lines.iter().filter(|l| l.state == State::Missing).count();
    let last = match missing {
        0 => "this computer is ready to migrate a C program".to_string(),
        1 => "1 thing is missing; fix it and run harness doctor again".to_string(),
        n => format!("{n} things are missing; fix them and run harness doctor again"),
    };
    Words {
        lines,
        missing,
        last,
        exit: u8::from(missing > 0),
    }
}

/// The thing a check looks at, in plain words.
fn thing(check: DoctorCheck) -> &'static str {
    match check {
        DoctorCheck::CCompiler => "the C compiler",
        DoctorCheck::MemoryChecks => "the C compiler's memory checks",
        DoctorCheck::Rust => "Rust",
        DoctorCheck::Together => "C and Rust together",
        DoctorCheck::Nm => "the symbol reader (nm)",
        DoctorCheck::SafetyBox => "the safety box",
        DoctorCheck::Chat => "the chat's program (claude)",
        DoctorCheck::Companions => "the cockpit and the chat's helper",
    }
}

/// The way out when the C compiler (or `nm`, which comes with it) is
/// missing.
fn c_way_out(mac: bool) -> &'static str {
    if mac {
        "install Apple's developer tools: xcode-select --install"
    } else {
        "install clang or gcc (on Debian or Ubuntu: sudo apt install build-essential)"
    }
}

/// One check's line.
fn line(finding: &Finding, mac: bool) -> Line {
    let check = finding.check;
    let (state, said) = match (&finding.found, check) {
        (Found::NotChecked(needs), _) => (
            State::Note,
            format!(
                "not checked: it needs {}",
                needs
                    .iter()
                    .map(|c| thing(*c))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
        ),
        (Found::SafetyBox(true), _) => (
            State::Ok,
            "on: a project's code and a model's code are built and run with no network and no \
             way to write outside their work folders"
                .to_string(),
        ),
        (Found::SafetyBox(false), _) => (
            State::Note,
            "not available on this system: commands that build or run code need \
             --allow-unsandboxed, which runs a project's code and a model's code with your own \
             rights"
                .to_string(),
        ),
        (Found::Companions(found), _) => companions(found),
        (Found::Works(line), DoctorCheck::CCompiler | DoctorCheck::Rust | DoctorCheck::Chat) => {
            (State::Ok, excerpt(line))
        }
        (Found::Works(_), DoctorCheck::Together) => (
            State::Ok,
            "a small C program calling Rust builds and runs".to_string(),
        ),
        (Found::Works(_), DoctorCheck::Nm) => (State::Ok, "found".to_string()),
        (Found::Works(_), _) => (State::Ok, String::new()),
        (problem, DoctorCheck::Chat) => (State::Note, chat_problem(problem)),
        (problem, _) => (
            if check.required() {
                State::Missing
            } else {
                State::Note
            },
            problem_words(check, problem, mac),
        ),
    };
    let words = if said.is_empty() {
        thing(check).to_string()
    } else {
        format!("{}: {said}", thing(check))
    };
    Line {
        check,
        state,
        words: format!("{} — {words}", state.word()),
    }
}

/// What a required check's problem says, with its way out.
fn problem_words(check: DoctorCheck, found: &Found, mac: bool) -> String {
    let what = match found {
        Found::NotFound(program) => format!("{program} not found"),
        Found::NoToolchain(name) => return harness_oracle::missing_toolchain_sentence(name),
        Found::Failed { step, printed } => format!("{}: {}", step_failed(step), excerpt(printed)),
        Found::TimedOut { step, secs } => {
            format!("{} did not finish within {secs} s", step_words(step))
        }
        // Handled by the caller; said plainly all the same.
        _ => "not as expected".to_string(),
    };
    let way_out = match check {
        DoctorCheck::CCompiler | DoctorCheck::Nm => c_way_out(mac).to_string(),
        DoctorCheck::MemoryChecks => "the judge builds the C with them to catch memory \
                                      mistakes, and clang has them"
            .to_string(),
        DoctorCheck::Rust => "install Rust from https://rustup.rs".to_string(),
        _ => String::new(),
    };
    if way_out.is_empty() {
        what
    } else {
        format!("{what}; {way_out}")
    }
}

/// A step, as the subject of a sentence.
fn step_words(step: &Step) -> String {
    match step {
        Step::Version(program) => format!("`{program} --version`"),
        Step::Build => "building a small C program with them".to_string(),
        Step::RustBuild => "building a small Rust library".to_string(),
        Step::Link => "linking a small C program with the Rust library".to_string(),
        Step::Run | Step::Output { .. } => "running the small program".to_string(),
    }
}

/// A failed step, said.
fn step_failed(step: &Step) -> String {
    match step {
        Step::Output { expected } => {
            format!("the small program did not print `{expected}`; it printed")
        }
        Step::Run => "the small program did not run clean".to_string(),
        other => format!("{} failed", step_words(other)),
    }
}

/// The chat's program's problem: a note, never failing.
fn chat_problem(found: &Found) -> String {
    let what = match found {
        Found::NotFound(_) => "not found".to_string(),
        Found::Failed { printed, .. } => {
            format!("`claude --version` did not work ({})", excerpt(printed))
        }
        Found::TimedOut { secs, .. } => {
            format!("`claude --version` did not answer within {secs} s")
        }
        _ => "not as expected".to_string(),
    };
    format!("{what}: the cockpit's chat is off without it; everything else works")
}

/// The other two programs' line.
fn companions(found: &[harness_oracle::Companion]) -> (State, String) {
    let mut problems = Vec::new();
    for c in found {
        let path = format!("cargo install --locked --path crates/{}", c.program);
        match &c.state {
            CompanionState::Same => {}
            CompanionState::NotFound => problems.push(format!(
                "{} not found: install it from the RuHarness folder with {path}",
                c.program
            )),
            CompanionState::BuiltBefore => problems.push(format!(
                "{} was built before this harness: install it again from the RuHarness folder \
                 with {path}",
                c.program
            )),
            CompanionState::OtherVersion(said) => problems.push(format!(
                "{} says {}, not this harness's version: install it again from the RuHarness \
                 folder with {path}",
                c.program,
                if said.is_empty() {
                    "nothing".to_string()
                } else {
                    format!("`{}`", excerpt(said))
                }
            )),
        }
    }
    if problems.is_empty() {
        (
            State::Ok,
            "installed, and neither was built before this harness".to_string(),
        )
    } else {
        (State::Note, problems.join("; "))
    }
}

/// A tool's output as one safe, bounded piece of a line: its first
/// [`EXCERPT_LINES`] non-empty lines, each cut at [`EXCERPT_LINE`]
/// characters and made safe to show, joined with ` / `.
pub(crate) fn excerpt(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return "it printed nothing".to_string();
    }
    let mut shown: Vec<String> = lines
        .iter()
        .take(EXCERPT_LINES)
        .map(|l| {
            let cut: String = l.chars().take(EXCERPT_LINE).collect();
            let more = if l.chars().count() > EXCERPT_LINE {
                "…"
            } else {
                ""
            };
            format!("{}{more}", safe_line(&cut))
        })
        .collect();
    if lines.len() > EXCERPT_LINES {
        shown.push("…".to_string());
    }
    shown.join(" / ")
}

/// `harness doctor`: the check-up, its lines, its events; exit 0 when the
/// computer is ready, 1 when something is missing.
pub(crate) fn cmd_doctor() -> Result<u8> {
    let exe = std::env::current_exe().ok();
    let up = harness_oracle::check_computer(&harness_oracle::DoctorOptions {
        exe: exe.as_deref(),
        version: env!("CARGO_PKG_VERSION"),
    })?;
    let said = words(&up.findings, cfg!(target_os = "macos"));
    for line in &said.lines {
        out(format!("doctor: {}", line.words));
        report::event(&CheckEvent {
            k: "doctor-check",
            name: line.check.name(),
            state: line.state.word(),
            required: line.check.required(),
            words: &line.words,
        });
    }
    report::event(&DoneEvent {
        k: "doctor",
        ready: said.missing == 0,
        missing: said.missing,
        words: &said.last,
    });
    out(format!("doctor: {}", said.last));
    Ok(said.exit)
}

/// `doctor-check`: one check of the check-up.
#[derive(Serialize)]
struct CheckEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The check's name (`c-compiler`, `memory-checks`, `rust`,
    /// `c-and-rust`, `nm`, `safety-box`, `chat`, `cockpit`).
    name: &'static str,
    /// `ok`, `MISSING` or `note`.
    state: &'static str,
    /// Whether a migration needs it.
    required: bool,
    /// The line as printed, after `doctor: `.
    words: &'a str,
}

/// `doctor`: the check-up's result.
#[derive(Serialize)]
struct DoneEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// Nothing is missing.
    ready: bool,
    /// How many things are missing.
    missing: usize,
    /// The last line, after `doctor: `.
    words: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_oracle::Companion;

    /// A finding.
    fn f(check: DoctorCheck, found: Found) -> Finding {
        Finding { check, found }
    }

    /// Every check found working, as on a ready Mac.
    fn all_ok() -> Vec<Finding> {
        vec![
            f(
                DoctorCheck::CCompiler,
                Found::Works("Apple clang version 17.0.0 (clang-1700.0.13.5)".into()),
            ),
            f(DoctorCheck::MemoryChecks, Found::Works(String::new())),
            f(
                DoctorCheck::Rust,
                Found::Works("cargo 1.91.0, rustc 1.91.0".into()),
            ),
            f(DoctorCheck::Together, Found::Works(String::new())),
            f(DoctorCheck::Nm, Found::Works(String::new())),
            f(DoctorCheck::SafetyBox, Found::SafetyBox(true)),
            f(
                DoctorCheck::Chat,
                Found::Works("2.1.274 (Claude Code)".into()),
            ),
            f(
                DoctorCheck::Companions,
                Found::Companions(vec![
                    Companion {
                        program: "harness-tui",
                        state: CompanionState::Same,
                    },
                    Companion {
                        program: "harness-mcp",
                        state: CompanionState::Same,
                    },
                ]),
            ),
        ]
    }

    /// The words of the line for `check`.
    fn line_of(w: &Words, check: DoctorCheck) -> String {
        w.lines
            .iter()
            .find(|l| l.check == check)
            .map(|l| l.words.clone())
            .unwrap_or_default()
    }

    #[test]
    fn a_ready_computer_reads_ok_on_every_line_and_ready_last() {
        let w = words(&all_ok(), true);
        let lines: Vec<&str> = w.lines.iter().map(|l| l.words.as_str()).collect();
        assert_eq!(
            lines,
            [
                "ok — the C compiler: Apple clang version 17.0.0 (clang-1700.0.13.5)",
                "ok — the C compiler's memory checks",
                "ok — Rust: cargo 1.91.0, rustc 1.91.0",
                "ok — C and Rust together: a small C program calling Rust builds and runs",
                "ok — the symbol reader (nm): found",
                "ok — the safety box: on: a project's code and a model's code are built and run \
                 with no network and no way to write outside their work folders",
                "ok — the chat's program (claude): 2.1.274 (Claude Code)",
                "ok — the cockpit and the chat's helper: installed, and neither was built before \
                 this harness",
            ]
        );
        assert_eq!(w.last, "this computer is ready to migrate a C program");
        assert_eq!((w.missing, w.exit), (0, 0));
    }

    #[test]
    fn a_missing_c_compiler_says_the_way_out_by_system_and_its_dependants_are_not_checked() {
        let mut findings = all_ok();
        findings[0].found = Found::NotFound("cc".into());
        findings[1].found = Found::NotChecked(vec![DoctorCheck::CCompiler]);
        findings[3].found = Found::NotChecked(vec![DoctorCheck::CCompiler]);
        let mac = words(&findings, true);
        assert_eq!(
            line_of(&mac, DoctorCheck::CCompiler),
            "MISSING — the C compiler: cc not found; install Apple's developer tools: \
             xcode-select --install"
        );
        assert_eq!(
            line_of(&mac, DoctorCheck::MemoryChecks),
            "note — the C compiler's memory checks: not checked: it needs the C compiler"
        );
        assert_eq!(
            line_of(&mac, DoctorCheck::Together),
            "note — C and Rust together: not checked: it needs the C compiler"
        );
        // Not counted twice: only the compiler is missing.
        assert_eq!(mac.missing, 1);
        assert_eq!(
            mac.last,
            "1 thing is missing; fix it and run harness doctor again"
        );
        assert_eq!(mac.exit, 1);
        let linux = words(&findings, false);
        assert_eq!(
            line_of(&linux, DoctorCheck::CCompiler),
            "MISSING — the C compiler: cc not found; install clang or gcc (on Debian or Ubuntu: \
             sudo apt install build-essential)"
        );
    }

    #[test]
    fn several_missing_things_are_counted_and_a_check_needing_two_says_both() {
        let mut findings = all_ok();
        findings[0].found = Found::NotFound("cc".into());
        findings[1].found = Found::NotChecked(vec![DoctorCheck::CCompiler]);
        findings[2].found = Found::NotFound("cargo".into());
        findings[3].found = Found::NotChecked(vec![DoctorCheck::CCompiler, DoctorCheck::Rust]);
        findings[4].found = Found::NotFound("nm".into());
        let w = words(&findings, true);
        assert_eq!(
            line_of(&w, DoctorCheck::Rust),
            "MISSING — Rust: cargo not found; install Rust from https://rustup.rs"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Together),
            "note — C and Rust together: not checked: it needs the C compiler and Rust"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Nm),
            "MISSING — the symbol reader (nm): nm not found; install Apple's developer tools: \
             xcode-select --install"
        );
        assert_eq!(w.missing, 3);
        assert_eq!(
            w.last,
            "3 things are missing; fix them and run harness doctor again"
        );
        assert_eq!(w.exit, 1);
    }

    #[test]
    fn every_failing_state_of_the_required_checks_has_its_line() {
        let cases: Vec<(usize, Found, &str)> = vec![
            (
                0,
                Found::Failed {
                    step: Step::Version("cc".into()),
                    printed: "xcrun: error: invalid active developer path\n".into(),
                },
                "MISSING — the C compiler: `cc --version` failed: xcrun: error: invalid active \
                 developer path; install Apple's developer tools: xcode-select --install",
            ),
            (
                0,
                Found::TimedOut {
                    step: Step::Version("cc".into()),
                    secs: 120,
                },
                "MISSING — the C compiler: `cc --version` did not finish within 120 s; install \
                 Apple's developer tools: xcode-select --install",
            ),
            (
                1,
                Found::Failed {
                    step: Step::Build,
                    printed: "cc: error: unsupported option '-fsanitize=address'\n".into(),
                },
                "MISSING — the C compiler's memory checks: building a small C program with them \
                 failed: cc: error: unsupported option '-fsanitize=address'; the judge builds \
                 the C with them to catch memory mistakes, and clang has them",
            ),
            (
                1,
                Found::Failed {
                    step: Step::Run,
                    printed: "==1==ERROR: AddressSanitizer: failed to map\n".into(),
                },
                "MISSING — the C compiler's memory checks: the small program did not run clean: \
                 ==1==ERROR: AddressSanitizer: failed to map; the judge builds the C with them \
                 to catch memory mistakes, and clang has them",
            ),
            (
                2,
                Found::NoToolchain("stable".into()),
                "MISSING — Rust: the Rust toolchain `stable` the harness pins its builds to is \
                 not installed, and the harness never installs one: install it yourself with \
                 `rustup toolchain install stable`, or run the harness under a toolchain you have",
            ),
            (
                2,
                Found::NotFound("rustc".into()),
                "MISSING — Rust: rustc not found; install Rust from https://rustup.rs",
            ),
            (
                3,
                Found::Failed {
                    step: Step::RustBuild,
                    printed: "error: could not compile\n".into(),
                },
                "MISSING — C and Rust together: building a small Rust library failed: error: \
                 could not compile",
            ),
            (
                3,
                Found::Failed {
                    step: Step::Link,
                    printed: "ld: symbol(s) not found\nclang: error: linker command failed\n"
                        .into(),
                },
                "MISSING — C and Rust together: linking a small C program with the Rust library \
                 failed: ld: symbol(s) not found / clang: error: linker command failed",
            ),
            (
                3,
                Found::Failed {
                    step: Step::Output {
                        expected: "2 + 3 = 5".into(),
                    },
                    printed: "2 + 3 = 6\n".into(),
                },
                "MISSING — C and Rust together: the small program did not print `2 + 3 = 5`; it \
                 printed: 2 + 3 = 6",
            ),
            (
                3,
                Found::TimedOut {
                    step: Step::RustBuild,
                    secs: 120,
                },
                "MISSING — C and Rust together: building a small Rust library did not finish \
                 within 120 s",
            ),
            (
                4,
                Found::Failed {
                    step: Step::Version("nm".into()),
                    printed: String::new(),
                },
                "MISSING — the symbol reader (nm): `nm --version` failed: it printed nothing; \
                 install Apple's developer tools: xcode-select --install",
            ),
        ];
        for (i, found, expected) in cases {
            let mut findings = all_ok();
            findings[i].found = found;
            let w = words(&findings, true);
            assert_eq!(w.lines[i].words, expected);
            assert_eq!(w.lines[i].state, State::Missing);
            assert_eq!((w.missing, w.exit), (1, 1));
        }
    }

    #[test]
    fn the_said_checks_are_notes_and_never_fail() {
        let mut findings = all_ok();
        findings[5].found = Found::SafetyBox(false);
        findings[6].found = Found::NotFound("claude".into());
        findings[7].found = Found::Companions(vec![
            Companion {
                program: "harness-tui",
                state: CompanionState::NotFound,
            },
            Companion {
                program: "harness-mcp",
                state: CompanionState::BuiltBefore,
            },
        ]);
        let w = words(&findings, false);
        assert_eq!(
            line_of(&w, DoctorCheck::SafetyBox),
            "note — the safety box: not available on this system: commands that build or run \
             code need --allow-unsandboxed, which runs a project's code and a model's code with \
             your own rights"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Chat),
            "note — the chat's program (claude): not found: the cockpit's chat is off without \
             it; everything else works"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Companions),
            "note — the cockpit and the chat's helper: harness-tui not found: install it from \
             the RuHarness folder with cargo install --locked --path crates/harness-tui; \
             harness-mcp was built before this harness: install it again from the RuHarness \
             folder with cargo install --locked --path crates/harness-mcp"
        );
        assert_eq!((w.missing, w.exit), (0, 0));
        assert_eq!(w.last, "this computer is ready to migrate a C program");

        findings[6].found = Found::TimedOut {
            step: Step::Version("claude".into()),
            secs: 10,
        };
        findings[7].found = Found::Companions(vec![
            Companion {
                program: "harness-tui",
                state: CompanionState::Same,
            },
            Companion {
                program: "harness-mcp",
                state: CompanionState::OtherVersion("harness-mcp 0.0.9".into()),
            },
        ]);
        let w = words(&findings, false);
        assert_eq!(
            line_of(&w, DoctorCheck::Chat),
            "note — the chat's program (claude): `claude --version` did not answer within 10 s: \
             the cockpit's chat is off without it; everything else works"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Companions),
            "note — the cockpit and the chat's helper: harness-mcp says `harness-mcp 0.0.9`, \
             not this harness's version: install it again from the RuHarness folder with cargo \
             install --locked --path crates/harness-mcp"
        );
        assert_eq!(w.exit, 0);
    }

    /// A tool's long or hostile output is cut and made safe: no escape
    /// sequence, no bidi override, at most three lines of 160 characters.
    #[test]
    fn a_long_or_hostile_output_is_cut_and_made_safe() {
        let hostile = format!(
            "\u{1b}[2J\u{1b}]0;owned\u{7}first\u{202e}line\n{}\nthird\nfourth\nfifth\n",
            "x".repeat(5000)
        );
        let mut findings = all_ok();
        findings[0].found = Found::Works(hostile.clone());
        findings[3].found = Found::Failed {
            step: Step::Link,
            printed: hostile,
        };
        let w = words(&findings, true);
        for line in [&w.lines[0].words, &w.lines[3].words] {
            assert!(
                !line.chars().any(harness_core::text::unsafe_to_show),
                "{line:?}"
            );
            assert!(!line.contains("fourth"), "{line}");
            assert!(line.chars().count() < 700, "{}", line.chars().count());
        }
        assert_eq!(
            excerpt(&format!("a\n{}\nc\nd", "y".repeat(200))),
            format!("a / {}… / c / …", "y".repeat(160))
        );
        assert_eq!(excerpt("\n \n"), "it printed nothing");
    }
}
