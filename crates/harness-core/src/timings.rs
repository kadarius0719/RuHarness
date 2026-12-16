//! Where the time of a judge's run goes: each check it ran, by wall clock,
//! and inside a check the stretches it is made of (building the C, building
//! the Rust, running them).
//!
//! These times travel beside a verdict, never inside one: a verdict is
//! stored, compared and replayed, and a time in it would make every replay
//! differ. A command prints them as one line ([`line`]) and keeps the last
//! run's copy in the piece's build folder ([`write`]); nothing reads that
//! copy back and nothing hashes it.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The file a run's times are written to, in the piece's build folder.
pub const FILE_NAME: &str = "timings.json";

/// One stretch inside a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartTime {
    /// What the stretch does, in plain words ("build the C side").
    pub name: String,
    /// Wall-clock milliseconds.
    pub ms: u64,
}

/// One check of a run, and its stretches in the order they first ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckTime {
    /// The check's name as the verdict names it (several checks of one
    /// kind, like the whole program's samples, are one entry), or a
    /// stretch outside every check ("set-up").
    pub name: String,
    /// Wall-clock milliseconds.
    pub ms: u64,
    /// The stretches of the check; empty when it is one stretch.
    pub parts: Vec<PartTime>,
}

/// The times of one run of a judge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RunTimes {
    /// The whole run, wall clock, in milliseconds.
    pub total_ms: u64,
    /// The checks in the order they first ran.
    pub checks: Vec<CheckTime>,
}

struct Open {
    name: String,
    since: Instant,
    parts: Vec<PartTime>,
    part: Option<(String, Instant)>,
}

/// Times a run as it goes: [`Stopwatch::check`] starts a check (ending the
/// one before), [`Stopwatch::part`] a stretch inside it. A name started
/// again adds to the time it already has. Whatever is open when the run
/// ends is closed by [`Stopwatch::finish`], so a run that stops early
/// still has every check it reached.
pub struct Stopwatch {
    since: Instant,
    done: Vec<CheckTime>,
    open: Option<Open>,
}

impl Default for Stopwatch {
    fn default() -> Self {
        Stopwatch::start()
    }
}

fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

fn add_part(parts: &mut Vec<PartTime>, name: String, ms: u64) {
    match parts.iter_mut().find(|p| p.name == name) {
        Some(p) => p.ms += ms,
        None => parts.push(PartTime { name, ms }),
    }
}

impl Stopwatch {
    /// A stopwatch running from now, with no check open.
    pub fn start() -> Stopwatch {
        Stopwatch {
            since: Instant::now(),
            done: Vec::new(),
            open: None,
        }
    }

    /// End the open check, if any, and start `name`.
    pub fn check(&mut self, name: &str) {
        self.end_check();
        self.open = Some(Open {
            name: name.to_string(),
            since: Instant::now(),
            parts: Vec::new(),
            part: None,
        });
    }

    /// End the open stretch of the open check, if any, and start `name`
    /// inside it. Nothing happens when no check is open.
    pub fn part(&mut self, name: &str) {
        if let Some(open) = &mut self.open {
            if let Some((was, since)) = open.part.take() {
                add_part(&mut open.parts, was, ms(since.elapsed()));
            }
            open.part = Some((name.to_string(), Instant::now()));
        }
    }

    /// End the open check, if any.
    pub fn end_check(&mut self) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        if let Some((was, since)) = open.part.take() {
            add_part(&mut open.parts, was, ms(since.elapsed()));
        }
        let took = ms(open.since.elapsed());
        match self.done.iter_mut().find(|c| c.name == open.name) {
            Some(c) => {
                c.ms += took;
                for p in open.parts {
                    add_part(&mut c.parts, p.name, p.ms);
                }
            }
            None => self.done.push(CheckTime {
                name: open.name,
                ms: took,
                parts: open.parts,
            }),
        }
    }

    /// Close what is open and give the run's times.
    pub fn finish(mut self) -> RunTimes {
        self.end_check();
        RunTimes {
            total_ms: ms(self.since.elapsed()),
            checks: self.done,
        }
    }
}

/// `ms` as seconds with one decimal, rounded half up: 49 ms is "0.0 s",
/// 50 ms "0.1 s".
fn seconds(ms: u64) -> String {
    let tenths = ms.saturating_add(50) / 100;
    format!("{}.{} s", tenths / 10, tenths % 10)
}

/// The one line a command prints after a judge's run, in its own prefix:
/// `verify: took 31.0 s: differential-driver 12.4 s, whole-program 9.8 s,
/// sanitizers 6.1 s, the rest 2.7 s`. The three largest checks are named,
/// largest first (a tie keeps the run's order); "the rest" is what the
/// run took beyond them, said when other checks ran or when it reaches
/// 0.1 s. A run that timed no check says its total alone.
pub fn line(prefix: &str, times: &RunTimes) -> String {
    let mut head = format!("{prefix}: took {}", seconds(times.total_ms));
    if times.checks.is_empty() {
        return head;
    }
    let mut order: Vec<&CheckTime> = times.checks.iter().collect();
    order.sort_by(|a, b| b.ms.cmp(&a.ms));
    let named = &order[..order.len().min(3)];
    let mut words: Vec<String> = named
        .iter()
        .map(|c| format!("{} {}", c.name, seconds(c.ms)))
        .collect();
    let shown: u64 = named.iter().map(|c| c.ms).sum();
    let rest = times.total_ms.saturating_sub(shown);
    if order.len() > 3 || rest >= 50 {
        words.push(format!("the rest {}", seconds(rest)));
    }
    head.push_str(": ");
    head.push_str(&words.join(", "));
    head
}

