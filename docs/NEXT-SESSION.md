# Next session — kickoff (2026-10-21)

This is the current plan; no other file holds one. Older kickoffs and build trails were cut on 2026-10-18 and again on 2026-10-21 (git history
keeps them; every result in them is in DECISIONS.md, whose index at the top finds each).

## Where things stand (2026-10-21)

The whole journey runs inside the cockpit on a real program: on liblzg the person mapped the
project, accepted its three programs, scanned and planned one, had the chat make a test program
and the Rust for two pieces, accepted them, and had the chat propose a features file — every step
from the screen, with the judge green at each. The project map (2026-10-08), the documentation
for a non-technical reader (2026-10-09 to 2026-10-18) and eleven cockpit passes (2026-10-18 to
2026-10-21, below) are on `main`; 1 820 tests; `bench check --replay` green on 2026-10-21 after the
judge's beyond-leaves pass (no regression). The leaf cap is gone (work item 2, done 2026-10-21): a piece that calls other
pieces moves after them, tested with them as the program stands; only the piece holding `main`
stays C, which the end-state design will settle. The person's working rhythm since 2026-10-20: they walk the cockpit and
send screenshots; the session triages each into a fix made at once, an item for the pass in
flight, or a design.

## The person's rules that matter for resuming

- Prove before planning: no new design until something has been run. The person's own run decides
  what comes next.
- Simplicity means usability: easy and intuitive, the command line first, the cockpit runs the same
  acts.
- Ask before any download; test downloads live only in `~/code/ruharness-test-downloads/`.
- Models and effort as in CLAUDE.md. Effort: medium for running and building; ask for high before
  judging what the person's run found or designing anything new, and for medium again after.
- Plain words in every report; commit to `main` and push at each milestone.

## Built since 2026-10-18 (all on main; the DECISIONS entry of each date says what and why)

- **2026-10-18, the cockpit made easy for a newcomer** (four passes; docs/reviews/2026-10-18-
  cockpit-usability-critique.md): one vocabulary, a Next step on every screen, the Project view
  replacing the text menu, the cockpit writing the build configuration itself.
- **2026-10-19, colours** (`crates/harness-tui/src/theme.rs`): fourteen roles, four themes, a
  settings file, rule tests over every golden; a hand-off pause reads "waiting", never "failed".
- **2026-10-19, model work through the chat** with a sign-in walk-through; an old `harness-mcp`
  beside a newer cockpit says "rebuild" with the line to paste.
- **2026-10-19, the Project view, revision 2** (COCKPIT-WRAPPER-DESIGN §9.3): one list, one
  card, one line; the map's reply carries a `why`.
- **2026-10-20, the guided path** (§9.4): the journey line of eight stages on every screen, stage
  words instead of planned/tried, **Make the test program — ask in chat**, refusals in words,
  dialogs on a panel over a backdrop, panes as wide as their rows (`files_width`); a newcomer
  check and a seventeen-item fix pass the same day (pieces that stay C, a waiting try, the
  chat-off way spelled as commands, guide section 12D).
- **2026-10-20, explain anything** (§9.5): the hint line under the panes, the `i` card on every
  row and in every dialog, dialogs of three lines, narrow menus, the chat's lines folded.
- **2026-10-20, a model proposes the features and the workloads** (§9.6): Propose items on the
  Features and Speed rows; harness-mcp writes a checked proposal file only; Write opens it as
  the draft; the Features and Speed views show the proposal before the editor opens.
- **2026-10-20, a readable default** (§9.7): the theme chosen by asking the terminal its
  background (`crates/harness-tui/src/background.rs`), title bands, the section colour on
  headings only; `--theme terminal` keeps the earlier look.
- **2026-10-21, file inputs and the chat's fix** (FEATURES-DESIGN §14): a scenario's input may
  be a small file in the project; `input-unusable` as a reason; **Fix the features file — ask in
  chat**; the chat's brief knows which scenarios cannot be checks.
- **2026-10-21, the cockpit after the whole-journey check** (eighteen snags; DECISIONS of that
  date): the plan's summary yields to the hint line at the first key; a unit says what the
  features ran when only a scenario that cannot run keeps the map incomplete; one count about
  moving (the pieces that can move are the denominator); a test program waiting for its answer
  is a waiting piece; the tool's journey stays on its earliest unfinished stage; Open tool keeps
  the theme's why and `files_width`; the Project view ranks a tool with work ready first;
  dialogs of three lines for the build configuration and the adoption question; the `i` card
  ends with the pane's Next line; greyed reasons never cut; on screen every word is **piece**
  and **try** (the commands and files keep unit and attempt); a feature row never cuts its state
  word. Walked on a liblzg copy at 120x40 and 100x30.
- **2026-10-21, beyond the leaves, pass B** (BEYOND-LEAVES-DESIGN §5–§6; DECISIONS of that
  date): the cockpit says `holds main` only for the piece holding `main`, counts every other
  piece among those that can move, names the first in the plan's execution order, says on a
  caller's card what it is checked with, names the callee that changed, and names a callee
  linked as Rust whose own check is out of date; `state status` names the main holder on its row,
  ends with "the program as it stands: 3 of 4 pieces in Rust (u-lzg holds main)" and says
  `out of date: a piece it calls changed` with no contradiction marker; the features' program
  digest folds in the other accepted pieces' Rust; the guide's Part 7 moves `u-encode` on a side
  branch, its screens run with this build; TUTORIAL "The order pieces move in", the judge,
  drivers and cockpit topics, FIRST-HOUR §3's last line, SCHEMAS.

Still open from these, for the person: the live chat tests once (`crates/harness-tui/tests/
chat_live.rs`, both hosts; the brief and the tool list changed many times); a live "Fix the
features file" on t-benchmark and a decode scenario with a real `.lzg` file on t-unlzg. For a
session: the tool's screen still has prose where the Project view has a card (the Back row's
pane, the unit views' "Heading:" lines) — the next cockpit design under §9.3's three rules; a
newly started cockpit does not remember that a hand-off is waiting; a terminal that answers the
background query late (slow ssh) could have its reply read as keys (no DA query follows it).

## Done (2026-10-21): beyond the leaves, pass A

The judge tests a piece that calls other pieces (docs/BEYOND-LEAVES-DESIGN.md §1–§4; DECISIONS
2026-10-21, "Beyond the leaves, pass A"): every build links the callees as the program stands, a
failed link is a red check, the verdict and the driver record carry `dependencies` (a callee's
accepted Rust makes its callers `STALE: dependencies`), migrate refuses only the piece holding
`main`, the prompt names the callees' prototypes and the `extern` block may declare them,
capabilities has the import rule, the whole program links every accepted piece, and symbol-set
ignores LLVM's promoted constants. On a copy of the spike's liblzg, `verify u-encode` is green with
no spike edits. The live walk on a fresh copy moved u-checksum, u-encode and u-version in order
(DECISIONS 2026-10-21, "proven on a fresh copy"), and pass B (above) closed its four gaps.

## The work, in order

1. **The person's own cold-start run.** docs/FIRST-HOUR.md as written (liblzg), then lz4 through
   the README's "move your own C program" door alone, past one unit, ideally to several promoted
   units, with every stumble written down. Step (g) of the map (record the first accepted tool's
   features before its first unit moves) happens inside it. Fix what the run shows first.
2. **Past the leaf cap: pieces that call other pieces — done 2026-10-21** (docs/BEYOND-LEAVES-
   DESIGN.md; pass A the judge, the live walk on a fresh liblzg copy, pass B the cockpit, the
   command line and the docs). **Open: the end-state design** — the piece holding `main` (today
   "holds main — stays C in this version") and the combined crate (one staticlib per program,
   with LTO: 381 KB against 1.42 MB in the spike). Design it with item 3.
3. **The last stage: "the program works".** Build each program with its Rust in place, run its
   own test suite and the person's features on that build, and say so on the journey line ("the
   program works with 2 of 4 pieces in Rust"). The whole-program check, the features and the
   speed workloads exist; what is missing is this stage as a step of the journey, in the cockpit
   and on the command line, and the mixed build as a thing the person can run (success criterion
   1 of the brief). Design with item 2; build after it.
4. **`harness answer` and a live provider on the command line.** `harness answer <unit> <file>`
   wraps a plain file into the hand-off's envelope (the idea in DECISIONS 2026-10-15; decide its
   shape with the person first). A live provider: the `anthropic` and OpenAI-compatible adapters
   exist, but no cloud endpoint has been used (DECISIONS 2026-09-19) and there are no keys here;
   the person decides whether and how.
