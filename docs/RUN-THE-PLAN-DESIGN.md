# Run the plan: every piece in one go (design, 2026-12-08)

Status: **tasks 1 (the loop) and 2 (Accept) built**, 2026-12-08 (see "As built, task 1" and
"As built, task 2" below); the stop list revised and its steps (a), (b) and (d) built on
2026-12-09 after the first real run (see "Going on"); the second real run, the same day,
used (a) and (b) and showed three more faults, all fixed that day with step (c), the report
(see "After the second real run"). The third real run (2026-12-10) reached its own end: 8
of 10 pieces accepted, 2 not moved, two compactions survived (see "After the third real
run"). No real run has yet paused at the usage limit. The first step of "Do it All"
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
  harness's own number of repairs each), who does the model's work (the chat's model, and what
  Claude Code signs in with: its own sign-in, or an API key, a token or a cloud service), that the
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
  does not go green, say so and stop. If it goes green, say so and stop too: this run accepts
  it by itself, so do not tell the person to accept it.`, sent with the context block, the
  piece selected first. (The last sentence is from the person's second real run, 2026-12-09:
  the chat ended a green piece with "select the attempt and press a to accept it" while the
  run was already accepting it.)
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
  green is left red, and the run goes on.` When pieces already have a green try, one line
  says so: `2 pieces already have a green try waiting for your Accept: the run leaves them to
  you.` (`1 piece already has … the run leaves it to you.`).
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

## Going on: one piece's trouble never ends the run (revision, 2026-12-09)

The first real run (cmark, 2026-12-09) accepted three pieces and then ended at the fourth with
"an error: failed (exit 10)": the model had answered that no test program could be written for
that piece, which is an ordinary result for one piece, and thirteen pieces were left untried.
The person's word the same day: "we need to think about how we don't stop things from
continuing to run, failing gracefully if needed". This section replaces the stop list above.

**The rule.** A run ends for one of three kinds of reason, and for nothing else:

1. *The person:* Esc; their own message to the chat; New chat; `[Stop]` or Ctrl-C; Quit;
   leaving the tool's screen.
2. *The run itself cannot go on:* the chat cannot be used at all (not installed, not signed
   in, the harness's tools not connected); the plan is out of date. (A message the cockpit did not
   send was of this kind until the second real run; it is now that piece's trouble, see
   "After the second real run".) Claude Code's usage limit is of this kind too, but when its
   reset is near it pauses the run instead of ending it (below). A project that cannot be read
   (a file saved with a mistake while the run is on) does not end the run either: the run waits, starts and
   decides nothing meanwhile, and goes on with the first read that succeeds (a run that is
   also paused for the usage limit waits for both; gate `q63`, 2026-12-27;
   `docs/topics/cockpit-reference.md`, "When the project cannot be read").
3. *The breaker:* three pieces in a row not moved after the model worked on them ("something
   may be wrong with the setup"). Three, not two as built: with one piece in four or five
   failing for its own reasons, two in a row happens by chance in most long runs.

**Everything else is one piece's trouble.** The piece is *not moved*, its reason is kept in
plain words, and the run goes on with the next piece:

- its test program could not be made (the checks refused it after the harness's repairs, the
  model answered that none can be written, it did not build);
- its Rust did not go green, or its Accept did not hold or was refused by a gate;
- any command of the piece failed (a harness error is a reason, never a bare exit code);
- the chat asked for something the run does not do (the run declines it and the chat is told
  so), a gate refused what it asked, it withdrew its ask, its reply ended in an error, it
  ended its turn with the try unanswered, or it said nothing for 15 minutes (the run stops
  that chat);
- the chat ended by itself.

"Left red" becomes **not moved** everywhere (the status line, the end line, the report): a
piece with no test program has no Rust to be red. `set aside` stays the plan's own word.

**A fresh chat per piece** (task 3, now part of this): whatever state a piece left the chat
in, the next piece starts a new one, so recovery is one mechanism and not one per cause. The
real run gave the second reason: the fourth piece's reply cost $5.42 in a chat that already
carried three pieces.

**Nothing is asked of the model that the harness already knows cannot work.** A piece the
harness can see it cannot test (today: its C reads a variable that no file in its test's link
defines) is passed over before any model call, with the reason, at no cost, and does not count
for the breaker.

**The usage limit pauses the run.** When the chat reports that Claude Code's usage limit
is reached and that it resets within 5 h 30 min, the run waits and goes on by itself after that:
`Paused: Claude Code's usage limit is reached — the run goes on at 13:00 · Esc ends it`. The
piece in hand is not moved and is tried again first. With a later reset, or none said, the run
ends with the words and the way out.

**What the person reads at the end.** One line (`The plan run is done: 12 pieces accepted; 5
not moved — r opens the report`) and the report (task 4): one row per piece not moved, its
reason in one sentence and its way out. Each piece's own card says the same about itself.

**What rust-anything does (read on the web, 2026-12-09), and what we take.** It has no
unattended loop: its `go` ports one function, and on any failure leaves it off and ends; going
on to the next is the agent's or the person's job, from a map file with three states (open,
claimed, done). What it does well around a single item is what we copy: every item it cannot
port gets exactly one stated reason before anything runs, and is never picked; every attempt
is bounded (three rounds, a stall rule, a timeout that kills the whole process group and
names what hung); a crash is a recorded result, not the end of the run; records are written
whole or not at all; each run ends by saying what needs the person and why. From that: a
piece has a time limit of its own (60 minutes from its message, checked between commands:
the run stops that chat, the piece is not moved, the reason says so; an hour because a
1,600-line file with three repairs can honestly take forty minutes, and the limit is there
for a runaway, not as a pace), and the report's first section is "what needs you".

Build order from here: (a) not moved and go on, the breaker at three, the run declining an
ask it does not do, the words; (b) a fresh chat per piece, the silent or ended chat, the time
limit, time and usage per piece; (c) the report; (d) the pause at the usage limit.

**As built, step (a) (2026-12-09).** A piece's trouble leaves it *not moved* with one
sentence of reason, and the run goes on: a command of it failed or was refused, a gate
refused a request for it, the chat withdrew, the reply ended in an error that is not the
account's, the try was left unanswered, the Accept was refused or did not hold. The reason is
read from the project first ("the model answered that no test program can check it"), then
from the act's own error message, never a bare exit code. An ask the run does not do is
declined by the run ("declined by the cockpit's plan run, which only makes a piece's test
program and its Rust") and the piece may still go green. The breaker is three in a row. The
account's troubles (the usage limit, not signed in, credits) still stop the run; so do the
chat ending, 15 minutes of silence, an ask from before the run's message or from another
chat, and a command that could not start. Status line: `Running the plan: piece 3 of 17 —
u-node, its Rust · 2 accepted · 1 not moved · Esc stops after this step`, with two shorter
forms chosen by the screen's width. End line: `The plan run is done: 12 pieces are in Rust
and accepted; 2 were not moved (u-node, u-iterator) — each card says why.` Each such piece's
card says `The last plan run did not move it: <reason>` until a new run starts or the piece
is accepted (kept in memory only; the report of step (c) is the lasting record). Not built
here: steps (b), (c), (d).

**As built, step (b) (2026-12-09).** Tested against the tests' stand-in chat only; no real
chat has run it yet.
- *A new chat for every piece, the first included.* Before a piece's message the old chat is
  ended as the person's New chat ends it (its process, its permissions, an ask it held),
  whatever state it was in. The pane keeps every earlier line and says `— a new chat for
  u-node (piece 4 of 17) —`; the diary says the same in a sentence. The run's own new chat
  never stops the run; the person's still does.
- *A silent chat:* after 15 minutes without a word while it owes one, the run stops that
  chat. The piece is not moved ("the chat said nothing for 15 minutes — the run stopped
  it") and the run goes on.
- *A chat that ends by itself* is the piece's trouble too, but the piece is judged from the
  project first: one that is green when its chat dies is green, and with `y` it is accepted.
  Otherwise "the chat ended by itself before the piece was done". Its walk-through does not
  open (nobody is there to close it). A chat the cockpit refuses at its start (the harness's
  tools not connected, the permission mode) still ends the run; a chat that keeps dying is
  caught by three in a row.
- *The hour.* A piece is given 60 minutes from its message. Past it, while its work is not
  settled, the run stops its chat: "it took longer than 60 minutes — the run stopped its
  chat (a try left unfinished waits on the piece)". Never while a command runs or an Accept
  is in hand, and never a piece already green.
- *Time and usage.* Per piece: the sum of its chat's turns (a turn the run cut short counts
  its time, and no usage, since the chat never said one). For the run: the sum of its
  pieces' chat time, not the clock, so an Accept's own seconds are not in it. The diary's
  lines end `(1 min 54 s, $1.45)`; the card's line ends the same way; the end line reads
  `The plan run is done in 11 min, $6.87: 1 piece is in Rust and accepted; 2 were not moved
  (u-hash, u-lz77) — each card says why.` and a stop line `The plan run stopped at u-hash
  after 1 min, $0.50: you pressed Esc — …`. The run keeps the figures per piece for the
  report of step (c).
- *Words.* The chat ends each reply with `— 97.8 s · $1.492 of subscription usage` (it said
  "of plan usage", and on this screen the plan is the migration's). The dialog says "Each
  piece is given at most an hour; one that cannot be moved is left as it is, with the
  reason, and the run goes on." and, in one more sentence, what stops the run (its words now
  are under step (d)); read drawn at 80 by 24 that day, every sentence and the three buttons
  whole.
- *What it costs:* a new chat reads its briefing again, so a piece starts without what the
  last one learned and pays for the reading; in return no piece inherits another's long
  conversation, and the 17th piece costs what the first did.

**As built, step (d) (2026-12-09; the quoted words are the screen's of 2027-01-01).** Tested
against the stand-in chat only; no real limit has been met with it.
- *The chat says which trouble it was:* a turn's end carries `usage_limit` only for
  Claude Code's usage limit, with the reset time when the chat was told one. Not signed
  in and credits still end the run.
- *Near and far:* a reset at most 5 h 30 min away pauses the run (the short window is five
  hours); one further away or unknown ends it: `The plan run stopped at u-cache: Claude
  Code's usage limit is reached — it resets in 3 days 2 h; Space on the tool row starts a new
  run then.`
- *Paused:* the chat is ended, nothing is sent, the piece in hand is not counted as not
  moved nor for three in a row, and its time and usage go on adding. A piece already green
  at that moment is decided first (an Accept needs no chat). The status line, by width:
  `Paused: Claude Code's usage limit is reached — the run goes on at 13:00 · Esc ends it`,
  `Paused at Claude Code's usage limit — goes on at 13:00 · Esc ends it` (the form at 80
  columns), `Paused: usage limit — goes on at 13:00 · Esc ends it`.
  With no local time zone known it counts down (`in 4 h 57 min`), redrawn once a minute.
  Esc ends the run at once.
- *Going on:* one minute after the reset, by whichever of the two clocks comes first (the
  steady clock stands still while a computer sleeps, the wall clock does not), the same
  piece's message goes to a new chat; its hour starts again.
- *A try the limit left waiting* is resumed: the run does not pass such a piece over, and
  the chat's ask for the same step is allowed for a piece that waits only on tries the chat
  asked for (it was refused, against the chat's own "no key held" advice).
- *The dialog* says: "It stops for three pieces in a row not moved, for Esc (after the
  step in hand), and at a usage limit, unless that is said to reset within 5 h 30 min: then it
  waits and goes on."
- *While paused* the person's own acts are refused with words of the pause's own: "the plan
  run is paused at your usage limit — Esc ends it" (on 2026-12-09 they were the running
  run's, "Esc stops it after this step", though Esc ends a paused run at once).
- *Left:* whether a real chat ends its turn at the limit (which the pause needs) or goes
  silent is not known.

**Step (c), the report: the design (2026-12-09, built the same day).** The person comes back to
the screen after hours. One card must say what happened and what needs them, and it must
still be there after the cockpit was closed, or died while the run was on.

- *The record.* `migration/build/plan-run.json`, beside the diary, holds the last run only:
  the tool, when it started, each piece in the run's order with what became of it (accepted,
  green, not moved with its reason, or still waiting) and its time and usage, and the end
  (when, done or stopped, the end line as shown). The cockpit writes it whole, by a
  temporary file and a rename, at the start, at each piece's outcome and at the end. This
  revises "written by a small `harness` command" above: the run's facts (the reasons, the
  time, the usage) exist only in the cockpit, a command taking them as arguments would be a
  command nobody types and a second writer of the same thing, and the diary is the
  precedent, the cockpit's own account of its own acts. It is not the ledger and is never
  read as the truth about a piece: it is read back to show the report and each not-moved
  piece's line on its card. A write that fails does not disturb the run.
- *A run cut short.* A record with no end means the cockpit ended while the run was on. The
  report says so ("Cut short at u-blocks: the cockpit ended while the run was on"), and one
  notice says it at the next start. Nothing is resumed: Space starts a new run over what is
  left, as after any stop.
- *The card,* "The last plan run": the head line (done or stopped, time and usage, from
  when to when); **What needs you**, one row per piece that is green and waits for the
  person's Accept and per piece not moved, each with its reason and, under it, the Next step
  the cockpit already computes for that piece (no second set of advice); the pieces in Rust
  and accepted with their time and usage; the pieces not reached; and the way on. A piece
  not moved by the run and accepted since is left out of "What needs you" and named in one
  last line.
- *Reaching it.* It opens by itself when a run ends that the person did not end (the end of
  the plan, three in a row, the usage limit, a chat that cannot be used, a plan out of
  date). It does not open when the person ended the run, nor over an open menu or dialog:
  nothing takes the keys from under the person's fingers. The tool row's menu has "The last
  run's report" whenever a record of that tool exists.

**As built, step (c) (2026-12-09).** As designed above, in
`crates/harness-tui/src/app/plan_report.rs`. The record is written on the screen's own
thread (a small file, a few times per piece, and on quit it must be finished). The
adoption check counts it as bookkeeping, like the diary. The card is the explanation card
with a layout of its own; a stopped run's head line is the whole stop line and the times,
which reads long (to shorten once a real run has shown it). Known and left: a second
cockpit opened on the same project during a live run would call that run "cut short".
Quitting while a run was between two pieces used to leave the run unended; it now ends it
with its record.

**After the second real run (2026-12-09): what is the piece's, what is nobody's.** The run
stopped at its fifth piece because Claude Code compacted its own conversation (DECISIONS,
the second entry of 2026-12-09, has the whole account). Built the same day:

- *The chat's own summary.* The runtime's `compact_boundary` line and the summary message it
  writes itself are known: one pane line ("Claude Code says: this chat's memory was full —
  it goes on from its own summary of the conversation"), nothing withdrawn, the turn goes
  on.
- *Green is green.* Once this run's try of a piece's Rust is green, the piece is accepted
  (or counts as green) whatever becomes of the chat afterwards: an error at the end of its
  reply, a foreign message, a chat that died or went silent, the piece's hour. The diary
  says `the plan run: u-utf8's chat ended badly after its Rust went green (<the trouble>) —
  the run accepts the green try`.
- *A foreign message is the piece's trouble.* Before green: the run stops that chat, the
  piece is not moved ("a message the cockpit did not send reached its chat — the run
  stopped that chat"), the next piece gets its new chat, and three in a row still end the
  run. Outside a run nothing changed.
- *The message* now ends "If it goes green, say so and stop too: this run accepts it by
  itself, so do not tell the person to accept it."
- Still ending a run, on purpose or not yet looked at: the chat reported unusable after a
  piece went green (the green try is then not accepted: to fix); a command of the chat's
  that could not start; an ask from an older chat arriving after the run moved on.

**After the third real run (2026-12-10): the reason is the model's, and "behind" is one
rule.** Ten pieces in 2 h 23 min for $81.77; the run ended by itself. What it changed here
(DECISIONS of that date has the why): (1) a piece not moved because the model answered
that it cannot translate it says so in the model's words, in the reason, in the diary
(`the model's reason for u-x: “…”`) and on the piece's card; a recorded outcome wins over
an exit code. (2) The chat's last words on a piece go to the diary before its "was not
moved" line, and the two reasons where the chat chose to stop carry a short quote. (3) A
run's end re-checks every accepted piece whose check is out of date because a partner
changed, with or without features (`status::needs_recheck`), and while a run is on offer
no Re-check step stands before it on the tool row. (4) While a piece is re-checked the
pieces checked with it keep their calm state. The run's message to the chat and its stop
rule are unchanged. Seen and left: the head line of a stopped run's report repeats the
whole stop line; with accepting left to the person, the Re-check is in the menu only.

## Not known yet

- What a run of 17 pieces costs: nothing stores a try's time, and a chat-answered try most
  likely holds no token counts. The first real run (cmark) is the measurement.
- (Settled 2026-12-09 by a new chat per piece: no one chat holds 17 pieces' work.)
- How much time the judge's run inside each Accept adds to a piece, and whether an Accept that
  holds in the fake ledger of the tests holds the same way in a real one.
- Whether the whole-program check with `args = []` runs on cmark as it parses (seen parsed on
  a scratch copy only).
