//! Confirmation dialogs and their arming latch (docs/COCKPIT-WRAPPER-DESIGN.md
//! §5): no act, quit or cancel happens without an ARMED dialog.
//!
//! A dialog arms once three things hold — it was drawn whole (its words seen
//! to the end), at least [`ARM_QUIET`] passed since the last input event was
//! READ, and no input is pending at that moment — and then stays armed (a
//! latch). Before it arms, `Esc`, `n` and `Ctrl-C` take the safe choice,
//! scroll keys scroll (and restart the wait), and every other key is DROPPED
//! — never queued — and restarts the wait, with visible feedback. Focus
//! starts on the first button, the safe one. After arming, a button's letter
//! acts, or a focus move (`←`, `→`, `Tab`) followed by `Enter` activates the
//! focused button; `Enter` on the safe button takes the safe choice. So a
//! held `Enter` (auto-repeat arrives as `Press`) can never run anything: its
//! repeats keep restarting the wait, and once armed it sits on the safe
//! button. The clock and the pending-input flag are passed in: the logic is
//! tested without a terminal.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

/// The quiet time a dialog needs before it arms.
pub const ARM_QUIET: Duration = Duration::from_millis(300);
/// A click on a button answers only this long after the dialog opened
/// (review SAFE-B-2): longer than a double click, at any usual setting —
/// the second press of the double click that opened a dialog, landing on a
/// button drawn under the pointer, never presses it.
pub const CLICK_SETTLE: Duration = Duration::from_secs(1);

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The safe choice: Cancel, Keep for later, Stay, Keep running.
    Safe,
    /// Run the act (`y`).
    Run,
    /// A hand edit's override: record it (`y`).
    Record,
    /// A hand edit: discard it (`D`).
    Discard,
    /// Quit and let the running command finish (`q`).
    QuitLeave,
    /// Stop the running command and quit (`x`).
    QuitStop,
    /// Stop the running command (`x`).
    Stop,
    /// End the chat's conversation and start a new one.
    NewChat,
    /// Check the chat's connection again (`y`).
    CheckAgain,
    /// Run the plan, each green piece left for the person's Accept (`l`).
    RunLeave,
    /// Write the Rust program: change the folder first (`f`); runs nothing.
    Folder,
    /// Write the Rust program: change the name first (`r`); runs nothing.
    Name,
}

/// One button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// Its words (the editor dialog names the editor: **[Open nano]**).
    pub label: std::borrow::Cow<'static, str>,
    /// The key shown beside it (`Esc`, `y`, …).
    pub key: &'static str,
    /// The letters that press it once armed (none for the safe button,
    /// which `Esc`/`n` take at any time).
    pub letters: &'static [char],
    /// What it does.
    pub choice: Choice,
}

const fn button(
    label: &'static str,
    key: &'static str,
    letters: &'static [char],
    choice: Choice,
) -> Button {
    Button {
        label: std::borrow::Cow::Borrowed(label),
        key,
        letters,
        choice,
    }
}

/// The kinds of dialog, each with its buttons (§5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An act: Cancel, Run.
    Act,
    /// A staged hand edit's override: Keep for later, Record, Discard.
    Override,
    /// Quit while a command runs: Stay, Quit (let it finish), Stop it and quit.
    Quit,
    /// Quit with nothing running, asked by a click (review SAFE-B-4): Stay,
    /// Quit. The key `q` quits at once; a click is asked first.
    QuitIdle,
    /// Cancel the running command: Keep running, Stop it.
    Cancel,
    /// New chat (docs/CHAT-PANE-DESIGN.md §5.4): Stay, Start a new chat —
    /// no letter presses it (it opens from the chat, under the chat-dialog
    /// rules).
    NewChat,
    /// Before the features Edit hands the screen to an editor
    /// (docs/FEATURES-DESIGN.md §7.2): Cancel, Open.
    OpenEditor,
    /// A features draft that does not validate: Keep for later, Edit again,
    /// Discard.
    EditAgain,
    /// A save refused because the features file changed since the edit
    /// started (docs/FEATURES-DESIGN.md §7.2 step 5): Keep for later, Edit
    /// the new file, Discard my draft.
    FeaturesChanged,
    /// The chat's connection walk-through (docs/CHAT-PANE-DESIGN.md §1.6):
    /// Cancel, Check again.
    Connection,
    /// Open a tool or go back to the Project view while the chat holds a
    /// conversation: Stay, Go on with a new chat (`y`).
    Switch,
    /// Run the plan (docs/RUN-THE-PLAN-DESIGN.md): Cancel, Run and accept
    /// each green piece (`y`, the recommended one), Run and leave accepting
    /// to the person (`l`).
    RunPlan,
    /// Write the Rust program to a folder: Cancel, Write it (`y`), and two
    /// that run nothing — Change folder (`f`), Change name (`r`) — each
    /// opening a typed field (`n` stays Cancel, as in every dialog).
    Export,
    /// Build both programs for your own tests: Cancel, Build (`y`), and
    /// Change folder (`f`), which runs nothing and opens the typed field.
    BuildTo,
}

