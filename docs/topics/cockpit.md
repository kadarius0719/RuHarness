# The cockpit

The cockpit (`harness-tui`) moves a C program to Rust one piece at a time.
You mostly press **Space**: it does the step the `Next:` line names. When
that step is a choice, Space opens a short menu (`Two ways to go on —
choose one:`). **The judge** is the harness's own checks that the Rust
behaves like the C.

**When does it ask first?** In the detail view (every step by hand), a step
that builds, measures or changes your Rust opens a dialog, and runs once you
confirm it. The start screen is quicker. It says what will happen, and one
Space starts these with no dialog: the first steps (check this computer, read
your C, make the plan), the check of pieces that came with the folder, and a
whole run. Its other steps can still open one, such as saying how your project
is built or, once every piece is in Rust, the steps that follow.

## The start screen

The cockpit opens on one screen: where your program is on its way to Rust,
the one thing to do next, and **Space** to do it. It shows one of four states:

- **Begin**: nothing read yet. Space checks this computer, reads your C, accepts the one program that builds as it is, then scans it and makes its plan; `Esc` stops after the step in hand.
- **Before you start** (**Go on**, once a piece is in Rust): a plan, and pieces a run can move. Its row `The run` says what Space does: a piece that passes is accepted without asking you, and `Esc` stops it after the step in hand. It names Claude Code and how it signs in; whether that works is checked when the chat starts. When something is wrong with Claude Code, Space shows how to fix it, and starts no run.
- **Running**: the run on, a cell per piece; `Esc` stops it.
- **Done**: the program in Rust and written out; what is not proved says so.

Pieces that came with the folder, last checked elsewhere, come before a run:
**One thing first: check N pieces on this computer**. Space has the judge
check them here (no model is asked), then the screen goes on to what is true.

**One thing to say: how your program is run** comes before that check and
before a run, for a program the project map found, while its whole-program
check is off because the trial at its accept did not show how it is run. One
line says what the trial saw, when this session made it, such as `Without
flags it printed the same for each of the three sample files`. Space opens a
small dialog: type the flags the program takes before its input file, or leave
the line empty when it takes only the file, and `Enter` tries them. The line
starts with the flags the program has, if any, also when they were given in
another terminal. `Enter` reads the project first: it runs nothing while a
question of the program waits for an answer, or when the flags were changed
elsewhere under it, and it asks again when a file you once chose to keep is no
longer one of the choices. Flags that end in an error or print nothing are asked about
again, as often as that happens. `Esc` there goes on without an answer until
you start the cockpit again, or until flags you give later end that way. While
nobody has said how the program is run, a run leaves out the piece that holds
`main`, the check of the other pieces does not run the whole program on the
sample files, and the program is not written.

When what Space does changes by itself (a run ends, a check is over, the
cockpit opens), Space waits a second: its line is grey, and a Space pressed too
early is told `One moment: the screen has just changed`. Press it again.

When a step needs you (which program, how the project is built, a header to
add), the screen says that one thing and Space goes there. Esc in a box it
opened means not now: nothing starts by itself until you press Space again. `d`
shows every step (the detail view below); `s` comes back. Every step is still there by
hand, in the detail view, with its dialog.

## Where things are

This is the detail view: `d` from the start screen, or `harness-tui --steps`.
Press `?` to see this map on screen. The left pane lists your project; the
pane beside it shows the row you are on (the chat, when it is on, can have a
column of its own on the right).

| Row | What it is |
|---|---|
| `lzg · tool t-lzg` | the program you move to Rust: scan, plan, re-check |
| `Pieces` | the parts of its C; each moves to Rust by itself |
| `u-checksum` | a piece: its test program, its Rust, its speed |
| `Rust` (under a piece) | the Rust it uses now, beside the C it replaces |
| `a-1b2c` (under a piece) | one try at its Rust, newest first: accept, compare or go back to it |
| `Features` | what your program does, checked on the real program |
| `Speed` | the C against the Rust on your workloads; your budget |
| folders and files | the C source; a function beside its Rust |