/// Where [`write`] puts the times of `unit`'s run: its folder under the
/// ledger's build folder.
pub fn path(build_dir: &Path, unit: &str) -> PathBuf {
    build_dir.join(unit).join(FILE_NAME)
}

#[derive(Serialize)]
struct File<'a> {
    unit: &'a str,
    command: &'a str,
    total_ms: u64,
    checks: &'a [CheckTime],
}

/// Write `times` of `unit`'s run by `command` (`verify`, `migrate`,
/// `gen-driver`) to [`path`], over the last run's. Not a ledger file: a
/// failure to write it is ignored.
pub fn write(build_dir: &Path, unit: &str, command: &str, times: &RunTimes) {
    let file = File {
        unit,
        command,
        total_ms: times.total_ms,
        checks: &times.checks,
    };
    if let Ok(mut text) = serde_json::to_string_pretty(&file) {
        text.push('\n');
        let _ = crate::ledger::write_atomic(&path(build_dir, unit), text.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, ms: u64) -> CheckTime {
        CheckTime {
            name: name.into(),
            ms,
            parts: Vec::new(),
        }
    }

    fn run(total_ms: u64, checks: Vec<CheckTime>) -> RunTimes {
        RunTimes { total_ms, checks }
    }

    #[test]
    fn the_three_largest_are_named_largest_first_and_the_others_are_the_rest() {
        let times = run(
            31_000,
            vec![
                check("symbol-set", 400),
                check("differential-driver", 12_400),
                check("sanitizers", 6_100),
                check("capabilities", 900),
                check("whole-program", 9_800),
            ],
        );
        assert_eq!(
            line("verify", &times),
            "verify: took 31.0 s: differential-driver 12.4 s, whole-program 9.8 s, \
             sanitizers 6.1 s, the rest 2.7 s"
        );
    }

    #[test]
    fn a_tie_keeps_the_order_the_checks_ran_in() {
        let times = run(
            3_000,
            vec![check("a", 1_000), check("b", 1_000), check("c", 1_000)],
        );
        assert_eq!(
            line("verify", &times),
            "verify: took 3.0 s: a 1.0 s, b 1.0 s, c 1.0 s"
        );
    }

    #[test]
    fn seconds_round_to_one_decimal_half_up() {
        assert_eq!(seconds(0), "0.0 s");
        assert_eq!(seconds(49), "0.0 s");
        assert_eq!(seconds(50), "0.1 s");
        assert_eq!(seconds(149), "0.1 s");
        assert_eq!(seconds(150), "0.2 s");
        assert_eq!(seconds(12_349), "12.3 s");
        assert_eq!(seconds(12_350), "12.4 s");
    }

    #[test]
    fn one_check_alone_has_no_rest_unless_the_run_took_longer() {
        assert_eq!(
            line("migrate", &run(1_220, vec![check("rust-build", 1_200)])),
            "migrate: took 1.2 s: rust-build 1.2 s"
        );
        assert_eq!(
            line("migrate", &run(1_400, vec![check("rust-build", 1_200)])),
            "migrate: took 1.4 s: rust-build 1.2 s, the rest 0.2 s"
        );
    }

    #[test]
    fn a_fourth_check_is_the_rest_even_when_it_rounds_to_nothing() {
        let times = run(
            3_020,
            vec![
                check("a", 1_000),
                check("b", 1_000),
                check("c", 1_000),
                check("d", 20),
            ],
        );
        assert_eq!(
            line("gen-driver", &times),
            "gen-driver: took 3.0 s: a 1.0 s, b 1.0 s, c 1.0 s, the rest 0.0 s"
        );
    }

    #[test]
    fn no_checks_says_the_total_alone() {
        assert_eq!(line("verify", &run(30, Vec::new())), "verify: took 0.0 s");
    }

    #[test]
    fn the_stopwatch_closes_what_is_open_and_adds_a_name_started_again() {
        let mut watch = Stopwatch::start();
        watch.check("set-up");
        watch.part("read");
        watch.check("rust-build");
        watch.check("set-up");
        watch.part("read");
        watch.part("digests");
        watch.check("differential-driver");
        watch.part("build the C side");
        let times = watch.finish();
        let names: Vec<&str> = times.checks.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["set-up", "rust-build", "differential-driver"]);
        let parts: Vec<&str> = times.checks[0]
            .parts
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(parts, ["read", "digests"]);
        assert_eq!(times.checks[2].parts.len(), 1);
        assert!(times.checks.iter().map(|c| c.ms).sum::<u64>() <= times.total_ms);
    }

    #[test]
    fn a_part_with_no_check_open_is_ignored() {
        let mut watch = Stopwatch::start();
        watch.part("nothing");
        assert!(watch.finish().checks.is_empty());
    }

    #[test]
    fn the_file_is_written_in_the_pieces_build_folder() {
        let dir = std::env::temp_dir().join(format!("timings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let times = run(
            1_500,
            vec![CheckTime {
                name: "sanitizers".into(),
                ms: 1_400,
                parts: vec![PartTime {
                    name: "build".into(),
                    ms: 1_000,
                }],
            }],
        );
        write(&dir, "u-one", "verify", &times);
        let text = std::fs::read_to_string(dir.join("u-one").join(FILE_NAME)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["unit"], "u-one");
        assert_eq!(value["command"], "verify");
        assert_eq!(value["total_ms"], 1_500);
        assert_eq!(value["checks"][0]["name"], "sanitizers");
        assert_eq!(value["checks"][0]["parts"][0]["ms"], 1_000);
        // Overwritten, never added to.
        write(&dir, "u-one", "migrate", &run(10, Vec::new()));
        let text = std::fs::read_to_string(dir.join("u-one").join(FILE_NAME)).unwrap();
        assert!(
            text.contains("\"migrate\"") && !text.contains("sanitizers"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