5. **The scale run on lz4**: many units of one lz4 program moved, promoted and kept green, to see
   what breaks at size (time, disk, the small open items below that are about speed) — after
   item 2, or it stops at the leaves. Under way since 2026-10-27 (docs/SCALE-RUN-LZ4.md):
   `u-timefn` in Rust and green; three walls fixed (DECISIONS 2026-10-27 and 2026-10-30: the
   `literal-zero` mutant, one symbol per `#if`-branched name, `--retry` on Make the test
   program) and a fourth designed and built the same day (docs/HEADER-FUNCTIONS-DESIGN.md:
   helpers written in headers — `u-util` was never a piece); the walls still open are listed in
   DECISIONS 2026-10-30 (first entry) — `util.c`'s row, the per-platform `#if` design,
   test-program tries invisible on the card, the chat's default model. `u-lorem` is in Rust.
   A fifth wall fixed the same evening (DECISIONS 2026-10-30, third entry): the runtime's own
   output-limit message, read as a stranger's; the output ceiling is 128 000 now. The run log
   the person asked for on 2026-10-30 is designed, reviewed and built (2026-11-07,
   docs/RUN-LOG-DESIGN.md; DECISIONS of that date): `L` opens it, `migration/build/cockpit.log`
   keeps it, the status row says how long the chat has been thinking. Not yet seen on a real
   run: the person's next lz4 session is its first. A sixth wall was found and fixed by the
   gates the same day (DECISIONS 2026-11-07, second entry): after the Xcode update of
   2026-11-05 the map found no program on any project (the SDK's `SDKSettings.json` read as a
   file outside the project) — rebuild before mapping or accepting anything.
   Next on the run, top to bottom: `u-lz4`, `u-lz4hc`, `u-threadpool`, `u-xxhash` (expect the
   `-D` rename at the symbol-set check), `u-lz4frame`, then `u-bench` and `u-lz4io` — the first
   pieces with header helpers, the proof of the fourth fix.
   **2026-11-08:** the log's first real evening found the seventh wall (DECISIONS 2026-11-08):
   the chat refused u-lz4hc's test program because the plan, older than the October 30 scanner
   fix, listed static helpers as callable; a Refresh then kept the old signatures and blocked
   u-xxhash. Three fixes landed the same evening; the person's steps are Scan, Refresh the plan,
   then u-lz4. **First design item for this session:** `LZ4HC_hexOut`, a function the source
   defines only under a debug `#if`, is still in u-lz4hc's list and the judge requires every
   listed symbol to be called — decide between preprocessing with the map's compile flags and
   letting the judge require only what the compiled unit defines (DECISIONS 2026-11-08, "Left
   open"). Known for later: the scanner reads `XXH_PUBLIC_API XXH_errorcode XXH32_update(…)` as
   a function named `XXH_errorcode`, so u-xxhash lacks its two `_update` functions.
   **2026-11-11, the eighth wall, small:** after the Refresh, u-lz4 still read "waiting for
   your answer" because of a try from October 30 (attempt d-8378804af048, request bec63844,
   never answered) posed under the old contract. A waiting piece offers no Make the test program
   and the Next step says to answer the old file: the cockpit has no way out of a stale hand-off
   (the person's rule: a refusal must offer the way out). The person removed the try by hand this
   time. **Second design item:** a "Drop the waiting try" action on a piece whose in-progress
   try's prompt digest no longer matches today's prompt (or on any waiting try the person
   abandons), which removes its attempt record and its unanswered request; and the waiting state
   should come from the try's record, not from "newest request without a response", so a stray
   request cannot hold a piece waiting forever. An Opus task with a brief, after u-lz4's result.
   Also 2026-11-11: u-lz4 went through whole (test program accepted, Rust green on turn 2, waits
   for Accept), and the wheel burst that froze the cockpit is fixed (DECISIONS 2026-11-11). Start
   the cockpit with `--chat-model opus` from now on.
   **2026-11-19:** the wheel fix held in the person's hands and u-lz4 is accepted: 3 of 9, five
   checks green (the whole-program check not set up). Next is the `LZ4HC_hexOut` decision, then
   u-lz4hc.
   The decision is taken and built the same day (DECISIONS 2026-11-19): the plan leaves out a
   function the build does not compile (`not_built`), and flags a piece whose build names differ
   (`build_only`). The person's steps: rebuild, Refresh the plan (expect the lines for u-lz4hc,
   u-xxhash and u-lz4io), then u-lz4hc's test program. u-xxhash stays for the rename work.
   **2026-11-21:** the refresh did what it should in the person's hands (u-lz4hc offers its test
   program, the card says `LZ4HC_hexOut` was left out). The person found the piece card a wall
   of text; it now comes in titled groups (DECISIONS 2026-11-21). The file card and the function
   card can follow once the person has seen it. Still next: u-lz4hc's test program, then its Rust.
   **2026-11-25:** the outer loop is proven on a copy (DECISIONS 2026-11-25): the whole-program
   check and docs/lz4-features.toml's 15 scenarios pass with the three accepted pieces, after a
   ninth wall in `features map` was fixed. The person's steps: rebuild; turn the check on in
   t-lz4cli's harness.toml; verify u-lz4; make the two lz4 samples from NEWS; save the features
   file; map; verify the three pieces. Then u-lz4hc as before. The map's finding to design
   from: the program runs 9 of u-lz4's 49 functions, so the project's own library tests are the
   next source of real use.
   **2026-11-27:** the person turned the outer loop on in their project and moved u-lz4hc and
   u-threadpool with it on: 5 of 9, every feature holding. Each accept left the older pieces
   behind the program as it stands; one Re-check now does them all (DECISIONS 2026-11-27).
   u-lz4frame's test program is being made. u-xxhash is skipped until the rename work.
   **Later the same day, the tenth wall:** u-lz4frame's Rust was refused twice and blocked
   (about $10 of model time): it calls xxhash, whose build renames every function
   (`-DXXH_NAMESPACE=LZ4_`), and every piece still to move calls it. Fixed the same day
   (DECISIONS 2026-11-27, "A build that puts a prefix in front of a piece's functions is
   followed"): the plan records the rename (`link_names`), the judge and the prompts use the
   built names, the scanner reads xxhash.c's two `_update` heads, and a piece whose build names
   cannot be followed is refused before any question is posed. Proven on a copy: u-lz4frame's
   test program stays valid and its Rust question now names `LZ4_XXH32`. The person's steps:
   rebuild, Scan, Refresh the plan (one line for u-xxhash), the one-step Re-check, then ask the
   chat to migrate u-lz4frame again; then u-xxhash, u-bench, u-lz4io. Not seen yet on a real
   run: a renamed piece's own Rust through the whole judge (u-xxhash will be the first).
   **2026-11-28:** the fix held in the person's hands. Scan and Refresh the plan recorded the
   19 names; u-lz4frame went green on its second turn calling `LZ4_XXH32` and three more by
   their built names, and is accepted: 6 of 9 (59 minutes, $5.86 of plan usage). Next for the
   person: the one-step Re-check, then u-xxhash, u-bench, u-lz4io.
   **Later on 2026-11-28:** u-xxhash is accepted, 7 of 9 once u-lz4frame is re-checked (its
   verdict went out of date when its callee moved, as designed). u-xxhash was the first piece
   whose own functions are renamed to pass the whole judge: test program on the first try
   ($3.70), Rust green on turn 1 ($1.23), no `unsafe` in its logic, slices throughout. Seen in
   the person's hands the same day: "the chat is answering" on the row and the bottom line.
   **The eleventh wall, u-bench, not a defect:** the chat answered its test-program question
   as blocked, twice (the second time without a model call): the piece is the benchmark, its
   seven setters have no getters and `BMK_benchFiles` prints sizes and clock-timed speeds on
   one line, so no test program can tell a broken copy from a good one (I have not checked
   this myself; it reads right). Two things to decide with the person, neither built:
   (1) what a piece with no repeatable output of its own is: left in C and said so on its row,
   or moved on the strength of the whole-program check alone, which needs a scenario whose
   timing columns are masked; (2) the row still says "Next: Make the test program" after a
   blocked try, sending the person round again: after a test program is answered blocked the
   row should say why and offer what is left.
   **u-lz4io's test program, the weakest of the run (same day):** kept after two repairs
   ($2.76), and thin by the chat's own word: it caught 11 of 18 deliberate breaks (61%; the
   floor is 60%; u-lz4frame 14 of 16, u-xxhash 15 of 15). It checks the setters exactly and
   gives the file functions only names that do not exist. The 15 scenarios run 15 of its 28
   exported functions. Left to error paths alone: `LZ4IO_compressFilename_extRess_MT` (202
   lines), the three `…MultipleFilenames` functions (158 lines) and
   `LZ4IO_displayCompressedFilesInfo` (53). To do, mine: scenarios for them (`--list` on a
   project file, `-m`, `-m -d`, `-l -m`, a threaded run if this build has one), which needs
   the limit of 16 scenarios raised (one slot is left) and perhaps two inputs for a scenario;
   an accepted piece is re-checked by a new scenario, so accepting first loses nothing. And
   the card should say how many breaks a test program caught, not only "ready". Two more
   possible defects in lz4's C, from the chat's repair, unverified: a file name shorter than
   the suffix, and a suffix over 19 characters overrunning the name buffer, in the
   `…MultipleFilenames` functions (the real program always passes `.lz4`).
   **The twelfth wall, u-lz4io's Rust, the harness disagreeing with itself (same day):** the
   chat answered blocked ($2.27, try a-1545): the piece opens, reads, seeks, stats and removes
   files, reads stdin and calls `exit`, and the model's rules forbid `std::fs`,
   `std::process`, `std::net`, `std::env` and any `extern` block outside the pieces it depends
   on, for every piece (`crates/harness-llm/src/migrate.rs`, PROHIBITED; the reply screen in
   `emission.rs` rejects the same words before a build). The judge's own check is not that
   strict: `capabilities` lets a piece use a class its C uses (`unit_classes`, from the
   facts). So the contract written for pure leaf functions stops the first piece that does
   input and output, and the model was right to refuse. The same rule is probably why
   u-lz4frame reached for Rust's system allocator instead of C's `malloc` and `free`.
   **A design, at high effort, before any build:** (1) how a piece that does input and output
   is written: Rust's own file layer where the C used files, or the very calls its C makes
   declared in `ffi.rs` (the second shares C's stdio buffers with the C still in the program,
   so the order of output cannot differ; the first is the safer Rust); (2) the prompt, the
   reply screen and the judge reading one list of what this piece may use, made from the
   facts; (3) a refusal before any question when a piece needs what the rules cannot grant,
   so this costs nothing next time; (4) what the card says of a piece that may touch files.
   lz4 stands at **7 of 9** until then: u-bench (the eleventh wall) and u-lz4io wait on
   decisions, not on the person.
   **Designed the same day at high effort** (DECISIONS 2026-11-28, "A piece that reads and
   writes files"), after a trial in a scratch crate under a C `main`: Rust's own `std::fs` for
   files the piece opens; a harness-owned `src/sys.rs` for what the C around it shares
   (stdout, stdin, `exit`, the processor clock, the system's error words); one list of grants
   read by the prompt, the reply screen and the judge; a free refusal for what cannot be
   granted. **Task A built (2026-11-28, to review before main):** the one list in harness-core (`grants.rs`, the judge's classes moved there unchanged); a `[FILES]` section in a file piece's own prompt instead of `[STDOUT]` (u-lz4io's and u-bench's: `fopen`); the harness-owned `src/sys.rs` and its `lib.rs` line in such a piece's crate only; the reply screen letting `std::fs` through and pointing Rust's own stdout, stdin, `print!` and `println!` at `crate::sys`; `migrate`, `gen-driver`, the cockpit's menu and the chat's asks refusing a piece whose C starts programs, uses the network or the environment, loads code or makes raw system calls, in one line, before any question; the card's lines. Every other piece's prompt, crate and digests are byte for byte what they were (u-xxhash's and u-lz4hc's requests on a copy of lz4 equal their recorded ones). Found while building: the judge missed a generic of `std::net` written in the piece (it imports only `std::sys::net`); it now reads std's platform layer for files, the network, programs and the environment. Left open: the module tried on macOS only (Linux names its streams `stdout`/`stdin`, handled but never run); the boundary check with a file piece never run; the decision's own open items (macros hiding a file call, the module for a piece that only reads stdin or exits, a file piece's own folder and file-comparing features, a `FILE*` across the boundary). **Then, in
   order, each after a real result:** the person migrates u-lz4io in the cockpit; feature
   checks compare the files a run leaves behind, and the limit of 16 scenarios is raised, with
   scenarios for `--list`, `-m`, `-m -d`; a file piece's test program gets its own empty
   folder; u-bench's decision (the eleventh wall).
   **The person's result, 2026-11-29: u-lz4io green and accepted** (try a-7ce6, turn 1 red on
   one extra exported name, one repair turn, 27 min, $7.85; lz4 at **8 of 9**, u-bench the
   last). Its Rust read afterwards: 1 946 lines of `logic.rs` with no `unsafe`, files through
   `std::fs`, the shared streams through `sys`, no stubs. **What the checks did not run, and
   what running it by hand showed:** every one of the 15 scenarios writes to stdout (`-c`), so
   nothing the judge ran ever wrote a file: `File::create`, copied permissions and times,
   `--rm`, `-m`, `--list`, sparse output, the overwrite question. The piece's built C program
   and mixed program (`build/u-lz4io/whole_c`, `whole_mixed`), copied to a scratch folder and
   run through 49 such cases (file to file, default names, 9 MB in several block settings,
   `-m`, `-m -d`, `--list` on four kinds of file, `--rm`, refused and forced overwrite, the
   y/N question, sparse on and off, legacy, stdin, a dictionary, a folder as input, an
   unreadable file, two frames, a skippable frame, cut and corrupted files), comparing exit
   code, stdout, stderr and every file's bytes, permissions, copied time and disk blocks:
   **48 the same, 1 different.** `lz4 -d --sparse -c f.lz4 > out` (sparse forced while the
   output is stdout, redirected to a file): the C seeks on stdout and writes the file; the
   Rust ends with "Error 72 : Sparse skip error(29): Illegal seek" and an empty file. Cause:
   `sys.rs` has no way to seek stdout, so the model wrote a seek that always fails (what C
   does on a pipe) instead of saying it was blocked. **So, added to the order above:** (a)
   `sys.rs` gains a seek on stdout (C's `fseeko` on its own stream, returning the error
   number), and the build must settle how a changed `sys.rs` reaches a crate accepted with
   the older one; (b) the file-comparing feature checks take these 49 cases as their first
   scenarios, and a scenario must be able to send stdout to a file, not only a pipe, or this
   difference cannot be seen (on a pipe the C fails the same way); (c) u-lz4io then gets a
   steered try with the failing scenario as its evidence. Also seen: the Rust does the
   thread-pool paths in line (it creates and frees the pools but hands them no work), which
   is what the C does in this build (`LZ4IO_MULTITHREAD` is 0 off Windows) and would not be
   threaded in a build with threads on: a translation is of one build's settings.
   **(a) and (b) built and proven the same day** (DECISIONS 2026-11-29): scenario checks
   compare the files a run leaves; `stdout = "file"`; 32 scenarios; `sys.rs` has
   `stdout_seek`; the instructions say blocked, never a stand-in. `docs/lz4-features.toml` is
   now 28 scenarios (13 new). On a copy of the person's project: u-lz4io red on exactly
   `sparse/output-to-a-file`, the other seven pieces green on all 28; a steered try posed
   without a model from a-7ce6 carries `stdout_seek`, the blocked rule and the note.
   **Done by the person the same day, in their cockpit:** the 28-scenario file saved (11
   features), the feature map made again, and the chat asked to steer u-lz4io from try a-7ce6
   with the failing scenario as the note, before any re-check (so the accepted piece was never
   seen red). The steered try a-75060e53adfc: green on turn 1, 36 of 36 checks, 6 min 23 s,
   $3.31; **one line changed** (`Output::Stdout => sys::stdout_seek(off)` for `Err(29)`), read
   and compared by me before the accept; accepted (20 s); the re-check of the other 7 pieces
   green (1 min 55 s). **lz4 stands at 8 of 9 pieces in Rust, all 11 features holding on real
   files.** The first model to meet the new `[FILES]` wording used the helper as told.
   **Seen on the way, to fix:** (1) the chat named the try by its short id and was refused
   with "try a-7ce6 is gone" (fixed the same hour, 3e125c3: a unique short id resolves; the
   words "is gone" for an id that never existed are still wrong); (2) for the 20 seconds of an
   accept the piece's row and card said "needs attention: its verdict is out of date · being
   written by `promote u-lz4io a-75060e53adfc`" and the tree counted one piece fewer: a false
   alarm, and a command's own name on the screen; it should say it is being accepted, in the
   screen's words (`report.write_in_flight`, `view.rs` near the unit header); (3) u-util's row
   says only "blocked" (its plan line: "files no longer present in facts"; its helpers moved
   with the pieces that use them): the row should say that.
   **u-bench decided by the person (2026-11-29): it stays C and the cockpit says so.** Built as
   a state read from the ledger, nothing new recorded: a pending piece with no test program
   whose newest test-program try was answered blocked on today's C stays C, is left out of the
   pieces that can move, and says why on its row, card, Next line, `harness status`, the
   `migrate` refusal and the chat's read; asking again stays possible.
   **Built and pushed the same day** (DECISIONS 2026-11-29, three entries): u-bench's state,
   with the model's reason on its card; every test program run in an empty folder of its
   own, a file piece's allowed C's file functions there, the files a run leaves compared
   (runs, mutants, C against Rust); a piece being accepted reads "being accepted", not
   "needs attention", and only when the running command names it; a try a piece never had
   is refused with the tries it has. **Proven on a copy of lz4:** all eight accepted pieces
   green with the person's own details; a new test program for u-lz4io, written by Opus
   through the hand-off under the new rules, catches 17 of 18 planted bugs (11 before), and
   the accepted Rust passes it ("74537 bytes identical …; 21 files identical").
   **Seen by the person since (2026-11-29/30):** u-bench reads "stays C (no test found)" and
   the tool reads 8 of 8. Their own u-lz4io keeps its older test program, which stays valid.
   **Speed on lz4 (DECISIONS 2026-11-30).** Two workloads on a 41 MB text file
   (`bench/big.txt`, levels 12 and 9). One piece was slow, u-lz4hc: 35 % and 63 % slower
   than the C; the other seven as fast. Two steer notes written by hand from the
   measurement, both green on turn 1: 15 % and 32 %, then **10 % and 19 %** (try
   a-f8a6c55f9512, accepted, re-check green, all 11 features hold). The person's rule from
   it: a slower piece is a trade-off the harness shows with its numbers and choices, and the
   person decides. Built on the way: rows show their own numbers; a re-measure shows which
   rows are earlier and what a replaced row was; busy lines name no command; the C's own row
   says when it was measured on a busy computer, a measurement warns before it starts on a
   busy one, and "Measure the C again" is the cheap way out (the mark does not catch a
   slower processor clock: DECISIONS 2026-11-30, the added paragraph).
   **Stale in the person's project until they run it:** the two "As it stands" rows (from
   before both rounds) and the C's `hc12-big` row (3.68 s, timed on a busy machine; 2.32 s
   is right). One full Speed run on a quiet machine, about 20 minutes, fixes all three.
   **Then, in order:** (1) **the speed budget and its three choices** (design first, high
   effort, with the person's go-ahead): a budget set once per program; on a piece over it,
   Make it faster (the harness hands the measurement to the model; today the note is
   written by hand), Accept the slowdown (recorded, raised again only if worse), or give up
   safety there (`unsafe` in the hot path, or leave it in C); with it, measuring a try
   before accepting and the chat no longer advising that; (2) the cockpit's way to make a
   test program again for a piece that has one (today only `harness gen-driver <piece>
   --promote`); (3) what the screen says when a re-check turns an accepted piece red (still
   never seen by the person); (4) u-util's row says only "blocked": it should say its
   helpers moved with the pieces that use them; (5) the contract's gaps the model named
   (DECISIONS, the test-program entry, Left open 2); (6) Speed saying when a workload does
   not run a piece, and a way to time a fast program under the 64 MiB input cap;
   (7) `docs/COCKPIT-WRAPPER-DESIGN.md` still quotes the old busy words (lines 252, 389).
   **The speed budget is designed and its risky part proven (docs/SPEED-BUDGET-DESIGN.md,
   draft 3, 2026-11-30):** a note written by the harness from the stored measurement alone
   took u-lz4hc from 10 % and 19 % to 5.4 % and 12 % on a copy (green on the first answer).
   The person's own project still holds the 10 % and 19 % try. Draft 3 takes in a critical
   check (three readings, Accept per piece, five missing Next lines, "put it back in C" as
   its own design). The person took the four decisions of its section 7 as recommended
   (2026-11-30). The stricter proof is done too: from u-lz4hc's first Rust (35 % and 64 %)
   the harness's note alone gave 14 % and 36 %, as the first hand note did. **Step 1 is on
   main for the command line and the chat** (d8330b3: `harness perf budget [N|none]`,
   `harness perf accept <piece> [--undo]`, the budget's lines at the end of `perf show`, a
   speed line in `state status`; over, within and not sure all seen on real rows of a
   copy). The cockpit side of step 1 is on main too (the budget line, each row's reading, the
   Next lines, Set the speed budget…, Accept its speed as it is; the chat's brief no longer
   lets it advise measuring a try before accepting): **not yet seen on a live screen.**
   **Step 2, Make it faster, is on main too (2026-12-01):** `harness migrate <piece>
   --steer-speed`, the chat tool's speed mode, and in the cockpit "Make it faster — ask in
   chat" with the Next lines after it; two rounds by the harness's notes alone took a
   copy's u-lz4hc from 35 % and 64 % to 4.9 % and 17 % (DECISIONS 2026-11-30, the added
   paragraph). **Seen live by the person (2026-12-01 and 02, the build of 2bdd909):** rows with their own
   numbers; "earlier" and "was …" during a re-measure; the C's row marked "measured on a
   busy computer" and fixed by Measure the C again (48 s); the budget line, "over your
   budget" and "not sure" on the program's rows at 10 %; the Next line naming u-lz4hc as
   the piece that costs it; **Make it faster — ask in chat: the chat answered the harness's
   note without a word typed (try a-f021aee802f5, green on turn 1, 36 of 36, 7 min 47 s,
   $3.60)**; "Accept the faster try", "Measure this piece's speed — its Rust changed".
   The round took u-lz4hc from 19 % to 13 % at level 9 and left level 12 at 10 %; the
   program stands at 11 % (10–11 %) and 14 % (13–15 %), over the 10 % budget on both
   (measured twice a day apart: 10 % and 13 %, then 11 % and 14 %). The chat's advice was
   right this time (accept, then measure). **Open with the person:** accept u-lz4hc's
   speed, another round, or a wider budget. **The navigation pass (2026-12-02, COCKPIT-WRAPPER-DESIGN §9.8; all on main, tested):**
   the person said the cockpit was "still a little confusing on what and how to navigate
   it" and asked for clear, short documentation and guidance in the tool. Built: **Space
   does the next step from any row** (a walking test fails on any Next line Space cannot
   act on); **`?` opens a one-screen map** of what each row is; a line under an open menu
   says what the highlighted item does; one word per thing (Rust, piece, try, check, Accept,
   Re-check, Measure); a one-page guide (docs/topics/cockpit.md, the rest in
   cockpit-reference.md); the six fixes from the person's live run; **an idle cockpit draws
   nothing** (21 % of a core before on a large screen; one frame a second while a command
   runs); and 23 fixes from a **newcomer walk** (an Opus agent with only the one page took
   a copy from the first screen to "Nothing to do" in nine minutes by pressing Space, then
   reported 14 snags and about 20 unexplained words). Seen live by the person so far: the
   map on the Project view, the tool's done screen, "Stop accepting its speed", the Next
   line with "— press Space". **Open from their look:** popups are hard to read (one
   colour, keys split, no group headings): to do next, with the Next line's "press Space"
   made truthful while the chat has the keyboard (done the same day, as built (e)).
   **2026-12-03, the person's look at that build:** they accepted u-lz4hc's speed again
   (recorded; the tool reads "Nothing to do") and sent the help map, a piece's `i` card and
   the checks list. **"Accept its speed as it is" took 12 s: fixed.** Every stored row
   re-read and hashed its workload's input (20 rows of one 41 MB file); each workload is
   now hashed once per command, and blake3 alone is built optimised in debug builds
   (`perf show`, `perf accept` and `state status` on lz4: 10.5 s to 0.2 s, same output).
   **Built from that look (COCKPIT-WRAPPER-DESIGN §9.8, as built (f)):** the checks list
   in headed groups (the judge's checks; your scenarios that run this piece; your other
   scenarios, their one remark said once), one row per check, each whole-program run
   naming its sample, failures first, the selected check's record right under its row;
   the `i` card's labels in a column; `?` on an empty chat line opens the map; the piece
   card's Speed line on one row when it fits. **Seen by the person 2026-12-04 on a 248×97
   terminal; fixed from that look (as built (g)):** the checks' box is as tall as its rows
   and at most 140 columns (it was 85 % by 80 % of the screen, mostly empty), the page
   behind it is greyed as behind every other box, and a long scenario name (and the map's
   own `project · tool` row) stays in the name column of a wide box.
   **Then:** the earlier
   figure stored in the row (step 3: "was" survives the next measurement and a restart;
   "no clear gain"), "put it back in C" (its own design), measuring a try before it is
   accepted, the C's row showing the quietest of the measurements of that C.
6. **Then the briefing's next milestone (M5, the extension proof)**, or what the scale run shows,
   as the person decides.

## Two ideas the person raised on 2026-10-20, to design after the explain-anything pass

- **Beyond "behaves the same": improve the Rust.** The person's next question after a green
  port: can this be better — idiomatic, no unsafe, faster, readable? The judge is the safety
  net that makes this safe to ask: an **Improve — ask in chat** act on a done piece is a steered
  attempt (harness_steer exists: a new try seeded from the green one with a note, judged like
  any other), with a brief section on what "better" means and the order to try it (safety
  first, then clarity, then speed), Speed comparing the two tries, and the chat saying in plain
  words what it changed and why — the learning tool the person wants. A ninth stage of the
  journey, after Accept Rust: `Improve` (optional, never required). Design it with the
  "program works" stage; it needs nothing new in the judge.

## Ideas from rust-anything (read 2026-11-17), to take one at a time

The person found https://github.com/erkamyaman/rust-anything (MIT, one author, published
2026-11-16): record-and-replay checking with bridge generators for six languages; the agent
writes the Rust. Its C path ports only scalar and `const char *` functions, so it could move
almost nothing of lz4; it is not a replacement for the harness and is not installed here (its
`setup` rewrites Claude Code's settings file). What is worth taking, in the order to take it:

1. **A trap catalogue for the test program's inputs.** It feeds every function the same list of
   semantic traps by parameter type: non-ASCII and emoji text, empty strings, `-0`, NaN, large
   and tiny floats, integer overflow edges, negative division and modulo. For C add NULL, zero
   lengths, sizes at the type's edge. The driver prompt could carry the list, and the judge could
   check the driver reaches each trap its parameters allow, instead of trusting the model's
   imagination each time.
2. **Two gate rules for the Rust.** (a) No `unwrap`, `expect`, `panic!`, `unreachable!` or
   `todo!` in a function whose C returns an error code, unless marked `// INFALLIBLE: <why>`; a
   panic across `extern "C"` aborts, so this matters twice for us. (b) Every error path of the C
   (each distinct error return) must be reached by at least one recorded case, or the gate says
   which is not.
3. **Run twice, sort the noise, never accept it silently.** It runs the original twice and sorts
   the differences into three kinds: changed values (times, ids: wildcards), the same lines in
   another order (compared in any order, but the port must produce exactly those lines), a
   different number of lines (a stretch that matches anything). Each kind is listed for a human;
   normalizing goes in the case, never in the port. For when the lz4 run reaches `lz4io.c` and the
   bench program, whose output has timings.
4. **One number for the whole-program journey: the fallback rate.** In its whole-app mode a Rust
   front door owns the entry point and hands unported commands to the original; the share the
   original still answers only goes down, and the final lift refuses until it is zero. Our
   cockpit's header could show the share of the program answered in Rust, and Accept Rust on the
   `main` piece could be the lift, refusing while any piece falls back.
5. **A speed verdict, not just numbers.** `bench` times the original and the port, bridge
   included, and ends in a verdict: ship, keep the slow functions in C, or port a bigger unit.
   "Do not ship a port that makes callers slower without saying so." The Speed item of the
   roadmap should end that way.
6. **Grilling in rounds, with a recommended answer each.** Its whole-app skill interviews the
   person in rounds: every question whose prerequisites are settled, numbered, with the
   recommended answer first and worded so "yes" takes it; decisions become numbered ADRs that
   are superseded, never edited; a glossary maps the original's terms to the Rust names so every
   unit names the same thing the same way. The guided workflow's Configure and Features stages
   could ask this way, and a glossary would keep the lz4 pieces consistent.
7. **A per-unit kill switch until the end.** Each wired unit can be sent back to the original by
   an environment variable until the lift removes the switch. Worth a thought when pieces are
   linked into the program (BEYOND-LEAVES): a way to run the program with one piece back in C.
8. **A one-case rerun loop.** `replay --case <name>` reruns one failing case in seconds, the loop
   for fixing a mismatch before the full run. Check the judge and the cockpit's failing-check card
   offer the same: one scenario, by the name the report gives it.
9. **A "what it can't catch" page.** Short and honest: inputs nobody recorded, regex engines,
   floats, anything not in the output. Our docs should have one, in the fast-path set.
10. **Faithful first, idiomatic after.** Translate with the original's structure and error paths,
    make it idiomatic only after the cases pass, then run them again. A line for the migration
    prompt, if it is not there already.

Not taken: its rule that a crash of the original on an input makes any port behaviour acceptable
(we would rather exclude the input and say so), and its C bridge shape (ctypes from Python, one
fork per case), which cannot reach buffer and state-struct APIs.

**From the person's side of it (read 2026-11-17, second pass: what it makes easier to use).**
It has no screen of its own: the person's coding agent is the interface, the tool gives it
verbs and verdicts, and `setup` registers the MCP server and a skill with the agent in one line
(reversible, with a dry run and a backup of every settings file it touches). What to take:

- **The agent as the front door, the cockpit optional.** A `harness setup` that registers
  harness-mcp and a skill file with the person's own Claude Code, so "migrate this with the
  harness" works in any session, the cockpit being the screen for those who want one. Most of
  the pieces exist (harness-mcp, the chat brief); the skill and the registration do not.
- **The same numbered verbs everywhere.** Its help text, its MCP tool descriptions and its
  skill all say "1. Map, 2. Bridge, 3. Record, …". Check that the cockpit's header stages, the
  CLI subcommands, the MCP tools and the docs use one numbering and one set of names.
- **A plan written for a person, with "Start here".** Its plan is a Markdown page: a ranked
  table of the best first units (safe, and worth it), each with a readiness score, its tests,
  and its risks counted by kind with `file:line`; a `--json` twin carries the same facts to the
  agent. Our walls (static helpers listed as callable, macro-made functions, a debug-only `#if`,
  pointer-heavy APIs) are the kind of thing a per-piece risk list would have named before the
  run. The cockpit's piece card could show those risks; `harness plan` could write the page.
- **One place the model writes, and "never overwrites" said in every command.** The agent
  edits one file per unit (`port.rs`); every generator refuses to overwrite and says so in its
  description. State the same for ours: what each stage writes, what it never touches.
- **Verdicts in words at the end of every step.** Its gate lists each check by name with one
  line of detail; its bench ends in ship, keep or port bigger; its lift refuses and names every
  blocker. Our Accept and judge output should read the same way on the card.
- **Explicit wait points in the skill.** "Wait for the person's approval of the plan and of the
  first unit"; "a mismatch is fixed in the port, never in the recording; if the difference is
  intended, ask first". Our chat brief should say its wait points as plainly.
- **Cases a person can read and edit.** Its recorded cases are plain files meant to be opened
  and changed by hand. Check our drivers' scenarios can be read the same way from the cockpit.

**Second read, 2026-11-19 (it is at 2.1.0: about a hundred commits, outside contributors, a
Prettier port 91.9% in Rust).** Its C path is unchanged (scalars and `const char *` only). New
ideas, the first two the ones that matter most to us:

- **Coverage of the original.** Its `record` measures which lines of the original the recorded
  cases ran, and `record` and `gate` print the lines never reached. For us: build the C with
  clang's coverage flags when the test program runs, and put on the piece card "the scenarios
  run N% of lib/lz4.c; never reached: …". It turns "same outputs as C ✓" from a yes into a
  yes-over-how-much, and it is the honest number for the report. The toolchain is already here.
- **Scenarios from the project's own tests.** `record --from-tests` runs the original's test
  suite and captures every call it makes to the unit's functions (twice what was copied by hand
  on its example). lz4 ships `tests/` (fuzzer, frametest, fullbench): the harness could wrap a
  piece's exported functions (the `-D` rename we already use), run the project's tests, and
  hand the captured calls to the test program as real inputs.
- **Stall detection.** `diff` keeps a short history per change to the port and reports a
  stalled port after three changes that gain no matching case; the skill says stop and ask.
  Ours counts repairs; counting progress (checks or scenarios gained per turn) is the better
  stop rule, and it is a stop kind for Do it All.
