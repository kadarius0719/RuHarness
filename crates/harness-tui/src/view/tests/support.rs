//! The helpers the view's test files share: drawing an app into a buffer and
//! reading it back as text or as coloured runs, the colour rules every drawing
//! is checked against, the goldens, the mouse's events, and the features and
//! speed files the tests write.

use super::*;

pub(crate) fn text(buffer: &Buffer) -> String {
    let area = buffer.area;
    let mut out = String::new();
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            line.push_str(buffer[(x, y)].symbol());
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

pub(crate) fn render(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

/// The marks a state colour may stand beside (docs/COCKPIT-WRAPPER-DESIGN.md
/// §2.3, §9.2): a token of its own.
pub(crate) const STATE_MARKS: [&str; 13] = [
    "✓", "✗", "⚠", "!", "?", "◐", "⚑", "↻", "◉", "–", "●", "✓?", "◇",
];

/// …or the words that say a state.
pub(crate) const STATE_WORDS: [&str; 26] = [
    // The speed budget's (docs/SPEED-BUDGET-DESIGN.md §2).
    "over your budget",
    "you accepted it",
    "waiting",
    "passed",
    "failed",
    "failing",
    "not run",
    "needs attention",
    "busy",
    "being written",
    "out of date",
    "could not",
    "cannot",
    "error",
    "ready",
    "too soon",
    "unavailable",
    "red",
    "green",
    "migrated",
    "ended",
    "refused",
    "rejected",
    "limit",
    "nothing from the model",
    // A greyed menu item's reason, under the menu (as built (e) of
    // §9.8).
    "not now",
];

/// One run of a row: cells side by side with the same colour.
pub(crate) struct Run {
    /// Its first column.
    pub(crate) x: u16,
    /// Its colour.
    pub(crate) fg: Color,
    /// Its cells' letters.
    pub(crate) text: String,
}

/// Row `y` of `buffer` in its runs of one colour.
pub(crate) fn runs(buffer: &Buffer, y: u16) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for x in 0..buffer.area.width {
        let cell = &buffer[(x, y)];
        match out.last_mut() {
            Some(r) if r.fg == cell.fg => r.text.push_str(cell.symbol()),
            _ => out.push(Run {
                x,
                fg: cell.fg,
                text: cell.symbol().to_string(),
            }),
        }
    }
    out
}

/// Where the section role may appear (docs/COCKPIT-WRAPPER-DESIGN.md
/// §9.7), by screen, beside the pane titles on every screen's top row
/// (Files or Project, the View's title, the chat's) and the frames and
/// titles of a dialog, a menu and the help. A pattern ending in `(` is a
/// heading with its count (`Units (11)`); one starting `──` the menu's
/// separator; any other is the whole heading.
pub(crate) const SECTION_ALLOWED: [(&str, &[&str]); 5] = [
    (
        "the tool's tree",
        &[
            "Pieces (",
            "Features (",
            "Speed",
            "Speed (",
            "Inputs",
            "Program",
        ],
    ),
    (
        "the Project view's tree",
        &[
            "Programs (",
            "Libraries (",
            "Tests (",
            "Examples (",
            "Benchmarks (",
        ],
    ),
    (
        "a View",
        &[
            "Checks",
            "This piece",
            "Where it stands",
            "Functions (",
            "Helpers (",
        ],
    ),
    (
        "the help",
        &[
            "Keys",
            "States",
            "Features",
            "Speed",
            "Chat",
            "What the states mean",
        ],
    ),
    ("a menu", &["──"]),
];

/// `text` (a run in the section colour) is on [`SECTION_ALLOWED`]; a
/// group with nothing in it yet (`Features (none yet)`, `Speed — not
/// set up`) is a row, never.
pub(crate) fn section_allowed(text: &str) -> bool {
    // A focused pane's frame shares the colour: its edge is not the run's.
    let text = text
        .trim_start_matches(['│', ' '])
        .trim_end_matches(['│', ' ']);
    if text.contains("none yet") || text.contains("not set up") {
        return false;
    }
    SECTION_ALLOWED
        .iter()
        .flat_map(|(_, patterns)| patterns.iter())
        .any(|p| {
            if p.ends_with('(') || p.starts_with("──") {
                text.starts_with(p)
            } else {
                text == *p
            }
        })
}

/// The colour rules on one rendered screen, in `palette`: nothing dims or
/// blinks, no dark grey, no background; every colour on screen is one of
/// the palette's roles (in mono: none); every good, bad or attention run
/// stands beside a state mark or word (a wrapped paragraph counts as
/// one: its rows start at the same column); the accent marks at most the
/// Next step's label and one menu item.
pub(crate) fn assert_colour_rules(name: &str, palette: Palette, buffer: &Buffer) {
    let theme = palette.theme;
    let roles: Vec<Color> = Role::ALL.iter().filter_map(|r| palette.fg(*r)).collect();
    // The backdrop behind a box (§9.4): its grey (the terminal's "bright
    // black" in the terminal theme), dim in mono; the box on the panel.
    let backdrop = palette.style(Role::Backdrop);
    let panel = palette.bg(Role::Panel).unwrap_or(Color::Reset);
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let cell = &buffer[(x, y)];
            let behind = backdrop.fg.is_none_or(|c| c == cell.fg)
                && cell.modifier == backdrop.add_modifier
                && cell.bg == Color::Reset;
            let banned = if behind {
                Modifier::SLOW_BLINK | Modifier::RAPID_BLINK
            } else {
                Modifier::DIM | Modifier::SLOW_BLINK | Modifier::RAPID_BLINK
            };
            assert!(
                !cell.modifier.intersects(banned),
                "{name} ({}): dim or blinking at {x},{y}",
                theme.name()
            );
            assert!(
                (cell.fg == Color::Reset || roles.contains(&cell.fg))
                    && (cell.fg != Color::DarkGray || behind)
                    && (cell.bg == Color::Reset || cell.bg == panel),
                "{name} ({}): a colour {:?}/{:?} that is no role's at {x},{y}",
                theme.name(),
                cell.fg,
                cell.bg
            );
        }
    }
    let colour = |role: Role| palette.fg(role);
    let states = [Role::Good, Role::Bad, Role::Attention].map(colour);
    let says_state = |text: &str| {
        let lower = text.to_lowercase();
        text.split_whitespace()
            .any(|t| STATE_MARKS.contains(&t) || t.starts_with(['✓', '✗', '⚠', '–']))
            || STATE_WORDS.iter().any(|w| lower.contains(w))
    };
    // Paragraphs: (x, fg) → (text so far, its first row, whether it
    // reached its row's end). A run at a row's start goes on from one
    // that reached the end of the row above (the line under a menu,
    // said over the two status rows).
    type Open = (u16, Color, String, u16, bool);
    let mut open: Vec<Open> = Vec::new();
    let mut done: Vec<(String, u16)> = Vec::new();
    let mut accents: Vec<(String, u16)> = Vec::new();
    for y in 0..buffer.area.height {
        let mut next: Vec<Open> = Vec::new();
        let row = runs(buffer, y);
        for (i, r) in row.iter().enumerate() {
            if r.text.trim().is_empty() {
                continue;
            }
            if Some(r.fg) == colour(Role::Accent) {
                accents.push((r.text.trim().to_string(), y));
            }
            if !states.contains(&Some(r.fg)) {
                continue;
            }
            let to_end = row[i + 1..].iter().all(|r| r.text.trim().is_empty());
            let at = open
                .iter()
                .position(|o| o.0 == r.x && o.1 == r.fg)
                .or_else(|| {
                    let lead = r.text.len() - r.text.trim_start().len();
                    (r.x as usize + lead <= 1)
                        .then(|| open.iter().position(|o| o.1 == r.fg && o.4))
                        .flatten()
                });
            let (mut text, first) = match at {
                Some(i) => {
                    let o = open.remove(i);
                    (o.2, o.3)
                }
                None => (String::new(), y),
            };
            text.push(' ');
            text.push_str(r.text.trim());
            next.push((r.x, r.fg, text, first, to_end));
        }
        done.extend(open.drain(..).map(|o| (o.2, o.3)));
        open = next;
    }
    done.extend(open.drain(..).map(|o| (o.2, o.3)));
    for (text, y) in done {
        assert!(
            says_state(&text),
            "{name} ({}): row {}: a state colour without a mark or word: {text:?}\n{}",
            theme.name(),
            y + 1,
            text_of(buffer)
        );
    }
    // The journey line's current stage is its one accent (§9.4).
    let (journey, accents): (Vec<_>, Vec<_>) = accents
        .into_iter()
        .partition(|(t, _)| t.ends_with(" ○") || t.starts_with("Step "));
    // The folded line's stage: a stage's name, with its count or not.
    let journey_stage = |t: &str| {
        crate::journey::STAGES.iter().any(|s| {
            t.strip_prefix(s)
                .is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit() || c == '/'))
        })
    };
    let (journey_short, accents): (Vec<_>, Vec<_>) = accents
        .into_iter()
        .partition(|(t, _)| journey_stage(t) && !t.contains(':'));
    assert!(
        journey.len() + journey_short.len() <= 1,
        "{name} ({}): more than one journey stage in the accent: {journey:?} {journey_short:?}",
        theme.name()
    );
    // The recommended item's `↳ recommended:` is its own (as built (e)
    // of §9.8).
    let accents: Vec<_> = accents
        .into_iter()
        .filter(|(t, _)| !t.starts_with("↳ recommended:"))
        .collect();
    let (next, items): (Vec<_>, Vec<_>) = accents
        .iter()
        .partition(|(t, _)| t == "Next step:" || t == "Next:");
    assert!(
        next.len() <= 1 && items.len() <= 1,
        "{name} ({}): the accent is on more than the Next step and one menu item: {accents:?}",
        theme.name()
    );
    // The roles that delineate: checked where their colour is theirs
    // alone in this palette (the terminal theme leaves status and label
    // the terminal's foreground).
    let own = |role: Role| {
        colour(role).filter(|c| {
            Role::ALL
                .iter()
                .filter(|r| **r != role)
                .all(|r| palette.fg(*r) != Some(*c))
        })
    };
    let row = |y: u16| -> Vec<String> {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol().to_string())
            .collect()
    };
    for y in 0..buffer.area.height {
        let cells = row(y);
        // A run starts its line: only frame, blank or a frame's rule
        // before it, back to the pane's edge (a title band's edge: where
        // the band's background or reverse ends, §9.7).
        let starts_line = |x: u16| {
            let look = |x: u16| {
                let c = &buffer[(x, y)];
                (c.bg, c.modifier.contains(Modifier::REVERSED))
            };
            let band = look(x);
            cells[..usize::from(x)]
                .iter()
                .enumerate()
                .rev()
                .take_while(|(i, c)| {
                    !matches!(c.as_str(), "│" | "┌" | "└" | "┐" | "┘") && look(*i as u16) == band
                })
                .map(|(_, c)| c)
                .all(|c| matches!(c.as_str(), " " | "─" | "▾" | "▸"))
        };
        for r in runs(buffer, y) {
            let text = r.text.trim();
            if text.is_empty() {
                continue;
            }
            let lead = r.text.len() - r.text.trim_start().len();
            let x = r.x + lead as u16;
            // The Next step's line (a View's "Next step:", the Project
            // view's "Next:").
            let next_step = text.contains("Next step:") || text.contains("Next:");
            let at = |what: &str| {
                format!(
                    "{name} ({}): row {}: {what}: {text:?}\n{}",
                    theme.name(),
                    y + 1,
                    text_of(buffer)
                )
            };
            // The focused pane's frame is drawn in the section colour
            // (§9.3): a run of frame alone is not a heading.
            let frame = text
                .chars()
                .all(|c| matches!(c, '│' | '┌' | '┐' | '└' | '┘' | '─'));
            // A box's frame with its title in it (a dialog, a menu, §9.4).
            let frame = frame || text.starts_with(['┌', '└']);
            if Some(r.fg) == own(Role::Section) && !frame {
                assert!(
                    starts_line(x) && !next_step,
                    "{}",
                    at("the section colour off a heading or a pane title")
                );
                // Only where §9.7 allows it: a pane's title (the top
                // row) or a heading on the allow-list.
                assert!(
                    y == 0 || section_allowed(text),
                    "{}",
                    at("the section colour on what is not a pane title or a group heading")
                );
            }
            if Some(r.fg) == own(Role::Notice) {
                assert!(
                    starts_line(x) && !next_step,
                    "{}",
                    at("the notice colour on part of a line")
                );
            }
            if Some(r.fg) == own(Role::Label) {
                assert!(
                    !next_step
                        && !text
                            .split_whitespace()
                            .any(|t| t.starts_with(['✓', '✗', '⚠'])),
                    "{}",
                    at("the label colour on more than secondary words")
                );
            }
        }
    }
}