impl Kind {
    /// Its buttons, the safe one first.
    pub fn buttons(self) -> Vec<Button> {
        match self {
            Kind::Act => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                button("Run", "y", &['y', 'Y'], Choice::Run),
            ],
            Kind::Override => vec![
                button("Keep for later", "Esc", &[], Choice::Safe),
                button("Record", "y", &['y', 'Y'], Choice::Record),
                button("Discard", "D", &['D'], Choice::Discard),
            ],
            Kind::Quit => vec![
                button("Stay", "Esc", &[], Choice::Safe),
                button("Quit, let it finish", "q", &['q', 'Q'], Choice::QuitLeave),
                button("Stop it and quit", "x", &['x'], Choice::QuitStop),
            ],
            Kind::QuitIdle => vec![
                button("Stay", "Esc", &[], Choice::Safe),
                button("Quit", "q", &['q', 'Q'], Choice::QuitLeave),
            ],
            Kind::Cancel => vec![
                button("Keep running", "Esc", &[], Choice::Safe),
                button("Stop it", "x", &['x'], Choice::Stop),
            ],
            Kind::NewChat => vec![
                button("Stay", "Esc", &[], Choice::Safe),
                button("Start a new chat", "Enter", &[], Choice::NewChat),
            ],
            Kind::Switch => vec![
                button("Stay", "Esc", &[], Choice::Safe),
                button("Go on, with a new chat", "y", &['y', 'Y'], Choice::NewChat),
            ],
            Kind::OpenEditor => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                button("Open", "y", &['y', 'Y'], Choice::Run),
            ],
            Kind::EditAgain => vec![
                button("Keep for later", "Esc", &[], Choice::Safe),
                button("Edit again", "y", &['y', 'Y'], Choice::Run),
                button("Discard", "D", &['D'], Choice::Discard),
            ],
            Kind::FeaturesChanged => vec![
                button("Keep for later", "Esc", &[], Choice::Safe),
                button("Edit the new file", "y", &['y', 'Y'], Choice::Run),
                button("Discard my draft", "D", &['D'], Choice::Discard),
            ],
            Kind::Connection => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                button("Check again", "y", &['y', 'Y'], Choice::CheckAgain),
            ],
            Kind::RunPlan => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                // Short labels: the three buttons must fit the dialog's one
                // button row (74 columns); the body says what each does.
                button("Run and accept green pieces", "y", &['y', 'Y'], Choice::Run),
                button("Run, I accept", "l", &['l', 'L'], Choice::RunLeave),
            ],
            // Four on the one button row: 72 of its 74 columns.
            Kind::Export => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                button("Write it", "y", &['y', 'Y'], Choice::Run),
                button("Change folder", "f", &['f', 'F'], Choice::Folder),
                button("Change name", "r", &['r', 'R'], Choice::Name),
            ],
            Kind::BuildTo => vec![
                button("Cancel", "Esc", &[], Choice::Safe),
                button("Build", "y", &['y', 'Y'], Choice::Run),
                button("Change folder", "f", &['f', 'F'], Choice::Folder),
            ],
        }
    }
}

/// What a key did to a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It stays open.
    Stay,
    /// It closes with this choice.
    Close(Choice),
}

/// A dialog's state (its words live with its owner).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    /// Which dialog.
    pub kind: Kind,
    /// Its buttons, the safe one first.
    pub buttons: Vec<Button>,
    /// The focused button (starts on the safe one).
    pub focus: usize,
    /// First row shown (a long argv scrolls).
    pub scroll: usize,
    /// Drawn whole, its words seen to the end (set by the view).
    pub seen: bool,
    /// The latch: once armed, it stays armed.
    pub armed: bool,
    /// When the last input event was read (the quiet time runs from here).
    pub quiet_since: Instant,
    /// Input was dropped before arming: "Too soon — wait for ready".
    pub too_soon: bool,
    /// A click on a button was refused although armed (it had not
    /// settled, or no frame had shown it armed): "Too soon — click again"
    /// until the next accepted press or key (review N-C3-7).
    pub click_refused: bool,
    /// When the loop first found it drawn whole: the quiet time also runs
    /// from here, so a stalled loop never arms a dialog on the very frame
    /// that first shows it (review SAFE-5).
    pub seen_at: Option<Instant>,
    /// The last frame could show it (set by the view): a dialog on a
    /// terminal too small to show its words and buttons neither arms nor
    /// acts, whatever it showed before (review N2-4).
    pub usable: bool,
    /// When it opened (a click answers only [`CLICK_SETTLE`] later).
    pub opened: Instant,
    /// A frame showed it armed ("ready"), set by the view: a click answers
    /// only what the user saw (review SAFE-B-7).
    pub shown_armed: bool,
    /// Opened while the chat had the focus: the chat-dialog rules
    /// (docs/CHAT-PANE-DESIGN.md §3.2) — no letter presses a button, and a
    /// focus move or `Enter` in a burst is dropped.
    pub chat_rules: bool,
    /// A letter was dropped under the chat-dialog rules: "use the buttons".
    pub use_buttons: bool,
    /// The command it runs is shown under its words ([`COMMAND_KEY`]
    /// toggles it): hidden at first, the words say what happens.
    pub show_command: bool,
}

