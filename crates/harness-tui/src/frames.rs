//! When the event loop draws a frame (docs/COCKPIT-WRAPPER-DESIGN.md §9.8,
//! as built (c)): only when it could differ from the last one. A frame is
//! due when the loop reports a change ([`Pacer::changed`]: the first frame,
//! an input event, a finished load, the chat's output, a child's message or
//! end, a command carried out, a frame that rebuilt the tree's rows) or when
//! the screen's [`Face`] moved: a clock on screen reached its next shown
//! step, the notice came or went, a read started or ended, the Log view
//! gained a row, an open dialog's state changed.

use crate::app::{App, Mode, LAST_SHOWN_FOR};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The input wait while anything may come without a key: a command, the
/// chat, a read, a dialog arming (the loop's wait as before).
pub const BUSY_WAIT: Duration = Duration::from_millis(60);

/// The input wait while nothing at all is under way: a key still ends it at
/// once (`event::poll` returns as soon as input arrives).
pub const IDLE_WAIT: Duration = Duration::from_millis(250);

/// How long a running command's spinner keeps one frame, in milliseconds:
/// a second, so the cockpit draws once a second while it waits (it is open
/// while it times the person's programs, and must not be a noisy neighbour).
pub const SPINNER_STEP_MS: u128 = 1000;

/// An open dialog's state as the screen shows it: armed, seen to the end,
/// usable, "Too soon", a click refused, shown armed, "use the buttons", the
/// focused button, the first row shown, and "· or click" (armed, settled,
/// the mouse on).
type DialogFace = (bool, bool, bool, bool, bool, bool, bool, usize, usize, bool);

/// What the screen shows that moves without a change the loop reports: the
/// clocks on screen, at the step each is shown in, and a few values cheap
/// to read. Two equal faces, and no reported change, draw the same frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Face {
    /// The notice row: when its notice was posted (it expires, or another
    /// replaces it).
    notice: Option<Instant>,
    /// A read is under way ("Files · reading…").
    loading: bool,
    /// A command runs: its spinner's step, one each second, as its elapsed
    /// seconds are shown: a running command (a speed measurement above all)
    /// gets one frame a second from the cockpit, not ten.
    spinner: Option<u128>,
    /// The chat pane's "thinking N s", in whole seconds.
    chat_thinking: Option<u64>,
    /// A command waits on the chat's answer (the status row's heartbeat and
    /// the Log view's live row): the chat alive, its turn, thinking and
    /// heard seconds, and whether the last command's `Last:` still shows.
    heartbeat: Option<(bool, bool, Option<u64>, u64, bool)>,
    /// The Log view, open: its rows (in memory and dropped), whether its
    /// file is written, and the live row's wall clock in seconds.
    log: Option<(usize, usize, bool, Option<u64>)>,
    /// An open dialog.
    dialog: Option<DialogFace>,
    /// The chat's request shown, past its settle (its buttons usable).
    request_settled: bool,
    /// The start screen: its frame while something on it moves, the minutes
    /// of the run's piece in hand, and whether its Space waits or a guard is up
    /// (`App::start_face`).
    start: (Option<u32>, Option<u64>, (bool, bool)),
}

/// The frame-due decision: the last frame's [`Face`] and whether a change
/// was reported since.
#[derive(Debug, Clone)]
pub struct Pacer {
    last: Option<Face>,
    changed: bool,
}

impl Default for Pacer {
    fn default() -> Pacer {
        Pacer::new()
    }
}

impl Pacer {
    /// Nothing drawn yet: the first frame is due.
    pub fn new() -> Pacer {
        Pacer {
            last: None,
            changed: true,
        }
    }

    /// Something the loop handled or pumped changed what is shown.
    pub fn changed(&mut self) {
        self.changed = true;
    }

    /// A frame is due for a screen whose face is now `face`.
    pub fn due(&self, face: &Face) -> bool {
        self.changed || self.last.as_ref() != Some(face)
    }

    /// The due frame is due only because the face moved (a clock, the
    /// notice, a dialog's state): no reported change, so nothing a tree
    /// row says changed either.
    pub fn clock_only(&self) -> bool {
        !self.changed && self.last.is_some()
    }

    /// A frame was drawn; `face` is the screen's face after it (the view
    /// sets an open dialog's "seen" and "shown armed" as it draws).
    pub fn drawn(&mut self, face: Face) {
        self.last = Some(face);
        self.changed = false;
    }
}