pub(crate) fn text_of(buffer: &Buffer) -> String {
    text(buffer)
}

/// A screen with its styles: each row's text, then under it every run
/// that is not plain text — its columns, its colour and its modifiers.
pub(crate) fn styled(buffer: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buffer.area.height {
        let mut row = String::new();
        for x in 0..buffer.area.width {
            row.push_str(buffer[(x, y)].symbol());
        }
        out.push_str(row.trim_end());
        out.push('\n');
        let mut x = 0;
        while x < buffer.area.width {
            let cell = &buffer[(x, y)];
            let (fg, m) = (cell.fg, cell.modifier);
            let start = x;
            let mut text = String::new();
            while x < buffer.area.width
                && buffer[(x, y)].fg == fg
                && buffer[(x, y)].modifier == m
                && buffer[(x, y)].bg == cell.bg
            {
                text.push_str(buffer[(x, y)].symbol());
                x += 1;
            }
            if (fg == Color::Reset && m.is_empty() && cell.bg == Color::Reset)
                || text.trim().is_empty()
            {
                continue;
            }
            let name = |c: Color| match c {
                Color::Indexed(i) => format!("{i}"),
                Color::Reset => "-".into(),
                named => format!("{named:?}"),
            };
            // The panel's background, where a box sets one (§9.4).
            let bg = if cell.bg == Color::Reset {
                String::new()
            } else {
                format!(" bg {}", name(cell.bg))
            };
            out.push_str(&format!(
                "  @{start}-{} fg {}{bg} {m:?} {:?}\n",
                x - 1,
                name(fg),
                text.trim()
            ));
        }
    }
    out
}

