//! While the project cannot be read (its `harness.toml` saved with a
//! mistake, a damaged plan file): the last read failed, and the cockpit
//! shows the project as it was last read ([`App::on_loaded`] keeps it, and
//! the reason). Nothing reads it again by itself, so this lasts until the
//! person has put it right and pressed `g`, or a command's end reads again.
//!
//! For as long as it lasts: one standing line on the screen
//! ([`App::unread_standing`], the start screen's own, the last run's
//! report's head), one Next step everywhere, to read the project again
//! ([`App::read_again_advice`]), the `i` card with the whole reason
//! ([`App::unread_card`]), and nothing that goes by the project starts (the
//! run of the plan, the run of re-checks, the set-up). The rows, the views
//! and the counts stay as last read. A good read takes all of it away.

use super::{notice, plan_report, App, Focus, Mode};
use crate::menu::{explain_item, item, Action, Item};
use crate::next::Advice;
use std::path::Path;

/// The standing line's start.
pub const CANNOT_READ: &str = "Cannot read the project";

/// The `i` card's title.
pub const TITLE: &str = "The project cannot be read";

/// The one Next step.
pub const READ_AGAIN: &str = "Read the project again";

/// The menu item (and the key row's `i`) that opens the card.
pub const WHY_ITEM: &str = "Why it cannot be read";

/// `line` with each file under `root` named from that folder.
fn from_folder(line: &str, root: &Path) -> String {
    let root = format!("{}/", root.display());
    if root == "/" {
        return line.to_string();
    }
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(&root) {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        // Only a path that starts there: not the end of a longer one.
        if out.ends_with(|c: char| !c.is_whitespace() && !"\"'`(".contains(c)) {
            out.push_str(&root);
        }
        rest = &after[root.len()..];
    }
    out + rest
}

/// `reason` where one line has room for it: its first line, and `…` when
/// more follows (a TOML error's first line names the file, the line and the
/// column; the lines after it quote the file). Of the TOML reader's own
/// "TOML parse error at line 6" it keeps "line 6", as the settings file's
/// reason says it. The whole reason is on the `i` card.
fn one_line(reason: &str) -> String {
    let mut lines = reason.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    let first = first.replacen(": TOML parse error at line ", ": line ", 1);
    if lines.next().is_some() {
        format!("{first}…")
    } else {
        first
    }
}

impl App {
    /// Why the project cannot be read now, whole; `None` when the last read
    /// was good, and in the Project view, which reads only its map.
    pub fn unread(&self) -> Option<&str> {
        self.last_load_error
            .as_deref()
            .filter(|_| !self.in_project_view())
    }

    /// `reason` on one line ([`one_line`]), a file of the project named from
    /// its folder: a whole path would leave no room for what is wrong.
    pub(super) fn reason_line(&self, reason: &str) -> String {
        let line = from_folder(&one_line(reason), &self.snapshot.root);
        from_folder(&line, &self.config.target)
    }

    /// [`App::unread`] on one line ([`App::reason_line`]).
    pub fn unread_line(&self) -> Option<String> {
        self.unread().map(|why| self.reason_line(why))
    }

    /// The menu's last item: what the row is, or, while the project cannot
    /// be read, why; `i` opens the same card.
    pub(crate) fn explain_item(&self) -> Item {
        match self.unread() {
            Some(_) => item(WHY_ITEM, Action::Explain, Some("i")),
            None => explain_item(),
        }
    }