impl App {
    /// The screen's [`Face`] at `now` (the frame's clock).
    pub fn face(&self, now: Instant) -> Face {
        // The screen's clock: never before the last input's.
        let t = now.max(self.now);
        let secs = |d: Duration| d.as_secs();
        let spinner = match (&self.run, self.running) {
            (Some(run), true) => {
                Some(now.saturating_duration_since(run.started).as_millis() / SPINNER_STEP_MS)
            }
            _ => None,
        };
        let chat_thinking = self
            .chat_on
            .then(|| self.chat.thinking_for(t).map(secs))
            .flatten();
        let heartbeat = self.chat_pause.as_ref().map(|p| {
            let fresh = self.last_ended.is_some_and(|ended| {
                ended > p.since && t.saturating_duration_since(ended) < LAST_SHOWN_FOR
            });
            (
                self.chat.alive(),
                self.chat.turn,
                self.chat.thinking_for(t).map(secs),
                secs(self.chat.heard_ago(t)),
                fresh,
            )
        });
        let log = matches!(self.mode, Mode::Log { .. }).then(|| {
            let live = crate::view::log_now_row(self).map(|_| {
                self.runlog
                    .wall_now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            });
            (
                self.runlog.events.len(),
                self.runlog.dropped,
                self.runlog.not_written.is_some(),
                live,
            )
        });
        let dialog = match &self.mode {
            Mode::Dialog(c) => {
                let d = &c.dialog;
                let settled = self.mouse
                    && d.armed
                    && now.saturating_duration_since(d.opened) >= crate::dialog::CLICK_SETTLE;
                Some((
                    d.armed,
                    d.seen,
                    d.usable,
                    d.too_soon,
                    d.click_refused,
                    d.shown_armed,
                    d.use_buttons,
                    d.focus,
                    d.scroll,
                    settled,
                ))
            }
            _ => None,
        };
        Face {
            notice: self.notice.as_ref().map(|n| n.at),
            loading: self.loading,
            spinner,
            chat_thinking,
            heartbeat,
            log,
            dialog,
            request_settled: self.asks.shown().is_some() && self.asks.settled(now),
            start: self.start_face(t),
        }
    }