/// The key that shows a dialog's command, and hides it again: free in
/// every dialog (no button's letter, never `y`, Enter or Esc).
pub const COMMAND_KEY: char = 'c';

/// The dialog's key line entry for [`COMMAND_KEY`], by whether the command
/// is shown.
pub fn command_hint(shown: bool) -> &'static str {
    if shown {
        "hide command"
    } else {
        "show command"
    }
}

impl Dialog {
    /// A fresh dialog, opened by an input read at `now`.
    pub fn new(kind: Kind, now: Instant) -> Dialog {
        Dialog {
            kind,
            buttons: kind.buttons(),
            focus: 0,
            scroll: 0,
            seen: false,
            armed: false,
            quiet_since: now,
            too_soon: false,
            seen_at: None,
            usable: true,
            opened: now,
            shown_armed: false,
            click_refused: false,
            chat_rules: false,
            use_buttons: false,
            show_command: false,
        }
    }

    /// Show the command, or hide it again: a key read at `now` (the quiet
    /// time restarts as for any key; nothing is pressed).
    pub fn toggle_command(&mut self, now: Instant) {
        self.input(now);
        self.click_refused = false;
        self.show_command = !self.show_command;
    }

    /// An input event was read at `now` (a key, a paste, a resize, the
    /// mouse): the quiet time starts again (until armed).
    pub fn input(&mut self, now: Instant) {
        if !self.armed {
            self.quiet_since = now;
        }
    }

    /// The event loop's check after a draw: arm when drawn whole, quiet for
    /// [`ARM_QUIET`], with no input `pending`. Returns whether it is armed.
    pub fn arm(&mut self, now: Instant, pending: bool) -> bool {
        if self.seen && self.seen_at.is_none() {
            self.seen_at = Some(now);
        }
        let since = self
            .seen_at
            .map_or(self.quiet_since, |s| s.max(self.quiet_since));
        if !self.armed
            && self.seen
            && self.usable
            && !pending
            && now.saturating_duration_since(since) >= ARM_QUIET
        {
            self.armed = true;
            self.too_soon = false;
        }
        self.armed
    }

    /// Whether `arm` could still change something (the loop polls for
    /// pending input only then).
    pub fn waiting(&self) -> bool {
        !self.armed && self.seen
    }