    /// How to go on from where the keyboard is: `i` and `g` themselves in
    /// the panes; the way to them from the chat, where letters are text,
    /// and from a box over the panes. Nothing while the person types into
    /// one: leaving it would lose the words.
    fn unread_way(&self) -> &'static str {
        let chat = self.focus == Focus::Chat;
        match &self.mode {
            Mode::Normal if chat => "Tab to the list, then i or g.",
            Mode::Normal => "i says why, g reads again.",
            // The details leave the panes' keys working.
            Mode::Details { .. } if !chat => "i says why, g reads again.",
            // A card reads again on `g` itself.
            Mode::Explain { .. } | Mode::Help { .. } | Mode::Verdict { .. } | Mode::Diff { .. } => {
                "g reads again."
            }
            Mode::Note { .. }
            | Mode::EditNote { .. }
            | Mode::RunName { .. }
            | Mode::ProgramField { .. }
            | Mode::Typed(_) => "",
            _ if chat => "Esc, Tab to the list, then i or g.",
            _ => "Esc, then i or g.",
        }
    }

    /// The standing line in at most `width` columns, while the project
    /// cannot be read: whole from 80 columns on; narrower, the way to go on
    /// is kept before the rest.
    pub fn unread_standing(&self, width: usize) -> Option<String> {
        self.unread()?;
        let way = self.unread_way();
        let forms = [
            format!("{CANNOT_READ}: shown as last read. {way}"),
            format!("{CANNOT_READ}. {way}"),
        ];
        let fits = |t: &&str| t.chars().count() <= width;
        let whole = forms.iter().map(|t| t.trim_end()).find(fits);
        Some(whole.unwrap_or(CANNOT_READ).to_string())
    }

    /// The one Next step while the project cannot be read.
    pub(crate) fn read_again_advice(&self) -> Option<Advice> {
        self.unread().map(|_| Advice {
            text: READ_AGAIN.into(),
            action: Some(Action::Reread),
            reason: Some("the project cannot be read".into()),
            ..Advice::default()
        })
    }

    /// The `i` card's lines while the project cannot be read: the whole
    /// reason, each of its lines on its own (indented by two, as the view
    /// tells them from the card's), what the screen shows, the Next line.
    pub fn unread_card(&self) -> Option<Vec<String>> {
        let why = self.unread()?;
        let mut card = vec!["The last read of the project failed:".to_string()];
        card.extend(why.trim_end().lines().map(|l| format!("  {l}")));
        card.push(
            "The list and the views show the project as it was last read. Put that right, then \
             read it again."
                .into(),
        );
        if let Some(next) = self.next_step() {
            let suffix = if self.space_does(&next) {
                self.space_suffix()
            } else {
                ""
            };
            card.push(format!("{}{suffix}", next.line()));
        }
        Some(card)
    }

    /// Say `words` as a notice that is true only while the project cannot
    /// be read: a good read takes it away ([`App::read_is_good`]).
    pub(super) fn say_unread(&mut self, words: String) {
        self.notice = notice(words);
        self.unread_notice = self.notice.as_ref().map(|n| n.at);
    }

    /// The last guard of what goes by the project: `true` while it cannot
    /// be read, and then said, with the way out, that nothing was started.
    pub(super) fn refused_unread(&mut self) -> bool {
        if self.unread().is_none() {
            return false;
        }
        let way = self.unread_way();
        self.say_unread(format!(
            "Nothing was started: the project cannot be read. {way}"
        ));
        // The start screen has no notice row, and its action says the way.
        if self.start.up {
            self.start.note = Some("Nothing was started: the project cannot be read.".into());
        }
        true
    }

    /// The set-up ends where it stands when the project cannot be read:
    /// said, with the way out, and nothing more started.
    pub(super) fn setup_unread(&mut self) {
        let Some(why) = self.unread_line() else {
            return;
        };
        self.setup = None;
        let way = self.unread_way();
        self.say_unread(format!(
            "The set-up stopped: the project cannot be read. {way}"
        ));
        if self.start.up {
            self.start.chain = None;
            self.start.note = Some(format!("The set-up stopped: {why}"));
        }
    }

    /// Tool `id` was not opened: its first read failed for `why`, and the
    /// Project view stays. A set-up that asked for it ends here: with no
    /// tool open, its scan would be of nothing it chose.
    pub fn tool_not_opened(&mut self, id: &str, why: &str) {
        let line = self.reason_line(why);
        self.notice = notice(format!("Open tool {id}: {line}"));
        if self.setup.take().is_some() && self.start.up {
            self.start.chain = None;
            self.start.note = Some(format!(
                "The set-up stopped: {id} cannot be opened: {line}. Put that right, then Space \
                 goes on from here."
            ));
        }
    }

    /// A read failed for `why`: said on the notice row (`said`), and on the
    /// start screen, which has none, when the person asked for it there.
    pub(super) fn read_failed(&mut self, why: &str, say: bool, asked: bool) {
        let line = self.reason_line(why);
        if say {
            self.say_unread(format!("unreadable: {line}"));
        }
        if asked && self.start.up {
            self.start.note = Some(format!("Read again, and it still cannot be read: {line}"));
        }
    }

    /// A read landed: what was said of a project that cannot be read goes.
    pub(super) fn read_is_good(&mut self) {
        if self.last_load_error.take().is_none() {
            return;
        }
        let at = self.unread_notice.take();
        if at.is_some() && self.notice.as_ref().map(|n| n.at) == at {
            self.notice = None;
        }
        self.start.note = None;
    }

    /// A read landed or failed under an open card that goes by it: the last
    /// run's report is drawn again; the card of a project that cannot be
    /// read says the newest reason, and closes once there is none.
    pub(super) fn cards_after_read(&mut self) {
        let Mode::Explain { title, .. } = &self.mode else {
            return;
        };
        let (report, unread) = (title == plan_report::TITLE, title == TITLE);
        let fresh = if report {
            self.plan_report_card()
        } else if unread {
            self.unread_card()
        } else {
            return;
        };
        match (fresh, std::mem::replace(&mut self.mode, Mode::Normal)) {
            (
                Some(lines),
                Mode::Explain {
                    title,
                    scroll,
                    back,
                    ..
                },
            ) => {
                self.mode = Mode::Explain {
                    title,
                    lines,
                    scroll,
                    back,
                }
            }
            (None, Mode::Explain { back, .. }) => self.close_explain(back),
            (_, mode) => self.mode = mode,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file under the folder is named from it, wherever the line holds
    /// it; the end of a longer path is no such file, nor is the folder
    /// itself.
    #[test]
    fn a_file_is_named_from_the_projects_folder() {
        let root = Path::new("/home/p");
        for (line, want) in [
            (
                "parse error in /home/p/harness.toml: line 1",
                "parse error in harness.toml: line 1",
            ),
            (
                "/home/p/a.c and \"/home/p/b/c.h\" (/home/p/d)",
                "a.c and \"b/c.h\" (d)",
            ),
            ("in /old/home/p/x.toml", "in /old/home/p/x.toml"),
            ("in /home/p2/x.toml", "in /home/p2/x.toml"),
            ("/home/p is no folder", "/home/p is no folder"),
        ] {
            assert_eq!(from_folder(line, root), want);
        }
        assert_eq!(from_folder("in /etc/x", Path::new("/")), "in /etc/x");
    }

    /// The first line, and "…" only when more follows; never a line break.
    #[test]
    fn a_reason_has_one_line() {
        for (reason, want) in [
            ("a FIFO is there", "a FIFO is there"),
            ("a FIFO is there\n", "a FIFO is there"),
            (
                "parse error in p: TOML parse error at line 6, column 18\n  |\n6 | x\n",
                "parse error in p: line 6, column 18…",
            ),
            ("\n  later \nmore", "later…"),
            ("", ""),
        ] {
            assert_eq!(one_line(reason), want);
        }
    }
}