    /// How long the loop waits for input: [`IDLE_WAIT`] when nothing at all
    /// is under way — no command (`child` says whether the loop holds one),
    /// no chat process alive or ending, no read in flight or asked for, no
    /// dialog open, no Continue of the chat's waiting, no Space of the start
    /// screen's that waits; else [`BUSY_WAIT`].
    pub fn input_wait(&self, child: bool) -> Duration {
        let quiet = !child
            && !self.running
            && !self.chat.alive()
            && self.chat.ending.is_empty()
            && !self.loading
            && self.load_request.is_none()
            && !matches!(self.mode, Mode::Dialog(_))
            && self.asks.waiting.is_none()
            && !self.start_waits()
            && !self.start_moving(self.frame_now.unwrap_or(self.now).max(self.now));
        if quiet {
            IDLE_WAIT
        } else {
            BUSY_WAIT
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, app_of};
    use crate::app::{Act, LoadWhy, Notice, NOTICE_TTL};
    use crate::tree::Selection;
    use crate::view::tests::render;
    use crate::view::{files_width, rows_need};
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// One pass of the loop at `now`, as `run` does it with no input: the
    /// frame clock, the notice's expiry, the frame when one is due, then a
    /// dialog's arming. Whether a frame was drawn.
    fn pass(app: &mut App, pacer: &mut Pacer, now: Instant) -> bool {
        app.set_frame_clock(now);
        app.expire_notice(now);
        let drawn = pacer.due(&app.face(now));
        if drawn {
            app.labels_steady = pacer.clock_only();
            let gen = app.rows_gen;
            render(app, 120, 40);
            pacer.drawn(app.face(now));
            if app.rows_gen != gen {
                pacer.changed();
            }
        }
        if app.dialog_waiting() {
            app.arm(now, false);
        }
        drawn
    }

    /// Frames drawn over `n` passes `every` apart from `from`.
    fn frames(app: &mut App, pacer: &mut Pacer, from: Instant, every: Duration, n: u32) -> u32 {
        (1..=n)
            .map(|i| u32::from(pass(app, pacer, from + every * i)))
            .sum()
    }

    /// The first frame, and the one a first frame's row rebuild asks for:
    /// a settled screen.
    fn settle(app: &mut App, pacer: &mut Pacer, t: Instant) -> Instant {
        app.notice = None;
        assert!(pass(app, pacer, t), "the first frame is drawn");
        let mut t = t;
        for _ in 0..3 {
            t += ms(60);
            pass(app, pacer, t);
        }
        assert!(!pass(app, pacer, t + ms(60)), "the screen settled");
        t + ms(60)
    }

    /// After the first frame, with nothing happening, no frame is due: not
    /// across a thousand passes, not across an hour of the clock.
    #[test]
    fn an_idle_cockpit_draws_nothing() {
        let mut app = app("frames-idle");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        assert_eq!(frames(&mut app, &mut pacer, t, ms(60), 1000), 0);
        assert_eq!(
            frames(&mut app, &mut pacer, t + ms(60_000), ms(3_600), 1000),
            0
        );
        assert_eq!(app.input_wait(false), IDLE_WAIT);
        assert_eq!(app.input_wait(true), BUSY_WAIT);
    }

    /// Each reported change makes exactly one frame due.
    #[test]
    fn a_reported_change_draws_one_frame() {
        let mut app = app("frames-change");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        for i in 0..5u32 {
            let at = t + ms(1_000) * (i * 10);
            pacer.changed();
            assert!(pass(&mut app, &mut pacer, at), "the change's frame");
            assert_eq!(
                frames(&mut app, &mut pacer, at, ms(60), 50),
                0,
                "and no other"
            );
        }
    }

    /// A key read (here: ↓ in the tree) is a reported change: one frame.
    #[test]
    fn a_key_draws_one_frame() {
        let mut app = app("frames-key");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        app.on_key(KeyEvent::from(KeyCode::Down), t);
        pacer.changed();
        assert!(pass(&mut app, &mut pacer, t + ms(1)));
        assert_eq!(frames(&mut app, &mut pacer, t + ms(1), ms(60), 100), 0);
    }

    /// A notice is a frame when it comes and one when it expires: none
    /// between.
    #[test]
    fn a_notice_draws_when_it_comes_and_when_it_goes() {
        let mut app = app("frames-notice");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        app.notice = Some(Notice {
            text: "something happened".into(),
            at: t,
        });
        assert!(pass(&mut app, &mut pacer, t + ms(10)), "it shows");
        let quiet = (NOTICE_TTL.as_millis() / 60) as u32 - 2;
        assert_eq!(frames(&mut app, &mut pacer, t + ms(10), ms(60), quiet), 0);
        assert!(app.notice.is_some());
        assert!(pass(&mut app, &mut pacer, t + NOTICE_TTL), "it goes");
        assert!(app.notice.is_none());
        assert_eq!(frames(&mut app, &mut pacer, t + NOTICE_TTL, ms(60), 100), 0);
    }

    /// A running command: a frame each spinner step (one a second, with its
    /// elapsed seconds), never more often however fast the loop passes; none
    /// once it ended and the end was drawn.
    #[test]
    fn a_running_command_draws_at_its_spinner_step() {
        let mut app = app("frames-run");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        let pending = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.on_spawned(&pending);
        app.run.as_mut().unwrap().started = t;
        pacer.changed();
        assert!(pass(&mut app, &mut pacer, t));
        // Ten seconds of passes every 10 ms: one frame per second.
        assert_eq!(frames(&mut app, &mut pacer, t, ms(10), 1000), 10);
        // Passes slower than the step: one frame each.
        assert_eq!(
            frames(&mut app, &mut pacer, t + ms(10_000), ms(1_500), 8),
            8
        );
        assert_eq!(app.input_wait(true), BUSY_WAIT);
        app.running = false;
        pacer.changed();
        let end = t + ms(20_000);
        assert!(pass(&mut app, &mut pacer, end));
        assert_eq!(frames(&mut app, &mut pacer, end, ms(60), 200), 0);
    }

    /// A dialog waiting to arm: drawn when it opens, then not again until
    /// it arms by itself ("ready" is one frame, which also marks it shown
    /// armed), and once more when a click would answer ("· or click");
    /// then nothing. The arming rules are the dialog's own: quiet for
    /// 300 ms after the frame that showed it whole.
    #[test]
    fn a_dialog_draws_the_frames_its_arming_needs() {
        let mut app = app("frames-dialog");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.now = t;
        app.ask(scan);
        let Mode::Dialog(c) = &mut app.mode else {
            panic!("the dialog opened")
        };
        c.dialog.opened = t;
        c.dialog.quiet_since = t;
        pacer.changed();
        assert!(pass(&mut app, &mut pacer, t), "the dialog's frame");
        assert!(app.dialog_waiting(), "seen whole, waiting to arm");
        assert_eq!(
            app.input_wait(false),
            BUSY_WAIT,
            "the arming is checked often"
        );
        let mut drawn = Vec::new();
        for i in 1..=50u32 {
            let at = t + ms(60) * i;
            if pass(&mut app, &mut pacer, at) {
                drawn.push(at.duration_since(t));
            }
        }
        let Mode::Dialog(c) = &app.mode else {
            panic!("still open")
        };
        assert!(c.dialog.armed && c.dialog.shown_armed);
        // Seen by the first frame, quiet from then: armed by the pass at
        // 300 ms (after that pass's frame check), so "ready" is drawn by the
        // next one; "· or click" once a second has passed since it opened.
        assert_eq!(drawn, vec![ms(360), ms(1_020)], "{drawn:?}");
        assert_eq!(frames(&mut app, &mut pacer, t + ms(3_000), ms(60), 100), 0);
    }

    /// The Log view: a row logged while it is open is a frame; its live row
    /// (a command running) ticks with the wall clock, once a second.
    #[test]
    fn the_log_view_draws_its_new_rows_and_its_clock() {
        let mut app = app("frames-log");
        let mut pacer = Pacer::new();
        app.open_log();
        let t = settle(&mut app, &mut pacer, Instant::now());
        app.say("a notice for the log");
        app.log_pass();
        assert!(pass(&mut app, &mut pacer, t + ms(1)));
        assert_eq!(frames(&mut app, &mut pacer, t + ms(1), ms(60), 100), 0);
        // A live row: the hand-off waits for the person (no spinner).
        app.last_waiting = true;
        pacer.changed();
        let wall = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        app.runlog.set_wall_clock(Some(wall));
        assert!(pass(&mut app, &mut pacer, t + ms(10_000)));
        assert!(!pass(&mut app, &mut pacer, t + ms(10_060)));
        app.runlog.set_wall_clock(Some(wall + ms(500)));
        assert!(
            !pass(&mut app, &mut pacer, t + ms(10_120)),
            "the same second"
        );
        app.runlog.set_wall_clock(Some(wall + ms(1_000)));
        assert!(
            pass(&mut app, &mut pacer, t + ms(10_180)),
            "the next second"
        );
        assert!(!pass(&mut app, &mut pacer, t + ms(10_240)));
    }

    /// A read under way and its end are frames ("Files · reading…").
    #[test]
    fn a_read_draws_when_it_starts_and_ends() {
        let mut app = app("frames-load");
        let mut pacer = Pacer::new();
        let t = settle(&mut app, &mut pacer, Instant::now());
        app.loading = true;
        assert!(pass(&mut app, &mut pacer, t + ms(1)));
        assert_eq!(app.input_wait(false), BUSY_WAIT);
        assert_eq!(frames(&mut app, &mut pacer, t + ms(1), ms(60), 20), 0);
        app.loading = false;
        assert!(pass(&mut app, &mut pacer, t + ms(2_000)));
        assert_eq!(frames(&mut app, &mut pacer, t + ms(2_000), ms(60), 20), 0);
    }

    /// The pane's width from the cached widest row is the width measured
    /// over every row: on the view tests' fixtures, before and after a
    /// fold, an unfold and a reload, and on the frames due only to a clock.
    #[test]
    fn the_cached_pane_width_is_the_measured_one() {
        let check = |app: &mut App, what: &str| {
            for w in [80u16, 120, 219] {
                // The second frame: the first may rebuild the rows for the
                // tree's height after the width was taken.
                render(app, w, 40);
                render(app, w, 40);
                let cached = files_width(app, w);
                assert_eq!(
                    app.rows_need.map(|(.., n)| n),
                    Some(rows_need(app)),
                    "{what} at {w}"
                );
                app.labels_steady = true;
                render(app, w, 40);
                assert_eq!(
                    files_width(app, w),
                    cached,
                    "{what} at {w}, a clock's frame"
                );
                let kept = app.rows_need;
                app.rows_need = None;
                assert_eq!(files_width(app, w), cached, "{what} at {w}, measured");
                app.rows_need = kept;
            }
        };
        for (fixture, tag) in [
            (crate::testutil::READ_SCALEFACTORS, "frames-w-sf"),
            ("targets/zopfli", "frames-w-zopfli"),
        ] {
            let mut app = app_of(fixture, tag);
            check(&mut app, &format!("{fixture} as opened"));
            // Unfold every row that folds, then fold them again.
            for _ in 0..3 {
                let shut: Vec<Selection> = app
                    .rows
                    .iter()
                    .filter(|r| r.expandable && !r.open)
                    .filter_map(|r| r.selection().cloned())
                    .collect();
                for sel in shut {
                    app.select(sel);
                    app.on_key(KeyEvent::from(KeyCode::Right), Instant::now());
                }
            }
            check(&mut app, &format!("{fixture} unfolded"));
            let open: Vec<Selection> = app
                .rows
                .iter()
                .filter(|r| r.expandable && r.open)
                .filter_map(|r| r.selection().cloned())
                .collect();
            for sel in open.into_iter().rev() {
                app.select(sel);
                app.on_key(KeyEvent::from(KeyCode::Left), Instant::now());
            }
            check(&mut app, &format!("{fixture} folded"));
            let read = crate::load::read(&app.config.target);
            app.on_loaded(read, LoadWhy::Key);
            check(&mut app, &format!("{fixture} reloaded"));
        }
    }
}