/// The scratch copy's path appears in some texts: replaced so goldens
/// are machine-independent (the project row shows the copy's name).
pub(crate) fn golden(name: &str, app: &App, buffer: &Buffer) {
    // Every golden screen keeps the colour rules (§9.2).
    assert_colour_rules(name, app.palette, buffer);
    let text = text(buffer).replace(&app.config.target.display().to_string(), "<target>");
    let got = mask_scratch(&text);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var("RUHARNESS_UPDATE_TUI_GOLDENS").as_deref() == Ok("1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing golden {} — render it with RUHARNESS_UPDATE_TUI_GOLDENS=1 and review it",
            path.display()
        )
    });
    if want != got {
        let (i, (w, g)) = want
            .lines()
            .chain(std::iter::repeat("<end>"))
            .zip(got.lines().chain(std::iter::repeat("<end>")))
            .enumerate()
            .find(|(_, (w, g))| w != g)
            .unwrap_or((0, ("", "")));
        panic!(
            "the view differs from golden {name} at row {}:\n  golden: {w}\n  now:    {g}\n\
                 A view change updates its golden in the same commit \
                 (RUHARNESS_UPDATE_TUI_GOLDENS=1 cargo test -p harness-tui) so the diff is reviewed.\n\
                 Full render:\n{got}",
            i + 1
        );
    }
}