In the detail view (`d`), a project not mapped yet shows the **project view**
first: `Map the project`, each program the map found (`✓ links`, `⚠ needs a decision`,
`✗ did not compile`), and each tool you accepted. The project's tests,
examples and benchmarks are folded into one row each (`▸ Tests (6)`, `Enter`
or `→` opens it): you can leave them alone. On a program that can be
accepted, Space accepts it; elsewhere, with one program outside those folded
rows, Space goes to it; with several, the Next line asks you to pick one
(`↑↓`, then Space). On a tool, Space opens it;
`Enter` shows what else can be done with it. A program file that did not
compile says why and what to do on its row, under **What to do** — for a
header that is not in the project (one the project's own build makes), make
it, copy it into a folder of the project such as `generated/`, then come back
and press Space: the Next line's step is Map the project again.

## The journey, step by step

The line under each title shows the eight steps: `Map ✓ · Configure ✓ ·
Accept program ✓ · Scan ○ · …` (on a narrow window `Step 4 of 8: Scan`). At each step press **Space**, read the
dialog, then press `y` to run it or `Esc` to back out. Steps 4 and 5 run by
themselves: once an Accept you confirmed ends well, the cockpit opens the
tool, scans it and makes its plan (no model, nothing to decide), and stops
at a scan or a plan that fails, showing why.

| Step | The screen shows | Space opens, and you confirm |
|---|---|---|
| 1. Map | `Next: Map the project` | the map: it reads your C files and runs nothing |
| 2. Configure | `Next: Say how the project is built` (skipped when the program links with no settings: `Next: Accept <program> — it builds without your project's settings`, and its Accept records that the build adds none) | a one-line dialog: the compiler settings, or nothing; Enter maps |
| 3. Accept program | a program `✓ links` (or `⚠ needs a decision`: Space first asks which file to keep) | Accept: the program becomes a tool, then its scan and plan run by themselves (when its whole-program check stays off, the Next step after the plan is `Say how <program> is run`: a one-line dialog of the flags it takes; Enter accepts it again with them) |
| 4. Scan | runs by itself after the Accept (`Scan the project` stays in the tool row's menu) | the scan of the tool's C files |
| 5. Plan | runs by itself after the scan (`Make the plan` stays in the menu); `The plan has 2 pieces now — c shows what changed` | the plan: the C cut into pieces |
| 6. Test program | a piece `◇ no test program` | the request in the chat; send it, confirm the chat's ask |
| 7. Rust | a piece `◈ test program ready` | the same, for the piece's Rust |
| 8. Accept Rust | a piece `✓? Rust green — accept it` | the try: look over its code, then Accept |

Then the piece reads `✓ done`, and the next piece starts at step 6.
With the chat on, the tool row offers `Run the plan — N pieces, one after another`: Space and `y`
run steps 6, 7 and 8 for every piece in turn (each green try accepted through Accept's own
checks), and re-check at the end every piece not yet checked on the program as it then stands
(those it accepted, and those due a re-check from before the run). When it accepted a piece
itself and the program is then finished, it goes on by itself: it checks the whole program on real
inputs and writes the program to the folder its dialog named (`With y, once the last piece is
accepted the program is also checked on real inputs and written to ~/cmark-rust as cmark (a folder of
its own, outside this project), unless a check speaks against it: the run then stops before the write
and says which.`, shown
only when the run holds the program's start and a folder and a name can be proposed). It stops before
the write when the program with your Rust does not link or a run differs, when no run could be compared,
and while the record says that a suite of your own tests passed with the C and did not pass with the
Rust on this computer. The status
line says `checking on real inputs`, then `writing the Rust program` (the check is passed over when
its last report was made on this computer, is up to date and its runs agree; one that came with the
project, or that an older version made and that leaves open whether a piece's C was in the program, is
made again, and the log says why; it is made again too where your features describe more ways now. It is
never passed over where `harness run` would make it, but for one case: with the whole-program check off,
`harness run` is refused there and writes nothing, and this run goes on to the write, which is then refused
too, so nothing is written and its end line says why); the
end line and the run's card add `831 real-input runs agree with the C. The program is written to ~/cmark-rust: build it
there with cargo build --release.` (`…agree with the C, run one way only.` when the check ran the
program one way), or why it was not written (`3 of 831 real-input runs differ:
the program was not written.`, or `No real-input run could be compared: the program was not written. To
write it all the same: Write the Rust program to a folder, on the Program row.`, a sample that
differs, a folder refused with the way out), and
the Next step offers what is left. While a run is offered, its
line is the tool row's Next step even when pieces are due a re-check: the run's end takes them.
Each piece gets a new chat (`— a new chat for u-node (piece 4 of 17) —` in the chat pane; the
earlier pieces' lines stay above it). One piece's trouble never ends the run: a piece that cannot
be moved (its test program or its Rust could not be made, a request for it was refused, its
Accept did not hold, its chat ended by itself or said nothing for 15 minutes, or it took longer
than an hour) is left as it is, with the reason, and the run goes on. When the chat itself ended its reply
before answering, or without asking for anything, the reason quotes what it said last (`— it
said: “…”`), and the diary keeps those last words longer for any piece not moved. When the model
answered that it cannot translate the piece, or that no test program can check it, the reason says
so and quotes the model's own reason (`the model answered that it cannot translate it — it said:
“…”`), the diary keeps that reason whole, and the piece's card shows it — never a bare exit code
when the project records what the try did. The end line gives the
run's time and usage and names the pieces not moved (`The plan run is done in 16 min, $11.23:
…`), and each one's card says why, with that piece's time and usage (`The last plan run did not
move it: … (8 min 46 s, $5.42)`). The run declines by itself anything the chat asks that is not
a piece's test program or its Rust. It stops, with the way out, for Esc (after the step in
hand), your own message to the chat, a New chat of yours, three pieces in a row not moved, or
the chat's sign-in. Stopping the chat's reply (`[Stop]`, or `Ctrl-C` in the chat) ends the run
too. While the project cannot be read it waits, and goes on by itself once it
can. After three pieces in a row whose Rust is kept but could not be judged, the
end line says why for each: the memory checker stops the test program with the C itself, or runs
with the C itself did not end, or a run with that Rust did not end for the first time, and for
these two it names this machine and the setting for the time (`timeout_secs`). The next run leaves those pieces out and goes on with the later ones. At Claude Code's usage limit it waits instead, when the limit
resets within five and a half hours: `Paused: Claude Code's usage limit is reached — the run goes
on at 13:00 · Esc ends it`. Nothing is sent meanwhile; a minute after the reset
the piece in hand is tried again in a new chat (a try the limit left waiting for its answer is
resumed), and it is not counted as not moved. Esc during the pause ends the run at once. A limit
further away, or one whose reset time is not said, ends the run with when it resets and the way
out. Space and `l` run steps 6 and 7 only, and leave each green piece for your Accept.
When a run ends on its own, or stops for a reason of its own, the card `The last plan run` opens:
what needs you first (each piece with its reason and its Next step), then the pieces in Rust and
accepted, then those not reached. It is kept on disk, so after closing the cockpit (or if the
cockpit ended while the run was on) the tool row's Enter menu still has `The last run's report`.
Once every piece is in Rust and checked, Space leads only to the finish: the check on real
inputs, then writing the Rust program to a folder. Features and Speed are extras: their rows and
menus stay, but they are never the Next step then. At the end the line reads
`Done ✓ — your program is in Rust, in ~/cjson-rust`, with no `press Space`; when you wrote it though
no run on real inputs could be compared, or though a suite of your own tests did not pass with the Rust,
that stands in place of the tick (`Done, but no real-input run could be compared — your program is in
Rust, in ~/cjson-rust`). After a change it offers
writing it again and says why; while a check holds the write back, the tool row and a finished
piece's row say what speaks against the write and not what changed (the `Program` row's own line
still says what changed). A finished piece's own Next line is the tool's next step,
naming its piece (`Open u-main, the last piece to move (18 of 19 in Rust) — press Space`), and
its step line is the tool row's, with the tool's counts.
While the chat is off, a step that needs it says so in words, with the way to turn it on; the
piece's card (`i`) ends with the command that does it in a terminal.

## The same things on the command line

The screen and the command line use different words for the same things:

| On screen | On the command line |
|---|---|
| a piece (`u-checksum`) | a unit: the `<UNIT>` a command takes |
| a try (`a-1b2c`) | an attempt: the `<ATTEMPT>` a command takes |
| the test program | the driver: `harness gen-driver <UNIT>` asks a model for it |
| the Rust | `harness migrate <UNIT>` asks a model for it, judges it, accepts it when green |
| Accept | `harness promote <UNIT> <ATTEMPT>`, for a green try not accepted yet |
| Run the plan | `harness run`: every piece that can move, one after another (`--list` says which, and runs nothing) |
| Re-check | `harness verify <UNIT>` |
| the check on real inputs | `harness inputs check` |
| Write the Rust program | `harness export --to <folder>` |

## When something needs you

- `⚠ needs attention`: the middle pane says why in one line; Space does the fix. The
  few that only a terminal mends say `press i`: the card has the command. One holds
  nothing up: `how strong its test program is could not be measured` is a fault of the
  harness on a piece that is done, and its menu tries again.
- While a piece's test program is out of date, or could not be measured, Accept, Modify,
  Retry, Hand edit and Make it faster are greyed, and each says what comes first.
- `✓ done · re-check due` is not one of them: the piece is in Rust and accepted,
  and a piece it is checked with changed since its last check. The tool row's one
  **Re-check the N pieces not yet checked** brings every such piece up to date at
  once; a plan run does it by itself at its end.
- `⚑ Rust kept, not judged yet`: the piece's test program already does something else
  with the memory checker on before that Rust is part of it, or a run of it, with the
  C or for the first time with that Rust, did not end in time. That is no verdict on
  the Rust, and the answer is kept: the card (`i`) says what stands in the way and what
  judges it then. A model is asked only if the judge says no to it
  ([the judge page](judge.md)). A later try that finished takes its place on the row.
- `⚑ waiting for your answer`: a model asked a question. Answer it in the
  chat (`Tab`), or drop the waiting try from the piece's menu. A question that was asked
  again in other words since, or whose piece was accepted from another try, waits for
  nothing: its try says that it was replaced, or left unanswered.
- `try a-1b2c has an answer nobody judged yet`: its run was cut short while the judge was
  at it. The line names the command that judges the answer; dropping the try would throw
  it away.
- `✗ failing`: the judge's last check failed; `v` shows each check, the failed
  ones first, the judge's and your scenarios under headings of their own.
- A greyed menu item says what it does and why it cannot run now, under the menu.
- `Cannot read the project: shown as last read. i says why, g reads again.`: a file the
  cockpit reads was saved with a mistake (`harness.toml`, for one). The line stays until a
  read succeeds; the screen shows the project as it was last read. `i` has the whole
  reason. Put the file right, then press Space or `g` (`g` while a run is on). Until then
  the run of the plan, the re-check on this computer of all pieces checked
  elsewhere, and the set-up do not start. A run of the plan or such a re-check that was
  already on waits: it starts nothing and decides nothing until the project can be read,
  then goes on by itself. Esc stops it.

## Keys

| Key | What it does |
|---|---|
| `Space` | the next step, whatever it is (a menu when the step is a choice); in the chat Space types, so the line ends `Tab to the list, then Space` — or `press Enter to send it` once the step has typed its request there |
| `Enter` | everything you can do with the row; the line under the menu says what each item does |
| `↑` `↓` | move |
| `Tab` | the other pane (the chat, when it is on) |
| `i` | what is this row; in a menu, what the highlighted act does; while the project cannot be read, why |
| `g` | read the project again |
| `L` | what happened: the log |
| `s` | the start screen: where the program is, and Space for the next thing |
| `d` | on the start screen: every step, by hand (this detail view); a run or a step in hand goes on |
| `Esc` | close what is open; with nothing open, back, when the keyboard is in the list or the pane beside it; but while a run of the plan is on, or the re-check of all pieces checked elsewhere, stop that |
| `?` | the map; `↓` there shows every key and mark (in the chat: on an empty line, or `F1`) |
| `q` | quit |

The speed budget is set straight from its list (no dialog: Esc changes nothing).
Everything else (themes and `cockpit.toml`, the flags, the chat, the log, the mouse): [cockpit-reference.md](cockpit-reference.md).