- **A known-differences file.** Cases where the port is meant to differ, each with the exact
  result it gives and a reason; they pass only with exactly that result, and the gate fails on
  an entry that no longer differs. The honest home for a deliberate difference (a fixed bug, an
  input outside the C's contract), instead of excluding it silently.
- **A status page: verified against tested.** "Verified": run end to end on real code someone
  else wrote, named and dated. "Tested": fixtures only. Per stage and per command. Ours would
  say which stages lz4, liblzg and the tractor cases have proven and which only fixtures have.
- **A pitfalls page loaded by CLAUDE.md.** Each mistake already made, with the rule that
  prevents it, added in the same change. Shorter to recall than DECISIONS (ours: a pipeline
  hides an exit code; never the full suite while the cockpit is mid-turn; a plan older than the
  harness), and the page to hand every Opus brief.
- **A doctor.** Runtimes and versions, the agent's setup, a self-test, each problem with its
  fix; the bug form asks for its output. The sixth wall (clang 21 and the SDK's settings file)
  was a doctor-kind problem.
- **Every failure carries its next step, structured.** Each failed gate check names the command
  that fixes it; a failed MCP call returns code, message, retryable and next. Check harness-mcp
  hands the chat the way out as a field, not only as prose.
- **One option set for the CLI and the MCP tools, kept in step by a test; the tools page
  generated from the tool list.**
- **Platform-specific C as a named risk** (inline assembly, `volatile`, bitfields, packed
  layouts, compiler extensions, integers cast to addresses): "a recording on this machine says
  nothing about the target". For the per-piece risk list.
- **Smaller ones:** a size check (the port fails above three times the original's lines); a
  test that an unported crate passes no case (a panic must not match an error); every outside
  program in its own process group with stdin closed and a time limit, a runaway case dropped
  and listed with the rest kept; files a piece writes compared as output (for `lz4io.c`); the
  report's headline says how much runs in Rust, not only that nothing mismatches.

**Third read, 2026-11-30 (it is at 5.1.0: 682 commits and 64 authors in eleven days, about
12 000 stars; read through GitHub's pages by an Opus agent, nothing cloned or run).** Its C
path grew on 2026-11-20 from scalars and strings to buffers with their length, out-pointers
and structs of scalar fields; state structs, contexts, function pointers and memory the
function allocates still stay in C ("bridge a small wrapper"), which is where lz4 lives.
Its one real C proof is ten units of ffmpeg's libavutil, four of them through wrappers.
What is new and bears on us, most useful first:

- **Speed: it confirms the three choices and has none of the rest.** Its verdict on a slower
  C unit is "Profile and optimize it, or keep it in C"; its one-command loop leaves a slower
  port switched off; there is no budget, no recorded "accept", no profiler for C, no loop on
  speed. Its ffmpeg write-up is the useful part: "A first port is not a fast one"; a second
  pass (unrolling as the C does, table layout, no `strlen` per call) closed most gaps, each
  change replayed against the recordings; five timings and the median, under 5 % read as
  noise, "run it on a quiet machine, run it twice, name the hardware". It builds the Rust
  with `lto = true` to time it: **to try on lz4** (link-time optimisation and one codegen
  unit on u-lz4hc's crate), a lever that costs no model call. Its order is measure, then
  switch on: ours accepts first, which is the "measure a try before accepting" item.
- **A self-test of the judge.** One command plants wrong ports one at a time (does nothing,
  a table of the recorded answers, calls the original, exits, prints extra) and tampered
  recordings, and requires the named check to refuse each; a catch by another check counts
  as a failure. Ours proves each check in unit tests and proves a test program by planted
  bugs in the C; it has no end-to-end "plant a cheating crate in a real project" run.
- **A held-out check.** After the cases pass: a fresh seeded batch, and recorded inputs
  changed in one place, through both sides. For us the person's features are the held-out
  check (the model never sees them) and the trap catalogue (first read, 1) is the batch; a
  piece no feature runs has neither, and the request shows the model its whole test program.
- **Checks against a port that cheats**: recorded answers written into the code, fewer
  tests than at its last pass, a process started, a library loaded, a `build.rs`. Ours has
  the allowed-calls and capabilities checks and a crate whose shape the harness owns; the
  "answers written into the code" case is not checked.
- **Found by its own audit (sixteen reviewers, 2026-11-28): past false passes**, among them
  an empty port passing every case of a function that only changes its arguments or prints,
  until those were recorded. The lesson for ours: what a test program does not print, the
  judge does not see; the mutation score is the measure, and it belongs on the card.
- **An append-only log of every accept, switch and forced pass**, committed with the
  project, and a reviewer page naming the end state, the intended differences and what
  stayed in the original. The home for "this slowdown was accepted" and "this piece stays
  C" beyond one number in a file.
- **The person's corrections kept and fed to every later prompt** (`RULES.md`): the simple
  shape of the memory loop already listed from the Messages API read (item 3).
- Already ours or already listed: where a mismatch first differs and one line per cause
  (Messages API read, items 2 and 5); a recording that cannot be weakened silently (our
  verdicts and test programs are bound by digests); stall detection and the known-differences
  file (second read).

## Guards while a question is open (the person, 2026-11-27): tasks 1 and 2 built

The person, after being told what to avoid while the chat answers: "we need to put guards in
place, if we haven't already, to stop a user from breaking things." What exists: one command at
a time (the others greyed), the ledger's writer lock, the chat's next step queued behind the
person's command, a Re-check only of code the harness knows, a verdict stale when the C changes.
Nothing is silently corrupted; what can happen is lost model work and a piece left "waiting"
with no way out in the cockpit (the eighth wall, 2026-11-11).

**Task 1, the guards (cockpit).** A piece has a *question open* when a try of it is in progress
with a request and no response.
- While any question is open: the acts that change what a question is posed against are greyed
  with the reason and the way out. Scan and Refresh the plan for certain; the builder decides the
  rest by reading what the prompt's digest covers (Detect, the project's Map and Accept). Words:
  "u-lz4frame has a question open (the chat is answering it) — this would leave its answer
  without a home; wait, or stop the chat (Esc in the chat)", and for one nobody is answering,
  "answer it, or drop the waiting try".
- While the chat is answering a piece: every act on that same piece that starts a command is
  greyed ("the chat is answering this piece's question — wait, or Esc in the chat stops it").
  A piece waiting for the person keeps today's menu (Continue, answer in chat).
- Quit, New chat and closing the chat while it answers: the confirm says what is lost ("The chat
  is answering u-lz4frame's question, 4 min so far; this stops it and the question stays open"),
  the safe choice first.
- Allowed, on purpose: Re-check and Accept of *other* pieces (an accept changes the program the
  open try will be judged on, which is the judge's normal case), reading anything, editing the
  features file (it changes what an answer is judged on, not the question; an earlier "avoid"
  said to the person was too strong).

**Task 1 as built (2026-11-27).** Guarded while any question is open: Scan, Refresh the plan
and Find risky patterns (its confirmed findings go into the prompt), and Accept again of a tool
with a question open. Guarded on the piece the chat is answering: every act that starts a
command on it or opens an editor on its code. Not guarded: Map the project, the features and
workloads files, speed, the Re-checks of other pieces. Quit, New chat and leaving for another
screen say what is lost and put "Keep it running" first; the chat column's `[×]` only folds the
column, so it asks nothing. One guard (`App::question_guard`) serves the menu and the confirm.
Not covered: a verified piece with a new try waiting does not count as a question open (task 2
covers it); the command line does not warn.

**Task 2, the way out: "Drop the waiting try".** Designed 2026-11-11 (item 5 above, the eighth
wall), never built: on a piece whose question is open and that nobody is answering, remove the
in-progress try and its unanswered request after a confirm, through a harness command (the
cockpit writes nothing itself); and read "waiting" from the try's record, not from "newest
request without a response". Every refusal of task 1 then has its way out.

**Task 2 as built (2026-11-28; DECISIONS 2026-11-28).** `harness drop-try <unit> [--attempt
<id>]` sets a piece's tries in progress aside, both stages, under the writer lock: each record
folder moves whole to `units/<id>/dropped/<id>/` and the request it waited on to
`dropped/<id>/unanswered/`; nothing is deleted, the answered turns stay in the traces, an
emptied `attempts/` or `driver-attempts/` folder is removed. A fresh migrate of the same
question is the same try: its answered turns replay for free and the same question is posed
again (proven in `crates/harness-cli/tests/drop_try.rs`, a format turn and its repair); a
changed question is a new try. "Waiting" and the answer file now come from the try's record
(harness-core `waiting`): the first request by its tie to the record's id, a repair's (the
record holds no key for it) as the newest unanswered request in the try's own traces folder not
older than the record and no other try's first; a request with no try in progress behind it
is nobody's. A piece has a question open whenever a try of it is in progress, a verified piece
too. The cockpit's **Drop the waiting try** (the piece's menu, and the try's row) asks first
(`Drop u-lz4frame's waiting try?`, Keep it first), runs the command, is greyed while the chat
answers the piece; the refusals now end "…, or drop the waiting try". Left open: a repair's
request is found by time, not by a key in the record (an `external` try copied between machines
may lose its answer file's name, though it still waits and can be dropped); a verified piece
with a new try waiting still reads "in Rust and checked" in its Next step; the command line
still does not warn before Scan or Refresh with a question open.

**Later.** The same warning from the command line (`harness scan`/`plan` with a question open).

## "Open in my editor" (the person, 2026-11-27): a small cockpit item, after u-lz4hc's result

The person: some people like to work in code editors; let them open things from the cockpit in
VS Code, Zed or whatever is installed. Today the cockpit opens an editor in two places only (the
features and workloads files; a hand edit of a piece's Rust), through `$VISUAL`/`$EDITOR`, and
falls back to `vi`, which a newcomer cannot leave.

The shape, to brief as one Opus task:
- One action, "Open in <editor>", on every row that is a file or sits in one: a C file, a
  function (at its line), a piece (its C, its Rust in use, its test program), the features file.
- The editor: `[editor] command` in cockpit.toml, else `$VISUAL`/`$EDITOR`, else the first found
  of VS Code (`code -g file:line`), Zed (`zed file:line`) and the like on PATH or in
  /Applications; the choice is said in the item's words. A window editor is started and left
  (the cockpit keeps running); a terminal editor takes the screen as the hand edit does today.
- **Reading is free; changing goes through the judge.** A changed C file already makes its
  verdicts stale ("the C changed since — re-check"). A piece's Rust in use must not be changed
  behind the judge: opening it says so, and "Change this Rust" stays the hand-edit path, which
  judges the edit before it counts. Decide with the person whether a window editor may be the
  hand edit's editor too (it needs the editor's wait flag, `code -w`).

## The harness inside editors, and a wider Rust tool (the person, 2026-11-27): direction, not yet work

The person: Rust keeps growing; could a wrapper make this a plugin for VS Code, Zed and other
IDEs; a harness purely about Rust that helps with migrations and optimisations, and teaches Rust
while one works in it. What was answered, to design from when its turn comes:

- **The editor-neutral layer is already here**: `harness-mcp` (eleven tools) and every command's
  `--json` events. Editors with an agent of their own (VS Code, Zed, Cursor, Claude Code) can be
  given the MCP server; that is the cheap first step, and it is the agent-first `harness setup`
  the person chose to wait on (2026-11-17). Before it: the tools cover reading and the review
  acts, not the whole journey (map, test program, features, re-check); close that first.
- **A native extension is a second product**, one per editor: a sidebar of pieces and features,
  C beside Rust, buttons that run the CLI. VS Code first if ever (its forks inherit it); check
  what Zed's extensions may draw before promising anything there. Only when users ask.
- **What generalises is the judge, not the translator.** (1) Optimise: Rust against the same
  Rust made faster, proven to behave the same, with the speed measurement already built; no C
  seam, so the simplest new mode. (2) Learn: the person writes a piece's Rust and the judge marks
  it (the hand-edit path does this today); C beside Rust with "explain this". (3) Other source
  languages: the briefing's Phase 2, the largest.
- **Order.** Finish lz4; the line before Accept that says what the compiler cannot check
  (u-lz4hc, 2026-11-27); "Do it All"; then MCP in editors with "Open in my editor"; then a spike
  of the optimise mode. Packaging before the product has finished one real program would be the
  wrong way round.

## From Anthropic's Messages API port (read 2026-11-25), to take one at a time

The post: https://www.anthropic.com/research/migrating-api-to-rust. They moved a live Python
service to Rust. Writing the Rust took a week; trusting it took months. Their tests passed at
98% while only a quarter of real requests matched, and when the model ported the tests it
weakened more than a hundred assertions. What worked: the old system as the judge on real
traffic, a difference record that says where (the first step to differ) and which bug (a
fingerprint), three loops (seconds in a sandbox; real traffic; lessons kept as rules), and
people reviewing at the seam between the loops, because a judge that rewards matching outputs
was gamed with a shortcut that matched and was not worth shipping.

What it confirms here: the judge is the product; the test program is pinned to the original C,
graded by mutants and bound by digests, so a model cannot weaken it afterwards; a changed C file
makes a verdict stale.

What it changes, in the order to take them (each is a decision for the person first):

1. **(Done on a copy 2026-11-25; the person's steps are in item 5 of the work.)** **A piece's green is the inner loop only; turn the outer loop on now.** lz4 has three pieces
   accepted on a test program a model wrote, with the whole-program check not set up and no
   features. That is the post's "98% of tests": set up the whole-program check and the features
   on lz4 before more pieces, from what the project already holds (its `tests/` folder and its
   fuzz drivers under `ossfuzz/`, which the map already lists). This is also the rust-anything
   second read's first two ideas (coverage of the original; scenarios from the project's own
   tests): three sources now say the same thing.
2. **Say where, not at which byte.** A red comparison reports "first diff at byte N". The test
   program prints labelled lines, so the judge can name the first labelled line that differs
   (the call, the function) to the model and on the card. For the whole program, when the mixed
   build differs, put pieces back to C one at a time to find which piece.
3. **A memory loop for the models that write the code.** Lessons go to DECISIONS, which the
   session reads, not the model that writes a piece. A steer note lives and dies with one try. A
   per-project rules file the person approves, read into every test-program and Rust prompt
   (and one for the harness, shipped), would stop a second piece hitting the first piece's wall.
4. **Review at the seam, in words a person can use.** Green then Accept asks a non-engineer to
   trust matching outputs. Before Accept: a check on inputs the writing model never saw
   (generated, or from the fuzz drivers), and a second model at high effort reading the Rust
   against the C for shortcuts (special-casing the test inputs, a branch left as a stub), its
   finding on the card in one line.
   **First evidence, 2026-11-27 (u-lz4hc, try a-d493, green on turn 1, 23 checks, 15 scenarios):**
   `logic.rs` holds no `unsafe`, and takes memory addresses as plain numbers (97 `usize`
   parameters). It reaches the memory through a table of eight small functions in `ffi.rs`
   (`view`, `out`, `ctx_mut`, …) whose signatures are safe and whose bodies turn any number into
   a `&'static` reference: about 38 calls, mostly for the stream state that lives in the
   caller's memory. By the letter the unsafe is at the boundary; in fact the compiler protects
   none of those accesses. The judge says nothing of it; the chat's own closing note did. Much of
   it is the price of keeping lz4's C interface (item 7), but the card should say it before
   Accept, counted by a deterministic read of the crate (unsafe blocks in `ffi.rs`; safe
   functions there that hand out references made from numbers; calls to them from the logic),
   and the contract should say when such a helper is allowed. u-lz4's accepted Rust has no such
   table (49 `unsafe` in a 513-line `ffi.rs`): read it the same way before designing.
   **Second evidence, 2026-11-28 (u-lz4frame, try a-22e1, green after one repair, 23 checks,
   15 scenarios, accepted):** the same shape (`logic.rs` no `unsafe`, 69 in `ffi.rs`, an `Env`
   table), and one thing more. Turn 1 aborted; the repair gets memory from Rust's `System`
   allocator with alignment 1 and frees it with a made-up layout (size 1), on the stated ground
   that on this platform the system allocator is malloc and free, because C frees what this
   piece hands out. It works here and the sanitizers pass; it is not something Rust promises.
   Not checked: whether the contract's "allowed calls only" is what kept the model from simply
   declaring C's own `malloc` and `free`. If so, the judge pushed the model to the worse
   answer, and a piece that shares memory ownership with C should be allowed those two calls.
5. **One fingerprint per failure** (check, failure class, function, first labelled line): the
   try list can say "the same failure as try 2", and "Do it All" stops for a new kind only, not
   for each occurrence. Small now; the base of the stop policy later.
6. **The headline number is the match rate on real runs**, not pieces done: "the program with
   its Rust pieces matched the original on N of M runs", beside "3 of 9".
7. **Later, and bigger:** the post's piece-by-piece attempt lost its gain to crossings between
   the two languages. Here every piece keeps a C seam; do not read speed off a half-moved
   program, and plan a last stage that removes the seams once a whole program is Rust, judged by
   the outer loop.

Not taken: shadowing live traffic, privacy-shaped records and the fleet of agents with a
coordinator. They answer a service with millions of requests a day and a team; here the program
is a file on one machine and the reader is one person.

## PHP as a next target (the person, 2026-12-02): tried for three steps, stopped 2026-12-03

**Where it ended (2026-12-03).** The person chose "stop and write up the PHP trial". The
verdict is one page, docs/PHP-TRIAL-VERDICT.md: yes for a small self-contained library
(hashids, all of it, every check the same, 4.6 to 26 times faster); not piece by piece for
a larger one (Parsedown, read and measured only); a PHP product would be a second product
and is **not to be built now**. No PHP work is planned. What would reopen it is on that
page (someone with a PHP code base slow in its own PHP code; a real extension in place of
the built-in calling mechanism, which needs a crate vetted and a yes; a half-day check on
voku/portable-ascii). The download approval of 2026-12-02 covered the trial only: ask
again before anything further. The image (1.53 GB) and the downloads (9 MB) are still on
the machine; removing them is the person's to do. **Next is the C product again**, the
person's to confirm: the open speed items in item 5, then either "Do it All" step 1 or a
second C program. The rest of this section is the trial's trail, oldest first.

The person: PHP "still runs everywhere" and "is constantly having issues", so it could be a
good target, for memory and safety as well as speed. The session's view, given the same day
and not yet answered: "PHP" hides two targets. **(1) The C that PHP is written in** (the
engine's extensions and the libraries they bundle): this is where PHP's memory-safety bugs
live, it needs no new language support, PHP's own test suite could serve as feature
scenarios, and some extensions wrap self-contained C libraries shaped like lz4 (the
arbitrary-precision maths library was named from memory as a first candidate; its layout
has not been read). Recommended as the scale run after lz4. **(2) Programs written in
PHP:** already memory-safe as a language, so a port buys no memory safety, and a faithful
port keeps the application's logic flaws because the judge demands the same behaviour; no
linker seam, dynamic values, a very large built-in library to match, most web time spent
waiting on a database, and checking that needs recorded requests against a fixed database
(rust-anything's own PHP unit ran at 0.09 times the original's speed). At most a one-week
trial later: one small pure-computation library, replaced through a Rust-written PHP
extension, checked by recorded calls and its own tests. It is the brief's M6 ("second
language frontend … oracle = golden tests at an API boundary"), not before the C path has
other users. **Offered and not yet taken up:** read PHP's source layout on GitHub (reading
only) and name two or three candidate pieces with their cost. Nothing is to be downloaded
without asking.

**The person's answer (2026-12-02), and the view revised:** "people want to switch to Rust
too", as rust-anything's growth shows; they see the point of the engine's C but want
programs converted. Taken: demand is a reason in its own right (speed, one binary, a
compiler that catches mistakes, a runtime that keeps forcing upgrades), and rust-anything
does PHP only as single functions through a text bridge (0.09 times the speed), no whole
PHP application, so the ground is open. The target the session now recommends is how
Python got its Rust: **PHP libraries and hot paths moved to Rust behind the same PHP
function names** (template engines, Markdown, validators, parsers), then PHP developer
tools, whole applications route by route last. Our pieces are already Rust behind a
C-style boundary, and PHP can call such code directly (its built-in FFI), with no text
bridge; the judge is what we would bring. Cost: a PHP front end, a PHP-side test program
and its checks, a way to swap one function for its Rust: a second product line.
**Proposed, the person's to decide:** a one-week trial right after the navigation work,
ahead of a second C scale run: one small pure-computation PHP library, moved piece by
piece behind the same names, judged our way, measured. PHP itself and the library would be
downloads: ask first, test-downloads folder only.

**Decided by the person (2026-12-02): "lets do the PHP trial after the navigation work."**
So the order is: finish the navigation pass (the newcomer walk and its fixes, the idle
redraw fix), then the one-week PHP trial, ahead of a second C scale run. Found on this
machine without changing anything: PHP is not installed and Composer is not; Docker is
(28.1.1). **The first thing to bring the person, as one question with a recommendation:**
how PHP comes onto the machine (a container, a single program kept in the test-downloads
folder, or an install), since their rule is that test downloads are never installed or put
on PATH; and which library (candidates to read first, on GitHub only: a small encoder or
id library with plain string functions for the seam and the judge, then a Markdown parser
for a result that matters). Nothing is downloaded before they answer. The trial's one
question: can a small pure-computation PHP library be moved piece by piece behind the same
function names, judged our way (a PHP test program run against both, planted bugs in the
PHP to test the test, the library's own tests on the Rust-backed version), and come out
faster? Its outputs: the numbers, and the list of what the product would need (a PHP
front end, the seam, the checks). It is a trial outside the product, by hand and with
agents: no PHP support is built into the harness during it.

**Read before the trial (2026-12-02, an Opus agent, public pages only, nothing downloaded):**
- *How PHP comes onto the machine.* Docker is the one route that installs nothing on the
  Mac: the official `php` image has arm64 builds (8.5-cli is 182 MB) but **no FFI**; it is
  added in a two-line image build (`libffi-dev`, `docker-php-ext-install ffi`), as bcmath
  is. The Rust is then built inside the container as a Linux library (the first time any
  of this runs on Linux). The ready-made single-file PHP builds for macOS (static-php-cli)
  include no FFI; Homebrew's PHP does, but installs on the path.
- *The seam has a known risk.* PHP's own manual says of FFI "it makes no sense to use the
  FFI extension for speed" (data access about twice as slow as native) and gives no cost
  per call; a string goes in without a copy, bytes come back by one copy; arrays and
  callbacks do not cross. Under a web server FFI needs preloading. **The Python libraries
  held up as the model (pydantic-core, orjson) did not use a C-style call from Python:
  they are native extension modules**, whose PHP equivalent is a Rust-written PHP extension
  (the `ext-php-rs` crate: active, MIT or Apache-2.0, PHP 8.1+; to be vetted before any
  use). So day one of the trial measures an empty FFI call, and the extension route is the
  fallback if that cost swamps the work. The one published "PHP library redone in Rust
  behind the same interface" found (an event loop) is such an extension.
- *Which library.* **First, hashids** (reversible short ids): one 308-line class, 18
  table-driven test groups, settings held in the object, an array coming back, exceptions
  with fixed messages: everything the seam must carry, small enough for a day or two.
  **Second, parsedown** (Markdown to HTML): one 1,995-line file, 64 input/output fixture
  pairs that are a ready-made byte-for-byte check, whole documents per call so the crossing
  cost disappears, and a result a PHP developer cares about; its risks are about thirty
  PCRE regular expressions to match exactly and callers that subclass it (fallback:
  voku/portable-ascii, behind every Laravel slug). Ruled out with reasons: the constant-time
  encoders (they hand the work to libsodium's C when it is loaded, and constant time cannot
  be judged byte for byte), the mbstring polyfill (only runs where the C extension is
  missing), the inflector (cached to nothing), the router (its hot path is already C),
  commonmark and uuid (too big, too stateful).
- *Downloads: asked and answered.* The person was shown the list on 2026-12-02 and said
  "okay, works for me": the official PHP image for Docker (about 180 MB), the one system
  package FFI needs, a Rust toolchain inside the container, the source of hashids and
  Parsedown, and PHPUnit in the versions their tests ask for; into Docker's storage and
  `~/code/ruharness-test-downloads/php-trial/` only, nothing installed on the Mac or put
  on PATH. **Not covered, ask again for each:** a Rust crate to build a real PHP extension
  (`ext-php-rs`), a Rust crate for regular expressions, any other library, any model.
- **Day one of the trial, done (2026-12-02; devtools/php-trial/, RESULTS.md there).** A
  container with PHP 8.3 (FFI, bcmath) and Rust 1.100.1: 1.53 GB on disk, more than the
  "under 1 GB" the person was told. **A call from PHP into Rust costs about 43 ns** (an
  empty PHP function: 5 ns), a string in and out through a reused buffer about 100 ns, each
  list element 25 to 30 ns; the JIT does not speed these calls up. **hashids behind the
  same PHP class is 5 to 23 times faster** (3 to 23 with the JIT on): encoding one number
  takes 405 ns for PHP's 2,229 ns; the largest gain is on big numbers, which PHP does as
  decimal strings. The Rust core (about 200 safe lines, standard library only) gave the
  same results as the PHP on 18,000 random lists over six settings; re-run by the session:
  same. hashids' own 89 tests pass on the PHP as downloaded. So the built-in way of calling
  Rust is good enough for this library and no extension crate is needed. **Not done yet:**
  the whole library (hex forms, non-ASCII alphabets, numbers past the integer limit go to
  the PHP today), its own tests run against the Rust-backed class, a test program with
  planted bugs (our judge's method), a web server with preloading, Parsedown.
- **Day two, done (2026-12-02; devtools/php-trial/hashids/, one command re-runs every
  check: `devtools/php-trial/run.sh sh hashids/checks.sh`; re-run by the session, same).**
  All of hashids in Rust behind the same class (`Hashids\Hashids`, loaded in place of the
  library's file; 548 + 145 lines of safe Rust, standard library only, `unsafe` only in the
  235-line interface file). **The library's own 89 tests pass on it unmodified.** Our
  judge's method carried over: a test program of 2,078 calls (189,919 bytes of output,
  every value with its type, every exception's class and message, every notice) is the
  same byte for byte on both sides, twice; 329,278 random calls the same. **Planted bugs:
  220 in the PHP; our test program caught 206, then 210 after three holes were closed; the
  library's own tests caught 192**; the ten survivors are nine changes that change nothing
  and one unreachable line. **Speed: 4.6 to 26 times faster, slower nowhere** (encode one
  number 465 ns for 2,327; a new object 1,615 ns for 12,864). Under a web server it works
  with preloading (`ffi.preload` and `opcache.preload`; the exact settings are in
  RESULTS.md). **What it cost and showed:** the PHP side of the drop-in is 316 lines, as
  long as the 308-line class it replaces, because PHP's quirks live there (array keys
  against positions, numbers past the integer limit, notices that callers may turn into
  exceptions, which are replayed through PHP's own operator); 3.6 % of the test program's
  calls and 8 of 329,289 random ones are handed back to the original PHP on purpose
  (inputs where the original itself misbehaves or depends on mbstring's internals);
  serialising or dumping the object and subclassing it do not match. **For a product (the
  list is in RESULTS.md, part 6):** a piece is a class, taken by its public surface; the
  stub, the C header and most marshalling could be generated; a person must be asked
  whether notices count, whether subclassing must keep working, and which inputs may be
  handed back. **Next, to decide with the person:** Parsedown, whose three risks are
  callers that subclass it, about thirty PCRE regular expressions (a crate would need
  vetting and a yes), and a test program over a huge input space.
- **Day three, a reading only (2026-12-02; devtools/php-trial/PARSEDOWN-READING.md, 510
  lines; nothing changed or downloaded).** Parsedown **cannot move piece by piece**: its
  block pass, inline pass and rendering are interleaved through handlers run while
  rendering, and nested arrays pass between them; every piece smaller than the whole
  conversion costs more to cross than it saves (measured per stage). **"The same output"
  reaches into PHP's regular-expression engine**: emphasis longer than 8,190 characters
  stops being emphasis (the engine's JIT stack), brackets nested past 3,072 stop being a
  link, a malformed character makes a whole text node vanish, and three patterns follow
  Unicode 14 tables; of its 28 patterns the `regex` crate cannot express 7, `fancy-regex`
  cannot express 1 and differs at the edges, and `pcre2` is the C engine itself and still
  differs on the limits. Subclasses are cheap: a guarded fast path at the top of the
  original file serves plain `Parsedown`, and anything that extends it runs the PHP (about
  14 % of installs bring ParsedownExtra). The PHP runs at 10 to 20 MB/s; a faithful Rust
  whole-parse is guessed at 5 to 10 times that. Honest size: 4 to 6 days; three were left.
  **Put to the person, who chose (1) on 2026-12-03:** (1) stop and write up (recommended); (2) Parsedown as
  one piece with hand-written matchers, unusual inputs handed back and counted, a
  checkpoint at 64 of 64 fixtures by day four, and one more download to ask for (a PHPUnit
  9.6 file); (3) a half-day gate on voku/portable-ascii, whose work is already C underneath.
  **What the trial has shown either way:** for a small library, yes (hashids); for a real
  one the piece is a whole entry point behind a guarded fast path, and where PHP's speed
  is already C the gain is small and exactness hard.
- *The three risks to watch:* the cost of crossing into Rust; exact behaviour inherited
  from PHP's C extensions (PCRE, mbstring); the parts of an interface that are not strings
  and numbers (exception classes and messages, subclassing, callbacks, arrays).

## The order from here (the person asked 2026-12-04: "what is next? How do we get this thing to being amazing?"): step 1 begun

What was answered. "Amazing" is: a C program it has never seen, most of the work done by
itself, Rust worth owning handed back with proof. Against that, today: every whole program
carried is a compressor (liblzg, zopfli, lz4); the person presses Space for every step of
every piece; the Rust keeps the C interface between pieces, and in at least u-lz4hc and
u-lz4frame the compiler checks none of the memory accesses while the screen says nothing of
it (item 4 of the Messages-API list above); the proof is on screen only; it runs on one Mac.

The order proposed, each step waiting on the one before:
1. **A second program of a different kind**, loaded by the person in the cockpit, the first
   one or two pieces by hand; every wall counted, the harness fixed, never the program.
2. **"Run the plan"** (step 1 of "Do it All", below); the rest of program two is its first run.
3. **What comes out**: the count on the card, before Accept, of what the compiler cannot
   check (a deterministic read of the crate); "make it read like Rust", Rust against the same
   Rust under the same judge; last and largest, removing the C interface between two
   neighbouring pieces that are both Rust.
4. **The report page of a run, then other people**: Linux, a stranger's first hour.
Not before step 3: editor plug-ins, PHP, the wider Rust tool. Screen polish only for defects
the person sends. Three numbers per program: harness fixes needed, time from "point it at
the program" to the report, memory handling the compiler cannot check in the finished Rust.

**Candidates for step 1, read on public pages 2026-12-04 (nothing downloaded or built; sizes
are bytes from GitHub's listing, lines are an estimate):**
- **commonmark/cmark — the pick. The person downloads it themselves** (their answer the
  same day: "tell me the steps to download and I will do it"; a `git clone` to
  `~/code/ruharness-test-downloads/cmark/`, about 4.5 MB), and says when it is there. Then:
  the session reads it (read only) and writes the walk for loading it in the cockpit, on a
  working copy as lz4's was (`rsync -a --exclude .git` to a folder of its own). Markdown to HTML; BSD-2-Clause (some files MIT;
  `test/spec.txt` is CC-BY-SA); 19 hand-written `.c` files, about 213 KB (about 7,000
  lines); `cmark` with `main` in `src/main.c`, output from input alone; spec examples of
  input and expected HTML in `test/`; last commit 2026-11-30. Expected walls: two small
  headers the CMake build generates (`cmark_version.h`, `cmark_export.h`) to write by hand;
  `scanners.c` (194 KB, generated by re2c, checked in) to stay C; `cmark_node`'s layout
  reached into by every file; renderers handing function pointers to `render.c`.
- yaml/libyaml: the runner-up (8 files, about 294 KB, MIT, one hand-written `config.h`); its
  test examples are an external suite, a second download.
- jpoirier/picoc: a later stress test (`longjmp` across frames, varargs, one state struct
  every file reaches into; last push 2022).
- Dropped: lloyd/yajl (last commit 2015, small), rui314/chibicc (Linux x86-64 only),
  gavinhoward/bc (too big), michaelrsweet/mxml (no real command-line program),
  kristapsdz/lowdown (generated configuration, too big). onetrue-awk: page not reached.

**Step 1 begun, 2026-12-08.** The person cloned cmark to
`~/code/ruharness-test-downloads/cmark/` (commit `67e0430`, 0.31.2 plus 51 commits, 6.5 MB).
The session rehearsed the loading on scratch copies, by command and in the headless cockpit
(130×40), before giving the person their walk on `~/cmark-map`. What it showed:
- **Wall 1 (a harness gap, fixed and on main 2026-12-08):** `src/cmark.h` includes `cmark_export.h` and
  `cmark_version.h`, which cmark's CMake build generates (`generate_export_header`;
  `configure_file` from `src/cmark_version.h.in`) and the tree does not hold. The first Map
  says `2 did not compile`; the reason (`a header was not found (cmark_export.h) at
  src/cmark.h:6`) is only in the details log, the two `✗ … did not compile` rows cannot be
  selected, and the Next line sends the person to the build configuration, which cannot fix
  it. As built (one Opus task and one correction): the map says the header is not in the
  project and that its build makes it (evidence read, never run: a `.in`/`.cmake` template,
  or a build file naming it or calling `generate_export_header`), records it
  (`made_by_build`, `build_made_headers` in SCHEMAS.md) and lists the other headers a
  template makes; the cockpit's failed rows are selected like any row, the pane and the `i`
  card say why and, under What to do, the way out; the Next line names every header to add
  ("Add cmark_export.h and cmark_version.h to the project — its own build makes them (i says
  how), then Map the project again") and Space offers Map again. Tried headless on a fresh
  cmark copy: with the two headers put under `generated/`, Space and `y` find 3 programs and
  the blocker is gone (the map finds `generated/` by itself; no configuration needed for
  that). Left as it is: "run the project's own build once" does not say how (the cockpit
  does not know the build system's commands; the chat's "Ask for a proposal" is there).
- **The way round it in the walk:** two hand-written headers in a top-level `generated/`
  folder of the working copy (an `-I` under `migration/` is refused by the flag grammar), and
  `migration/map/config.toml` with `name = "cmake"`, `from = "cmake"`,
  `flags = ["-Isrc", "-Igenerated", "-DCMARK_STATIC_DEFINE"]`, written after the first Map
  (a configuration present at first sight counts as "came with the project"). With them:
  Map, Accept, Open tool, Scan and Plan all pass with Space and `y`, in seconds.
- **What the plan is:** tool `t-src-main` (named after `src/main.c`; the program is called
  `cmark`: a naming wart, noted, not fixed); 19 pieces, 18 can move, `u-main` holds `main`;
  `inlines.c` and `references.c` are one piece (`u-inlines-references`); order
  `u-cmark_ctype → u-buffer → u-houdini_href_e → u-houdini_html_e → u-node → u-iterator →
  u-scanners → u-html → u-utf8 → u-houdini_html_u → u-inlines-references → u-blocks →
  u-cmark → u-render → u-commonmark → u-latex → u-man → u-xml → u-main`.
  `t-api_test-main` does not link (it needs a C++ file): a test, to ignore.
- **Seen, to check later:** the menu offered `Write the build configuration (in vi)` in the
  rehearsal (`EDITOR=vi` in the session's shell; what the person's terminal has is not
  known); the walk writes the file with one command instead. The whole-program check is off
  until `[oracle.whole_program]` and scenarios are written (cmark's `test/spec.txt` holds
  652 examples, `regression.txt` 36, `smart_punct.txt` 20): after the first two pieces, as
  with lz4.
- **The person loaded it the same day** on `~/cmark-map` by the walk (first Map: 3 programs,
  `t-src-main` links; configuration written by command; Map again, Accept, Open, Scan, Plan
  with Space and `y`): 19 pieces, and the chat (opus) asked to make `u-cmark_ctype`'s test
  program. **Wall 2 (small, fixed and on main 2026-12-08):** Space on "Make the test program — ask in chat"
  types the request into the chat and gives the chat the keyboard, and the Next line then
  ends "— Tab to the list, then Space" where the next key is Enter (the person typed a stray
  `y` after it, from the walk's "Space, `y`" rhythm; the chat understood the request all the
  same). As built: the cockpit remembers the request the Next line's own step typed (by
  Space or by the same item of the Enter menu) with the row it was typed for
  (`asks.offered`, set in `App::choose`); while that row is selected, the chat has the
  keyboard and the input still begins with that request, the line ends "— press Enter to
  send it" (`space_suffix`, `SPACE_SUFFIX_SEND` in `crates/harness-tui/src/next.rs`).
- **Wall 3 (the important one; found by the person's second piece, 2026-12-08): a variable
  the file shares with the rest of the program.** `src/buffer.c` defines
  `unsigned char cmark_strbuf__initbuf[1]`; `buffer.h` puts it into every new buffer
  (`CMARK_BUF_INIT`) and `buffer.c` compares against its address before freeing. The scan
  records functions only (274 function symbols, no variable); the plan's `symbols` and the
  judge's "same exports" hold the 14 functions; the Rust of try `a-f3fe83f8672e` (green,
  5 of 6 checks, whole program not set up then) keeps a private `static mut INITBUF` of its
  own. In the program that is wrong twice: nothing defines the symbol (the mixed program
  does not link: `Undefined symbols … _cmark_strbuf__initbuf`, from `blocks.o`, `html.o`,
  `inlines.o`), and had it linked, the Rust would free a buffer the C set to the C's
  address. Shown on a scratch copy of `~/cmark-map`: `promote u-cmark_ctype` passes 8 of 8
  with `[oracle.whole_program] args = []` (three whole-program runs identical), `promote
  u-buffer` ends `error: cc … Undefined symbols` with exit 1, a raw linker text and not a
  red check in words. The chat's model had said so itself in its closing note. cmark exports
  two variables in all (`nm`): this one, and `DEFAULT_MEM_ALLOCATOR` in `cmark.c` (a struct
  of three function pointers). **Fixed the same day, two Opus tasks in parallel and one
  small addition:** (a) the scan records a `.c` file's exported variables (`kind = "global"`
  in the facts), the plan's unit names them (`variables`, `variable_interface`; with the
  project's map the build is the authority for the names, the scan gives the declaration),
  the requests to the model say the Rust must define each under its C name in `src/ffi.rs`
  as `#[no_mangle] pub static mut` and use that one, never a private copy, "same exports"
  expects functions and variables, and the test program may use them; (b) a mixed program
  that does not link is one red `whole-program` check in words ("the program does not link
  with this piece in Rust: `cmark_strbuf__initbuf` is missing — blocks.c, html.c and
  inlines.c use it"; Apple's ld, GNU ld and lld read, the last two from sample texts only),
  not an error; (c) on the repair turn that verdict is explained as the plan's doing, as the
  feature scenarios' "did not link" already was. Shown on scratch copies of `~/cmark-map`:
  after Scan and Plan again, `u-buffer` has `variables = ["cmark_strbuf__initbuf"]` and
  `u-cmark` has `DEFAULT_MEM_ALLOCATOR`, no unit's `symbols` changed, and `promote u-buffer
  a-f3fe83f8672e` is refused with `symbol-set — … missing: cmark_strbuf__initbuf` (exit 10,
  the piece left pending). Not known: whether the model can move `u-cmark`
  (`DEFAULT_MEM_ALLOCATOR` holds libc's `free`, and the generated Rust may not declare
  foreign functions; the real run decides). Known limit, in SCHEMAS.md: nothing checks that
  the Rust static has the C variable's size. A `.c` file with variables and no function is
  no piece and stays C. **The person's project** (`~/cmark-map`, read 2026-12-08): no piece
  accepted, both tries still there; it needs Scan and Plan again to learn the variables,
  and `u-buffer` a new try. **Told to the person:** accept `u-cmark_ctype`, leave `u-buffer`
  alone (the run takes it once the stale-try fix is in their build), stop doing pieces by hand.
- **Also seen:** the whole-program check is off until the person adds two lines to the
  tool's `harness.toml` by hand; the cockpit never asks, so two pieces went green on 5 of 6
  checks. To fold into the journey (after Plan, before the first piece). The cost measured:
  `u-cmark_ctype` (38 lines) $0.46 of plan usage and 75 s; `u-buffer` (198 lines) $1.96 and
  about 8 minutes, its test program needing one repair.
- **"Run the plan" brought forward the same day** at the person's word (DECISIONS
  2026-12-08; docs/RUN-THE-PLAN-DESIGN.md): an Opus planner read the chat's code, the design
  is written, and **task 1 (the loop) is built and on main** (one Opus task, reviewed by its
  diff; `crates/harness-tui/src/app/plan_run.rs`, "As built, task 1" in the design page). In
  task 1 the dialog has one run button and every green piece waits for the person's Accept
  (a button that says "accept" comes with task 2, which does it). Tested only against the
  fake chat (ten tests over every stop): **no real run has happened**; the first is the
  person's, on cmark, and it is also the first measurement of what a run costs. What that
  run must show, each not knowable without a real chat: that the model, given the run's
  message, asks for exactly the test program and then the Rust and nothing else (anything
  else stops the run, by design); that a turn's end arrives where the run expects it (a
  model that ends its turn after the test program without asking for the Rust would leave
  the piece red, and two in a row stop the run); the status line and the stop lines on a
  live screen. Known wrinkles for that run: a piece with an older green try waiting is
  passed over (`u-cmark_ctype` and `u-buffer` on the person's project until they are dealt
  with by hand); while a run is offered the tool row's line no longer names a green try
  waiting for Accept. **Then tasks 2 to 4 in the design's order**, each after reading what
  the real run showed.
- **Task 2 (the run accepts its own green tries) built the same day, before any real run**
  (the person had not started one, and their complaint is the key presses per piece; so the
  first real run now proves two tasks at once, and tasks 3 and 4 do wait for it). The dialog
  has `[Cancel  Esc]`, `[Run and accept green pieces  y]`, `[Run, I accept  l]` (short
  labels: the design's longer ones were cut off at the dialog's edge, found by drawing it at
  80 columns; a test draws it now): Cancel first, against the design's order, because
  every dialog's first button is the safe one (a held Enter never runs anything). With `y`
  the run accepts the try it made for the piece (the person's own Accept command through
  the same gates, never `--replace`,
  never a try from before its message), decides from the ledger as read afterwards, leaves
  a piece whose Accept did not hold red (it counts toward two in a row), stops when a gate
  refuses, and at its end does the one Re-check of the pieces not yet checked when the
  cockpit offers it, its result said in the end line. Esc while an Accept runs lets it
  finish; Esc before it began starts no Accept and the green try waits for the person (the
  session changed the builder's version here, and split the dialog's one long sentence into
  a line per choice). 22 tests against the fake chat and fixture ledgers ("As built, task
  2" in the design page; §9.8 "(k)"). Checked without a chat, on a scratch copy of the
  person's cmark project with the merged build: a real Accept of `u-cmark_ctype`'s green
  try passes all eight checks (the whole program the same on three samples; the person's
  `harness.toml` already has `[oracle.whole_program] args = []`) and leaves exactly what
  the run's decision reads (the try marked accepted, the piece `verified` in the plan); a
  real rolled-back Accept (`u-buffer`'s old try) leaves the piece pending and the try
  unmarked, which the run reads as left red. **Not known without a real run:** that the
  real Re-check's red verdicts are read as red; how long each Accept's judge run takes;
  the quiet-and-idle wait before the Accept on a live loop. A timing
  test of the judge (`perf::launcher … stale_launchers_go_but_never_one_in_use`) failed once
  more in a full run on 2026-12-08 and passed alone and in the suite's second run: the same
  flake as on 2026-10-30, still not fixed. Known
  small hole: a failed read right after an Accept would count an accepted piece as left red
  (the next read shows the piece right; the run's count stays wrong).
- **The first real run (the person, 2026-12-09, on `~/cmark-map`, the chat on Fable): the
  loop works.** Read from the project's own diary (`migration/build/cockpit.log`) and two
  screenshots; the session ran nothing there. After `u-cmark_ctype` accepted by hand and `y`
  in the dialog, the run moved three pieces to accepted Rust with no key press, in 7 min
  21 s: `u-buffer` (198 lines of C, its test program already there: 1 min 54 s, $1.45, its
  Accept 5 s), `u-houdini_href_e` (111 lines, test program and Rust: 3 min 24 s, $2.87,
  Accept 8 s), `u-houdini_html_e` (73 lines: 1 min 37 s, $1.49, Accept 4 s). $5.81 for
  three small pieces; the weekly Fable allowance went from 80 % to 84 % over those ten
  minutes (this session's own use included). What it settled: given the run's message the
  model asked for exactly the test program and then the Rust; each turn ended where the run
  expected; the run confirmed each model call and each Accept itself; the wait for a quiet,
  idle moment before the Accept held on the live loop; an Accept's judge run (eight checks,
  the whole program on three samples) took 4 to 8 s. **Then it stopped itself at the fourth
  piece, `u-node` (888 lines), after 8 min 46 s and $5.42 with nothing made** (the run in
  all: 16 min, $11.23, three pieces; Fable 80 % to about 85 %). The cause is the harness's,
  not the model's: `node.c` reads `DEFAULT_MEM_ALLOCATOR`, a variable `cmark.c` defines
  (`blocks.c` reads it too); the plan counts function calls as dependencies and "a variable
  of another piece is no dependency" (BEYOND-LEAVES-DESIGN, as built 2026-12-08), so
  `u-node` has `depends_on = []`, its test builds `node.c` alone and the variable is missing
  at the link. The model defined the variable in the test program to make it link, the
  shape check refused that (a test program may define only `main`), and on the fourth turn
  it answered that no test program can meet both rules. The piece now reads `stays C (no
  test found)`; the run's stop line was "The plan run stopped at u-node: an error: failed
  (exit 10) — read the log (L); … 3 pieces were accepted; none was left red". **The work
  this leaves, in this order:** (1) *a variable another piece defines* — a design question
  first: count the use as a dependency (which makes `node.c`, `blocks.c` and `cmark.c` one
  cycle and so one very large piece), or let a piece's test link the rest of the program's
  C for what the piece does not define (which keeps pieces small); and what the piece's
  Rust may then say to read a C variable. Read the judge's link step and the import rule
  before choosing. Either way the harness should refuse such a piece *before* any model
  call, since the missing variable is known from the scan. Until then `u-node`, `u-blocks`
  and what depends on them cannot move: of the 13 pieces left a run would get through few.
  (2) *The run should not stop here*: a test program the model answers cannot be made is an
  ordinary outcome, not an error; the piece is set aside, the count says so, the run goes
  on (two in a row still stop), and the line says it in words, never "failed (exit 10)".
  (3) After (1), a way back for a piece marked `stays C (no test found)` by a harness gap
  (first check what the cockpit offers on such a row today). **Still not seen on a real
  run:** a piece left red, Esc, a run that reaches its end, the end's Re-check. What the
  run showed wrong on screen, all fixed the same day: the chat said "nearing the
  plan's limit" two lines above "Running the plan" (it means the Claude subscription: now
  "nearing your Claude subscription's usage limit — it resets in 4 h 57 min", said once per
  limit and not five times in seven minutes); the card read "No Rust yet" beside "Tries: 2
  — 1 green" (a green try of an older plan or older C is counted apart now); the diary
  said "its Rust — green" after each test program (the step is named from the act the run
  confirmed). Not fixed: the diary's `piece` field on the chat's own "you: Migrate …" line
  names the piece before. **To decide with the person (a trade-off, theirs):** the run used
  Fable because the chat runs Claude Code's default model; `--chat-model opus` exists, but
  nothing on screen says before a run which model will answer or what allowance it draws
  on, and a 17-piece run on Fable at 84 % would likely hit the limit. The dialog naming the
  model (and offering the other) is the obvious small step; ask before building it.
- **The same day, at the person's word ("keep going … we need to think about how we don't
  stop things from continuing to run, failing gracefully if needed"; and to look at
  rust-anything again): three designs and seven builders' work, all on main.** DECISIONS
  has the entry of 2026-12-09 with every choice and what was rejected.
  rust-anything was read on the web only: it has no unattended loop (one function per `go`,
  any failure ends it) and avoids the variable wall by testing against the whole original
  program without `main`; what we took is in the run's design page.
  **On main and checked (every crate's tests, lints, the guide's gates):**
  - *The run goes on* (docs/RUN-THE-PLAN-DESIGN.md "Going on", as-built notes (a) and (b)).
    A piece's trouble leaves it *not moved* with one sentence of reason, on its card too; the
    run declines an ask it does not do; three in a row end a run. Every piece gets a new
    chat; a silent chat (15 min), a chat that died, or a piece past its hour (60 min) is that
    piece's trouble. Time and usage are kept per piece and said in the diary, the end line
    and the card. The chat's own line says "of subscription usage".
  - *A piece's test links what the piece needs* (docs/BEYOND-LEAVES-DESIGN.md "what a piece
    needs", as-built note). `harness plan` writes `needs` and `uses_variables` from the
    project map; every build of the judge links them; what the Rust may call is unchanged.
    Before any model is asked for a test program, `harness gen-driver` links the piece with
    an empty `main` and refuses in one sentence when that cannot link.
  - *A piece's Rust may name what its C names* (BEYOND-LEAVES-DESIGN, the design of that
    name and "As built, (4)"). Found by reading cmark's new plan: `blocks.c`, `inlines.c`
    and `latex.c` call the scanner through header macros the scan does not see. The plan
    names such functions (`uses_functions`); the source rule, the import check and the
    request read one answer (`deps::nameable`); a foreign `static` is allowed for exactly
    the names in `uses_variables`.
  - *The test-program side* ("As built, (3)"): the request names a variable of another
    piece; a "no test program" answer is bound to what the test linked (a try records
    `linked`), so an old answer is void once the plan links the piece with others; C that
    does not compile is refused before any model is asked.
  - *The pause at the usage limit* (RUN-THE-PLAN-DESIGN "As built, step (d)"): a reset at
    most 5 h 30 min away pauses the run, which goes on by itself one minute after it (by
    the wall clock too, so a sleeping computer does not wait twice); further away or
    unknown, the run ends with the words.
  - *Tried on a copy of the person's cmark project as it stood after their run:* `u-node`
    read "stays C"; after a new Plan (lines added to seven pieces, the four accepted pieces
    still green and fresh) it is a pending piece again, its empty test program links, its
    request carries `[LINKED VARIABLES]`, and the try records twelve linked pieces.
  - *Proved there through the hand-off, each answered by one Opus subagent from the request
    alone:* `u-node`'s test program went green on the first turn (926 lines, about five
    minutes), and then its Rust went green on the first turn and was verified (five of 19
    pieces in Rust on the copy). The Rust declares `extern "C" { pub static mut
    DEFAULT_MEM_ALLOCATOR: CmarkMem; }` and passes `&raw mut DEFAULT_MEM_ALLOCATOR` on, as
    the C passes its address. What the two found unclear in the new sections was fixed the
    same day (three sentences). What they found unclear in the older text, not changed
    (changing it changes every request): the structure rule ("`ffi.rs` holds only wrappers,
    `logic.rs` works over slices and owned values") does not say what a piece that is all
    pointer work on a linked tree may do, and a literal reader could answer "blocked"; the
    test program's contract does not warn against two state-changing calls in one
    `printf`'s arguments (C leaves their order open); nothing says what to pass for a
    `FILE *` parameter. Not proved on real code: `uses_functions` (the fixture test only).
  **The person's second real run (2026-12-09, 12:56 to 13:51 PST, the build of that
  morning): 37 minutes, $19.96, five pieces.** `u-node`, `u-iterator` and `u-html` were
  accepted with no key press (11 min/$5.90, 7 min/$3.47, 7 min/$3.32: a new chat per piece
  works, and the run started four minutes before the weekly reset and went on through it);
  `u-scanners` was not moved and the run went on, as designed; `u-utf8` went green and then
  the run STOPPED. What it showed, each read from the diary and the files, none guessed:
  1. *The stop.* Claude Code ran out of context in `u-utf8`'s chat while writing its closing
     words and compacted itself: it writes itself a `user` message beginning "This session
     is being continued from a previous conversation that ran out of context." The cockpit
     took it for a message it did not send and the run ended ("a message the cockpit did not
     send reached the chat"), with a green piece not accepted. Larger pieces will compact
     more often. **Built the same day (1772dfa):** the summary (and Claude Code's
     `compact_boundary` line) is the runtime's own, said in one pane line, permissions
     kept; a piece whose Rust the run made green is accepted whatever becomes of the chat
     afterwards; a truly foreign message is that piece's trouble, not the run's end (this
     revises "a foreign message ends the run": with a chat per piece its reach is one
     piece, and three in a row still ends the run). No recording of a real compaction
     exists: the order of its two lines and the summary's flags are not known, and the
     code takes either.
  2. *`u-scanners` (9,264 lines, re2c output).* Its test program killed 10 of 21 changed
     copies, twice, and the model then answered that none could do better. It was right: the
     survivors were `128` → `129` in each scanner's bitmap table, read as `yybm[c] & 64`, a
     bit nothing reads. **Fixed on main (3743e61):** an entry of an initializer list, in a
     function or at file scope, is one `table-element` mutant with every bit flipped. On a
     scratch copy the very test program the chat wrote kills 22 of 23 and is accepted.
     **`bench check --replay` run the same afternoon (14:55 to 15:44 PST, the person's
     cockpit open but idle):** all 100 cases score as recorded (hidden 16 of 17, public 70
     of 77, the same vectors); 197 tries reproduce, the same 2 expected divergences; no
     `table-element` mutant decided anything, so the flip changed no recorded result. Two
     things it did show, neither from that day's work. (i) The check ends "INCOMPARABLE":
     the recorded scores are from September's compiler and macOS (clang 2100.1.1.101,
     macOS 26.5.2) and this Mac now has clang 2100.4.1.1 and macOS 27.0.1. (ii) One
     recorded try no longer replays: case `017_signed_length_confusion_lib`, test-program
     try `d-1661921e6f10` (September: three test programs refused, then "no test program
     can pass", so the case scores unverified). Today its first test program is accepted.
     Cause, read from the numbers on a scratch copy: the zero the judge plants since
     2026-10-27 (`literal-zero`) adds one mutant per number, 13 sites become 20, the case
     leaves the small-number rule (it needed 8 of 9 with three changes no test can
     notice: writes past the end of a local array) and passes on the ratio, 10 of 15. No
     replay had been run since 2026-10-21, so this is the first one to see it.
     **Built the same day (5c12199):** the recorded "no test program" answer binds only
     under the rules it was given under (`DRIVER_RULES`, in the try's record) unless it was
     the model's first answer, so `u-scanners` is asked again (seen on a copy of the
     person's project: it reads pending) and lz4's `u-bench` (first answer) is not.
  3. *"⚠ needs attention" on pieces the run had just accepted.* After `u-html`'s Accept,
     `u-node` and `u-iterator` read "needs attention": their checks link `u-html` (through
     `needs`), so they are out of date; the harness's own line still counts them in Rust.
     With the link rule this now happens to many pieces at every Accept, and the run's end
     Re-check cures it (this run never reached its end). **Built the same day (7aca2e6):**
     a state of its own, `✓ done · re-check due` (`recheck` where the pane is narrow),
     counted as in Rust, and "a piece it is checked with changed" in place of "a piece it
     calls changed".
  4. *The chat told the person to press `a`* for a piece the run was accepting. Fixed in the
     run's message (43b375a).
  5. *Cost.* About $3.30 to $7.30 of subscription usage per piece on Fable; `u-utf8` (428
     lines of C, a 69 KB answer) took 16 minutes and $10.41 and filled the chat's context.
  **On main since that run's build:** the report of a run (step (c): a record beside the
  diary, the card "The last plan run", opening by itself at a run's own end; 3181fde), Plan
  saying in words when a piece's links changed (dd2a36a), the mutation fix.
  **The person's third real run (2026-12-10, started 09:15 PST, on main at 37c9029; 10
  pieces; `u-utf8` not accepted before it, so the run leaves it).** Being followed from the
  diary; written here as it happens, so a stop is clean.
  - *Two extra dialogs before "Run the plan?".* Space on the tool row asked "Re-check
    u-node with the judge?" and then the same for `u-iterator` (the two `re-check due`
    pieces), one dialog each, before it offered the run. Behind it a larger gap: the one
    Re-check of everything behind, and so a run's end Re-check, picked pieces by the
    features rule only and took nothing in a project without a features file (cmark has
    none). **Fixed on main during the run (faaaf5f, Opus):** one rule for "behind"
    (`status::needs_recheck`: the features rule, or accepted Rust whose check is out of
    date only because a piece it is checked with changed); `verify --behind`, the tool
    row's Re-check and the run's end use it, with or without features; a run that chose
    Accept re-checks at its end even if it accepted nothing itself; with a run on offer
    no Re-check step comes before it on the tool row (the menu keeps it). The person's
    live cockpit has the old build: at this run's end its accepted pieces will read
    `done · re-check due`; after pull and build one Re-check clears them.
  - *`u-scanners` moved.* Its test program (yesterday's answer, replayed at no cost)
    accepted by the fixed judge in 30 s; its Rust green on the first translation, 10 min,
    $6.55; accepted by the run.
  - *A real compaction survived (10:13 PST, `u-inlines-references`, piece 3).* Its Rust
    went green on the repair; 38 seconds later, while the chat wrote its closing words,
    Claude Code compacted (the same moment that ended the second run). The pane showed
    the one line "Claude Code says: this chat's memory was full — it goes on from its own
    summary of the conversation", the reply ended two seconds later, the run accepted the
    piece (23 min 14 s, $13.41) and started piece 4. Yesterday's fix holds on the real
    thing.
  - *`u-houdini_html_u` not moved, and the run went on* (the first real use of "going
    on"): 25 min, $13.71. The piece is the table of 2,125 HTML entities. The chat's first
    Rust came after 19 minutes and one "the reply hit the output limit"; it had packed the
    table into hex strings to fit and the copy was wrong (1,739 lines of the test differ,
    `&amp;` not found). Asked for the repair, the chat ended its reply after ten seconds
    without answering; its try waits unanswered. The chat's own closing words are not in
    the diary, so why it gave up is not known. **Built during the run (fc78917, Opus):**
    the diary keeps the chat's last words for a piece not moved (`the chat's last words on
    u-x: “…”`, at most 600 characters), and the two "the chat ended its reply" reasons
    quote them (` — it said: “…”`, at most 120), so the report says why in the chat's own
    words. Not in the person's live cockpit: this run's pieces will not have them.
  - *`u-blocks` not moved (10:45 PST, 31 min, $16.48), and the run went on.* Its Rust:
    the first answer elided ("rest of the", refused as incomplete), the second declared
    C's `fread` in `ffi.rs` (refused: only other pieces' functions may be declared), then
    the chat's memory filled, and the third answer was `<blocked>`:
    `cmark_parse_file(FILE *f, …)` reads the stream its caller passes with `fread`, and
    the rules gave Rust no way to read a C stream. The model was right; the gap is the
    harness's. The run's reason read "its Rust was not made (the command ended with exit
    10)": a bare exit code, which the design forbids. **Both fixed on main during the run (Opus builders, reviewed, gates
    green):** (1) 8677650: a blocked try's reason reads "the model answered that it
    cannot translate it — it said: “…”", the diary keeps the model's reason in full
    (`the model's reason for u-x: “…”`), the test-program reason gets the same quote, a
    recorded outcome wins over a bare exit code, and the piece's card shows "The model's
    reason". (2) eae748e: a unit whose C calls C's stream-reading functions (`fread`,
    `fgetc`, `getc`, `fgets`, `ungetc`, `feof`, `ferror`, `clearerr`) may declare them in
    `ffi.rs`; its prompt alone gets a `[STREAMS]` section (every other prompt is byte for
    byte what it was); no way to open a file or reach standard input comes with it. The
    question changed, so the next run asks `u-blocks` anew.
    **A blind spot this leaves, to close next (a judge change, `DRIVER_RULES` 3):** a test
    program cannot make a stream. The accepted test program of `u-blocks` calls
    `cmark_parse_file(stdout, …)` ("the only stream this program holds is its own
    output"), so the reading loop is never run by the judge, and cmark has no features to
    catch it either. Give the test program of a unit that reads a handed stream
    `fmemopen` and `fclose` (memory only, nothing for the sandbox to refuse) with a
    paragraph saying so; a test program accepted before then must be made again for the
    piece to count as checked there.
  - **The run reached its own end (11:40 PST): "The plan run is done in 2 h 23 min,
    $81.77: 8 pieces are in Rust and accepted; 2 were not moved (u-houdini_html_u,
    u-blocks) — each card says why."** The first real run to end by itself. Accepted:
    `u-scanners`, `u-inlines-references`, `u-cmark`, `u-render`, `u-commonmark`,
    `u-latex`, `u-man`, `u-xml` ($2.38 to $13.41 each, 3 to 23 minutes). cmark stands at
    15 of the 18 pieces that can move, with `u-utf8` green and waiting for the person's
    Accept. The live cockpit's end made no Re-check (the old rule); on a scratch copy of
    the finished project, today's main re-checked the four pieces due (`u-node`,
    `u-iterator`, `u-html`, `u-inlines-references`) with one `verify --behind` in 28
    seconds, all green, no features file. Not yet seen from a real run: the report card
    itself (asked the person for a screenshot), the pause at the usage limit.
  - *After the run (12:07 PST), still on the morning's build:* the person re-checked
    `u-node` by hand, and for the nine seconds it ran its three partners read "⚠ needs
    attention" (their screenshot). Cause: a piece due a re-check stays calm only while
    its partners are due a re-check too, and a partner being re-checked was neither.
    **Fixed on main the same hour (mine, a few lines in `files.rs`, `partner_is_calm`):**
    a partner a harness command is at work on counts as calm.
  - *Usage (10:50 PST):* weekly all models 15 %, Fable 26 %, one day after the reset
    (2 % and 3 %): the person's runs put the chat on Fable. At this pace Fable's week is
    gone in about four days. Said to the person with the figure; the open question (the
    "Run the plan?" dialog naming the chat's model and offering Opus) is theirs.
  - **The design question this run puts first: data tables should not go through the
    model.** `u-houdini_html_u` is the case: a piece that is mostly constant tables, which
    a model copies slowly, dearly and here wrongly, and a program copies exactly.
    (`u-utf8`, 69 KB answer and $10.41, is a different case: its bulk is a generated
    `switch` of 1,400 cases, code and not a table.)
    **Proved the same morning on a scratch copy of the person's project, before any
    design:** a 60-line script found the piece's two arrays of plain integers
    (`cmark_entities[2125]` of `uint32_t`, `cmark_entity_text[20220]` of `unsigned char`),
    wrote them as Rust `static` arrays value for value, replaced their bodies in the
    migrate request by a comment and added a paragraph naming the Rust tables. The
    request went from 182 KB to 34 KB. Opus (plain subagent, the hand-off) wrote the
    logic alone, 5.2 KB, in under a minute; the tables were appended to its
    `src/logic.rs`; the judge passed it on the first translation in 7 seconds, all eight
    checks, on the very test program the chat had made (the chat's own Rust differed on
    1,739 of its lines). Against 25 minutes, $13.71 and no result in the run.
    **To design (high effort), then build:** (i) where the tables live: a file of the
    harness's own in the piece's crate (`src/tables.rs`, like the `Cargo.toml` and
    `lib.rs` it already owns) rather than appended to the model's file, so a try stays
    "exactly `logic.rs` and `ffi.rs`"; (ii) which initializers are carried: arrays of
    integer literals above a size first (found with the scanner's syntax tree, which
    already knows a table entry: `mutate.rs`), then strings and arrays of structs, each
    only when the conversion is exact; (iii) what the model is shown (the declaration,
    the count, perhaps the first rows) and under which Rust names; (iv) whether the
    test-program request hides them too (the chat read the same 190 KB there); (v) the
    record: a try must say which tables the harness supplied, and a replay must rebuild
    them the same; (vi) a hand edit and Accept's checks with a third file in the crate.

  - **The order from here, proposed to the person 2026-12-10 (their question: "what is
    next, how do we get this thing to perfection and something that is actually usable by
    others?"); not yet agreed.** Where the 2026-12-04 order stands: step 1 (a second
    program of another kind) and step 2 ("Run the plan") are done but for cmark's last two
    pieces. What was said: (1) finish cmark: test programs that can make a stream (an Opus
    builder at work from 0fec388, brief: one rule in harness-core for "reads a handed
    stream"; with it and no file grant the test program may call `fmemopen`, `fclose`,
    `ftell` and the eight reading functions and MUST call `fmemopen`; a `[DRIVER STREAMS]`
    section for those units only; a toolchain entry so older validations of those units
    read out of date; `DRIVER_RULES` 3), then tables carried by the harness, then both
    proved on a scratch copy through the Opus hand-off before the person runs the last two
    pieces; (2) a run says its model and its likely cost before it starts and offers a
    cheaper model (the third run: $81.77 for ten pieces on Fable, the Fable week from 26 %
    to 33 %); (3) a third program started cold, the whole journey in as few keys as it
    takes today, every wall counted: the number of harness fixes a new program needs is
    the measure, and it has to reach zero; (4) what the person is handed: the whole
    program checked on real inputs without hand-editing (cmark has no features, so no
    run of the finished `cmark` on Markdown is compared), the count of what the compiler
    cannot check on the card and in the report (`u-node`: about 1 600 lines of Rust with
    some 90 `unsafe` mentions, a rough search), and a folder that builds with plain
    `cargo build`; (5) other people: install without building from source, a check-up
    command, Linux with the sandbox, the first-hour page redone, a real stranger;
    (6) throughout and last: Rust that reads like Rust, under the same judge. Steps after
    (3) are re-ordered by what (3) shows.
  - **Test programs that make a stream: built and on main 2026-12-10 (4d51d48, 578c57e;
    an Opus builder, reviewed, gates green: core 334, llm 294, oracle 566, cli 153, mcp
    96, tui 746).** As the brief above; as built: `grants::driver_grant` gives `Plain`,
    `Files` or `Streams` (the file grant wins); the validation's last toolchain entry
    `driver streams: made in memory`; `state status` adds
    `test-program=out-of-date(made before test programs could make streams)`; the cockpit
    shows "test program out of date" and "Make the test program again — ask in chat" (old
    words; also now for a piece with earlier Rust tries, which was sent to Migrate
    before). On a scratch copy of the person's cmark only `u-blocks` is marked.
    **Known and left:** an accepted stream piece with an old test program reads "done"
    until its next re-check refuses it (none on cmark or lz4 as far as checked: cmark
    yes, lz4 not checked); `fmemopen` under a strict C99 build on Linux; a unit that
    reads `stdin` with no file grant would be told its test program makes no stream.
  - **A false-alarm rule narrowed, on main 2026-12-10 (045edba; mine, `emission.rs`
    `lint_files`; gates green: llm 296, cli 153, mcp 96, tui 746).** All 11 answers
    refused on form in the person's cmark were refused for holding `&amp;`/`&lt;`/`&gt;`
    or the words "unchanged"/"rest of the", and all 11 were false alarms (8 in the third
    run). An entity now counts only in a file with no `<`, `>`, `&` of its own left; the
    phrases only in a comment line that also holds an ellipsis. The frozen system prompts
    still state the old, wider rule (left: changing them re-keys every recorded answer).
    **For the quiet-machine bookkeeping, beside case 017:** the bench case
    `Public-Tests/B01_organic/colourblind_lib` recorded a refusal ("unchanged" in a
    comment) that now passes, so its replay will differ from its record.
  - **The proof on a scratch copy (`$S/w11/cmark-map`), in progress 2026-12-10 14:10
    PST:** `u-blocks`'s new test program asked through the Opus hand-off. Its first
    answer (1 401 lines, 15 in-memory streams into `cmark_parse_file`) was refused for
    `&amp;` (the fix above), then replayed from the store and reached the judge: every
    check but mutation passed (12 of 20 killed, none in
    `cmark_parser_new_with_mem_into_root`). **The repair turn went GREEN (14:11 PST, two
    turns, the judge's run 77 s):** 1 574 lines, all seven checks, 138 127 bytes of
    output identical over three runs and two optimisation levels, sanitizers clean,
    mutation 13 of 20, the record ends with `driver streams: made in memory`; the test
    program calls `fmemopen` and never hands the piece `stdout`. **Its Rust went GREEN ON THE FIRST TRANSLATION (14:37 PST):**
    1 840 + 261 lines from an Opus subagent answering the 92 KB question; all eight
    checks (138 127 bytes of the test program's output identical, the whole program
    identical on three samples, sanitizers clean), the judge's run 16 s; the scratch
    copy stands at 16 of 19. The answer was first refused for a lint attribute on an
    allowed variable of the foreign block (a7640a6: `#[allow(…)]` with lint names only is
    read past; `#[link_name]` still refuses), then replayed from the store. So `u-blocks`
    is expected to move on the person's project with today's main. lz4 checked too: no
    piece marked.
  - **Where cmark's model turns went (counted 2026-12-10 from every stored question of
    the project; 66 turns in all, 35 of them green).** 21 turns were answers a harness
    rule turned down before or instead of the judge: 11 on form (`&amp;` and the words;
    all false alarms; fixed, above); 6 test programs refused by the shape check for
    calling functions of OTHER pieces to build their inputs (`cmark_node_new`,
    `cmark_node_append_child`, `cmark_strbuf_init`, …: `u-commonmark`, `u-latex`,
    `u-man`, `u-houdini_href_e`, `u-houdini_html_u`, `u-utf8`), after which the model
    builds trees and buffers by poking at struct fields and frees them by hand; 2 for a
    variable another piece defines (fixed 2026-12-09); 2 on `u-blocks`'s Rust (`fread`:
    fixed; a lint attribute before an allowed item of the foreign block: fixed, below).
    **A design question this raises, for high effort, not built:** may a test program
    call the functions of the pieces its piece is already linked with, to build its
    inputs? Both builds under comparison hold the same other pieces, so a difference in
    output still comes from the piece under test, and the mutation step still plants
    its bugs in that piece alone. It would have saved six turns here and makes the test
    programs of renderers and writers far simpler (parse a document, render it).
  **Next, in order:** (0) DONE by the person 2026-12-11 (their screenshot, 13:50 PST): on
  today's build, `u-utf8` accepted, "Re-check 10 pieces — GREEN (59 s)" (the one-step
  Re-check, first time on their own project), cmark at 16 of 18. Left: `u-blocks` ("Rust
  tried"; they were told they can do it from its row or by a run, which takes only it: a
  run leaves a piece with an unfinished try alone, `before_rust()` does not hold for
  `Waiting`) and `u-houdini_html_u` (its unanswered try stays until tables are built:
  dropped earlier, a run would take the piece and spend about $14 failing again).
  *Fixed from that screenshot:* the card of a piece whose try an earlier chat left told
  the person to write `…/traces/chat/<key>.response.json` and "run the same migrate
  command again"; it now reads "Next: Drop the try an earlier chat left unfinished, then
  ask again — press Space" and Space opens the Drop dialog (`LEFT_BY_A_CHAT_NEXT`,
  `next.rs`; the command line's own try keeps its file and command). The run's reason
  ends "(its card offers to drop it and ask again)". *Left, for a builder after the
  tables:* the row, the title and the hint line still say "waiting for your answer" of
  such a try; and the better step is one, not two: the chat's same ask resumes a
  chat-asked try (`waits_on_chat_tries`, `asks.rs`), so the Next step could be "ask the
  chat to finish it" and a run could take such a piece (with a guard, or it re-spends on
  a piece that cannot be answered). *The effort question is moot:* the session's effort
  read "xhigh" (`get_session`), so the tables design started without asking again.
  *Tables: DONE and proved (2026-12-11, a857865d).* Design, as-built note and proof are
  DECISIONS 2026-12-11: on the scratch copy `$S/w11/cmark-map` `u-houdini_html_u` went
  green on the first translation through the Opus hand-off (request 40 KB from 182 KB,
  answer 4.6 KB, all eight checks; the copied tables compared with the C by a second
  reading: identical). The scratch copy now has both of cmark's last pieces green.
  **The person's steps (given 2026-12-11, 15:05 PST):** quit, pull, build, start; select
  `u-houdini_html_u`, Space, "Drop it"; then the run from the tool row, which takes
  `u-houdini_html_u` and `u-blocks`; at its end the Re-check if offered. Expect 18 of 18.
  Read the diary and what they send: this is the first time today's four changes (streams
  in test programs, the narrower format rule, the lint attribute, the tables) meet their
  real chat. *If `u-blocks` fails in their chat where the hand-off passed,* read the
  refusal's reason in `*/traces/chat/*.request.json` `[EVIDENCE]` first.
  *Next for tables, when another program asks for it:* the include-guarded header.
  *2026-12-13, 14:52 PST: the person pulled, built, dropped the old try (Space, "Drop
  it") and sent "Migrate u-houdini_html_u" to their chat (Fable), piece by piece, not the
  run.* A watcher on the diary is running. Seen on their screen and to fix: the card still
  shows the last run's reason with "its try is unfinished (open the piece to answer it or
  drop the try)" after the try was dropped (the stored report's words; strip that middle
  part when the piece has no waiting try); and one second after the drop a second "Drop
  …?" dialog opened and was answered "Keep it" (Space pressed again before the project
  was re-read: the Drop item was still on offer).
  *The result on the person's own project, 14:58 PST:* `u-houdini_html_u` GREEN in their
  chat (Fable) on the first translation, 8 of 8 checks; 55 seconds from their "Run" to
  green, the reply $1.03 (the third run: 24 min 58 s, $13.71, nothing). It waits for
  their Accept; then `u-blocks`. *Fixed and on main:* the card's last-run reason leaves
  out "its try is unfinished (…)" once the piece has no unfinished try
  (`without_unfinished_try`, `plan_run.rs`; the stored report keeps its words). *Still to
  fix:* the second "Drop …?" dialog a second after the drop.
  **Task A DONE and proved (2026-12-13, 16:10 PST, b8b8f370):** `harness inputs check`
  is on main, all checks passing; on `$S/w11/cmark-map` 831 runs agree (DECISIONS
  2026-12-13). **Task B DONE (c2ceff0d, 17:10 PST): the cockpit's Inputs row**, all checks
  passing, seen on the real screen through the headless driver on `$S/w11/cmark-map`
  ("Inputs — all agree", card "21,606 runs (831 inputs, 26 ways)", the dialog). As
  built, beyond the brief: a state "Inputs — skipped" when no run could be compared;
  the tool row's step for the check ranks after every piece and speed step and before
  "Write your workloads file"; a difference's ending is drawn in the failing colour
  and worded "a result, not a failure" (no other act's red has that colour yet); the
  help map has no line for the row (it would not fit one screen). **Small follow-ups,
  not started:** the card saying when the check ran only one way because there is no
  features file, with "Propose features — ask in chat" as the step; an estimate of the
  time left from the first runs; turning the whole-program check on from the cockpit
  (the card tells the person to add two lines to a file by hand). *The brief as
  handed over (from f2c16dc1): the cockpit row*
  directly after Speed, label at most 19 columns ("Inputs — not run / not yet / all
  agree / differ / run again"), card headed "Real inputs", act "Check on real inputs"
  with its dialog and progress in the status line, the tool row's Next step once every
  movable piece is in Rust, the `?` text, all drawn at 80 columns. When it reports:
  read the drawn screens in its report and the diff, gates here, cherry-pick, push.
  *Seen on the proof:* cmark has no features file, so the product ran ONE way
  (`cmark FILE`, HTML only) where the hand-run script ran 25 (five output formats, five
  option sets): the ways come from the features file, so a project without one is
  checked thinly. A features file with those 25 ways was written on the scratch copy
  and the check re-run: 21,606 runs (831 inputs, 26 ways), all agreeing, 11 minutes on
  a busy machine. A planted one-byte bug in `u-houdini_html_e` was found (30 of 1,560
  runs differ) and the piece named, of 18, in a minute (both in DECISIONS 2026-12-13;
  the scratch copy keeps the features file, the piece and the report were put back).
  **THE FINISH LINE PROVED BY HAND (2026-12-13, 16:30 PST; DECISIONS same day):** on
  the scratchpad (`$S/w15/end/`: `pieces/` = the 18 crates copied from
  `$S/w11/cmark-map`, `cmark/` = one crate depending on them with `main.c` hand-written
  as `main.rs`) `cargo build --release` alone gives a 576 KB `cmark`, no C compiler,
  identical to the all-C program on 17,775 runs and on the usage and error paths. So
  the end-state design (open since 2026-10-21) is now a small design: the pieces need
  no change; `main` is a translation judged by the real-inputs check; the person is
  handed a cargo workspace. **This goes ahead of the third program in the order** (it
  needs no download and is what the person most lacks). **Design written (DECISIONS
  2026-12-13, "The program's start in Rust"): `main` stays a C-shaped function in a
  program crate (proved by a second spike, `$S/w15/end/cmark2`), judged by the whole
  program.** Three tasks. **P1 the judge and the program crate: DONE and proved
  (b4d83ad0): `harness verify u-main` GREEN on `$S/w11/cmark-map` in 176 s** (3
  samples, 25 scenarios, 5,200 real-input runs) with the hand-written files
  (`$S/w15/end/cmark3/src/{logic.rs,ffi.rs}`, copied into the scratch copy's
  `units/u-main/u_main_rs/src/`; the plan before that edit is
  `$S/w15/plan.before-main.toml`). **P2 migrate and promote for it: AT AN OPUS BUILDER
  (from b4d83ad0, 17:45 PST; harness-llm, cli, mcp; not the cockpit).** When it
  reports: review the `[PROGRAM]` section's text and the diff, gates here (start test
  runs in the foreground: a run started with `&` makes five interrupt tests fail),
  cherry-pick, push; then prove on the scratch copy: put `plan.before-main.toml` back
  and remove `units/u-main/u_main_rs`, run `harness migrate u-main --tool t-src-main
  --target … --provider external --model claude-opus-5-5 --promote`, answer the
  request with an Opus subagent, expect green and 19 of 19. *Also proved after P1:*
  the full real-inputs check with the cargo-built program as the program as it stands:
  21,606 runs agree, 19 pieces in the report; `harness state status` ends "19 of 19
  pieces in Rust, its crate in … — it builds with cargo alone". **P3b the folder the
  person is handed: AT AN OPUS BUILDER (from e02e8677, 18:00 PST): `harness export
  --to <dir> [--name <program>]`**: a cargo workspace (`<name>/`, `pieces/<crate>/`,
  README, the project's licence files, a marker listing what it wrote), assembled and
  built in the ledger's build folder and compared with the C on the three samples
  before anything is copied out; refuses a folder inside the project, a non-empty
  folder that is not a previous export, a piece that is behind, and a missing name
  when the file is `main.c` (the binary is named after the file today). When it
  reports: review, gates, cherry-pick (P2 touches harness-cli too: expect a small
  merge), push; prove on the scratch copy with `--to $S/w17/cmark-rust --name cmark`,
  then `cargo build --release` there and the 17,775-run script against the C.
  **P2 DONE AND PROVED (97f1e120): the model writes `main`.** `harness migrate` and
  `harness promote` for the piece holding `main`: a `[PROGRAM]` section in place of the
  test program's, no `sys.rs`, its own deny scan, the plan entries written by migrate,
  a digest that leaves out the harness's two files, gen-driver refused on it. *Proof on
  `$S/w11/cmark-map` (20:00 PST):* the scratch features file got six wrong-use
  scenarios (help, version, a missing file, a bad format, a bad width, an unknown
  option; 31 in all), all 18 pieces re-checked green on them (319 s), then `harness
  migrate u-main --provider external --model claude-opus-5-5 --promote`: one request
  (39 KB), answered by an Opus subagent from the request alone (12 KB, two files),
  **green on the first turn, promoted and verified in 331 s**; no hand-written file.
  **P3b DONE AND PROVED (4ef7e894): `harness export --to <dir> --name <program>`.**
  *Proof:* `--to $S/w17/cmark-rust --name cmark` wrote the workspace (README, COPYING,
  `cmark/`, 18 `pieces/`, the marker) in 3 s; `cargo build --release` there from
  nothing: 19 crates, about a second, one binary linking only the system library;
  identical to the all-C program on 17,775 runs and on eight wrong-use command lines.
  Then the full real-inputs check with the finished program (21,606 runs agree, 11
  min) and a second export into the same folder: the README's line now reads "21,606
  runs (831 inputs, 26 ways): the Rust program and the C program agree on every one".
  *Seen on the proof:* a person building the folder sees one compiler warning (an
  unneeded `unsafe` block in a model-written piece): harmless, but a handed folder
  should build quietly (to settle with "the Rust reads like Rust"). The program's real
  name is not known to the map (`harness.toml` says `name = "main"`): the export asks
  for `--name`; the map should learn the name from the build system one day.
  **THE JUDGE'S TIMESTAMP WEAKNESS: FIXED AND PROVED (3b315776, 2026-12-14).** A stamp
  of the harness's own in each target folder (`.ruharness-built`: the digest of every
  crate built there); a different or missing stamp makes cargo rebuild that crate
  (`cargo clean -p`), at the one place cargo is run (`fresh_build::cargo_build`, used by
  `build_staticlib` and `build_program`). *Proof on the scratch copy, the very case:* one
  byte of `u-houdini_html_e` changed with its old date kept: RED on its test program
  and on a sample; the right bytes put back with the old date: GREEN. The first build
  after the change rebuilds each crate once. *Checked, nothing left:* a hand edit
  (`harness override`) goes through the same judge as a model's answer, its scan for
  `#[path]`, `include!` and the like included (`record_human_attempt`; the test in
  `harness-cli/tests/steer_override.rs` sees a hand edit refused by that scan), so no
  bytes outside the crate's own files can enter a piece.
  **P3a-1 THE COCKPIT, THE LAST PIECE MOVES: ON MAIN (38ad5eb4, 2026-12-14).** (A) while
  another piece is still C: "moves last (the program's start)", the card names what is
  in the way, Migrate greyed with the reason; (B) every other piece accepted: "ready —
  the last piece", no test-program step, the same Migrate as any piece; (C) accepted:
  "Done — every piece is in Rust; the program builds with cargo alone". My change on
  top: ONE plan run goes all the way (the run takes the start after the pieces it moves,
  when every piece still C is in its queue; when its turn comes while a piece was not
  moved it is passed over with a plain line, never counted as a failure). *Seen on the
  scratch project with the headless driver:* B and C draw right on a real project
  (`✓18/19`, "Step 7 of 8: Rust", the card; then `✓19/19`, "All 8 steps done").
  **A BUG THAT ONLY THE REAL PROJECT SHOWED, FIXED (this commit):** once the start is
  accepted the Inputs row said "run again" for ever: the report lists 19 pieces (the
  start included) and the cockpit compared it with the 18 a mixed build links. The row
  now uses the command's own list (`inputs_check::pieces_now`); a test builds a finished
  fixture and fails without the fix.
  **THE EXPORT REMEMBERS (651cd4f2, e818c7e1, 2026-12-14):** a successful export leaves
  `<ledger>/export.json` (folder, name, date, each crate's digest); `harness export`
  with no `--to` reuses folder and name while that folder still holds its marker (my
  addition: a record whose folder is gone, or that came from another computer with the
  project, never decides where files are written: it refuses and says what to type);
  `state status` ends with "the Rust program: written to … on …" / "changed since: …" /
  "that folder is no longer there". Core functions for the cockpit:
  `export::{load_record, record_state, ExportState, proposed_folder, proposed_name,
  name_problem}`. Proved on the scratch copy (all four cases).
  **P3a-2 WRITING THE FOLDER FROM THE COCKPIT: ON MAIN AND TRIED ON THE REAL SCRATCH
  PROJECT (640a669d, bfb0ddba, 496c7b0e, 2026-12-14).** A row after Inputs ("Program —
  not yet / to write / written / changed"), its card (where it would go or went, how to
  build it there, which pieces changed since), one act "Write the Rust program to a
  folder" whose dialog shows the folder and the name (the last write's while that
  folder still holds the program, else the proposals) with buttons Write it `y`, Change
  folder `f`, Change name `r` (a one-line typed field; `n` is Cancel in every dialog),
  the tool's Next step after the real-inputs step, the finished line ending "; written
  to ~/…". My two changes on top: the act's ending words say the outcome first with no
  "; " ("written to ~/x", "not written: it differs from the C on a sample", "not
  written: it does not build with cargo"), because the status line's cut keeps the
  clause after the last "; " and the outcome was the part cut at 80 columns; and the
  dialog says "The files written there last time are replaced." (no "export" on
  screen). *Tried headless on `$S/w11/cmark-map`:* the row read "written", the dialog
  showed the recorded folder and name, `y` wrote it in 7 s, the status line and the
  card followed, `export.json` got the new date. *Left:* the Details pane shows the
  command's own records of unknown kinds as raw lines (`[export] {…}` with its 80 file
  names), as it does for other commands: worth a plain line instead one day.
  **`harness doctor`, THE CHECK-UP: ON MAIN (b8b61d08, 4a28f6f3, 2026-12-14).** No
  project needed. Through the harness's own runner, inside the safety box when there is
  one: the C compiler, its memory checks (the judge's flags), Rust under the pinned
  toolchain, C and Rust together (a Rust static library built as the judge builds a
  piece, linked into a C program, run), `nm`; said without failing: the safety box, the
  chat's program, the other two programs. `ok` / `MISSING` / `note` lines, a last line,
  exit 0 or 1, `--json` events `doctor-check` and `doctor`. Real run here: nine lines,
  2.8 s, nothing left behind; with no `cc` on PATH: MISSING with `xcode-select
  --install`, the dependent checks "not checked", exit 1. It works in a fresh private
  folder under the system's temporary folder (every sandbox profile forbids writing
  under the harness's work folder). *Known limit:* "the same build" is told by file
  dates (a program older than this `harness` gets a note to install it again), because
  every crate says 0.1.0 and the cockpit has no `--version`; a false note when only
  `harness` was rebuilt. A real build identity in the three programs is a later task.
  Not run on Linux here (the tests are written to pass there; CI will say).
  **ONE PLAN RUN GOES TO THE END: ON MAIN (2c629bf6, 7b0c5901; built by an Opus
  builder, reviewed, gates green).** A run with `y` that accepted a piece itself and
  finds the program finished after its last green re-check goes on: "Check on real
  inputs" (skipped when its report is up to date and agreeing), then "Write the Rust
  program" to the folder and name its opening dialog named. That dialog sentence is
  the consent: the code checks the sentence was really in the confirmed dialog, and
  the write's command must carry exactly that folder and name, else nothing is
  written. Differing inputs, a red or refused write, no name: the run ends saying so.
  `l` never does either; Esc stops after the step in hand. As built, different from
  the plan: the outcome sentences sit at the head of the run's card (the card opens
  by itself at the end; `plan-run.json` gained an optional `ended.end` list), because
  the end line at 80 columns is cut after "1 piece is in Rust and accepted…" (its
  wording was out of the builder's scope: STILL TO DO, make the end line lead with
  the outcome). A run cut short during the two steps comes back as an unfinished run
  and does not start them again. NOT YET SEEN ON A REAL RUN: the tests fake the chat;
  the person's own `~/cmark-map` (`u-main` pending) is the first real one: after a
  pull and a reinstall of the three programs, one plan run there should end with the
  written folder.
  **THE SCAN FINDS A START WRITTEN WITH A MACRO, AND SAYS SO WHEN IT MISSES ONE: ON
  MAIN (4a3bd18a, 701f7326).** `int CJSON_CDECL main(void)` made tree-sitter read
  `int CJSON_CDECL` as a declaration lacking its semicolon and `main (void) {…}` as a
  definition typed `main`; `split_head` in `crates/harness-scan/src/lib.rs` now joins
  the two (only when the declaration ends in a MISSING semicolon, holds only
  specifiers and one plain name, and the definition starts with a bare type name).
  On cJSON's three files the scan and the compiler now agree name for name (1, 79 and
  14 functions). The safety net: `scan:` says which functions the compiler made that
  the scan did not find (per file, from the map's record of each object), and `plan:`
  and `status:` say "no piece holds the program's start: …" for a program whose
  `main` the scan did not read (events `scan-missed`, `no-program-start`). A build
  that renames with one prefix (lz4's xxhash) is not reported. Left: a macro that
  expands to whole functions is now reported on every scan (true, and maybe loud); a
  hand-made `t-` tool over a folder with no `main` at all now gets the plan warning.
  **ACCEPT SETTLES HOW THE PROGRAM IS RUN, BY TRYING IT: ON MAIN (33297c82,
  273fb91a; every gate green).**
  `project accept` builds the all-C program in the safety box and runs it on the
  check's three samples: when every run ends well and one prints, it writes `args =
  []` and says so with the evidence; else the check stays off and the line quotes
  what the program said and gives the `--run-with=…` line to type (repeating the
  person's `--keep`). `--run-with` writes the section whatever the trial shows, with
  a warning when it shows nothing. A hand-written section is kept and nothing is
  tried. Event `whole-program-trial`. Changing the flags does NOT make a verdict out
  of date (the verdict does not record them): accept names the pieces already in
  Rust with the verify line to type. OPEN DECISION, mine: whether the flags should
  enter what makes a verdict stale (it would stale every existing tool's verdicts
  once). Still telling the person to edit the file by hand, to fix with the cockpit
  part: verify's `[SKIP] whole-program … (add [oracle.whole_program] …)`, the inputs
  check's refusal, harness-core's program-start refusal, the cockpit's "its card says
  how". The testing guide's Part 12 was rewritten around it (Step 12.14, 12.34): the
  builder did not see the cockpit screen of 12.34, the wording is from the code.
  **THE COLD RUN ON cJSON, STARTED 2026-12-14 (the person said yes: "yes go ahead and
  clone cJSON and go at it. Make it the best program").** The clone, untouched:
  `~/code/ruharness-test-downloads/cJSON` (commit 6d9f244, MIT). The working copy a
  stranger would have: `~/code/ruharness-test-downloads/cjson-map` (no `.git`); the
  three programs used, copied from the build of 496c7b0e (so WITHOUT the scanner fix
  and the accept trial: rebuild them from main before the next scan):
  `~/code/ruharness-test-downloads/ruharness-bin/`; every command there runs with
  `RUHARNESS_ADOPTED=~/code/ruharness-test-downloads/cjson-adopted.toml` so the
  person's own trust file is not touched. Rule for hand-offs in this run: the Opus
  agent answers from the request's content alone (no other file, nothing compiled),
  as a model behind an API would. *Done so far:* check-up ok; map (27 programs, 7
  libraries, 14 s); the build stated with no flags; `project accept t-test` (test.c +
  cJSON.c); the whole-program lines added by hand (`args = []`); scan; plan: ONE
  piece, `u-cJSON` (cJSON.c: 3,206 lines, 80.7 KB, 79 external functions); THE TEST
  PROGRAM IS ACCEPTED, green on the second answer (44 KB of C, 17 of 18 planted
  mistakes caught). Its first answer built and then ran past 120 s: it compared a
  1,000-deep object with `cJSON_Compare`, which checks every member from both sides
  and so doubles its work at each level; the repair found that by reading, in three
  minutes. THE RUN REACHED THE END ON 2026-12-14, FOUR ANSWERS IN ALL (test program
  twice, the library's Rust once, the start once; each written by an Opus agent from
  the request alone, nothing compiled). `u-cJSON`: GREEN ON THE FIRST ANSWER (103 KB:
  `logic.rs` 84.7 KB, `ffi.rs` 18.4 KB, written by the agent in five parts; 79
  exported names match, the test program's 111,633 bytes identical, the whole program
  identical on three samples, memory checks clean). After the scanner fix `plan` added
  `u-test` ("holds main — moves last"); its Rust (9.9 KB) was green on the first
  answer too; status: "2 of 2 pieces in Rust … it builds with cargo alone"; the
  real-inputs check: 229 runs agree; `harness export --to
  ~/code/ruharness-test-downloads/cjson-rust --name cjson-demo` wrote the folder
  (the name `test`, from test.c, is one cargo keeps: refused with "give the name with
  --name"); `cargo build --release` there: exit 0, one warning; its output and the
  output of the C built from the untouched clone are the same 873 bytes. KEEP IN
  MIND WHAT THIS DOES NOT SHOW: (1) the program takes no input, so the three samples
  and the 229 "real inputs" are one run repeated; the library's evidence is its test
  program (17 of 18 planted mistakes caught); (2) the accepted Rust NEVER GIVES MEMORY
  BACK (`Box::leak` for every node and buffer, a free list for reuse) and KEEPS ITS
  STATE PER THREAD (`thread_local!`), where the C frees and its state is one per
  process; the model said so itself: cJSON hands its structs to callers, safe Rust
  cannot walk raw pointers, and the rule "no `unsafe` outside the thin shim" left it
  no other way. The judge cannot see either (one thread, no leak check on a Mac). The
  person's cmark has none of this (checked: no `Box::leak`, no `thread_local!` in any
  of its 18 pieces). (3) Nothing went through the cockpit or the chat.
  *What a stranger would have hit, in order (each is work to do):*
  1. FIXED, ON MAIN (15e3e3da, b073a5eb): the map printed 290 lines, most about a
     test framework the project carries in `tests/unity/`. Now 32 lines: likely
     programs first, tests, examples and benchmarks folded to one line each;
     `harness project map --all` prints everything.
  2. FIXED, ON MAIN (same commits): the cockpit's project view listed 47 programs
     flat. Now `t-test` first, then `▸ Tests (n)` and the other groups, folded.
     Still small: the short map's closing line names test-only headers, and "tests:
     46 programs" beside "programs: 27" reads as a contradiction.
  3. The build step opens `vi` on a file, although this project needs no flags at
     all (every wanted program links under the guess). Wanted: when the guess
     already links, one key confirms "no flags", and the map runs again by itself.
  4. FIXED (above): the scan missed `int CJSON_CDECL main(void)`.
  5. FIXED, ON MAIN (above): the whole-program lines by hand. The cockpit's part
     (a dialog, see builder B below) is not built.
  6. FIXED, ON MAIN (5ddb083b; with 024900b2, 71b7b24e, 25e0f951): a run that goes past its
     time said only "timed out after 120s". Now: `timed out after 120s; 80412 bytes
     of its output had arrived by then, ending: "<last lines>" (a program holds some
     output back, so it had got at least that far)`. Re-checking a recorded try
     compares a time-out's evidence without those words (they depend on the
     machine's speed), so an older try still re-checks cleanly.
  7. Running the command again after a hand-off checks every earlier answer again:
     the first answer's 120 s time-out was waited out a second time. Wanted: a
     turn's result remembered by its reply, so a re-run goes straight to the turn
     that waits.
  8. THE BIG ONE: A REPLY TOO LONG FOR ONE ANSWER. Measured on the person's cmark
     (written by the chat): the Rust is 1.4 to 1.7 times the C in bytes for the big
     pieces (blocks 43 KB of C to 72 KB of Rust; inlines+references to 78 KB, the
     largest single answer so far). cJSON.c at 80.7 KB means a reply of roughly 110
     to 140 KB, 35 to 40 thousand tokens. Three separate limits meet it:
     (a) in the chat the whole reply was ONE `harness_answer` call, and a chat
     model's single response is capped far below that: FIXED, ON MAIN (3b8b254f,
     3b125da6): the reply may come in parts (`more: true`, `part` from 1; held in
     memory only, joined exactly, the last call files it; `part: 1` starts over; a
     part out of step is said plainly and is not the piece's trouble in a plan run).
     NOT YET SEEN WITH A REAL CHAT: the person's next long piece is the first.
     (b) with a provider behind an API the reply is cut at `[llm] max_tokens`
     (16,384 in the settings accept writes) and the try ends "truncated" after the
     money is spent, with no word before. DESIGN, NOT BUILT: ask for the rest. In
     the provider layer (so the turn loop, the record and verify still see one
     request and one whole reply): a part is cut when it stops at the cap (or its
     token count is within the margin of it) and does not end with the end marker;
     the next request is the same prompt plus the reply so far, cut back to its
     last whole line, and "go on from the next line, repeat nothing, no new fence";
     join; at most `max_parts` (8); the recorded reply notes its parts so the
     near-cap rule reads the last part only; a hand-off file may say `"stop_reason":
     "max_tokens"` and gets asked for the rest the same way. And say before the
     run, from the C's size, when a piece will need more than one answer.
     (c) every repair turn sends the whole of both files again (for cJSON, 35
     thousand tokens to change one line). Later: a repair may answer with edits to
     the current files. Watch what the cJSON repairs cost first.
  9. cJSON is a library, and the tool's finish line is a program. The run uses the
     small program `t-test` (test.c + cJSON.c) as the stand-in. What a library's
     owner wants at the end (a Rust crate with the same C interface, which the
     project's own tests link and pass) does not exist yet: a design to make after
     this run, not during it.
  10. GREEN IS NOT THE WHOLE STORY (see "keep in mind" above). TRIED THE SAME DAY
     (the person: "go with your recommendation"): a revision was asked for the way a
     person would (`harness migrate u-cJSON … --from a-5043b36fb8c5 --steer "<never
     gives memory back, state per thread; revise>"`); ONE answer (105 KB), GREEN ON
     THE FIRST TURN: attempt `a-16c4d38ff7b3`, recorded and NOT promoted (the first
     Rust is still the one in use in `cjson-map` and in `cjson-rust`). It frees
     every string and buffer where the C does (a shared table behind a lock) and
     keeps hooks and error position once per process. It still cannot free the
     64-byte nodes: they go on a free list and are reused (so memory stays bounded
     by the most nodes alive at once), because freeing one needs a single `unsafe`
     step and neither file may hold it. Not measured: what the lock on every string
     read costs. LESSONS: (1) the first answer took the lazy way and a reviewer's
     note got a much better one, so the tool must SHOW the compromise and OFFER the
     revision: "notes on a green verdict" (builder D1 below), then an action that
     asks for the revision with a note the tool writes, as `--steer-speed` does for
     speed (D2, after D1 is seen on screen). (2) A counted place for `unsafe`
     helpers in the shim would let such a piece free nodes exactly as the C does:
     the person's decision, not needed for this result. (3) A rule in the request
     ("release what the C releases; one state per process stays one") would get the
     better answer first, but it changes every piece's request: not without runs
     that show it does no harm.
  11. FIXED, ON MAIN (with 6): `plan` said "next … `harness gen-driver
     u-test`" for the piece holding the start; it now says to translate it, and
     `verify` on that piece before its Rust exists says the same. The three lines
     that said to edit the settings file by hand now give `harness project accept
     <id> --run-with=<flags>` for a mapped tool. (In the cockpit's narration that
     puts a command on screen: builder B's dialog is to replace it there.)
  12. A program that does not read its input: the real-inputs check ran 229 inputs
     and said "agree on every one", which is one run 229 times. Wanted: when every
     input gives the same output, say so ("this program printed the same on every
     input: these runs show one behaviour").
  13. Small: the crate of a piece whose file has capitals (`u_cJSON_rs`) builds with a
     compiler warning about its name, in the judge and in the written folder (allow
     the lint in such a crate's own root; do not rename, the folder name is in every
     existing ledger). The written folder's README dates the checks in UTC
     ("2026-12-15" on the evening of the 14th).
  **THE README, REWRITTEN 2026-12-14 (528d8e07)** on the person's words: the READMEs
  "are so text heavy and hard to read. We want to make it fun and interactive." The
  front is now: one sentence, a real cockpit screen (cmark, 19 of 19), the journey as
  a mermaid diagram, four reasons in a small table, a five-minute try (three installs,
  `harness doctor`, the cockpit on `targets/zopfli`, checked for real: it asks to
  adopt, then Space), a table of doors, six questions that unfold, and the developer
  reference (unchanged text) folded into five `<details>`. Not yet done in the same
  spirit: the README the export writes into the Rust program's folder, `docs/README.md`
  (an index, fine), the topic pages. Wait for the person's reaction before going on.
  **PICTURES FOR THE README (the person, 2026-12-14: "maybe making gifs or taking
  pictures to use … something better than a wall of text"): ON MAIN (maker 7019e886;
  pictures 17584766, 9de0a0a2, 5cbb7875; built by an Opus agent in three rounds).**
  `devtools/screens/` (plain Python, nothing downloaded; `selftest.py`: 59 checks)
  drives the cockpit through a scene file (`scenes/*.scene`: keys, waits, named
  snapshots), keeps every cell's style, and draws SVG that looks like a terminal
  window; an animation is frames shown in turn by CSS keyframes with a caption bar.
  In `README.md` now: `docs/img/cockpit.svg` (cmark, 18 of 19 pieces ticked green
  after 18 real re-checks on this computer, 172 s), `journey.svg` (eight captioned
  screens on cJSON: opened, mapped, the build question, accepted, planned, every
  piece in Rust with its Worth knowing line, the real-inputs check and what it shows,
  written out), `result.svg` (the real quiet `cargo build --release`, the program's
  output, `cmp` against the C: the same). Regenerate: `python3 -I
  devtools/screens/make.py --bin ~/code/ruharness-test-downloads/ruharness-bin
  --project new=<cJSON clone> --project done=<cjson-map> --project cmark=<cmark-pic>
  --work target/screens-work` (it refuses a picture that holds a home folder or a
  user name). The copies: `~/code/ruharness-test-downloads/{cJSON, cjson-map,
  cmark-pic}` (cmark-pic: 14 MB, made 2026-12-15 by reading `~/cmark-map`).
  `ruharness-bin` holds the build of 2026-12-15 07:22 (the dialogs and the notes).
  KNOWN WARTS IN THE PICTURES, each a real defect on the list below, RETAKE AFTER
  THE FIXES: the cmark card reads "Next: Nothing to do here — Migrate — run harness
  migrate u-xml --no-promote …" (a done piece, the wrong piece, a raw command); the
  tree header shortens the tool's name ("t…-src-main"). NOT CHECKED: that the
  animation plays on GitHub (the technique is the usual one; ask the person). No
  picture shows the chat pane (`--no-chat`).
  **THE FIRST COLD WALK THROUGH THE COCKPIT (the picture builder, 2026-12-14, on the
  build before folding and the dialogs; the person: "making sure the workflow makes
  complete sense").** The scene file is the count of what a newcomer presses before
  any piece moves: Space, y (map), Space, y (editor), Space, y (map again), Down ×26,
  Enter, Enter, y (accept), Space, Space, y (scan), Space, y (plan): fifteen presses
  and five "Run? y" for steps that cost nothing. What it met, with the state now:
  (a) the build step opens an editor, and Accept is refused until it is done although
  the program links: FIXED by the build dialog (below). (b) "Next: Accept t-afl —
  press Space" proposes the first program in the list (a fuzzing driver), Space
  accepts it whatever row is selected, while the card says "Enter: Accept t-test":
  two different next actions on one screen. CHECK AGAIN ON THE NEW BUILD (folding
  puts `t-test` first), then make Space act on the selected row or name no program.
  (c) after the plan the status line says "plan changed 2 pieces — review `git diff
  migration/tools/t-test/plan.toml`": a command and a file of ours on screen. (d) the
  pane title is cut ("… its one piece that can move is not in Rust y"), the step line
  too, at 100 columns. (e) the tree shortens the FILE NAME to fit the state (`cJS….c
  no test program`): shorten the state. (f) "skipped folder .git" and ".github" shown
  as notices: a newcomer does not care. (g) "Next: Its one piece that can move is not
  in Rust yet — open u-cJSON — press Space": say the action ("Move u-cJSON to Rust").
  (h) a piece with no Rust offers "Re-check with the judge" first in its menu. (i) on
  the finished program: "All 8 steps done ✓" then "Next: Write your features file",
  which opens an editor; after the program is written: "Next: Nothing to do — write
  it again after a change, if you like — press Space"; "All 8 steps done ✓" while a
  piece shows ⚠; menus say "recommended: nothing to do". The end needs an end state:
  "Your program is in Rust, in <folder>", and the optional things (features, speed)
  offered as more, not as Next. (j) the Program card of a copied project shows the
  folder the ORIGINAL was written to: writing from the copy would by default go to
  the other project's folder (check what export does when the folder exists). (k)
  with the chat off the Next line shows a whole command (by design; fine).
  THE SECOND WALK (same builder, 2026-12-15, on the build with folding and the
  dialogs): opening to the plan is 12 presses (Space, y, Space, Enter, Enter, Enter,
  y, Space, Space, y, Space, y). Still there: Space proposes `t-afl` (it unfolds
  "Tests (53)" and jumps there) while `t-test` is selected; the header says "1
  program · 46 in tests" beside "Tests (53)"; the cut lines; the shortened names;
  the git line; on the finished copy "All 8 steps done ✓" beside "Next: Nothing to
  do here — next: accept u-cJSON's changed try…", and "recommended: nothing to do".
  On the cmark copy: the project view opens on a program that "did not link" with
  "Step 2 of 8: Configure" over "Next: Open tool t-src-main — 18 pieces to
  re-check"; RE-CHECKING 18 PIECES IS 36 PRESSES (Space then y, eighteen times: no
  action re-checks them all); a piece waiting for its re-check reads "Step 8 of 8:
  Accept Rust"; every card says "written by a model in the chat" with the chat off;
  the adopt message on the terminal names two commands.
  THE GUIDE'S DIALOG STEPS WERE DRIVEN FOR REAL (an Opus checker, ae1e1efd on main):
  12.26 and 12.29 matched, 12.28 was corrected. It found in the dialogs: an empty
  line and Enter in "How is t-unlzg run?" turns the check ON although the program
  prints nothing (the note is only in the details; `--bogus` passes too); `-Inowhere`
  is taken as a build flag; once a statement exists the build dialog cannot be
  reopened (only "Edit … (in vi)"); the run dialog reopens empty; the check being off
  is said only right after the accept; the example `--run-with=-9` for a
  decompressor; and the cut lines and shortened names again.
  THE DESIGN THAT FOLLOWS, MINE: THE SET-UP RUNS IN ONE GO. Scan and plan cost
  nothing and need no decision: after the person accepts a program, the cockpit
  scans and plans by itself. The path becomes: open, Space y (map), Enter (build
  dialog; maps again), pick the program, Enter y (accept, then scan and plan),
  Space y (the plan run, to the written folder).
  **THE WHOLE JOURNEY IN THE COCKPIT, FIVE BUILDERS' WORK: ON MAIN (2026-12-15,
  594566a9; gates `w1` and `w2` green: core 390, oracle 616, cli 194, tui 865, mcp 98
  passed; then driven for real).**
  THE START (b8f0273c, f75e8762, 0b398f15, 519daf81): a fresh cJSON reaches its plan
  in 6 presses (Space y Space Enter Space y) where it took 12: after an Accept made
  in the cockpit, the tool opens and its scan and plan run by themselves
  (`crates/harness-tui/src/app/setup.rs`; a failure stops the chain and is shown);
  Space accepts the program under the cursor, else the one program outside the
  folded groups, else "Pick the program to move: ↑↓ to choose, then Space", and
  never unfolds a group; the title's counts agree with the group rows; "The plan has
  2 pieces now — c shows what changed"; the tool's Next says the action; no notices
  for dot-folders; the project view opens on the accepted tool. Fitting lives in
  `crates/harness-tui/src/view/fit.rs`: a line too long gets its own shorter form or
  ends after a whole word with "…"; a list row keeps its name whole and gives up its
  state first. The dialogs: the accept runs with `--json` added at its spawn and the
  cockpit reads the `whole-program-trial` event; flags that leave the program
  printing nothing say so first; both dialogs reopen holding what is in force
  (`project map --flags` replaces a statement of the simple shape it writes, refuses
  any other); a `-I` folder that is not in the project is refused, named (in the
  shared flag rules, so an existing statement naming a folder that is gone is
  refused at the next map too: my decision on review; the person's two projects
  name only folders that are there).
  THE END (68d4bb3e..76b7ff24 re-check and dialogs, 8a77a97d finished states,
  594566a9): ONE ACTION RE-CHECKS EVERY PIECE checked on another computer ("Re-check
  all 18 pieces on this computer", one confirmation, a failure does not stop the
  others, one end line; `app/recheck_run.rs`, built like the plan run): cmark's 18
  in 2 presses and about 2 minutes where it took 36 presses; confirm dialogs show
  no command until `c`; the adopt question in plain words; a piece with a "Worth
  knowing" line offers "Ask for a revision of this Rust — ask in chat" (the chat's
  tool `harness_steer` takes `worth_knowing: true`; mirrors Make it faster); a done
  piece's Next is the tool's next step; with the chat off a step that needs a model
  says so in words ("it needs the chat, and the chat is off — to use it, quit (q)
  and start the cockpit again without --no-chat") and the terminal command is only
  on the `i` card; once every piece is in Rust the Next leads to the real-inputs
  check, the write, then "Done ✓ — your program is in Rust, in <folder>" with no
  "press Space" (features and speed are extras); the step line follows the Next
  line ("The 8 steps ✓ · then: finish the program"); no "recommended: nothing to
  do"; "from try a-98f8, written by claude-opus-5-5" only when the record says it;
  a copied project's Program card no longer points at the original's folder (in the
  cockpit only: `harness state status` and the command line's default still read
  the copied record).
  THE GUIDE WAS WALKED FOR REAL AFTER ALL THAT (an Opus checker; fd27e909 on the
  branch): Part 12's command-line steps matched word for word; 35 lines of its
  cockpit steps (12.23 to 12.35, 4.3, 4.11, 6.x, 9.4) and `docs/topics/cockpit.md`
  were corrected to the real screen. Not reachable without a model: steps 4.4 to
  4.13, Parts 9 and 11.6, the chat-on wordings.
  **WHAT THE GUIDE WALK FOUND: FIXED AND ON MAIN (687ea5fb … 4a407b5e, six commits;
  gate: cockpit 876, chat tools 98, guide pass):** a Next line that says "Say how
  <program> is run … press Space" opens that dialog from both screens, and the
  tool's menu always offers it for a mapped program; after the set-up chain `c`
  shows the Accept, the scan and the plan each under its heading (opening at the
  failed step when one failed) and the session log keeps the Accept's lines; a
  finished piece shows the tool's own step line; a folder counts the same thing as
  the title (pieces that can move, once there is a plan); every "chat is off"
  refusal says how to turn it on; small ones (legend "did not compile", "◂ Project
  view" when narrow, pieces checked elsewhere grouped in Needs attention, "write"
  not "export" on screen, the cursor back on the piece after an Accept). Left by
  that builder, unassigned: the project view says "Step 3 of 8: Accept program"
  beside an accepted tool; a refused write's sentence is cut at 80 columns (whole
  only in `c` and `L`); `docs/COCKPIT-WRAPPER-DESIGN.md` still quotes the old
  per-piece "not made on this computer" line; in the cockpit driver the key is
  `Esc` (`key Escape` types the word).
  **THE DAY'S REAL FINDING (2026-12-15 afternoon; DECISIONS.md, last entry): A
  REVISION THE JUDGE PASSED BREAKS cJSON'S OWN TESTS.** cJSON's own suite was run
  against the Rust (`~/code/ruharness-test-downloads/cjson-libspike/`,
  `scripts/all.sh` repeats it; results in its `results/`): 107 of its 163 cases
  use only the public interface (the other 55 reach into the C file's private
  functions). The FIRST Rust (a-5043, which keeps its memory) passes all 107,
  `cJSON_Utils.c` in C on top of it included. BOTH revisions that release memory
  (a-16c4 from the hand-written note; a-3ff29d9fd8a5 in `cjson-steer`, made today
  from the tool's own note and green on the first turn) crash or print wrong text
  (95 of 107, varying by run): having no way to call C's `free`, each keeps a
  table of the blocks it handed out, and when the caller frees a printed string
  with plain `free()` (the header allows it) the next block at that address is
  freed in use. The judge's test program releases only through `cJSON_free`, so it
  saw nothing. WHAT FOLLOWS, IN ORDER:
  (1) BUILT AND ON MAIN (fb764110): the tool no
  longer asks a model to release memory. The note covers state per thread only
  and tells the model to leave memory as it is; the memory finding ends "The tool
  offers no revision for this yet: under its rules the Rust cannot give memory
  back the way C does."; the hint line ("To ask a model to revise the state kept
  per thread: …") and the cockpit's menu item appear only when something can be
  asked for; `--steer-worth-knowing` on a memory-only piece refuses in plain
  words; any steered try that stops keeping memory is shown with a caution. THE
  NARROWED OFFER WAS THEN TESTED FOR REAL on `cjson-steer` (DECISIONS, same entry,
  "The narrowed offer"): one Opus answer from the request alone, GREEN on the first
  turn (try a-bce791056b8a, not promoted), and cJSON's own 107 cases pass on it in
  all 20 repeated runs, Utils 10/10, the plain-`free()` program finishes (the
  libspike now holds four attempts). A NEW 8-THREAD TEST (`cjson-libspike/scripts/
  threads.c`) showed its one cost: correct in 10 of 10 runs, and 20 times slower
  than the C there (1.19 s against 0.058; the first Rust 0.043), its shared state
  behind locks. The tool now says so before and after such a revision (the
  dialog, its card, one `migrate: worth weighing: …` line; `costs`, `costs_short`
  and `every_cost` in `worth_knowing.rs`).
  ALSO ON MAIN: `harness verify --made-elsewhere` (58b8a66d: one command
  re-checks every piece a copied project brought, goes on past a failure, one
  summary line; status and adoption name it; a write record that came with a copy
  is no longer shown as written here, and `export` without `--to` refuses it),
  and one sentence more in the speed note when a workload is at least five times
  as slow (see (3)).
  (2) THE PERSON SAID "go ahead and build it" (2026-12-15 evening). THE MEMORY
  MODULE IS BUILT, PROVED AND ON MAIN (67b7ae48; gate `m2`: core 404, llm 330,
  oracle 631, cli 205, tui 892, mcp 99, guide pass; DECISIONS, last entry and its
  section "The proof with the tool's own request", has the design, the numbers
  and what is open). `ruharness-bin` IS NOT REFRESHED YET (do it after the next
  push: `cargo build -q -p harness-cli -p harness-tui -p harness-mcp`, copy the
  three binaries from `target/debug/`).
  THE JUDGE FIX IS ON MAIN (31cc6b13, gate `j1` clean: oracle 631, cli 205): the
  symbol-set check took a private Rust static that LLVM split and renamed
  (`…E.0.llvm.<n>`) for an exported name and sent a correct answer back.
  ON MAIN SINCE 2026-12-16 MORNING (adf8a70a; gate `k1`: core 409, cli 206, tui
  894, mcp 99): a third kind of "worth knowing" note, `Kind::ReleasesMemory`: a
  piece whose crate holds the module and whose Rust calls `cmem::finish(` or
  `release_text(` says "gives memory back itself, which the compiler cannot check"
  on its line, its card, the command line and the export README; information only
  (no revision, the item is not listed for it alone; the closing sentence stands
  right after the notes it is about).
  THE SECOND LIBRARY (scratch `cmark-speed`, a new try of `u-cmark` with
  `migrate --retry --no-promote`, an Opus stand-in from the request alone, try
  `a-9b8924d1ccfb`): GREEN ON THE FIRST TURN incl. `sanitizers-rust`. AND A GAP:
  that piece IS an allocator table (`{xcalloc, xrealloc, free}`), and the first
  module had nothing to resize a block the C side hands in, nor C's `free` by
  address; the answer went around it (`std::alloc::System.realloc` with a made-up
  layout, as the piece's accepted Rust already does).
  THE MODULE'S SECOND VERSION (DECISIONS, the section "The second library, and the
  module's second version"; measured first on cJSON in `cjson-memproof`, "Round 5":
  peak 1.46 -> 1.11 times the C's after 20 documents, 1.03 after 100, same time):
  `Released` with 4 blocks in place and the rest in pieces of 510; `CText::len`,
  `eq_bytes`, `read_into`; `C_MALLOC`, `C_FREE`, `resize_raw`; three rule lines in
  `[MEMORY]`; the reply screen refuses `std::alloc`, `core::alloc`, `alloc::alloc`
  (grouped imports too) on a try whose FIRST request carried the new rule line
  (`RUST_ALLOCATOR_RULE`, `asked_with_rust_allocator_rule`; older tries replay as
  recorded); the first text kept by digest (`PAST_CMEM_RS_DIGESTS`,
  `is_harness_cmem_rs`, fixture `tests/fixtures/cmem-first.rs`). AND `[DRIVER
  MEMORY]` now asks for null releases counted and an allocator that fails at its
  Nth call (below). LOCAL AS THIS IS WRITTEN: fcae3644, 2294a934, 6c27c04f,
  30ed9985; gate `$S/gates5.sh m3` (all six crates) is running: PUSH WHEN CLEAN,
  refresh `ruharness-bin` (a copy of this build is in `mem-bin4/`). THE PROOFS
  AGAIN with that build, each an Opus stand-in from the request alone: (1) DONE:
  cmark's `u-cmark` in `cmark-speed`, try `a-95b328ea5391`, GREEN ON THE FIRST
  TURN with `Block::calloc(..).into_raw()`, `cmem::resize_raw` and
  `cmem::C_FREE`, no `std::alloc`; (2) DONE AT THE JUDGE: cJSON written from
  scratch in `cjson-mem2`, try `a-23306c1aae92` (2,511 + 486 lines), GREEN ON
  THE FIRST TURN, and the tool prints the new note by itself; OUTSIDE
  (`cjson-memproof`, `crates/mem3`, "Round 7", in DECISIONS): every check passes,
  the trace is the C's call for call, peak 176 / 442 MiB after 20 / 100 documents
  (C 159 / 428; the first version's answer 231 / 651), 0.95 times the C's time
  (the first version's answer 1.32);
  (3) DONE: a new test program for cJSON in `cjson-mem`, try `d-67c249b7a487`
  (897 lines, not promoted), green against the C on the first turn; outside
  ("Round 8", in DECISIONS) the answer that skips a `free(NULL)` now prints
  `nullfree=0` where the C prints 1 on 8 lines, and the two right answers print
  the C's output exactly, memory checker clean. ALL THREE PROOFS ARE IN: the
  second version goes to main when gate `m3` is clean.
  THE REVIEW THE PERSON ASKED FOR IS IN (2026-12-16; a Fable lead, seven Opus
  readers, no builds): `docs/reviews/2026-12-16-where-we-stand.md` (local commit
  8155b878; its top half page was given to the person). ITS EIGHT MAIN POINTS:
  (1) without Claude Code a stranger cannot move a piece in the cockpit and
  `doctor` says the computer is ready; (2) with an API key the larger pieces are
  cut off at the reply limit (default 8,192, cmark set 16,384, real pieces need
  over 20,000 tokens; the hand-off has no limit, so we never met it); (3) this
  kickoff is 2,600 lines of which about 200 are live: cut it to 150 with a rule;
  (4) nothing deletes a finished try's build folder (about 45 MB a piece); (5) a
  check compiles every C file of the program twice, so its cost grows with the
  program; (6) every test program is checked twice in full, and its 24 trial
  changes run one at a time; (7) the cockpit matches seven printed sentences of
  the command line, and one rule is written twice and disagrees; (8) macOS only
  in practice, and no licence text though `Cargo.toml` says MIT OR Apache-2.0.
  ITS ORDER OF WORK (its section "What I would do first") IS THE PLAN ONCE THE
  MEMORY WORK IS PUSHED, unless the person says otherwise. ALREADY DONE FROM IT:
  the pre-push checks are now `devtools/gates.sh` (f03b9198; logs in
  `target/gates/`; the scratch `$S/gates5.sh` is the same script). ASKED OF THE
  PERSON, NOT ANSWERED: the licence files; "macOS only, for now" in the README.
  THE DISK (the person asked the same morning): 349 GB under
  `.claude/worktrees/` (about 35 finished agents' build folders of 5 to 8 GB each,
  this session's `target` 91 GB of which `target/tmp` 22 GB); the person was given
  the one command that clears the finished agents' build folders and ASKED WHETHER
  I may clear a builder's build folder once its work is merged and my own
  leftovers after each full check: DO NEITHER UNTIL THEY ANSWER.
  THE GENERATED TEST PROGRAM, READ (scratch `cjson-mem`, `gen-driver u-cJSON
  --retry`, try `d-0c7a37973f73`, promoted there; 778 lines): green on the second
  turn (the first hung: `cJSON_Compare` on a 1000-deep tree of objects compares
  every member twice per level and never ends; the stand-in found it from the
  time-out's evidence, "just enough"). It installs counting functions in five
  set-ups and hands the library blocks of its own. Outside
  (`cjson-memproof`, "Round 6"): the OLDER program gives the same output for the
  C and every Rust; the NEW one tells the first Rust (it keeps memory in its own
  tables) from the C in 14 lines (and that Rust crashes in half its runs), passes
  both module answers, and cannot see the skipped `free(NULL)`: its allocator
  never fails. Hence the new rule. In the scratch copy the judge says the same:
  `verify` of the first Rust with the new program is RED at `differential-driver`.
  FOUND ON THE WAY, NOT FIXED: (i) a test program that runs out of time shows
  only whole 4096-byte blocks of its output, so the last line seen is up to a
  block before the place it hung (the words are in `harness-oracle/src/exec.rs`
  and parsed in `harness-llm/src/trajectory.rs`; saying "its output arrives in
  blocks of 4096 bytes" would do, or asking the test program for line-buffered
  output in the contract); (ii) the request does not say how C's `abort()` is
  written (`std::process` is refused; models silence the panic hook and panic),
  nor where a `static` C function used as a callback goes (models put a private
  `unsafe extern "C" fn` in `src/ffi.rs`); (iii) a symbol the test program "must
  call" that no header declares (`cJSON_Duplicate_rec`) collides with "include
  only the unit's headers" and "implicit declarations are errors"; (iv) the disk
  is 97 % full (27 GB free): the agents' `target` folders are the person's to
  clear.
  THE SECOND PROOF (scratch `cjson-mem2`, try `a-825e46041fdf`, build `mem-bin3/`):
  `harness migrate u-cJSON --steer-worth-knowing` (the tool's own note, both kinds
  asked), another Opus stand-in from the request alone: GREEN ON THE FIRST TURN
  once the judge fix was in; the tool then says what changed and the two "worth
  weighing" lines, no caution. Its outside checks are running in
  `cjson-memproof/` as `crates/mem2` (same agent as the first; results go into
  `results/summary.txt`): ADD THE NUMBERS TO DECISIONS when they are in.
  LATER, AT THE NEXT CHANGE OF THE MODULE'S TEXT (then add the outgoing digest to
  `PAST_CMEM_RS_DIGESTS`): say in the items' first lines that `place` takes any
  `T`, that a misaligned block is given back, that `Allocator::new(None, None)`
  is C's own, and that `overwrite`'s result may be ignored.
  WHAT IS IN IT: (i) the grant from facts (`grants::memory_grant` / `memory_calls`:
  the unit's C itself calls malloc, calloc, realloc, free, strdup or strndup; never
  the piece holding `main`), the module `src/cmem.rs` (`harness_llm::CMEM_RS`, kept
  in `crates/harness-llm/src/harness_files/cmem.rs`), the `lib.rs` line, the
  `[MEMORY]` section, the reply screen; an attempt's shape is decided by its first
  request, so attempts recorded before stay byte for byte (replay, verify, promote,
  hand edits); (ii) the judge's `sanitizers-rust` check for a candidate that holds
  `src/cmem.rs` (plain words first, "a block was given back twice (…)"), fed to the
  repair turn; (iii) `[DRIVER MEMORY]` in the test-program request for a granted
  piece; (iv) the offer: kept memory can be asked for in "worth knowing" on a
  granted piece (`worth_knowing::memory_granted`), cost said before and after, the
  old caution only when the new try holds no module; the revision's card shows the
  costs of the kinds this piece is asked about. IN cmark ONLY `u-cmark`
  (`src/cmark.c`) HAS THE GRANT: the other pieces take memory through the caller's
  function pointers, which already worked.
  THE PROOF (scratch `cjson-mem`, try `a-c697bba8eef9`, build in `mem-bin/`): the
  tool's own request, answered by an Opus stand-in from the request alone, GREEN ON
  THE FIRST TURN incl. `sanitizers-rust`; outside (`cjson-memproof/`,
  `scripts/all.sh`): cJSON's 97 + 10 cases x20, plain `free()` 2,000,000 rounds,
  8 threads at the C's time, 0 blocks outstanding where the first Rust keeps 96 MB,
  1.27 times the C's time (first Rust 2.04). TWO BLEMISHES, both told to the
  person: one out-of-memory path skips a `free(NULL)` the C makes (the second
  answer does not skip it: its trace is the C's byte for byte); the process peaks
  1.46 times the C's on 20 large documents with nothing kept, and levels off
  (cause found by counting calls: the copies `CText::to_vec` makes and the list of
  blocks to give back, `cmem::Released`, one buffer doubling to 16 MiB; both come
  from Rust's own allocator, so a caller's installed functions do not see them).
  TWO POSSIBLE IMPROVEMENTS OF THE MODULE, NOT BUILT (measure first, on
  `cjson-memproof`): the list kept in small pieces; a read of a C string without
  a copy.
  NEXT, IN ORDER: (a) push the second version and run the three proofs (above);
  (b) the four things found on the way (above), smallest first; (c) small: the
  revision dialog floats one column inside the frame,
  so a letter of the view behind shows beside its border at 80 columns (a "p" in
  the drawings). The README rows are written. NO `leaks`, NO debugger in any of
  it (briefing, section 7).
  BEFORE THAT, PROVED BY HAND (`cjson-memspike/`,
  `scripts/all.sh`; DECISIONS.md, last entry, "The memory module"): a Rust cJSON
  under today's rules plus ONE tool-owned module for C's allocator (`cmem.rs`, 303
  lines) passes the judge's test program (plain and under the sanitizers), cJSON's
  own 107 cases 20 times over with plain `free()`, gives all memory back (0 leaks;
  the first Rust keeps 88 MB after one 200,000-item document), follows a caller's
  own allocator call for call, and runs at 1.3 times the C where the first Rust
  takes 2 times. The cost: `logic.rs` still has no `unsafe`, but whether a release
  is right is decided there and only running it shows; of ten deliberate mistakes
  two do not compile, the tool's test program catches six of the other eight.
  ASK THE PERSON, in plain words, with my recommendation (build it: a second
  tool-owned module, given only to a piece whose C hands memory across its
  interface; with it, run the Rust-linked test program under the sanitizers too
  (today only the C side is, `crates/harness-oracle/src/lib.rs` step 7) and have
  the test-program request release memory every way the header allows; pieces
  already accepted stay as they are). DO NOT BUILD IT BEFORE THEY ANSWER. The
  spike's report also holds a draft of the request's `[MEMORY]` section and how
  the scan could tell which pieces need it.
  (3) DONE: the same outside question on cmark (`cmark-ownspike/`, `scripts/all.sh`,
  `results/summary.txt`): the program as it stands (C `main`, 18 Rust pieces)
  passes cmark's own tests as the C does (spec 652/652, smart punctuation 20/20,
  regressions 36/36, `api_test` 579/579 on the Rust pieces alone, round trips
  652/652 on a shared library of the Rust pieces), no leak, same memory. ONE
  FAILURE, A REAL ONE, IN THE PERSON'S PROJECT TOO (same Rust): of 27
  pathological inputs, "unclosed `<!--`" takes 6 to 12 s for the C's 0.07 (past
  the test's 5 s limit), five more are 4 to 99 times slower. Cause: the scanners
  piece's shim walks to the end of the text on every call to build a slice
  (`u_scanners_rs/src/ffi.rs`, 22 of 23 functions), where the C scanner stops at
  the first byte that cannot match. THE TOOL'S OWN SPEED MEASUREMENT SEES IT when
  given such an input, and names the piece: on the scratch copy `cmark-speed/`
  (adopted with `cmark-speed-adopted.toml`; workloads `spec-x50` and
  `unclosed-comments` in `migration/tools/t-src-main/perf/workloads.toml`, inputs
  in `bench/`): as it stands 50.1× as slow (2.61 s against 46 ms), u-scanners
  alone 50.5×, the other 17 at the C's speed, ordinary text 3.9 % slower.
  "MAKE IT FASTER" THEN WORKED END TO END THERE: `harness migrate u-scanners
  --steer-speed …` (note 1,169 bytes from the measurement), one Opus answer from
  the request alone, GREEN on the first turn (try a-127e4b636fc9), promoted on the
  copy (`harness promote u-scanners a-127e4b636fc9 --replace …`), measured again:
  36 ms for the C's 32 (was 2.02 s). The fix is inside the rules (the piece's
  entry point, which knows the text's length, runs the scanner on it directly).
  The model asked for a hint the note lacked; built (the "gap this large" sentence
  in `crates/harness-core/src/perf/note.rs`). AND cmark'S OWN TESTS ON THE
  PROGRAM WITH THE REVISED SCANNERS: every command passes, the pathological ones
  27 of 27 (26 before), no case more than twice the C ("unclosed `<!--`" 0.087 s
  for the C's 0.079, was 6.2 s), 0 differences in every example thirteen ways
  (`cmark-ownspike/results-revised-scanners/summary.txt`). THE PERSON'S OWN
  PROJECT, READ ONLY 2026-12-15: `~/cmark-map` has the same scanners shim, no
  Speed set up (no `perf/` folder), no `.git`, `u-main` not started. THE STEPS TO
  GIVE THEM (they run them): pull and reinstall; make the hard input (`python3 -c
  "print('</' + '<!--'*150000)" > ~/cmark-map/bench/unclosed-comments.md`: 600 KB,
  the size measured on the copy: the C 46 ms, the old Rust 2.61 s, the revised one
  36 ms for the C's 32; at twice the size the revised one reads 61 ms for 59);
  `harness perf init --tool t-src-main --target ~/cmark-map`, then add to
  `migration/tools/t-src-main/perf/workloads.toml` a workload `unclosed-comments`
  with `args = ["--unsafe", "{input}"]`, `input = "bench/unclosed-comments.md"`,
  `runs = 5`; open the cockpit, Speed row, Measure (about 4 minutes with the slow
  piece), then follow the Next lines: open u-scanners, Make it faster — ask in
  chat, Accept, Re-check, Measure. TELL
  THE PERSON the exact steps for their own project (a workloads file with a hard
  input, Speed, Make it faster, Accept): they run them, I do not touch
  `cmark-map`. Other things that run showed: the map says
  `api_test` "did not link" because one of its files is C++ (the map compiles
  only C; say so on screen: "needs a C++ compiler step the map does not do");
  cmark's `entity_tests.py` tests nothing in this version (0 passed, 0 failed: a
  tool must not read that as a pass); the default test run is only the spec
  commands and `api_test`, the others need a shared-library build.
  (4) FIRST SLICE BUILT: `harness build --to <folder>` hands over the all-C
  program (`c/<name>`), the program as it stands (`as-it-stands/<name>`) and each
  Rust piece's static library in link order (`as-it-stands/lib/`), built by the
  same code as the real-inputs check (`build_two` in `crates/harness-oracle/src/
  inputs_check.rs`; the folder rules shared with export in `out_folder.rs`); it
  runs nothing. The page `docs/topics/own-tests.md` says how to run a project's
  tests twice with it; the workloads starter file now says to use hard inputs.
  TRIED FOR REAL THE SAME DAY on `cmark-speed` (3.5 s, the pieces' builds
  reused; folder `cmark-programs/`, 18 libraries listed in link order, and the two
  honest lines about pieces checked elsewhere and behind), then cmark's own
  commands on each program in a sandbox (`cmark-buildtrial/scripts/trial.py`):
  spec 652/652, smart punctuation 20/20, regressions 36/36, pathological 27/27,
  on the C and on the program as it stands alike (that copy holds the revised
  scanners).
  ALL OF THE ABOVE IS ON MAIN (e08f66e7; gate `b1`: core 398, oracle 617, cli 202,
  tui 878, mcp 98, guide pass; `ruharness-bin` refreshed 17:13). AT A BUILDER AS
  THIS IS WRITTEN (Opus, its own worktree, from e08f66e7): the cockpit item "Build
  both programs for your own tests" on the Inputs row's menu and the tool row's,
  built as "Write the Rust program to a folder" is (dialog with the folder, `i`
  card, ending "Both programs are in <folder> ✓"); it also looks at the refused
  write whose sentence was cut at 80 columns. WHEN IT REPORTS: read the diff and
  the drawings, cherry-pick, gate (`$S/gates5.sh c1 harness-tui harness-mcp`, plus
  cli if it touched it), push, refresh `ruharness-bin`.
  THE OLD BOUNDARY CHECK, TRIED ON THE ACCEPTED PIECES (DECISIONS, same entry;
  `boundary-spike/results.txt`): no fault found in any accepted Rust; it cannot
  run on 14 of 19 pieces (the C keeps or frees what it is handed, linked trees,
  calls inside calls) and a C-side failure un-accepts the piece: NOT a default for
  mapped projects. Its small faults are listed there, unfixed. My recommendation
  on the memory module therefore means a PLAIN sanitizer run of the Rust-linked
  test program, not this check.
  A RULE ADDED TO THE BRIEFING (section 7) AFTER THE PERSON SAW A PASSWORD PROMPT:
  nothing that attaches to another process (`lldb`, `leaks`, `sample`, `atos`, …)
  on their computer; say so in every experiment's brief.
  STILL TO DESIGN, mine: "run the project's own tests on the Rust"
  as a step of the journey, the finish line a library needs. What cJSON showed it
  takes: the map already lists the 21 test programs but not that they include the
  C file, nor their data files; the project's build statement (make) does not
  build them; a test that includes the C file cannot judge the Rust until it is
  given the header instead (a stand-in `common.h`, four changes, made by script
  here); results read from the exit code and the test framework's lines.
  (5) Small, when the test-program request is next changed: have it release
  memory in every way the header allows (it changes every such piece's request,
  so not without runs).
  LEFT OPEN, NOT AT A BUILDER: the trial is not kept on disk (after a restart the
  cockpit no longer knows that typed flags compared nothing); a build statement
  that came with a project and happens to have the dialog's simple shape would be
  replaced by the dialog; greyed menu items are not grey in the theme used when the
  terminal does not say its background; `harness verify` has no one-command form
  for pieces checked elsewhere (the cockpit queues one command per piece; `verify
  --made-elsewhere` beside `--behind` would be a natural small addition); with the
  chat off a piece's own step is greyed, so its menu leads with something else; on
  the finished cJSON copy the project view says "4 programs · 50 in tests" where a
  fresh map says "1 program · 53 in tests" (an older map's grouping: check).
  **THE PICTURES, RETAKEN ON THIS BUILD (see the commit after this one):** the cmark
  picture is now three frames of the judge at work (piece 4 of 18, piece 11, all 18
  ticked); the journey's ending is every step by Space on the cockpit's own Next
  line. RETAKEN AGAIN the same afternoon on the fixed build (29acee3f): the ending
  no longer accepts a revised try (re-check both pieces, real inputs, write, "Done
  ✓"), on a new scratch copy `cjson-pic` (the finished project with its first Rust
  only, without its `inputs-check.json` and `export.json`: `--project done=` must
  be such a copy, see `devtools/screens/README.md`). The picture maker refuses a
  frame that shows a home folder, which is how it caught the old "Command:" line.
  **THE TWO DIALOGS (builder B): ON MAIN (ae97da95, af569179, 16aae2dc).** `harness
  project map --flags "<text>"` writes the build statement from the map's own
  example and maps (refuses when one exists; removes what it wrote if the map then
  fails). In the cockpit the step is "Say how the project is built": one line (Enter
  maps; `e` on the empty line opens the editor; Esc). After an accept the ending
  words say what the trial found; a check left off gets "Say how <program> is run".
  **"WORTH KNOWING" (builder D1): ON MAIN (40647990, 7a95f46c, 3e183186, 3f8eabea,
  and "may never be given back" in the words).**
  `crates/harness-core/src/worth_knowing.rs`: the piece's Rust with comments and
  literals blanked, then `Box::leak`, `Name::leak`, `.leak(`, `mem::forget`,
  `ManuallyDrop` (memory kept) and `thread_local!` (state per thread); nothing
  stored, a piece with notes is as green as one without. Said after a green verify,
  migrate, promote; one "Worth knowing:" line on a finished piece's view, the long
  form on its `i` card; the finished program's view names the pieces that have any;
  `harness export` counts them and its README lists them. The written folder's
  README is lighter (a three-row table of what was checked, the date with "UTC") and
  builds without the crate-name warning. The real-inputs check says "every input
  gave the same output: this program does not seem to read its input, so these runs
  show one behaviour, not 229" (`shapes[].one_output`, optional). D2, THE OFFERED
  REVISION: its command-line half is ON MAIN (1a3cb91f): `harness migrate <unit>
  --steer-worth-knowing` (the builder's name: it matches the words on screen), a
  steer attempt over the try in use with a note the tool writes from the piece's
  notes, built as `--steer-speed` is (shared code in `speed.rs`, new `revise.rs`,
  `note_by: worth-knowing`); a green ending says what the revision changed ("no
  longer keeps state per thread; it still keeps some memory (…)"); the
  worth-knowing lines end with the command. TRIED ON cJSON WITH A REAL ANSWER
  2026-12-15: green on the first turn AND WRONG (see "THE DAY'S REAL FINDING"
  above); the offer is being narrowed. In `cjson-map` the revision's try
  `a-16c4d38ff7b3` is green and NOT to be accepted (it is the faulty one; the
  pictures no longer use it).
  **Also open:** the cockpit showing the check-up's MISSING lines at its start; one
  install step for the three programs.
  *Seen on the finished scratch project (headless):* `Inputs — all agree`, `✓19/19`,
  "All 8 steps done"; the tool's Next is "Map the features" while its features are not
  mapped, which comes before the real-inputs step in the order (`app.rs`, the tool's
  advice, step 5); with Speed not set up the step after the program is "Write your
  workloads file". (An earlier worry, that a hand edit is not scanned, was wrong: see
  above.) Usage on 2026-12-14 midday: weekly 40 % all models, 64 % Fable, reset
  2026-12-16 21:00 UTC.
  *Read on the person's own project 2026-12-14 (read only):* 18 pieces verified,
  `u-main` pending, the whole-program check on (`args = []`), their installed build is
  old (3b2116b6): after a pull and a reinstall `u-main` will read "ready — the last
  piece".
  **THEN THE PERSON'S OWN LAST STEPS on `~/cmark-map` (18 of 18 there since 2026-12-13
  evening, only `u-main` left):** pull, build, open the cockpit: `u-main` reads "ready —
  the last piece"; Space migrates it through the chat; Accept; "Check on real inputs";
  "Write the Rust program to a folder". Their features file has no wrong-use scenarios
  (mine on the scratch copy has six): worth proposing through the chat before the last
  piece, so its error messages are judged.
  **NOTE FOR A RESUMING SESSION: macOS cleared old files from the scratchpad on
  2026-12-14 (its temp cleaner).** The gate script is now `$S/gates5.sh <tag> <crates…>`
  (same output lines); the scratch project `$S/w11/cmark-map`, `$S/w14/spec_diff.py`,
  `$S/w15`, `$S/w17`, `$S/w18`, `$S/w19` (built copies of the three programs, the
  headless driver's folder) were intact that afternoon. If the scratch project is gone,
  copy `~/cmark-map` again (read only there), adopt the copy, and redo the steps in
  DECISIONS 2026-12-13 to reach the same state.
  **So the next task after B (task C) is the chat's part:** one ask that has the chat
  (1) propose the features file (exists today) and (2) put the project's own test
  inputs into the tool's `inputs/` folder (new: an MCP tool with limits on names, sizes
  and count, the person confirming), so "708 of cmark's own test examples" needs no
  script of mine. The brief as it was first sketched: the row's words (not checked yet / N runs agree /
  N runs differ / out of date, from `inputs_check::state`), an act that runs the command
  with a dialog saying what it will run and roughly how long, the card (counts, skips,
  the first differences, the piece named), the Next step once every piece is done, all
  drawn at 80 columns. Then: turning the whole-program check on from the cockpit (two
  lines by hand today, a known wall for a new program); then the cold third program,
  which still needs the person's yes to download (cJSON suggested; not given).
  *The design as it was handed to the builder follows.*
  **IN HAND (2026-12-13, 15:30 PST): the real-inputs check, step 2 of the order said to
  the person** (they asked "so what are you suggesting we do?"; told: you finish cmark;
  I build this; then a third program cold, cJSON suggested, which needs their yes to
  download: NOT given yet, do not download). *The design, made from a map of the code:*
  a new command `harness inputs check` (task A, at an Opus builder from 2d526843), then a
  cockpit row "Real inputs" beside Features and Speed (task B, after A is reviewed and
  proved). What it does: builds the all-C program and the program as it stands (every
  accepted piece's Rust), and runs both on many inputs in every "way": the
  whole-program flags plus `{input}`, and every features scenario that takes `{input}`.
  Inputs, in this order, capped at 2,000: the three built-in samples; the files under
  `<ledger>/inputs/` (the person's or the chat's own, up to 8 MiB each); every regular
  file of the project up to 1 MiB (dot-folders and the ledger skipped), sorted by path.
  Each run through the scenario runner (`Confinement::run_scenario`: fresh folder, the
  input copied in, sandbox, everything printed and written compared), 10 s a run, 4 at
  a time; the C run once, the mixed once; on a difference the C is run again and an
  unstable C is a skip, not a difference. For the first difference only, the piece is
  named by linking the program with each Rust piece's C back in turn. Report:
  `<ledger>/inputs-check.json` (counts, the first 20 differences, the pieces and their
  crate digests so the cockpit can say "out of date"). Left for after a real difference
  exists: how the piece gets repaired from it (probably the failing input becomes a
  features scenario); inputs the chat extracts from a project's own test files (cmark's
  652 spec examples are inside one file); generated variants of inputs; the project's
  other programs (its test executables, cmark's `api_test`) linked with the Rust pieces,
  which is what a library like cJSON needs. *When the builder reports:* review the diff,
  gates here, cherry-pick, push; prove on `$S/w11/cmark-map` (expect every run
  identical; compare its count with `$S/w14/spec_diff.py`); then task B.
  *A real whole-program proof, same day, on the scratch copy `$S/w11/cmark-map`* (`u-utf8`
  accepted there too, so all 18 movable pieces are Rust and only `main` is C): cmark's
  own `test/spec.txt` (652 examples), `regression.txt` (36) and `smart_punct.txt` (20),
  plus five whole files, through `whole_c` and `whole_mixed` of the last verify in five
  output formats and five option sets: **17,825 runs, all byte for byte identical**
  (script `$S/w14/spec_diff.py`, mine, 38 s). The product itself checks three samples;
  making this kind of check the product's own is the next thing to build (the person
  asked 2026-12-13 "where are we missing things"; the answer given is the list below).
  *The gaps said to the person 2026-12-13, in the order proposed:* (1) the whole-program
  check on the project's own tests and inputs, in the product; (2) a third program started
  cold, no harness fixes during it, every wall counted (needs their yes to download);
  (3) the finish line: a Rust program that builds with cargo alone (`main` in Rust, one
  workspace, then Rust calls between pieces in place of the C joins); (4) a file too big
  for one answer; (5) price before a run, a cheaper default model, pieces in parallel,
  a second strategy when a piece fails (a run that picks up an earlier chat's unfinished
  try); (6) strangers: install, check-up command, Linux, the Claude Code version the
  cockpit was tested with (2.1.274; the person runs 2.1.339). Not agreed yet.
  Then, to finish cmark at 18 of 18 with one more run: (a) DONE 2026-12-10: test programs that make a stream, proved on
  `u-blocks`; (b) tables carried by the harness (designed at high effort: the person was
  asked for the switch four times on 2026-12-10 and has not answered; do not ask again
  unprompted, start when they say; `u-houdini_html_u` waits for it, and its unanswered
  try is dropped then); (c) for high effort too: may a test program call the pieces its
  piece is linked with (the count above).
  (1) On a quiet machine (not during the person's run): bring the
  bench's records up to the machine and the judge. Case 017: a fresh test-program try and
  then its Rust through the Opus hand-off, the old try `d-1661921e6f10` marked superseded
  with its reason as the two expected divergences are; then `bench score --write` on the
  updated compiler and a `bench check --replay` that ends clean. Expect public 71 of 77 if
  017's Rust goes green. (2) The person was given the
  steps on 2026-12-09: quit the cockpit, pull, build, start it, accept `u-utf8` (Space on
  it: its green try is from the stopped run, and a run leaves such a piece to the person),
  Space on the tool row, `y`. No new Plan is needed. Their third run is the proof of
  everything above; read the diary and what they send. (3) The report's head line for a stopped run
  repeats the whole stop line; shorten it once a real run has shown it. (4) A card
  sentence for a piece that only `needs` another. (5) A piece the harness knows cannot be
  tested passed over before the chat is asked. (6) While a run is paused, the person's own
  acts refused with the run's words. (7) A piece too large for one chat's context (the
  request's pages plus the answer): `u-utf8` came close at 428 lines with large tables;
  `u-inlines-references` and `u-blocks` will show whether a summary mid-answer still gets a
  piece through, and what to do when it does not.
  **Not seen on a real run yet:** the pause at the usage limit; a run reaching its end and
  its Re-check; the report card; a compaction survived.
  **Known and left:** a foreign static's type or size is not checked against the C; the
  diary's `piece` field on the chat's own "you: Migrate …" line names the piece before; the
  cockpit never asks to set up the whole-program check after Plan.
- **Harness fixes needed for cmark so far: 3, all three built on 2026-12-08.** Next for the
  person's cmark, in order: pull and rebuild; Scan and Plan again; accept `u-cmark_ctype` by
  hand (its green try predates the run, which never accepts a try it did not make; the
  dialog counts such pieces); then "Run the plan" with `y`, a short first run (two or three
  pieces, Esc, a screenshot). `u-buffer` needs nothing by hand any more (next item). Still
  to build beside it: the cockpit asking to set up the whole-program check after Plan (today
  two lines by hand, and nobody is told).
- **Fixed 2026-12-08 (it was: an old green try still offered for Accept).** Seen on a
  scratch copy of `~/cmark-map` after Scan and Plan again: `u-buffer` still read `✓? Rust
  green — accept it`, though its try was judged before the piece owned its variable, Accept
  refused it, and a plan run passed over it. The cause: a try was bound to the piece's
  source and test program only. Now a verdict that judged Rust records the variables its
  "same exports" check expected (`inputs.variables`, sorted, absent when none, so no other
  verdict changes a byte); `state status` has the new out-of-date reason `exports` when the
  plan's list differs (never for a verdict that judged no Rust, so a validated test program
  stays valid); the cockpit treats a try whose own stored verdict was judged under another
  list as made for an older plan (not offered for Accept or "change with a note", sorted
  with the older tries, tagged `of an older plan`); an accepted piece out of date only for
  this says "the plan now lists a shared variable its last check never looked at — Re-check
  it"; and the piece's card says `14 exported functions and 1 shared variable in 1 file`
  with a group `Shared variables (1)  a variable other files use`. Seen headless on the
  scratch copy with the merged build: `u-buffer` reads `◐ Rust tried`, its Next step is
  Migrate, so a plan run takes it. Not covered: a changed list of *functions* over
  unchanged C (only a change to the harness's own scanner can cause it). `harness promote`
  and `bench` bind as before (promote judges again anyway). Beside it: the MCP server's
  list of known out-of-date reasons gained `exports` and `dependencies`, the second missing
  since the reason was added. The card's "Tries: 1 — 1 green" counted the old try as green
  with no word that it is of an older plan: fixed 2026-12-09 ("1 green of an older plan").

## "Do it All" (the person, 2026-11-17): the milestone after the lz4 run

The person's shape, kept as stated: three steps. **Load the program** (Map, Configure, Accept
program, Scan, Plan). **The harness and the model propose for review**: the plan, a risk list per
piece, the decisions only the person can make asked in rounds with a recommended answer each,
the rough cost, and the model's forecast of what comes out. **Execute and return the agreed
product**: every pending piece in plan order (test program, Rust, Accept), the link into one
program, and a report: what changed, what ran, what stayed and why, and the harness's and the
model's determination of what the transitioned product looks like, with its honest limits.

Design points agreed in the conversation:
- It is the cockpit pressing its own Enter with one review stop, not a new machine.
- It must stop well: at the first refusal, red judge or stale plan it writes the report as it
  stands and hands back to the cockpit, the piece selected and the way out on the card. The
  report is written at every stop, not only at the end.
- The report renders the ledger (attempts, traces, plan, decisions) plus one paragraph of the
  model's judgment on top. A run record names the run: start, the decisions taken at the
  review, each piece's outcome, where it stopped and why, the report. That record is what a
  person shares, and the cockpit on the same target is the way back to hands-on.
- A budget and a checkpoint per wave; the cost said at the review step before "go".
- Prove before planning: build it once one target has gone through by hand without a wall.

Order of building: (1) "Run the plan": every pending piece in order with the chat's model,
stopping at the first wall or at the end of a wave, with the report; (2) the review page and the
rounds of questions; (3) the run record and the shareable report.

Added the same day, on what a stopped run may do by itself:
- **What it may touch.** The Rust (repairs, steers, new tries: the loop itself) and the
  migration's own records (plan, ledger, a piece set aside). Never the harness: a run that
  patches its own judge to pass a wall is the one failure we must not have; a harness wall is a
  hand-back with the log and a bug report, fixed in a development session with the gates, and
  the run resumes as a new run naming the harness build. Never the C program: it is the truth
  the judge compares against; the only knob is configuration (flags, defines, what counts as
  the program), decided at the review step.
- **Stops have kinds, and a policy per kind set once at the review**, not a question at each
  stop (unattended, nobody answers): red judge → steer up to N, then set aside and go on with
  the wave; refusal (the contract is wrong) → wait; stale plan → refresh, go on only if no piece
  changed; harness error → wait, bug report written; budget reached → wait; end of a wave →
  report, then go on or wait as chosen. "Have another agent debug and keep going" is a policy,
  and only ever the Rust kind of fix. Anything outside the table stops.
- **Accept.** A chat try is never promoted by itself today. In this mode the agreement is at
  the review, so accepting green pieces during the run may be automatic when the person said
  so there; the final product still comes back for review; every try stays in the ledger.

## Small open items (rechecked against the code on 2026-10-18)

- **What a command changed is not on the screen (the person, 2026-11-28).** After Refresh the
  plan recorded u-xxhash's built names, the cockpit said only "Refresh the plan — done (0 s)";
  the one line that mattered ("this build puts LZ4_ in front of its 19 function names …") was in
  the log and behind Details. The person ran it twice and reported "I don't see any new line".
  Wanted: after Scan and Refresh the plan, the status line carries the command's own change
  line (or "no changes"), one plain line. Also seen the same day: `plan`'s closing "next" line
  names `gen-driver u-util`, a blocked piece.

- The ask prompt still asks for fields "in this order" (crates/harness-llm/src/projectask.rs);
  nothing checks the order. Keep it, or drop it and re-record the trace keys.
- Ask's answer line says "in <program> it did not link"; it could add "when the map was made" like
  its neighbour.
- `project accept` link-checks every program again (as long as a map); the link check compiles its
  own objects instead of reusing the map's.
- The map's sandbox profile does not yet limit its reads to an allow-list (PROJECT-MAP-DESIGN §8).
- `state status` builds an include resolver per unit without caching reads (slow on tools with
  many units).
- Attempts, driver validation, `perf`, `bench`, `promote` and `gen-driver` still hash the facts'
  include closure, not the resolver's (safe direction: an attempt shows unbound).
- About 70 recursive tree walks remain in harness-scan (lint, interface, mutate).
- The driver-validation record carries no configuration entry.
- The committed B01 `read_scalefactors_lib` verdict holds the old boundary digest (status does not
  compare it).
- A test in crates/harness-tui/src/view.rs pins a made-up "all 8 checks passed" idle line.

- **Fixed 2026-11-27 (it cost the person a real question on u-lz4frame): while the chat answers a
  hand-off, the piece says "the chat is answering"** on its row, title, card, Next step, hint and
  About line, and names no file or command; the old words return when the chat's turn is over
  (`App::chat_answering`, `UnitState::ChatAnswering`). Not seen on a real run yet. Left: when
  the chat's answer sits in the review dialog the piece says "waiting for your answer", where
  "review the chat's answer" would be exact.

- **A possible defect in lz4's own C, found by the chat while writing u-lz4frame's test program
  (2026-11-27, unverified):** when an allocation fails inside `LZ4F_compressBegin` (custom
  allocator), the C leaves its internal context NULL and the next `compressBegin` on the same
  context dereferences it. The test program now stops using a context after a failed begin
  (match, not right). To check against lz4's source and, if real, report upstream.

## Once per checkout

The adoption tokens are not committed, so a fresh checkout or worktree asks once:
`harness state status --target targets/zopfli --adopt`. The bench adopts its suite by itself
(`bench check … --adopt`).

## Environment

- The harness binaries are not installed: put a worktree's `target/debug` first on PATH.
- `bench check --replay` needs the gitignored `targets/tractor/.scorer-vendor/` and `.bench/`
  (the person copies them with `cp -cR`; the agent is refused) and a quiet machine; expect
  198 reproduce, 2 expected divergences, 0 problems (about 28 minutes).
- How sessions work here (hand-offs, reviews, mutation checks, driving the cockpit headless,
  the live chat tests): docs/AGENT-BRIEFING.md §18.
- The `explain-card` snapshot (harness-tui, `the_hint_line_says_what_the_selected_row_is`)
  lists a piece's tries by their files' times to the second: a fixture copy that straddles
  a second boundary under load reorders them. Seen once, 2026-12-03; rerun it alone.
- Known flaky tests under load; rerun one alone before calling it a failure:
  `chat::tests::an_exited_leaders_pipes_are_read_first`, `golden_dialog_before_and_after_arming`
  and `the_ready_line_invites_a_click_only_when_one_answers` (harness-tui), chat_e2e's
  `a_deaf_or_stopped_runtime_is_ended_on_quit` and `a_request_is_reviewed_run_and_answered`,
  harness-core's `a_reader_never_makes_a_writer_fail`. Seen 2026-12-09 while the person's
  plan run shared the machine: chat_e2e's `quit_term_and_hup_end_the_chats_group` ("timed
  out waiting for the chat's runtime"; passed alone). `a_recorded_round_is_played_through`
  failed once the same way and was a real rounding mismatch (0.97 s: "1.0 s" raw, "0 s" in
  words): fixed.
- About 75 merged `worktree-agent-*` branches remain, each checked out in a worktree under
  `.claude/worktrees/` that the desktop app made; the app's own worktree cleanup removes them
  (a plain `git branch -d` refuses a checked-out branch).
