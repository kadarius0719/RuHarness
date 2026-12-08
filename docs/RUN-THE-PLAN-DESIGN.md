# Run the plan: every piece in one go (design, 2026-12-08)

Status: **tasks 1 (the loop) and 2 (Accept) built**, 2026-12-08 (see "As built, task 1" and
"As built, task 2" below); tasks 3–4 next. The first step of "Do it All"
(docs/NEXT-SESSION.md, the section of that name, agreed 2026-11-17), brought forward on
2026-12-08 at the person's word, on their second piece of cmark: "it becomes a lot of button
clicks for a user at some point, and they honestly may just give up".

## What the person gets

One key instead of about six per piece. On a tool's screen, while a piece that can move has no
accepted Rust:

- The tool row's Next line reads `Run the plan — N pieces, one after another — press Space`,
  and the tool row's Enter menu holds the same act. A piece row keeps its by-hand steps.
- Space opens **one dialog, the only review stop**. It says what the run does (for each of the
  N pieces, in the plan's order: its test program, its Rust, the judge on both, up to the
  harness's own number of repairs each), who does the model's work (the chat's model, on the
  person's Claude subscription, or their API key when the chat is signed in with one), that the
  run reports its time and usage as it goes (no figure is known in advance), one warning line
  when the whole-program check or the person's scenarios are not set up, and what stops it.
  Buttons (as built they are shorter, see "As built, task 2"): `[Run and accept each green
  piece  y]` (recommended), `[Run, leave accepting to me  l]`, `[Cancel  Esc]`.
- While it runs, the list shows progress with today's marks, and one status line says
  `Running the plan: piece 3 of 18 — u-node, its Rust · 2 accepted · 0 left red · Esc stops
  after this step` (the step `accepting it` while the run's Accept runs, `the last re-check` at
  the end; with accepting left to the person it counts `2 green`).
- **It stops only for a reason, the piece selected and the way out on screen:** something the
  chat asks for that the run did not expect (a question for the person); a refusal; an error of
  the harness or of the chat's connection; a stale plan; two pieces in a row that did not go
  green (something may be wrong with the setup); the chat silent for 15 minutes; the person's
  Esc (after the current step; `[Stop]` and Ctrl-C stay the immediate stop).
- **A piece that does not go green is left red and the run goes on** to the next piece (a later
  piece is checked against the C of a piece that is not accepted, so nothing depends on it).
  The words "set aside" are not used for this: they already mean the plan's `⊘ set aside`.
- After a stop, Space starts a **new run** over what is still pending; a run is never resumed.
- A report at every stop and at the end: a card on screen, and a file under the tool's
  migration folder (pieces done, pieces left red and why in words, where it stopped and why,
  time and plan usage).

## What a run may and may not do

- It does only acts a person could do by hand in the cockpit, through the same gates.
- **The loop is the cockpit's, never the model's.** The model does not decide the order, nor
  what is confirmed. The run confirms an ask by itself only when it is exactly the act expected
  for the current piece and step, from the run's own chat.
- It never edits the C program, the harness or the person's files; a wall of the harness is a
  stop with its report, fixed in a development session.
- No new try with a note in version 1 (a note is a model's judgement): the repairs are the
  harness's own further turns inside one try (`max_repairs`, 3 by default).
- **One armed confirmation now covers a whole run's expected acts** (about three per piece).
  This extends the continuation permission, and the same causes end it: Stop, New chat, a
  withdrawal, a message that is not the run's. Recorded in DECISIONS 2026-12-08.

## How one piece goes through today (read 2026-12-08; line numbers of that day)

- **The request:** `App::space` (`app.rs:5051`) → `space_step` → `choose` →
  `chat_gen_driver_item` / `chat_migrate_item` (`app/asks.rs:2146`, `2120`) type it into
  `chat.input` and move the focus; Enter → `chat_key` (`asks.rs:1888`) → `chat_send`
  (`asks.rs:2004`) → `chat.send(text, context_block())` (`chat/mod.rs:830`).
- **The ask:** the model's `can_use_tool` → `chat::Event::Ask` → `chat_ask` (`asks.rs:489`) →
  `chat_request` (`asks.rs:562`; `harness_gen_driver` at 619, `harness_migrate` at 602) queues
  a `Request`; its line ignores keys for 1 s (`REQUEST_SETTLE`, `asks.rs:19`).
- **Confirming:** Enter → `chat_review` (`asks.rs:1284`) rebuilds the request from a fresh
  read and opens `Purpose::Act` (`app.rs:3807`); the dialog arms after 300 ms; Run →
  `close_chat_dialog` (`asks.rs:1404`) → `confirm_gate` (`app.rs:4026`: `question_guard`, the
  preflight, `chat_gate` at `asks.rs:1201`) → `Command::Spawn` with `tag.epoch`;
  `on_spawned` (`app.rs:2258`), `chat_spawned` (`asks.rs:1444`).
- **The model's turns:** `Event::Awaiting` → `chat_hand_off` (`asks.rs:1495`) grants the
  continuation permission; the model reads the request and answers; a permitted Continue
  waits in `asks.waiting` and `chat_step` (`asks.rs:1666`, from `main.rs:934-942`) runs it
  once `chat_waits_why` (`asks.rs:1721`) is clear (no menu, dialog or note open, nothing
  running, 1 s after the last key).
- **The outcome:** `on_child_exit` (`app.rs:2359`) → `chat_reaped` (`asks.rs:1552`) queues it
  as owed; the read lands in `on_loaded` (`app.rs:1708`) → `chat_after_read` → `chat_owed` →
  `chat.deny(request_id, outcome)`, which is how the model hears it. The word is one of
  `green|red|awaiting|refused|interrupted|failed|done` (`outcome_word`, `asks.rs:2358`); a
  test program is ready when the ledger says `unit.driver == Validated`.
- **Idle and down:** `chat.turn` goes false on a `result` with no queued turn
  (`chat/mod.rs:1416-1428`), with no event today; `ChatEvent::Ended` / `Unavailable` say the
  connection is down. Seconds and cost of a turn are known only at `chat/mod.rs:1431-1496`.
- **Accept:** the try's row → `act_argv(Act::Accept)` (`app.rs:2831`, `promote <unit>
  <attempt> [--replace]`) → a dialog → `confirm_gate`'s Accept branch (`app.rs:4110`);
  promote runs the judge once more.
- **Tests fake the chat** with `Chat::test_live` (`chat/mod.rs:1725`, a `cat` that records
  what the cockpit writes), inject events with `on_chat_event(ChatEvent::Ask{…})`
  (`app/asks/tests.rs:165`), pass the settle with `settle()` (`:196`), and play a command with
  `on_spawned`, `on_child_msg`, `on_child_exit`, `load_now()` (`:480-540`).

## The mechanism

A state machine in `App` (`plan_run: Option<PlanRun>`, new `app/plan_run.rs`), stepped from
the main loop right after `chat_step` (`plan_run_step(now) -> Command`), moved forward by the
events the screen already reacts to. It holds: the pieces fixed at start in plan order, an
index, the current step (send, wait for the ask, act running, wait for the chat to be idle,
accept), the choice, the results so far, the Esc flag, the chat's generation.

For one piece:
1. Select it (so the chat's context names it).
2. Send one message with a new `run_send` that calls `chat.send` directly: the person's draft
   in `chat.input` is left alone and the focus does not move. The message is `Migrate
   <piece>` plus a sentence saying the cockpit's plan run sent it and to ask for nothing else;
   the chat's brief (`chat_brief.md:76-82`) already chains the test program and the Rust.
3. In `chat_ask`'s not-permitted branch (`asks.rs:525`), an ask that matches exactly is routed
   to the run: tool `harness_gen_driver` while the piece's test program is not validated,
   `harness_migrate` once it is; `unit` the run's current piece; the generation the run's.
4. The run then does what Review and Run do, without the dialog: rebuild the request with
   `chat_request`, pass `confirm_gate` (with `chat_gate`), set `tag.epoch`, spawn; only when
   `chat_waits_why` would allow a permitted Continue.
5. The repairs run under the permission that confirm grants.
6. The next step is decided from the snapshot (the ledger is the truth), once the chat's turn
   has ended (a new `chat::Event::TurnEnded {gen, secs, spent, error, stopped}`), nothing
   runs, nothing is owed, the read has landed, no request is shown and no Continue waits: a
   validated test program and `acceptable(unit)` (`files.rs:914`) equal to this run's try is
   green; a try still in progress is a stop; anything else is left red.
7. Any other ask stays on the request line as today, and the run stops.

Rejected: spawning the commands without the chat (the answers can only come through it);
typing into the input and pressing Enter (collides with drafts, focus, the typing guard);
letting the model loop over the pieces (the model must not decide order or confirmation).

Guards: one command at a time (`busy()`, `menu.rs:416`); no start while a question is open
(`question_guard`, `open_questions`, `menu.rs:438, 523`); the chat's permission and generation
rules; the same quiet a permitted Continue waits for; the person's own acts during a run are
greyed and refused in `confirm_gate` with "the plan is running — Esc stops it after this step"
(the run's own spawns pass an internal gate); Quit, New chat and leaving the screen say in
their confirm that the run stops.

## Build order

1. **The loop.** Next line, menu item, the dialog (both Run buttons shown; in this task both
   leave accepting to the person), the status line, the stops, Esc. Green pieces are left for
   the person to accept; a piece that does not go green is left red and the run goes on; two
   in a row stop it.
2. **Accept.** The run accepts its own green try with exactly `promote <unit> <its try>`
   (never an older try), Accept's gates kept and no dialog; a rolled-back Accept counts as not
   green; at the end, when pieces need a re-check, the run does the one Re-check.
3. **A fresh chat per piece, and time and usage per piece** from `TurnEnded`, shown on the
   status line and kept for the report. A fresh chat costs a start of Claude Code and of the
   harness's tools per piece and the brief sent again; it keeps the context from carrying
   every earlier piece's code.
4. **The report:** the card (`Mode::Explain`) and the file, written by a small `harness`
   command (the cockpit never writes records itself: docs/COCKPIT-WRAPPER-DESIGN.md §0).

Later, as agreed on 2026-11-17: the review page with a risk list per piece and the questions
asked in rounds; the run record to share; waves in parallel.

## As built, task 1 (2026-12-08)

The loop is in `crates/harness-tui/src/app/plan_run.rs` (`App::plan_run`, `plan_run_step`, called
from the main loop after `chat_step`), tested against the fake chat in `app/plan_run/tests.rs`.
It was never run against a real chat. What differs from the design above:

- **One Run button.** The dialog has `[Cancel  Esc]` and `[Run  y]` only; its words say each
  green piece is left for the person to accept. The run's choice is kept (`RunChoice`, one
  variant today), so task 2 adds the second.
- **The dialog names no scenarios line.** Its one warning is the whole-program check not set
  up; whether the person's scenarios are set up is not said yet.
- **The repairs** are read: `[llm.driver] max_repairs` for the test program and
  `[llm.migrate] max_repairs` for the Rust, both 3 when unset; the dialog says one number when
  they agree, both when they differ.
- **The message** is `Migrate <piece>. The cockpit's plan run sent this message: make its test
  program first if it has none, then its Rust, as your steps say. Ask for nothing else; if it
  does not go green, say so and stop.`, sent with the context block, the piece selected first.
- **Each expected tool is confirmed once per piece.** A second ask for the same tool (the model
  trying again by itself) is unexpected: it goes to the request line and the run stops.
- **Esc** stops after the act in hand has told its outcome; an ask the run holds but has not
  confirmed yet goes to the request line. Esc in the panes and in the chat both mean this while
  a run is on (in the panes it no longer goes back a row then; a second Esc says how to stop the
  chat now).
- **Stops besides the design's:** the person's own message to the chat, the chat stopped,
  Cancel of the running command, a withdrawal, a message the cockpit did not send, an error the
  chat's reply ended in, and a try still waiting for an answer at the turn's end. A piece that
  no longer waits for its Rust when its turn comes (accepted meanwhile) is passed over, said in
  the log.
- **The stop and the end** are the `Last:` line (and a notice and a log row), the piece
  selected; there is no card yet (task 4).

## As built, task 2: Accept (2026-12-08)

Built in the same file and tested the same way (`app/plan_run/tests.rs`: the Accept and the
Re-check played as commands, with the ledger each outcome leaves); never run against a real
chat. What it does, and what differs from the design above:

- **The dialog's buttons** are `[Cancel  Esc]`, `[Run and accept green pieces  y]`,
  `[Run, I accept  l]`. The labels are shorter than the design's: its longer ones did not fit
  the dialog's one button row, and the third was cut off at the dialog's edge (found by drawing
  the dialog at 80 columns; a test now draws it). Cancel stays first, against the design's
  order, because every dialog's focus starts on its first button and that button must be the
  safe one (a held Enter, or an Enter typed ahead, never runs anything). Of the two Run
  buttons, the recommended one comes first and has `y`. The dialog says each choice in a line
  of its own: `y: each green piece is accepted at once, through Accept's own checks (left red
  if they fail). At the end, the pieces not yet checked on the program as it then stands are
  re-checked.`, `l: each green piece waits for your Accept.`, then `A piece that does not go
  green is left red, and the run goes on.` When pieces already have a green try, one line says so: `2 pieces already have a green try waiting for your
  Accept: the run leaves them to you.` (`1 piece already has … the run leaves it to you.`).
- **The Accept.** Once task 1 decides a piece green with accepting on, the run accepts exactly
  that try (the one it made for this piece, never one from before its message) with the argv a
  person's Accept builds (`act_argv(Act::Accept)`: `promote <piece> <try>`), refused if that argv
  would carry `--replace`, through `act_gate` (the lock, the questions, the preflight, Accept's
  check of the piece's crate), with no dialog, once quiet as a permitted Continue waits and with
  the chat idle. The log says it was `allowed by the plan run you confirmed`. It is decided from
  the ledger as read after the command ended, never from its exit: the piece verified and this
  try marked accepted is accepted; anything else (rolled back, failed) leaves the piece red with
  its try kept, and counts toward two in a row (whose stop line then says `two pieces in a row
  were left red`). A gate's refusal before it starts stops the run (`its Accept was refused:
  …`), the green try left for the person; a command that cannot start stops it as an error.
- **Esc and the Accept.** Esc pressed while the Accept runs lets it finish, then the run stops.
  Esc pressed before the Accept began means no Accept: the person asked the run to stop, so it
  starts nothing more, and the green try waits for their own Accept. While the piece's Rust is in
  hand that is task 1's stop (after the act, before the piece is decided); in the moment between
  the green and the Accept the stop line adds `u-x went green and waits for your Accept.`
- **The end's Re-check.** A run that accepted at least one piece, at its end, takes the tool
  row's `Re-check the N pieces not yet checked` (`verify --behind`, through `act_gate`) when the
  cockpit offers it (`behind_pieces()` not empty), then ends. The end line adds what it found:
  `The last re-check is green: u-a is checked on the program as it now stands.`, `The last
  re-check found u-a red on the program as it now stands — open it and read why.` (red read from
  the verdicts as read), `The last re-check did not finish: failed (exit 2) — read the log (L),
  then choose Re-check the 1 piece not yet checked in the tool row's menu.`, or, when it could not
  start (its gate, or Esc before it): `The re-check of the pieces not yet checked is still to do
  (…) — choose Re-check the 1 piece not yet checked in the tool row's menu.`
- **The words with accepting on:** the status line counts `accepted` in place of `green` and
  names the step `accepting it` or `the last re-check`; the end line is `The plan run is done: N
  pieces are in Rust and accepted; M were left red.`; a stop line ends `N pieces were accepted;
  M were left red.`, plus `u-x went green and waits for your Accept.` when the run stopped before
  the Accept of a green piece began. With `l`, every word of task 1 is unchanged.

## Not known yet

- What a run of 17 pieces costs: nothing stores a try's time, and a chat-answered try most
  likely holds no token counts. The first real run (cmark) is the measurement.
- Whether one chat holds 17 pieces' work without losing its thread before task 3 lands.
- How much time the judge's run inside each Accept adds to a piece, and whether an Accept that
  holds in the fake ledger of the tests holds the same way in a real one.
- Whether the whole-program check with `args = []` runs on cmark as it parses (seen parsed on
  a scratch copy only).
