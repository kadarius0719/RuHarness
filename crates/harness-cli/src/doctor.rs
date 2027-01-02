//! `harness doctor` (docs/SCHEMAS.md "`harness doctor`"): a check-up of
//! this computer. It needs no project, takes no lock, reads no project,
//! changes nothing on the computer and leaves no file behind; it says one
//! plain line per thing a migration needs, one line saying who can write
//! the Rust here, and one line saying whether this computer is ready. The
//! probes are the oracle's (`harness_oracle::check_computer`) and
//! [`look_for_writers`]; the words and the exit code here are a pure
//! function of what they found ([`words`]).

use crate::{out, report};
use anyhow::Result;
use harness_core::text::safe_line;
use harness_llm::providers::{ProfilesFound, BUILTIN_ANTHROPIC_KEY_ENV};
use harness_oracle::{CompanionState, DoctorCheck, Finding, Found, Step};
use serde::Serialize;
use std::ffi::OsString;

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
    /// The line saying who can write the Rust, after the checks' lines.
    pub(crate) who: Who,
    /// How many things are missing.
    pub(crate) missing: usize,
    /// The last line, after `doctor: `.
    pub(crate) last: String,
    /// 0 when ready, 1 when something is missing.
    pub(crate) exit: u8,
}

/// The line saying who can write the Rust: a note, never failing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Who {
    /// `ok` when one way was found, else a note.
    pub(crate) state: State,
    /// The line, after `doctor: `.
    pub(crate) words: String,
}

/// The ways besides the chat to reach a model, as found on this computer.
/// Whether `claude` is there is the chat check's own finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Writers {
    /// The built-in `anthropic` provider's key variable is set (its value
    /// is never kept).
    pub(crate) key: bool,
    /// The providers file, where `--provider` reads it from.
    pub(crate) profiles: ProfilesFound,
}

impl Writers {
    /// A way besides the chat was found.
    fn any(&self) -> bool {
        self.key || matches!(self.profiles, ProfilesFound::Valid { .. })
    }
}

/// Where the ways to write the Rust are said, when nothing found here can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    /// By the last line: nothing is missing.
    LastLine,
    /// By the page: something is missing, and the last line says that.
    Page,
}

/// A check a run cannot do without found a problem.
fn is_missing(finding: &Finding) -> bool {
    let fine = matches!(
        finding.found,
        Found::Works(_) | Found::NotChecked(_) | Found::SafetyBox(_) | Found::Companions(_)
    );
    finding.check.required() && !fine
}

/// Look for the ways besides the chat, through `env` (the process's own
/// environment in [`cmd_doctor`]): the key variable is only tested, and the
/// providers file is read where and as `--provider` reads it.
pub(crate) fn look_for_writers(env: &dyn Fn(&str) -> Option<OsString>) -> Writers {
    Writers {
        key: harness_llm::providers::builtin_key_is_set(env),
        profiles: harness_llm::providers::look_for_profiles(env),
    }
}

/// The page that says how to work without Claude Code.
const WITHOUT_CLAUDE_CODE: &str = "docs/topics/models.md, \"Without Claude Code\"";

/// Most characters of one line of a tool's output shown.
const EXCERPT_LINE: usize = 160;
/// Most lines of a tool's output shown.
const EXCERPT_LINES: usize = 3;

/// The words for `findings` and `writers`; `mac` picks the way out by
/// system.
pub(crate) fn words(findings: &[Finding], mac: bool, writers: &Writers) -> Words {
    let missing = findings.iter().filter(|f| is_missing(f)).count();
    let told = match missing {
        0 => Told::LastLine,
        _ => Told::Page,
    };
    let lines: Vec<Line> = findings
        .iter()
        .map(|f| line(f, mac, writers.any(), told))
        .collect();
    let chat = findings
        .iter()
        .any(|f| f.check == DoctorCheck::Chat && matches!(f.found, Found::Works(_)));
    let who = who(chat, writers, told);
    let last = match missing {
        0 if who.state == State::Ok => "this computer is ready to migrate a C program".to_string(),
        0 => format!(
            "this computer can map, plan and judge a C program, but nothing here can write the \
             Rust yet: install Claude Code for the cockpit's chat; or set \
             {BUILTIN_ANTHROPIC_KEY_ENV} and use --provider anthropic --model <model>; or add a \
             providers file ({WITHOUT_CLAUDE_CODE})"
        ),
        1 => "1 thing is missing; fix it and run harness doctor again".to_string(),
        n => format!("{n} things are missing; fix them and run harness doctor again"),
    };
    Words {
        lines,
        who,
        missing,
        last,
        exit: u8::from(missing > 0),
    }
}