    /// One key press, read at `now` (the caller already reported it through
    /// [`Dialog::input`] or not — this restarts the quiet time itself).
    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Outcome {
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        self.input(now);
        self.click_refused = false;
        // The safe choice is always one key away.
        if ctrl_c
            || key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N')))
        {
            return Outcome::Close(Choice::Safe);
        }
        let scroll = match key.code {
            KeyCode::Up | KeyCode::Char('k') if plain => Some(-1),
            KeyCode::Down | KeyCode::Char('j') if plain => Some(1),
            KeyCode::PageUp => Some(-10),
            KeyCode::PageDown | KeyCode::Char(' ') => Some(10),
            KeyCode::Home => Some(isize::MIN / 2),
            KeyCode::End => Some(isize::MAX / 2),
            _ => None,
        };
        if let Some(by) = scroll {
            // The view clamps it to what the rows need.
            self.scroll = self.scroll.saturating_add_signed(by);
            return Outcome::Stay;
        }
        if !self.armed || !self.usable {
            self.too_soon = true;
            return Outcome::Stay;
        }
        let n = self.buttons.len();
        match key.code {
            // Focus never wraps: `←` from the safe button stays on it, and a
            // destructive button is only ever reached by moving right to it
            // (review USE-1/SAFE-6).
            KeyCode::Right | KeyCode::Tab => self.focus = (self.focus + 1).min(n - 1),
            KeyCode::Left | KeyCode::BackTab => self.focus = self.focus.saturating_sub(1),
            KeyCode::Enter => return Outcome::Close(self.buttons[self.focus].choice),
            KeyCode::Char(c) if plain => {
                if let Some(b) = self.buttons.iter().find(|b| b.letters.contains(&c)) {
                    return Outcome::Close(b.choice);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// A key under the chat-dialog rules, when they apply
    /// (docs/CHAT-PANE-DESIGN.md §3.2): a person typing into the chat who
    /// opened a dialog by mistake can never press Run. No letter presses a
    /// button — `Esc`, `n` and `N` still take the safe choice and `j`, `k`
    /// and `Space` still scroll; any other letter is dropped ("use the
    /// buttons") — and a focus move or `Enter` read in a `burst` (keys
    /// within 5 ms of each other: a paste without bracketed paste, a key
    /// repeat) is dropped as a typed-ahead key is before arming. Otherwise
    /// [`Dialog::on_key`].
    pub fn on_key_in(&mut self, key: KeyEvent, now: Instant, burst: bool) -> Outcome {
        if self.chat_rules {
            let plain = !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            if let KeyCode::Char(c) = key.code {
                if plain && !matches!(c, 'n' | 'N' | 'j' | 'k' | ' ') {
                    self.input(now);
                    self.use_buttons = true;
                    self.click_refused = false;
                    return Outcome::Stay;
                }
            }
            // Tab is how a typist leaves the chat: it never moves a chat
            // dialog's focus — only ← and → do (review SAF-10).
            if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                self.input(now);
                self.use_buttons = true;
                return Outcome::Stay;
            }
            let moves = matches!(key.code, KeyCode::Left | KeyCode::Right | KeyCode::Enter);
            if burst && moves {
                self.input(now);
                self.too_soon = true;
                return Outcome::Stay;
            }
        }
        self.on_key(key, now)
    }

    /// A press on button `i`, read at `now` (docs/COCKPIT-WRAPPER-DESIGN.md
    /// §7): whether its release on the button may press it. A click is a
    /// deliberate press at a position, so no prior move is needed — but
    /// never within [`CLICK_SETTLE`] of the dialog opening (review
    /// SAFE-B-2), only on a frame that can show the dialog, and for any
    /// button but the safe one only once the dialog is armed AND was drawn
    /// armed (SAFE-B-7: the user saw "ready"). Refused, it is dropped like a
    /// key: "Too soon", and the quiet time restarts.
    /// `late`: how long the press may have waited in the input queue — it
    /// is settled only if it came after the settle time even so (review
    /// N-C2-2).
    pub fn press_button(&mut self, i: usize, now: Instant, late: Duration) -> bool {
        self.input(now);
        let settled = now
            .saturating_duration_since(self.opened)
            .saturating_sub(late)
            >= CLICK_SETTLE;
        let ok = settled
            && self.usable
            && i < self.buttons.len()
            && (i == 0 || (self.armed && self.shown_armed));
        if ok {
            self.click_refused = false;
        } else if self.armed {
            self.click_refused = true;
        } else {
            self.too_soon = true;
        }
        ok
    }

    /// The release of an accepted press on button `i` (on the same button):
    /// its choice — unless the frame can no longer show the dialog.
    pub fn release_button(&self, i: usize) -> Outcome {
        match self.buttons.get(i) {
            Some(b) if self.usable => Outcome::Close(b.choice),
            _ => Outcome::Stay,
        }
    }

    /// The status the dialog shows beside its buttons.
    pub fn state_text(&self) -> String {
        if self.armed && self.click_refused {
            // A click refused while it settles (review SAFE-B-2).
            "Too soon — click again".into()
        } else if self.armed && self.chat_rules && self.use_buttons {
            "use the buttons: → then Enter".into()
        } else if self.armed && self.chat_rules {
            "ready: → then Enter".into()
        } else if self.armed {
            let letter = self.buttons.get(1).map_or("y", |b| b.key);
            format!("ready: → then Enter, or {letter}")
        } else if !self.seen {
            // Waiting alone never arms it: say what does (review USE-12).
            "↓ more below — scroll to the end".into()
        } else if self.too_soon {
            "Too soon — wait for ready".into()
        } else {
            "reading…".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(c: KeyCode) -> KeyEvent {
        KeyEvent::from(c)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A dialog drawn whole at `t0`, as the view leaves it.
    fn drawn(kind: Kind, t0: Instant) -> Dialog {
        let mut d = Dialog::new(kind, t0);
        d.seen = true;
        d.seen_at = Some(t0);
        d
    }

    /// Mutation-checked rule: the latch drops early input. A key before
    /// arming is dropped, says so, and restarts the wait.
    #[test]
    fn a_key_before_arming_is_dropped_and_restarts_the_wait() {
        let t0 = Instant::now();
        let mut d = drawn(Kind::Act, t0);
        assert!(!d.arm(t0 + ms(299), false), "not before 300 ms");
        assert_eq!(
            d.on_key(press(KeyCode::Char('y')), t0 + ms(250)),
            Outcome::Stay
        );
        assert!(d.too_soon);
        assert_eq!(d.state_text(), "Too soon — wait for ready");
        assert!(!d.arm(t0 + ms(400), false), "the wait restarted at 250 ms");
        assert!(d.arm(t0 + ms(550), false));
        assert_eq!(
            d.on_key(press(KeyCode::Char('y')), t0 + ms(600)),
            Outcome::Close(Choice::Run)
        );
    }

    /// Pending input blocks arming; an unseen argv blocks arming; once
    /// armed, the latch holds whatever comes.
    #[test]
    fn pending_input_and_an_unseen_argv_block_arming_and_the_latch_holds() {
        let t0 = Instant::now();
        let mut d = Dialog::new(Kind::Act, t0);
        assert!(!d.arm(t0 + ms(1000), false), "not seen to the end");
        assert_eq!(d.state_text(), "↓ more below — scroll to the end");
        d.seen = true;
        d.seen_at = Some(t0);
        assert!(!d.arm(t0 + ms(1000), true), "input pending");
        assert!(d.arm(t0 + ms(1000), false));
        d.input(t0 + ms(1001));
        assert!(d.arm(t0 + ms(1002), true), "a latch");
        assert_eq!(
            d.on_key(press(KeyCode::Char('z')), t0 + ms(1003)),
            Outcome::Stay
        );
        assert!(d.armed);
    }

    /// Mutation-checked rule (§7, §12.1): a click never runs an unarmed
    /// dialog. A press on a button is refused — "Too soon", the quiet time
    /// restarting — within the settle time of opening (the safe button
    /// too: a double click that opened the dialog never lands on one),
    /// before the dialog is armed AND drawn armed (all but the safe one),
    /// and on a frame too small to show it.
    #[test]
    fn a_click_acts_only_once_armed_shown_and_settled() {
        let t0 = Instant::now();
        let mut d = drawn(Kind::Override, t0);
        for i in 0..3 {
            assert!(!d.press_button(i, t0 + ms(100), Duration::ZERO));
            assert!(d.too_soon);
        }
        assert!(!d.arm(t0 + ms(399), false), "the wait restarted at 100 ms");
        assert!(d.arm(t0 + ms(400), false));
        // Armed, not yet drawn armed; and within the settle time.
        assert!(!d.press_button(1, t0 + CLICK_SETTLE + ms(1), Duration::ZERO));
        d.shown_armed = true;
        assert!(
            !d.press_button(1, t0 + CLICK_SETTLE - ms(1), Duration::ZERO),
            "settling"
        );
        assert!(
            !d.press_button(0, t0 + CLICK_SETTLE - ms(1), Duration::ZERO),
            "settling"
        );
        assert_eq!(d.state_text(), "Too soon — click again");
        assert_eq!(
            d.on_key(press(KeyCode::Char('z')), t0 + CLICK_SETTLE - ms(1)),
            Outcome::Stay
        );
        assert!(d.state_text().starts_with("ready"), "a key clears it");
        let later = t0 + CLICK_SETTLE;
        assert!(d.press_button(2, later, Duration::ZERO));
        assert_eq!(d.release_button(2), Outcome::Close(Choice::Discard));
        assert!(d.press_button(0, later, Duration::ZERO));
        assert_eq!(d.release_button(0), Outcome::Close(Choice::Safe));
        assert!(!d.press_button(9, later, Duration::ZERO));
        assert_eq!(d.release_button(9), Outcome::Stay);
        d.usable = false;
        assert!(!d.press_button(1, later, Duration::ZERO));
        assert_eq!(d.release_button(1), Outcome::Stay, "a frame too small");
        // Unarmed, the safe button answers once settled (review USE-B-5); a
        // refused press before arming says "wait for ready".
        let mut d = drawn(Kind::Act, t0);
        assert!(d.press_button(0, t0 + CLICK_SETTLE, Duration::ZERO));
        assert!(!d.press_button(1, t0 + CLICK_SETTLE, Duration::ZERO));
        assert!(d.too_soon && !d.click_refused);
        // A press read late may have come before the settle time (review
        // N-C2-2): refused.
        let mut d = drawn(Kind::Act, t0);
        d.arm(t0 + ms(400), false);
        d.shown_armed = true;
        let read = t0 + CLICK_SETTLE + ms(100);
        assert!(!d.press_button(1, read, ms(200)));
        assert!(d.press_button(1, read, ms(100)));
        // "click again" only after a refused click, until a press is
        // accepted or a key comes (review N-C3-7).
        let mut d = drawn(Kind::Act, t0);
        d.arm(t0 + ms(400), false);
        d.usable = false;
        let _ = d.on_key(press(KeyCode::Char('y')), t0 + ms(500));
        d.usable = true;
        assert!(
            d.state_text().starts_with("ready"),
            "a key on a small frame"
        );
        assert!(!d.press_button(1, t0 + ms(600), Duration::ZERO));
        assert_eq!(d.state_text(), "Too soon — click again");
        d.shown_armed = true;
        assert!(d.press_button(1, t0 + CLICK_SETTLE, Duration::ZERO));
        assert!(d.state_text().starts_with("ready"), "accepted");
    }

    /// Mutation-checked rule: a held `Enter` never runs anything — one
    /// press, 600 ms of silence (the OS repeat delay), then repeats every
    /// 30 ms, the loop arming between reads as it does.
    #[test]
    fn a_held_enter_never_runs_anything() {
        for kind in [
            Kind::Act,
            Kind::Override,
            Kind::Quit,
            Kind::QuitIdle,
            Kind::Cancel,
            Kind::RunPlan,
            Kind::Export,
            Kind::BuildTo,
        ] {
            let t0 = Instant::now();
            // The press that opened the dialog was read at t0.
            let mut d = drawn(kind, t0);
            let mut t = t0;
            let mut outcome = Outcome::Stay;
            for i in 0..40 {
                t = if i == 0 { t0 + ms(600) } else { t + ms(30) };
                d.arm(t - ms(1), false);
                outcome = d.on_key(press(KeyCode::Enter), t);
                if outcome != Outcome::Stay {
                    break;
                }
            }
            assert_eq!(outcome, Outcome::Close(Choice::Safe), "{kind:?}");
        }
        // Held from before arming: its repeats keep restarting the wait.
        let t0 = Instant::now();
        let mut d = drawn(Kind::Act, t0);
        let mut t = t0;
        for _ in 0..100 {
            t += ms(30);
            assert!(!d.arm(t, false));
            assert_eq!(d.on_key(press(KeyCode::Enter), t), Outcome::Stay);
        }
    }

    /// After arming: `Enter` on the safe button is the safe choice; a move
    /// plus `Enter`, or the letter, runs.
    #[test]
    fn after_arming_a_move_and_enter_or_the_letter_acts() {
        let t0 = Instant::now();
        let armed = |kind| {
            let mut d = drawn(kind, t0);
            assert!(d.arm(t0 + ms(300), false));
            d
        };
        let mut d = armed(Kind::Act);
        assert_eq!(
            d.on_key(press(KeyCode::Enter), t0),
            Outcome::Close(Choice::Safe)
        );
        let mut d2 = armed(Kind::Act);
        d2.on_key(press(KeyCode::Right), t0);
        assert_eq!(
            d2.on_key(press(KeyCode::Enter), t0),
            Outcome::Close(Choice::Run)
        );
        let _ = &mut d;
        // Focus never wraps: ← from the safe button stays on it (USE-1).
        for kind in [
            Kind::Act,
            Kind::Override,
            Kind::Quit,
            Kind::QuitIdle,
            Kind::Cancel,
        ] {
            let mut d = armed(kind);
            d.on_key(press(KeyCode::Left), t0);
            d.on_key(press(KeyCode::BackTab), t0);
            assert_eq!(
                d.on_key(press(KeyCode::Enter), t0),
                Outcome::Close(Choice::Safe),
                "{kind:?}"
            );
        }
        let mut d = armed(Kind::Override);
        for _ in 0..5 {
            d.on_key(press(KeyCode::Right), t0);
        }
        assert_eq!(
            d.on_key(press(KeyCode::Enter), t0),
            Outcome::Close(Choice::Discard)
        );
        let mut d = armed(Kind::Override);
        assert_eq!(
            d.on_key(press(KeyCode::Char('D')), t0),
            Outcome::Close(Choice::Discard)
        );
        let mut d = armed(Kind::Quit);
        assert_eq!(
            d.on_key(press(KeyCode::Char('q')), t0),
            Outcome::Close(Choice::QuitLeave)
        );
        let mut d = armed(Kind::Quit);
        assert_eq!(
            d.on_key(press(KeyCode::Char('x')), t0),
            Outcome::Close(Choice::QuitStop)
        );
        let mut d = armed(Kind::Cancel);
        assert_eq!(
            d.on_key(press(KeyCode::Char('x')), t0),
            Outcome::Close(Choice::Stop)
        );
        // A letter of another dialog does nothing; Ctrl-Y is not y.
        let mut d = armed(Kind::Cancel);
        assert_eq!(d.on_key(press(KeyCode::Char('y')), t0), Outcome::Stay);
        let mut d = armed(Kind::Act);
        let ctrl_y = KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL);
        assert_eq!(d.on_key(ctrl_y, t0), Outcome::Stay);
    }

    /// `D`, `q` and `x` need arming inside their dialogs; `Esc`, `n` and
    /// `Ctrl-C` take the safe choice at any time.
    #[test]
    fn every_non_safe_letter_needs_arming_and_the_safe_choice_never_does() {
        let t0 = Instant::now();
        for (kind, letter) in [
            (Kind::Act, 'y'),
            (Kind::Override, 'D'),
            (Kind::Override, 'y'),
            (Kind::Quit, 'q'),
            (Kind::Quit, 'x'),
            (Kind::QuitIdle, 'q'),
            (Kind::Cancel, 'x'),
            (Kind::RunPlan, 'y'),
            (Kind::RunPlan, 'l'),
            (Kind::Export, 'y'),
            (Kind::Export, 'f'),
            (Kind::Export, 'r'),
            (Kind::BuildTo, 'y'),
            (Kind::BuildTo, 'f'),
        ] {
            let mut d = drawn(kind, t0);
            assert_eq!(
                d.on_key(press(KeyCode::Char(letter)), t0 + ms(100)),
                Outcome::Stay,
                "{kind:?} {letter}"
            );
            assert!(!d.armed);
        }
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        for key in [press(KeyCode::Esc), press(KeyCode::Char('n')), ctrl_c] {
            for kind in [Kind::Act, Kind::Export, Kind::BuildTo] {
                let mut d = Dialog::new(kind, t0);
                assert_eq!(d.on_key(key, t0), Outcome::Close(Choice::Safe));
            }
        }
        // Armed, the write dialog's two field letters close it with their
        // choice (the app opens the field; nothing runs).
        for (letter, choice) in [('f', Choice::Folder), ('r', Choice::Name)] {
            let mut d = drawn(Kind::Export, t0);
            assert!(d.arm(t0 + ARM_QUIET, false));
            assert_eq!(
                d.on_key(press(KeyCode::Char(letter)), t0 + ARM_QUIET),
                Outcome::Close(choice)
            );
        }
    }

    /// SAFE-5: the quiet time also runs from the first draw that showed it
    /// whole — a loop that stalled past 300 ms after the opening key never
    /// arms the dialog on the frame that first shows it.
    #[test]
    fn a_dialog_never_arms_on_the_frame_that_first_shows_it() {
        let t0 = Instant::now();
        let mut d = Dialog::new(Kind::Act, t0);
        d.seen = true; // the first draw, after a 2 s stall
        assert!(!d.arm(t0 + ms(2000), false));
        assert!(!d.arm(t0 + ms(2299), false));
        assert!(d.arm(t0 + ms(2300), false));
    }

    /// Third pass, N2-4: a dialog on a frame too small to show it neither
    /// arms nor acts, even one armed before.
    #[test]
    fn a_dialog_too_small_now_never_acts() {
        let t0 = Instant::now();
        let mut d = drawn(Kind::Act, t0);
        d.usable = false;
        assert!(!d.arm(t0 + ms(1000), false));
        d.usable = true;
        assert!(d.arm(t0 + ms(1000), false));
        d.usable = false;
        assert_eq!(
            d.on_key(press(KeyCode::Char('y')), t0 + ms(1100)),
            Outcome::Stay
        );
        d.usable = true;
        assert_eq!(
            d.on_key(press(KeyCode::Char('y')), t0 + ms(1200)),
            Outcome::Close(Choice::Run)
        );
    }

    /// USE-12: an unseen dialog says what arms it, even after a dropped key.
    #[test]
    fn an_unseen_dialog_asks_to_scroll_first() {
        let t0 = Instant::now();
        let mut d = Dialog::new(Kind::Act, t0);
        d.on_key(press(KeyCode::Char('y')), t0);
        assert!(d.too_soon);
        assert_eq!(d.state_text(), "↓ more below — scroll to the end");
    }

    /// Scroll keys scroll before arming, and restart the wait: the argv must
    /// be seen to its end.
    /// Mutation-checked rule (docs/CHAT-PANE-DESIGN.md §3.2): under the
    /// chat-dialog rules no letter presses a button, even armed; the safe
    /// letters and the scroll letters still work; a focus move or Enter in
    /// a burst is dropped, the same keys alone act.
    #[test]
    fn the_chat_dialog_rules_take_no_letters_and_no_bursts() {
        let t0 = Instant::now();
        for kind in [
            Kind::Act,
            Kind::Quit,
            Kind::QuitIdle,
            Kind::Cancel,
            Kind::NewChat,
        ] {
            let mut d = drawn(kind, t0);
            d.chat_rules = true;
            assert!(d.arm(t0 + ms(400), false));
            for c in ['y', 'q', 'x', 'D', 'Y', 'Q'] {
                assert_eq!(
                    d.on_key_in(press(KeyCode::Char(c)), t0 + ms(500), false),
                    Outcome::Stay,
                    "{kind:?} {c}"
                );
            }
            assert!(d.use_buttons);
            assert_eq!(d.state_text(), "use the buttons: → then Enter");
            // Tab never moves the focus under the rules.
            assert_eq!(
                d.on_key_in(press(KeyCode::Tab), t0 + ms(550), false),
                Outcome::Stay
            );
            assert_eq!(d.focus, 0);
            // A move and Enter in a burst: dropped; alone: they act.
            assert_eq!(
                d.on_key_in(press(KeyCode::Right), t0 + ms(600), true),
                Outcome::Stay
            );
            assert_eq!(d.focus, 0);
            assert_eq!(
                d.on_key_in(press(KeyCode::Right), t0 + ms(700), false),
                Outcome::Stay
            );
            assert_eq!(d.focus, 1);
            assert_eq!(
                d.on_key_in(press(KeyCode::Enter), t0 + ms(800), true),
                Outcome::Stay,
                "Enter in a burst"
            );
            let run = d.buttons[1].choice;
            assert_eq!(
                d.on_key_in(press(KeyCode::Enter), t0 + ms(900), false),
                Outcome::Close(run)
            );
            // The safe letters, at any time, in a burst too.
            let mut d = drawn(kind, t0);
            d.chat_rules = true;
            assert_eq!(
                d.on_key_in(press(KeyCode::Char('n')), t0 + ms(1), true),
                Outcome::Close(Choice::Safe)
            );
            let mut d = drawn(kind, t0);
            d.chat_rules = true;
            d.on_key_in(press(KeyCode::Char('j')), t0 + ms(1), false);
            assert_eq!(d.scroll, 1, "j scrolls");
        }
        // Without the rules the letter acts.
        let mut d = drawn(Kind::Act, t0);
        assert!(d.arm(t0 + ms(400), false));
        assert_eq!(
            d.on_key_in(press(KeyCode::Char('y')), t0 + ms(500), true),
            Outcome::Close(Choice::Run)
        );
        let mut d = drawn(Kind::Act, t0);
        d.chat_rules = true;
        assert!(d.arm(t0 + ms(400), false));
        assert_eq!(d.state_text(), "ready: → then Enter");
    }

    #[test]
    fn scroll_keys_scroll_and_restart_the_wait() {
        let t0 = Instant::now();
        let mut d = drawn(Kind::Act, t0);
        assert_eq!(d.on_key(press(KeyCode::Down), t0 + ms(200)), Outcome::Stay);
        assert_eq!(d.scroll, 1);
        assert!(!d.too_soon, "a scroll is not dropped");
        assert!(!d.arm(t0 + ms(400), false));
        assert!(d.arm(t0 + ms(500), false));
        assert_eq!(d.state_text(), "ready: → then Enter, or y");
    }

    /// The command's key is free in every dialog: no button's letter, and
    /// it presses nothing; it shows the command, then hides it again.
    #[test]
    fn the_command_key_presses_nothing_and_toggles() {
        let kinds = [
            Kind::Act,
            Kind::Override,
            Kind::Quit,
            Kind::QuitIdle,
            Kind::Cancel,
            Kind::NewChat,
            Kind::OpenEditor,
            Kind::EditAgain,
            Kind::FeaturesChanged,
            Kind::Connection,
            Kind::Switch,
            Kind::RunPlan,
            Kind::Export,
            Kind::BuildTo,
        ];
        for kind in kinds {
            for b in kind.buttons() {
                assert!(!b.letters.contains(&COMMAND_KEY), "{kind:?}: {b:?}");
                assert_ne!(b.key, "c", "{kind:?}");
            }
        }
        assert!(!['y', 'n', 'N'].contains(&COMMAND_KEY));
        let t0 = Instant::now();
        let mut d = drawn(Kind::Act, t0);
        assert!(d.arm(t0 + ms(400), false));
        assert!(!d.show_command);
        d.toggle_command(t0 + ms(500));
        assert!(d.show_command);
        assert!(d.armed, "the latch stays");
        assert_eq!(command_hint(d.show_command), "hide command");
        d.toggle_command(t0 + ms(600));
        assert!(!d.show_command);
        assert_eq!(command_hint(d.show_command), "show command");
    }
}