/// The scratch copy's name holds the pid: its digits are masked by
/// position (a name cut with `…` keeps its length).
pub(crate) fn mask_scratch(text: &str) -> String {
    // A name cut in the middle (§9.4) shows the scratch copy's digits
    // after its "…": masked too.
    let masked = mask_after_ellipsis(text);
    let text = masked.as_str();
    let mut got = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("harness-tui-") {
        got.push_str(&rest[..i + "harness-tui-".len()]);
        rest = &rest[i + "harness-tui-".len()..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .unwrap_or(rest.len());
        got.extend(
            rest[..end]
                .chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c }),
        );
        rest = &rest[end..];
    }
    got.push_str(rest);
    got
}

pub(crate) fn mask_after_ellipsis(text: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for c in text.chars() {
        if c == '…' {
            digits = true;
            out.push(c);
            continue;
        }
        // The rest of the cut name: its digits masked.
        if digits && (c.is_ascii_alphanumeric() || c == '-') {
            out.push(if c.is_ascii_digit() { '0' } else { c });
            continue;
        }
        digits = false;
        out.push(c);
    }
    out
}

pub(crate) fn row_with<'a>(screen: &'a str, needle: &str) -> &'a str {
    screen
        .lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no row with {needle:?} in\n{screen}"))
}

pub(crate) fn propose(app: &App, workloads: bool, text: &str) {
    let kind = if workloads {
        crate::app::features_edit::DraftKind::Workloads
    } else {
        crate::app::features_edit::DraftKind::Features
    };
    let path = kind.proposed_path(&app.config).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
}

pub(crate) fn running(app: &mut App) {
    let argv: Vec<OsString> = [
        "/opt/ruharness/bin/harness",
        "--json",
        "verify",
        "u-lib",
        "--target=/work/case",
    ]
    .map(OsString::from)
    .to_vec();
    let mut narrator = Narrator::new("Re-check u-lib", &argv);
    narrator.on_event(&crate::events::Event::Check {
        unit: "u-lib".into(),
        name: "differential-driver".into(),
        passed: true,
        detail: "183832 bytes identical".into(),
    });
    let pending = app
        .act_argv(Act::Verify, Some("u-lib"), None, None)
        .unwrap();
    app.running = true;
    app.run = Some(RunPanel {
        argv,
        lines: vec![
            RunLine {
                tone: Tone::Good,
                text: "[check] symbol-set ✓ 1 exported symbol(s) match".into(),
            },
            RunLine {
                tone: Tone::Good,
                text: "[check] differential-driver ✓ 183832 bytes identical".into(),
            },
        ],
        exit: None,
        saw_result: false,
        expect_attempt: None,
        act: Act::Verify,
        recorded: false,
        cleanup: None,
        narrator,
        // The elapsed time shows as whole seconds: a start in the past
        // that renders the same whatever the test's speed.
        started: Instant::now() - std::time::Duration::from_millis(41_050),
        plan_changes: 0,
        pending,
        collect: Default::default(),
        log_from: 0,
        status: None,
        trial_event: None,
        cut_short: None,
    });
}

// ----- the mouse (§7) ------------------------------------------------------

pub(crate) const LEFT: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
pub(crate) const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);

pub(crate) fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub(crate) fn mouse(kind: MouseEventKind, (column, row): (u16, u16)) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

