//! The six states the start screen will have, with the words the screen
//! will say, and the extra cases the tests draw.

use crate::start::{Cell, Mood, Row, Start, State, Station, StationState, SHINE_FRAMES};

fn s(t: &str) -> String {
    t.to_string()
}

fn station(a: &str, b: &str, state: StationState) -> Station {
    Station {
        label: [s(a), s(b)],
        state,
    }
}

fn fact(label: &str, value: &str, state: State) -> Row {
    Row::Fact {
        label: s(label),
        value: s(value),
        state,
    }
}

fn keys(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, d)| (s(k), s(d))).collect()
}

/// The five stations, each in `states`, with the labels of the begin.
fn stations(states: [StationState; 5]) -> [Station; 5] {
    let labels = [
        ("check", "this computer"),
        ("read", "your C"),
        ("move", "the pieces"),
        ("real", "inputs"),
        ("write", "it out"),
    ];
    let mut i = 0;
    states.map(|st| {
        let (a, b) = labels[i];
        i += 1;
        station(a, b, st)
    })
}

use StationState::{Ahead, Done, Here, Trouble};

/// a. Begin. Every sample rests: its title lit (frame [`SHINE_FRAMES`]).
pub(super) fn begin() -> Start {
    Start {
        name: None,
        under: s("your C program, moved to Rust piece by piece"),
        stations: stations([Here, Ahead, Ahead, Ahead, Ahead]),
        at: 0.0,
        mood: Mood::Still,
        cells: Vec::new(),
        cells_line: String::new(),
        rows: vec![
            fact("Project", "~/code/cmark", State::Plain),
            Row::Gap,
            Row::Text(s(
                "First, two steps that ask no model and leave your C as it is:",
            )),
            Row::Step {
                n: 1,
                name: s("Check this computer"),
                what: s("a C compiler, cargo, a sandbox"),
            },
            Row::Step {
                n: 2,
                name: s("Read your C"),
                what: s("what it builds, cut into pieces"),
            },
            Row::Text(s("Then you see what moving it takes, and you decide.")),
        ],
        action: Some(s("press Space to begin")),
        note: None,
        answer: None,
        keys: keys(&[("d", "every step, by hand"), ("?", "help"), ("q", "quit")]),
        frame: SHINE_FRAMES,
        motion: true,
        waits: false,
        said: false,
    }
}

/// b. One thing to decide.
pub(super) fn decide() -> Start {
    Start {
        stations: stations([Done, Here, Ahead, Ahead, Ahead]),
        at: 1.0,
        rows: vec![
            Row::Heading(s("One thing to decide: which program?")),
            Row::Choice {
                text: s("cmark         builds as it is"),
                selected: true,
            },
            Row::Choice {
                text: s("cmark-fuzz    builds as it is"),
                selected: false,
            },
            Row::Choice {
                text: s("api_test      needs your project's settings"),
                selected: false,
            },
            Row::Text(s("↑↓ to choose")),
        ],
        action: Some(s("press Space to take cmark")),
        ..begin()
    }
}

/// The stations with "move" at `third` and its count.
fn moving(third: StationState, count: &str) -> [Station; 5] {
    let mut st = stations([Done, Done, third, Ahead, Ahead]);
    st[2].label[1] = s(count);
    st
}

/// c. Before you start.
pub(super) fn before() -> Start {
    Start {
        name: Some(s("cmark")),
        under: s("to Rust"),
        stations: moving(Here, "0 of 19"),
        at: 2.0,
        mood: Mood::Still,
        cells: vec![Cell::ToGo; 19],
        cells_line: s("19 pieces, in the plan's order"),
        rows: vec![
            Row::Heading(s("Before you start")),
            fact("Your C", "41 files, cut into 19 pieces", State::Plain),
            fact(
                "Moves",
                "18 pieces, then the one that holds main, last",
                State::Plain,
            ),
            fact(
                "The run",
                "a piece that passes is accepted without asking you",
                State::Plain,
            ),
            Row::More(s("Esc stops it after the step in hand")),
            fact(
                "Who writes",
                "Claude Code, with its own sign-in",
                State::Plain,
            ),
            Row::More(s("its sign-in is checked when the chat starts")),
            fact(
                "Written to",
                "~/cmark-rust (its own folder; your C stays as it is)",
                State::Plain,
            ),
            fact(
                "Time, cost",
                "not measured yet: the first pieces will tell",
                State::Dim,
            ),
            Row::More(s(
                "A model writes the Rust, and test programs where needed: one try each, and up \
                 to 3 repairs.",
            )),
        ],
        action: Some(s("press Space to start the run")),
        note: None,
        answer: None,
        keys: keys(&[
            ("i", "the pieces"),
            ("d", "every step, by hand"),
            ("?", "help"),
            ("q", "quit"),
        ]),
        frame: SHINE_FRAMES,
        motion: true,
        waits: false,
        said: false,
    }
}