/// The line saying who can write the Rust: every way found, in order (the
/// chat, an API key, a providers file), or nobody yet. A providers file
/// that does not parse is said either way, as a note.
fn who(chat: bool, writers: &Writers, told: Told) -> Who {
    let mut ways = Vec::new();
    if chat {
        ways.push(
            "the chat (claude was found; whether it is signed in is not checked)".to_string(),
        );
    }
    if writers.key {
        ways.push(format!(
            "an API key ({BUILTIN_ANTHROPIC_KEY_ENV} is set, for --provider anthropic)"
        ));
    }
    let mut broken = None;
    match &writers.profiles {
        ProfilesFound::Absent => {}
        ProfilesFound::Valid { path, names } => ways.push(format!(
            "a providers file ({}) with {}; nothing was contacted",
            safe_line(&path.display().to_string()),
            match names.len() {
                0 => "no profiles".to_string(),
                1 => format!("1 profile: {}", safe_line(&names[0])),
                n => format!("{n} profiles: {}", safe_line(&names.join(", "))),
            }
        )),
        ProfilesFound::Broken { path, why } => {
            broken = Some(format!(
                "the providers file {} does not parse: {}",
                safe_line(&path.display().to_string()),
                excerpt(why)
            ));
        }
    }
    let state = if ways.is_empty() {
        State::Note
    } else {
        State::Ok
    };
    let mut said = if ways.is_empty() {
        match told {
            Told::LastLine => "nobody yet (the last line says the ways)".to_string(),
            Told::Page => format!("nobody yet ({WITHOUT_CLAUDE_CODE}, says the ways)"),
        }
    } else {
        ways.join("; ")
    };
    if let Some(broken) = broken {
        said.push_str(&format!("; note: {broken}"));
    }
    Who {
        state,
        words: format!("{} — who writes the Rust: {said}", state.word()),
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

/// One check's line; `others` is whether a way besides the chat to write
/// the Rust was found, `told` where they are said when none was.
fn line(finding: &Finding, mac: bool, others: bool, told: Told) -> Line {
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
        (problem, DoctorCheck::Chat) => (State::Note, chat_problem(problem, others, told)),
        (problem, _) => (
            if is_missing(finding) {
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
        // Not the tool's fault: the harness's own words, whole, for they name
        // what to put right, and no advice of this check's beside them.
        Found::NoRun(why) => return safe_line(why),
        Found::Failed { step, printed } => format!("{}: {}", step_failed(step), excerpt(printed)),
        Found::TimedOut { step, secs } => {
            format!("{} did not finish within {secs} s", step_words(step))
        }
        // Handled by the caller; said plainly all the same.
        _ => "not as expected".to_string(),
    };
    let way_out = match check {
        DoctorCheck::CCompiler | DoctorCheck::Nm => c_way_out(mac).to_string(),
        DoctorCheck::MemoryChecks => "the judge needs them to catch memory mistakes: install \
                                      clang, which has them"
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

/// The chat's program's problem: a note, never failing; `others` is
/// whether the command line has another way to write the Rust, `told` where
/// the ways are said when it has none.
fn chat_problem(found: &Found, others: bool, told: Told) -> String {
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
    let rest = match told {
        _ if others => {
            "the command line can still write the Rust (see who writes the Rust)".to_string()
        }
        Told::LastLine => "the last line says how to write the Rust without it".to_string(),
        Told::Page => format!("{WITHOUT_CLAUDE_CODE}, says how to write the Rust without it"),
    };
    format!("{what}: the cockpit's chat is off without it; {rest}")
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
            "installed, and not older than this harness".to_string(),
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

/// `harness doctor`: the check-up, its lines, its events; exit 0 when
/// nothing is missing (whoever writes the Rust), 1 when something is.
pub(crate) fn cmd_doctor() -> Result<u8> {
    let exe = std::env::current_exe().ok();
    let up = harness_oracle::check_computer(&harness_oracle::DoctorOptions {
        exe: exe.as_deref(),
        version: env!("CARGO_PKG_VERSION"),
    })?;
    let writers = look_for_writers(&|name| std::env::var_os(name));
    let said = words(&up.findings, cfg!(target_os = "macos"), &writers);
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
    out(format!("doctor: {}", said.who.words));
    report::event(&CheckEvent {
        k: "doctor-check",
        name: WHO_NAME,
        state: said.who.state.word(),
        required: false,
        words: &said.who.words,
    });
    report::event(&DoneEvent {
        k: "doctor",
        ready: said.missing == 0,
        missing: said.missing,
        words: &said.last,
    });
    out(format!("doctor: {}", said.last));
    Ok(said.exit)
}

/// The `doctor-check` name of the line saying who writes the Rust.
const WHO_NAME: &str = "who-writes";

/// `doctor-check`: one check of the check-up.
#[derive(Serialize)]
struct CheckEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The check's name (`c-compiler`, `memory-checks`, `rust`,
    /// `c-and-rust`, `nm`, `safety-box`, `chat`, `cockpit`, `who-writes`).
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
    /// Nothing is missing (who writes the Rust is not counted: its own
    /// `doctor-check` says it).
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

    /// No way besides the chat: no key, no providers file.
    fn nothing() -> Writers {
        Writers {
            key: false,
            profiles: ProfilesFound::Absent,
        }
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
        let w = words(&all_ok(), true, &nothing());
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
                "ok — the cockpit and the chat's helper: installed, and not older than this \
                 harness",
            ]
        );
        assert_eq!(
            w.who.words,
            "ok — who writes the Rust: the chat (claude was found; whether it is signed in is \
             not checked)"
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
        let mac = words(&findings, true, &nothing());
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
        let linux = words(&findings, false, &nothing());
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
        let w = words(&findings, true, &nothing());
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
                 failed: cc: error: unsupported option '-fsanitize=address'; the judge needs \
                 them to catch memory mistakes: install clang, which has them",
            ),
            (
                1,
                Found::Failed {
                    step: Step::Run,
                    printed: "==1==ERROR: AddressSanitizer: failed to map\n".into(),
                },
                "MISSING — the C compiler's memory checks: the small program did not run clean: \
                 ==1==ERROR: AddressSanitizer: failed to map; the judge needs them to catch \
                 memory mistakes: install clang, which has them",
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
            let w = words(&findings, true, &nothing());
            assert_eq!(w.lines[i].words, expected);
            assert_eq!(w.lines[i].state, State::Missing);
            assert_eq!((w.missing, w.exit), (1, 1));
        }
    }

    /// A small program that the harness could not run: the line is the cause
    /// with its way out, whole however long its folder's name is, and never
    /// says to install a compiler. It is missing all the same.
    #[test]
    fn a_small_program_that_was_not_run_gives_the_cause_and_no_other_advice() {
        let folder = format!("/Users/u/{}/Library/Caches/ruharness", "long/".repeat(40));
        let why = format!(
            "no test program was run, for the small helper that runs test programs cannot be \
             made ready: {folder} is a link, and so on: remove the link. Put that right, then \
             run this again"
        );
        for (check, thing) in [
            (1, "the C compiler's memory checks"),
            (3, "C and Rust together"),
        ] {
            let mut findings = all_ok();
            findings[check].found = Found::NoRun(why.clone());
            let w = words(&findings, true, &nothing());
            assert_eq!(w.lines[check].words, format!("MISSING — {thing}: {why}"));
            assert_eq!(w.lines[check].state, State::Missing);
            assert_eq!((w.missing, w.exit), (1, 1));
        }
        // What cannot be shown safely is not, as in every line.
        let mut findings = all_ok();
        findings[1].found = Found::NoRun("a folder\nof two lines".into());
        let w = words(&findings, true, &nothing());
        assert!(w.lines[1].words.ends_with("a folder?of two lines"));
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
        let key = Writers {
            key: true,
            profiles: ProfilesFound::Absent,
        };
        let w = words(&findings, false, &key);
        assert_eq!(
            line_of(&w, DoctorCheck::SafetyBox),
            "note — the safety box: not available on this system: commands that build or run \
             code need --allow-unsandboxed, which runs a project's code and a model's code with \
             your own rights"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Chat),
            "note — the chat's program (claude): not found: the cockpit's chat is off without \
             it; the command line can still write the Rust (see who writes the Rust)"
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
        let w = words(&findings, false, &nothing());
        assert_eq!(
            line_of(&w, DoctorCheck::Chat),
            "note — the chat's program (claude): `claude --version` did not answer within 10 s: \
             the cockpit's chat is off without it; the last line says how to write the Rust \
             without it"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Companions),
            "note — the cockpit and the chat's helper: harness-mcp says `harness-mcp 0.0.9`, \
             not this harness's version: install it again from the RuHarness folder with cargo \
             install --locked --path crates/harness-mcp"
        );
        assert_eq!(w.exit, 0);
    }

    /// A providers file that parses, with two profiles.
    fn valid_file() -> ProfilesFound {
        ProfilesFound::Valid {
            path: "/home/u/.config/ruharness/providers.toml".into(),
            names: vec!["ollama-anthropic".into(), "ollama-openai".into()],
        }
    }

    /// A providers file that does not parse.
    fn broken_file() -> ProfilesFound {
        ProfilesFound::Broken {
            path: "/home/u/.config/ruharness/providers.toml".into(),
            why: "line 3: unknown field `api_key`, expected one of `kind`, `base_url`".into(),
        }
    }

    const CHAT: &str = "the chat (claude was found; whether it is signed in is not checked)";
    const KEY: &str = "an API key (ANTHROPIC_API_KEY is set, for --provider anthropic)";
    const FILE: &str = "a providers file (/home/u/.config/ruharness/providers.toml) with 2 \
                        profiles: ollama-anthropic, ollama-openai; nothing was contacted";
    const BROKEN: &str = "note: the providers file /home/u/.config/ruharness/providers.toml does \
                          not parse: line 3: unknown field `api_key`, expected one of `kind`, \
                          `base_url`";
    const READY: &str = "this computer is ready to migrate a C program";
    const NOBODY: &str = "this computer can map, plan and judge a C program, but nothing here can \
                          write the Rust yet: install Claude Code for the cockpit's chat; or set \
                          ANTHROPIC_API_KEY and use --provider anthropic --model <model>; or add \
                          a providers file (docs/topics/models.md, \"Without Claude Code\")";

    /// Every combination of the three ways: the line saying who writes the
    /// Rust, the chat's line and the last line; never a failure.
    #[test]
    fn who_writes_the_rust_in_every_combination() {
        for chat in [true, false] {
            for key in [true, false] {
                for (file, file_found) in [
                    (ProfilesFound::Absent, None),
                    (valid_file(), Some(true)),
                    (broken_file(), Some(false)),
                ] {
                    let mut findings = all_ok();
                    if !chat {
                        findings[6].found = Found::NotFound("claude".into());
                    }
                    let writers = Writers {
                        key,
                        profiles: file,
                    };
                    let w = words(&findings, true, &writers);
                    let case = format!("chat {chat}, key {key}, file {file_found:?}");

                    let mut ways = Vec::new();
                    if chat {
                        ways.push(CHAT);
                    }
                    if key {
                        ways.push(KEY);
                    }
                    if file_found == Some(true) {
                        ways.push(FILE);
                    }
                    let found = !ways.is_empty();
                    let mut said = if found {
                        ways.join("; ")
                    } else {
                        "nobody yet (the last line says the ways)".to_string()
                    };
                    if file_found == Some(false) {
                        said = format!("{said}; {BROKEN}");
                    }
                    let state = if found { "ok" } else { "note" };
                    assert_eq!(
                        w.who.words,
                        format!("{state} — who writes the Rust: {said}"),
                        "{case}"
                    );
                    assert_eq!(w.last, if found { READY } else { NOBODY }, "{case}");
                    // A note, never a failure: the exit stays the tools'.
                    assert_eq!((w.missing, w.exit), (0, 0), "{case}");

                    let chat_line = line_of(&w, DoctorCheck::Chat);
                    if chat {
                        assert!(chat_line.starts_with("ok — "), "{case}");
                    } else if key || file_found == Some(true) {
                        assert!(
                            chat_line.ends_with(
                                "off without it; the command line can still write the Rust \
                                 (see who writes the Rust)"
                            ),
                            "{case}: {chat_line}"
                        );
                    } else {
                        assert!(
                            chat_line.ends_with(
                                "off without it; the last line says how to write the Rust \
                                 without it"
                            ),
                            "{case}: {chat_line}"
                        );
                    }
                }
            }
        }
    }

    /// A missing tool keeps the count's last line, whoever writes the Rust;
    /// the line saying who writes the Rust is still said, and names the page
    /// with the ways, which that last line does not say.
    #[test]
    fn a_missing_tool_keeps_its_last_line_whoever_writes_the_rust() {
        let mut findings = all_ok();
        findings[2].found = Found::NotFound("cargo".into());
        findings[3].found = Found::NotChecked(vec![DoctorCheck::Rust]);
        findings[6].found = Found::NotFound("claude".into());
        let w = words(&findings, true, &nothing());
        assert_eq!(
            w.last,
            "1 thing is missing; fix it and run harness doctor again"
        );
        assert_eq!(
            w.who.words,
            "note — who writes the Rust: nobody yet (docs/topics/models.md, \"Without Claude \
             Code\", says the ways)"
        );
        assert_eq!(
            line_of(&w, DoctorCheck::Chat),
            "note — the chat's program (claude): not found: the cockpit's chat is off without \
             it; docs/topics/models.md, \"Without Claude Code\", says how to write the Rust \
             without it"
        );
        assert_eq!(w.exit, 1);
    }

    /// The key's value is looked at, never said: not in any line, not its
    /// length. Everything is looked up in an injected environment.
    #[test]
    fn the_keys_value_never_appears() {
        let secret = "sk-ant-api03-TOPSECRETVALUE-0123456789";
        let env = |name: &str| -> Option<OsString> {
            match name {
                "ANTHROPIC_API_KEY" => Some(secret.into()),
                "RUHARNESS_PROVIDERS" => Some("/nonexistent/ruharness-doctor-test/p.toml".into()),
                _ => None,
            }
        };
        let writers = look_for_writers(&env);
        assert_eq!(
            writers,
            Writers {
                key: true,
                profiles: ProfilesFound::Absent
            }
        );
        assert!(!format!("{writers:?}").contains("TOPSECRET"));
        let mut findings = all_ok();
        findings[6].found = Found::NotFound("claude".into());
        let w = words(&findings, true, &writers);
        let mut all: Vec<String> = w.lines.iter().map(|l| l.words.clone()).collect();
        all.push(w.who.words.clone());
        all.push(w.last.clone());
        for line in &all {
            assert!(!line.contains("TOPSECRET"), "{line}");
            assert!(!line.contains("sk-ant"), "{line}");
            assert!(!line.contains(&secret.len().to_string()), "{line}");
        }
        assert_eq!(w.who.words, format!("ok — who writes the Rust: {KEY}"));
        assert_eq!(w.last, READY);
        // An empty key is no key.
        let empty = |name: &str| (name == "ANTHROPIC_API_KEY").then(OsString::new);
        assert!(!look_for_writers(&empty).key);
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
        let w = words(&findings, true, &nothing());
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