/// One mouse event read at `now` on time, through the loop's own step
/// (`App::on_event`: the quiet time, then the gesture).
pub(crate) fn event(app: &mut App, kind: MouseEventKind, at: (u16, u16), now: Instant) -> Command {
    app.on_event(TermEvent::Mouse(mouse(kind, at)), now, Duration::ZERO)
}

/// A left press and its release at `at`, read at `now`: what the
/// release (or the press) did.
pub(crate) fn click(app: &mut App, at: (u16, u16), now: Instant) -> Command {
    crate::app::tests::a_moment_later(app);
    let pressed = event(app, LEFT, at, now);
    let released = event(app, UP, at, now + ms(20));
    if pressed == Command::None {
        released
    } else {
        pressed
    }
}

/// A spot inside the region the last frame recorded for `hit` (the one
/// on top).
pub(crate) fn spot(app: &App, hit: &Hit) -> (u16, u16) {
    let (r, _) = app
        .hits
        .iter()
        .rev()
        .find(|(_, h)| h == hit)
        .unwrap_or_else(|| panic!("{hit:?} is not drawn: {:?}", app.hits));
    (r.x + r.width / 2, r.y)
}

/// [`click`] on the region recorded for `hit`.
pub(crate) fn click_on(app: &mut App, hit: &Hit, now: Instant) -> Command {
    let at = spot(app, hit);
    click(app, at, now)
}

pub(crate) fn drawn(app: &App, hit: &Hit) -> bool {
    app.hits.iter().any(|(_, h)| h == hit)
}

/// A dialog that has been open long enough, armed and drawn armed: what
/// a click may answer.
pub(crate) fn ready(app: &mut App, width: u16, height: u16, opened: Instant) -> Instant {
    render(app, width, height);
    app.arm(opened + ms(400), false);
    app.arm(opened + ms(800), false);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
    render(app, width, height);
    opened + CLICK_SETTLE + ms(1)
}

/// A summary's lines as plain text, one string per line.
pub(crate) fn summary_text(app: &App, unit: &UnitView, width: usize) -> Vec<String> {
    unit_summary(app, unit, width)
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect()
}

/// The groups' headings in a summary, in order; and every heading
/// after the lead stands under exactly one blank line, with its rows
/// indented two (or the checks' own strip), never two blanks running.
pub(crate) fn summary_groups(lines: &[String]) -> Vec<String> {
    let headings = [
        "This piece",
        "Where it stands",
        "Checks",
        "Functions (",
        "Shared variables (",
        "Helpers (",
    ];
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if headings.iter().any(|h| line.starts_with(h)) {
            assert!(i >= 1 && lines[i - 1].is_empty(), "{i}: {lines:#?}");
            assert!(i < 2 || !lines[i - 2].is_empty(), "{i}: {lines:#?}");
            assert!(
                lines
                    .get(i + 1)
                    .is_some_and(|l| l.starts_with("  ") || line.starts_with("Checks")),
                "{i}: {lines:#?}"
            );
            found.push(line.clone());
        }
    }
    assert!(
        !lines.windows(2).any(|w| w[0].is_empty() && w[1].is_empty()),
        "{lines:#?}"
    );
    assert_eq!(lines.last().map(String::as_str), Some(""), "{lines:#?}");
    found
}

// ----- the person's features (docs/FEATURES-DESIGN.md §8) -----------------

pub(crate) const FEATURES_TOML: &str = "schema_version = 1\n\
[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\
[[feature]]\nid = \"help\"\nname = \"Show the help\"\n\
[[scenario]]\nfeature = \"gzip\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"sample:text\"\n\
[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