/// d. Running: 7 in Rust, one in hand, one that needs you.
pub(super) fn running() -> Start {
    let mut cells = vec![Cell::Done; 6];
    cells.push(Cell::NeedsYou);
    cells.push(Cell::Done);
    cells.push(Cell::InHand);
    cells.extend([Cell::ToGo; 10]);
    Start {
        name: Some(s("cmark")),
        under: s("to Rust"),
        stations: moving(Here, "7 of 19"),
        at: 2.37,
        mood: Mood::Walking,
        cells,
        cells_line: s("7 in Rust · 1 needs you · 11 to go"),
        rows: vec![
            fact("Now", "u-inlines: its Rust (3 min)", State::Plain),
            fact("Last", "u-buffer is in Rust and accepted", State::Plain),
            fact("So far", "41 min, $18.20", State::Plain),
            fact("To go", "about 1 h 10 min at this pace", State::Plain),
        ],
        action: None,
        note: Some(s("checking it against your C…")),
        answer: None,
        keys: keys(&[
            ("Esc", "stop after this step"),
            ("d", "watch every step"),
            ("q", "quit"),
        ]),
        frame: SHINE_FRAMES,
        motion: true,
        waits: false,
        said: false,
    }
}

/// e. Done.
pub(super) fn done() -> Start {
    let mut st = moving(Done, "19 of 19");
    st[2].label[1] = s("19 of 19");
    st[2].label[0] = s("moved");
    st[3].state = Done;
    st[4].state = Done;
    st[4].label = [s("written"), String::new()];
    Start {
        name: Some(s("cmark")),
        under: s("is in Rust ✓"),
        stations: st,
        at: 4.0,
        mood: Mood::Glad,
        cells: vec![Cell::Done; 19],
        cells_line: s("19 of 19 pieces in Rust"),
        rows: vec![
            Row::Heading(s("Done")),
            fact(
                "Pieces",
                "19 of 19, each checked against your C",
                State::Good,
            ),
            fact("Real inputs", "831 runs agree with the C", State::Good),
            fact("Took", "2 h 14 min, $43.10", State::Plain),
            fact(
                "Written to",
                "~/cmark-rust: build it there with cargo build --release",
                State::Plain,
            ),
            fact(
                "Not proved",
                "anything your test programs and real inputs never ran",
                State::Dim,
            ),
            Row::More(s(
                "nor whether the C itself is right; no person has reviewed the Rust",
            )),
        ],
        action: None,
        note: None,
        answer: None,
        keys: keys(&[
            ("d", "every piece and its checks"),
            ("?", "help"),
            ("q", "quit"),
        ]),
        frame: SHINE_FRAMES,
        motion: true,
        waits: false,
        said: false,
    }
}

/// f. Needs you.
pub(super) fn needs_you() -> Start {
    let mut cells = vec![Cell::Done; 17];
    cells.push(Cell::NeedsYou);
    cells.push(Cell::ToGo);
    Start {
        under: s("17 of 19 in Rust"),
        stations: moving(Trouble, "17 of 19"),
        at: 2.9,
        mood: Mood::Still,
        cells,
        cells_line: s("17 in Rust · 1 needs you · 1 waits"),
        rows: vec![
            Row::Heading(s("Needs you")),
            fact(
                "u-html",
                "the model answered that it cannot translate it",
                State::Attention,
            ),
            fact("u-main", "waits for u-html", State::Dim),
        ],
        action: Some(s("press Space to open u-html")),
        note: None,
        ..running()
    }
}

/// d, paused: the crab asleep and the note saying why.
pub(super) fn paused() -> Start {
    Start {
        mood: Mood::Asleep,
        note: Some(s(
            "Paused: Claude Code's usage limit is reached — the run goes on at 13:00 · Esc ends it",
        )),
        ..running()
    }
}

/// `n` pieces, a mix of states: most done, some needing the person, one
/// in hand, a few staying C, the rest to go.
pub(super) fn many(n: usize) -> Start {
    let cells = (0..n)
        .map(|i| match i {
            _ if i < n * 6 / 10 && i % 37 == 5 => Cell::NeedsYou,
            _ if i < n * 6 / 10 => Cell::Done,
            _ if i == n * 6 / 10 => Cell::InHand,
            _ if i % 11 == 0 => Cell::StaysC,
            _ => Cell::ToGo,
        })
        .collect::<Vec<_>>();
    let count = |c: Cell| cells.iter().filter(|x| **x == c).count();
    let line = format!(
        "{} in Rust · {} {} you · {} to go",
        count(Cell::Done),
        count(Cell::NeedsYou),
        if count(Cell::NeedsYou) == 1 {
            "needs"
        } else {
            "need"
        },
        n - count(Cell::Done) - count(Cell::NeedsYou)
    );
    Start {
        cells,
        cells_line: line,
        ..running()
    }
}

/// Every sample, by name.
pub(super) fn all() -> Vec<(&'static str, Start)> {
    vec![
        ("a. Begin", begin()),
        ("b. One thing to decide", decide()),
        ("c. Before you start", before()),
        ("d. Running", running()),
        ("e. Done", done()),
        ("f. Needs you", needs_you()),
        ("d. Paused", paused()),
        ("150 pieces", many(150)),
        ("3,000 pieces", many(3000)),
    ]
}