/// zopfli with `text` as its features, and u001's verdicts from before
/// it had any (their features inputs dropped).
pub(crate) fn zopfli_with_features(tag: &str, text: &str) -> App {
    let app = crate::app::tests::app_of_without_features("targets/zopfli", tag);
    let unit = app.config.target.join("migration/units/u001-katajainen");
    for name in ["oracle-latest.json", "oracle-last-green.json"] {
        let path = unit.join(name);
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let inputs = v["inputs"].as_object_mut().unwrap();
        for key in ["features", "program", "features_skipped"] {
            inputs.remove(key);
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    }
    let dir = app.config.target.join("migration/features");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("features.toml"), text).unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

/// A current map in which gzip runs katajainen and main, help runs main.
pub(crate) fn write_current_map(app: &App) {
    write_map_with(app, |_| {});
}

/// [`write_current_map`], changed by `tweak` before it is written.
pub(crate) fn write_map_with(app: &App, tweak: impl Fn(&mut harness_core::features::FeatureMap)) {
    let read = crate::load::read(&app.config.target).unwrap();
    let now = read.map_now.expect("today's inputs");
    let record =
        |f: &str, s: &str, funcs: Vec<(&str, &str)>| harness_core::features::ScenarioRecord {
            feature: f.into(),
            scenario: s.into(),
            end: "exit 0".into(),
            stdout_bytes: 1,
            stderr_bytes: 0,
            stderr_head: String::new(),
            stable: true,
            probe_agrees: true,
            noted: "complete".into(),
            reason: None,
            functions: funcs
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
            files_left: 0,
        };
    let mut map = harness_core::features::FeatureMap {
        schema: harness_core::features::MAP_SCHEMA_NAME.into(),
        schema_version: 1,
        inputs: now,
        unwatched: vec![],
        unwatched_reasons: Vec::new(),
        scenarios: vec![
            record(
                "gzip",
                "text",
                vec![
                    ("src/zopfli/katajainen.c", "ZopfliLengthLimitedCodeLengths"),
                    ("src/zopfli/zopfli_bin.c", "main"),
                ],
            ),
            record("help", "flag", vec![("src/zopfli/zopfli_bin.c", "main")]),
        ],
    };
    tweak(&mut map);
    std::fs::write(
        harness_core::features::map_path(&harness_core::ledger::Ledger::new(&app.config.target)),
        map.to_bytes().unwrap(),
    )
    .unwrap();
}

/// Speed results on a copy of zopfli: the C alone, the program as it
/// stands and u001, each on two workloads, with today's digests (or
/// `stale` ones).
pub(crate) fn write_speed_results(app: &App, stale: bool) -> App {
    use harness_core::perf::results::{
        self as res, Compilers, Computer, CrateDigest, LeftOut, ProgramResults, Row, RowInputs,
        Run, Step1, Step1Run, UnitRef, UnitResults,
    };
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    std::fs::create_dir_all(root.join("bench")).unwrap();
    std::fs::write(root.join("bench/big.txt"), "big ".repeat(1000)).unwrap();
    std::fs::write(root.join("bench/small.txt"), "small\n").unwrap();
    std::fs::create_dir_all(&perf).unwrap();
    std::fs::write(
        perf.join("workloads.toml"),
        "schema_version = 1\n\
             [[workload]]\nid = \"big-text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/big.txt\"\n\
             [[workload]]\nid = \"many-small\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/small.txt\"\n",
    )
    .unwrap();
    // A first read gives today's digests.
    let id = "u001-katajainen";
    let fake = format!("blake3:{}", "f".repeat(64));
    std::fs::create_dir_all(perf.join(res::UNITS_DIR)).unwrap();
    let mut file = UnitResults::new(id);
    file.rows.push(Row {
        workload: "big-text".into(),
        outcome: "not-verified".into(),
        short: None,
        runs: None,
        platform_metrics: None,
        inputs: RowInputs {
            workload: fake.clone(),
            program: fake.clone(),
            crates: None,
            replaces: None,
            program_name: "zopfli".into(),
            units: None,
            left_out: None,
            recipe: harness_core::perf::PERF_RECIPE.into(),
            launcher: harness_core::perf::PERF_LAUNCHER.into(),
            computer: Computer {
                os: "15.6".into(),
                build: "24G84".into(),
                arch: "arm64".into(),
                cpu: "Apple M3".into(),
                two_kinds: true,
                fast_cores: 4,
            },
            compilers: Compilers {
                cc: "Apple clang version 17.0.0".into(),
                rustc: Some("rustc 1.94.1 (e408947bf 2026-03-25)".into()),
            },
        },
        c: None,
        other: None,
        std: None,
        fat_lto: None,
        profile: None,
        step1: None,
        failed_run: None,
        setup: Some(res::SetupFacts {
            reason: Some("not-fresh".into()),
            ..res::SetupFacts::default()
        }),
        first_difference: None,
        found_before: None,
        last_try: None,
    });
    res::write_unit(&res::unit_path(&perf, id), &file).unwrap();
    let read = crate::load::read(&root).unwrap();
    let p = &read.snapshot.perf;
    let digest = |w: &str| match p.inputs.get(w) {
        Some(crate::perfread::InputNow::Digest(d)) if !stale => d.clone(),
        _ => fake.clone(),
    };
    let program = if stale {
        fake.clone()
    } else {
        p.program_now.clone().expect("the program's digest")
    };
    let krate = p.crates.get(id).expect("u001's crate digest").clone();
    let program_name = read.snapshot.program_name.clone();
    // Runs around `base` cycles, spread ±1 % evenly.
    let side = |base: f64| -> Vec<Run> {
        (0..15)
            .map(|i| {
                let c = base * (1.0 + 0.01 * (i as f64 / 7.0 - 1.0));
                Run {
                    instructions: Some(33_000_000_000),
                    cycles: Some(c as u64),
                    cpu_us: Some((c / 3_200.0) as u64),
                    wall_us: Some((c / 3_200.0) as u64 + 5_000),
                    memory: Some(12_400_000),
                    p_instructions: Some(33_000_000_000),
                    p_cycles: Some(c as u64),
                    load: Some(150),
                    end: "exit 0".into(),
                    ..Run::default()
                }
            })
            .collect()
    };
    let short = |cpu: u64| Step1 {
        c_first: Step1Run {
            instructions: Some(2_000_000),
            cpu_us: Some(cpu),
            end: "exit 0".into(),
            stdout_bytes: 30,
            stderr_bytes: 0,
        },
        other: None,
        c_second: Step1Run {
            instructions: Some(2_000_000),
            cpu_us: Some(cpu),
            end: "exit 0".into(),
            stdout_bytes: 30,
            stderr_bytes: 0,
        },
    };
    let base = file.rows[0].clone();
    let inputs = |w: &str, rust: bool| RowInputs {
        workload: digest(w),
        program: program.clone(),
        program_name: program_name.clone(),
        compilers: Compilers {
            cc: base.inputs.compilers.cc.clone(),
            rustc: rust.then(|| base.inputs.compilers.rustc.clone().unwrap()),
        },
        ..base.inputs.clone()
    };
    let measured = |w: &str, rust: bool, slower: Option<f64>| Row {
        workload: w.into(),
        outcome: if slower.is_some() {
            "measured"
        } else {
            "baseline"
        }
        .into(),
        short: Some(false),
        runs: Some(15),
        platform_metrics: Some("macos-v6-cycles".into()),
        inputs: inputs(w, rust),
        c: Some(side(3.9e9)),
        other: slower.map(|s| side(3.9e9 * (1.0 + s))),
        std: rust.then_some(true),
        setup: None,
        ..base.clone()
    };
    let too_short = |w: &str, rust: bool| Row {
        workload: w.into(),
        outcome: "too-short".into(),
        inputs: inputs(w, rust),
        step1: Some(Step1 {
            other: rust.then(|| short(1_100).c_first),
            ..short(1_000)
        }),
        setup: None,
        ..base.clone()
    };
    let mut unit = UnitResults::new(id);
    let mut u_big = measured("big-text", true, Some(0.062));
    u_big.inputs.crates = Some(vec![CrateDigest {
        id: id.into(),
        digest: krate.clone(),
    }]);
    u_big.inputs.replaces = Some(
        read.snapshot
            .unit(id)
            .unwrap()
            .unit
            .oracle_param_list("replaces"),
    );
    let mut u_small = too_short("many-small", true);
    u_small.inputs.crates = u_big.inputs.crates.clone();
    u_small.inputs.replaces = u_big.inputs.replaces.clone();
    unit.rows = vec![u_big, u_small];
    res::write_unit(&res::unit_path(&perf, id), &unit).unwrap();
    let held = |mut r: Row| {
        r.inputs.units = Some(vec![UnitRef {
            id: id.into(),
            crate_digest: krate.clone(),
        }]);
        r.inputs.left_out = Some(vec![LeftOut {
            id: "u-zopfli_bin".into(),
            crate_digest: String::new(),
            reason: "does-not-link".into(),
        }]);
        r
    };
    let program_file = ProgramResults {
        c_alone: vec![
            measured("big-text", false, None),
            too_short("many-small", false),
        ],
        as_it_stands: vec![
            held(measured("big-text", true, Some(0.062))),
            held(too_short("many-small", true)),
        ],
        ..ProgramResults::default()
    };
    res::write_program(&res::program_path(&perf), &program_file).unwrap();
    crate::app::tests::app_of_path(&root)
}

/// The workload whose id is the longest allowed (24 characters).
pub(crate) const LONG_WORKLOAD: &str = "compress-a-big-text-file";

/// [`write_speed_results`] and what the Speed View's golden must show
/// (§4 *The cockpit*, build notes 16, 23 and 28): a workload whose id is
/// 24 characters, its C-alone line at 12.41 s and 124.3 MB with a C-side
/// last try beside it, a unit row on several cores, and the program as
/// it stands built with a second rustc.
pub(crate) fn write_speed_golden(app: &App) -> App {
    use harness_core::perf::results::{self as res, LastTry};
    let app = write_speed_results(app, false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    assert_eq!(LONG_WORKLOAD.len(), 24);
    let workloads = perf.join("workloads.toml");
    let mut text = std::fs::read_to_string(&workloads).unwrap();
    text.push_str(&format!(
        "[[workload]]\nid = \"{LONG_WORKLOAD}\"\nargs = [\"--i10\", \"{{input}}\"]\n\
             input = \"bench/big.txt\"\n"
    ));
    std::fs::write(&workloads, text).unwrap();
    let read = crate::load::read(&root).unwrap();
    let Some(crate::perfread::InputNow::Digest(digest)) =
        read.snapshot.perf.inputs.get(LONG_WORKLOAD).cloned()
    else {
        panic!("{:?}", read.snapshot.perf.inputs)
    };
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    let mut c = program.c_alone[0].clone();
    c.workload = LONG_WORKLOAD.into();
    c.inputs.workload = digest.clone();
    for r in c.c.iter_mut().flatten() {
        r.cpu_us = Some(12_410_000);
        r.wall_us = Some(12_415_000);
        r.memory = Some(124_300_000);
    }
    c.last_try = Some(LastTry {
        outcome: "c-unstable".into(),
        setup: None,
        units: None,
    });
    program.c_alone.push(c);
    for r in &mut program.as_it_stands {
        r.inputs.compilers.rustc = Some("rustc 1.95.0 (0a1b2c3d4 2026-05-14)".into());
    }
    res::write_program(&path, &program).unwrap();
    let id = "u001-katajainen";
    let path = res::unit_path(&perf, id);
    let mut unit = res::read_unit(&path, id).unwrap().unwrap();
    let mut u = unit.rows[0].clone();
    u.workload = LONG_WORKLOAD.into();
    u.inputs.workload = digest;
    for r in u.other.iter_mut().flatten() {
        r.wall_us = r.cpu_us.map(|c| c / 4);
    }
    unit.rows.push(u);
    res::write_unit(&path, &unit).unwrap();
    crate::app::tests::app_of_path(&root)
}

/// A try of `unit`'s stopped at a hand-off, as the command line leaves
/// it: its record in progress (a test program's when `driver`) and its
/// request with no answer yet.
pub(crate) fn waiting_try(app: &App, unit: &str, id: &str, driver: bool) {
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let seed = app
        .snapshot
        .unit("u001-katajainen")
        .and_then(|u| u.attempts.first())
        .expect("u001's try")
        .record
        .clone();
    let c_now = app.snapshot.unit(unit).expect("the piece");
    let record = harness_core::attempts::AttemptRecord {
        id: id.into(),
        unit: unit.into(),
        unit_source: c_now.unit.source_hash.clone(),
        stage: driver.then(|| "driver".to_string()),
        outcome: "in-progress".into(),
        turns: vec![],
        candidate_digest: String::new(),
        promoted: false,
        seeded_from: None,
        steer_note: None,
        // Its question is a file beside it: a hand-off's.
        provider_kind: harness_core::attempts::EXTERNAL_KIND.into(),
        // Asked after everything that is there.
        step: harness_core::attempts::next_step(&ledger.unit_dir(unit)),
        ..seed
    };
    let dir = if driver {
        harness_core::attempts::driver_attempt_dir(&ledger, unit, id)
    } else {
        harness_core::attempts::attempt_dir(&ledger, unit, id)
    };
    std::fs::create_dir_all(&dir).unwrap();
    record.store(&dir).unwrap();
    let traces = ledger
        .unit_dir(unit)
        .join(if driver { "driver-traces" } else { "traces" });
    std::fs::create_dir_all(&traces).unwrap();
    std::fs::write(traces.join("0badf00d.request.json"), "{}").unwrap();
}

/// The try `id` of `unit`, in progress with no turn, gets an answer the judge
/// could say nothing of, for `why`, as `migrate` keeps it: with its question
/// and answer on disk, the try named by that question. Its new id, and the
/// answer.
pub(crate) fn keep_answer(
    app: &App,
    unit: &str,
    id: &str,
    why: &str,
) -> (String, harness_core::not_judged::Answer) {
    keep_answer_in(&app.config.ledger(), unit, id, why)
}

/// [`keep_answer`], of the tool whose ledger that is.
pub(crate) fn keep_answer_in(
    ledger: &harness_core::ledger::Ledger,
    unit: &str,
    id: &str,
    why: &str,
) -> (String, harness_core::not_judged::Answer) {
    let dir = harness_core::attempts::attempt_dir(ledger, unit, id);
    let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
    let request = harness_core::traits::CompletionRequest {
        model: record.model.clone(),
        system: "words of an earlier day".into(),
        user: format!("translate {unit}"),
        max_tokens: 16_384,
    };
    let key = harness_core::traces::request_key(&request).unwrap();
    record.id = harness_core::attempts::attempt_id_with(
        unit,
        &record.unit_source,
        &record.driver,
        &record.provider_kind,
        &record.model,
        &key,
        record.requester.as_deref(),
    );
    let text = "the answer";
    let answer = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    let traces = harness_core::waiting::traces_dir(ledger, &record);
    std::fs::create_dir_all(&traces).unwrap();
    let request = serde_json::to_string(&request).unwrap();
    std::fs::write(traces.join(format!("{key}.request.json")), request).unwrap();
    std::fs::write(
        traces.join(format!("{key}.response.json")),
        answer.to_string(),
    )
    .unwrap();
    let to = dir.with_file_name(&record.id);
    std::fs::rename(&dir, &to).unwrap();
    record.store(&to).unwrap();
    let answer = harness_core::not_judged::Answer {
        request: key,
        response_hash: harness_core::hash::bytes_hash(text.as_bytes()),
    };
    harness_core::not_judged::keep(&to, why, answer.clone()).unwrap();
    (record.id, answer)
}
