# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit; a day's diary
belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 is whole in `docs/history/`: searched.

## Where things stand (2026-12-22)

- **The journey runs end to end, in the cockpit and on the command line,** from the map to `harness
  export`; `harness run` takes the whole plan, `harness demo` shows a first minute with no model.
- **`docs/STATUS.md` is the honest count:** keep it current. cmark and cJSON whole; lz4 8 of 10.
- **zstd, 39 of 46** (`DECISIONS.md`, 2026-12-19 to 2026-12-22): its largest file is cut into nine
  parts by `harness plan`; all nine have a test program, 5, 7, 8 and 9 are in Rust. All green and
  current; the same result as the all-C program on 5,784 runs with 39 pieces. Still in C: parts 1,
  2, 4 (each has a kept answer, not judged yet: hand out none of their old questions), 3 and 6 (no
  Rust yet), `u-fileio` (signals), `u-zstdcli` (`main`, environment). All seven can move, and are
  held until the person answers.
- **On main, and in the trial's programs** (gate `q42`): the memory-checker fix and its two
  follow-ups. On COPIES, with zstd's switch set, one `harness run` takes it to 42 of 46; that does
  not count. **In review, NOT on main:** the work on the questions the writers get (Next, 1).
- **The plans behind the list below**, in `docs/reviews/`: 2026-12-16 (`…-where-we-stand.md`) and
  2026-12-18 (`…-ours-against-rust-anything.md`: five things to borrow; the licence).
- Tests on main (gate `q42`, clean): core 532, llm 429, oracle 791, cli 325, tui 1002, mcp 102;
  harness-scan 157 (not in the gate's list: `cargo test -p harness-scan`).

## Next, in order

1. **Land the question work** (`DECISIONS.md`, 2026-12-22, the morning and the afternoon): join it
   with main, the reviewer's read, gate `q43`, push. With it, the memory-checker builder's last
   small round (a run of the C that was cut off is never the Rust's fault). **Before its programs
   replace the trial's:** put them in a staging folder, read the trial's status with them and
   compare it with `zstd-logs/status-44.log`.
2. **The real zstd run, ONLY after the person answers** (the two questions below): set the switch;
   ONE `harness run` (it measures parts 1, 2, 3, 4 and 6 again and judges the kept answers of 1, 2
   and 4 itself); `harness verify --behind`; writers for parts 3 and 6 (let the run reach part 6
   before a writer answers it; each gets a new question beside its old one: hand the writer the path
   the run prints); the two permissions; `u-fileio`; `u-zstdcli` last.
3. **Clock pieces judged on twenty runs,** as threaded ones are: decided, not built. It leads to
   `u-timefn`'s repair (its Rust can read a time of exactly 0): when red, hand out its question.
4. **"Made elsewhere" by a list of what THIS computer made.** Today the tool lists what came with a
   project, so a verdict changed after the adoption reads as made here.
5. **Left of zstd:** a hand-off run that first does all the work that asks no model, and only then
   stops at its questions; a compiler that runs out of time as a note, not a result; `u-pool`'s Rust
   never drops its locks (a small leak); the cockpit's actions for missed bugs; `u-benchzstd`'s
   recorded answer refused when judged again.
6. **`harness run` on a real program with a live model**: never done (zstd: the hand-off, one piece
   at a time). Its per-step lines still say unit, attempt and oracle.
7. **Scale.** NOT measured again since the map compiles files side by side: the 3,000-file probe
   (`devtools/scale-probe/`; map was 550 s, accept 837 s). Each library carries 16.5 MB of std.
8. **Structure**, left: a few `view/tests/` remove their folders by hand; typed messages for the
   three lines the cockpit matches; advice chosen by an error's words (`view.rs`); a "to check" cell
   on the start screen. Left alone: see the review.

## Waiting on the person

- **Asked 2026-12-16, not answered, DO NONE OF IT BEFORE THEY ANSWER:** add the two licence
  texts `Cargo.toml` names (MIT and Apache-2.0; which name on the copyright line)? Say
  "macOS only, for now" in the README? May the cockpit or the command call a model itself?
- **Asked again and again through 2026-12-22, not answered, RECORD NEITHER BEFORE THEY DO:** (a)
  their yes, on the zstd trial, for `u-zstdcli` to read the environment and `u-fileio` to handle
  signals (`harness allow <piece>` shows what each means); (b) zstd's switch
  `ZSTD_ASAN_DONT_POISON_WORKSPACE` in the memory-checker builds. Its cost, in the tool's words:
  "the checker may no longer see what the C marks for it itself, so a fault there may go unseen".
- **Asked 2026-12-21, not answered:** should `CLAUDE.md`'s hand-off line name
  `claude-opus-5-6`, as the writers report, in place of `claude-opus-5-5`?
- **Leftovers, not asked yet, so kept:** the builders' worktrees, four of another session, an empty
  `/tmp/x`; downloads: `guide-check-2026-12-18/`, `zstd-run2/`, `ruharness-bin-q16/` to `-q22/`.
- **Told 2026-12-18, not answered:** a builder's slip left one entry in their trusted projects
  (`adopted.toml`, the path ending `…cc4c4eee7/target/run-scratch/demo`): harmless, not removed.
- **Also not asked yet:** "Find risky patterns" off the menu? The README's animation on GitHub
  (never checked). The PHP trial's image (1.53 GB): theirs to remove.
- **Their own steps on `~/cmark-map`** (a session only reads that folder, never while a run is
  live): pull and reinstall; Speed with the hard input; "Make it faster" on `u-scanners`; wrong-use
  scenarios through the chat; then `u-main`, real inputs, write the program (history file, "THE
  PERSON'S OWN LAST STEPS").

## Open items (dated; at most 20)

1. 2026-12-19. zstd, unverified: two writers said `FSE_BUILD_CTABLE_WORKSPACE_SIZE` is two
   bytes short when the highest symbol number is odd. Check by a run before a word upstream.
2. 2026-12-19. From the writers' notes (`zstd-logs/WRITER-NOTES.md`): how a C enum crosses into
   Rust; buffer lengths never stated; "rest of the" voids a reply from inside a comment;
   hazards read "none recorded"; `eprint!` cannot write a file name that is not UTF-8.
3. 2026-12-19. A thread piece whose own C names hold the letters `env` cannot be moved (the
   thread rule reads the text). 70 functions of `xxhash.h` the features map cannot read.
4. 2026-12-16. What three stand-ins said the memory rules leave open (pointer fields between
   structs, where the C structs live, who owns a string's text): `DECISIONS.md`, 2026-12-16.
5. 2026-12-16. At the memory module's next change of text: the outgoing digest into
   `PAST_CMEM_RS_DIGESTS`; `place` takes any `T`, and a misaligned block is given back.
6. 2026-12-16. cJSON's very first Rust passes the newest test program though it failed the one
   before it (values the caller allocated): not looked into.
7. 2026-12-17. "Run the plan?" could name the chat's model and what the pieces done cost
   each. A planted bug that never ends costs 20 s (a 10 s limit paid twice).
8. 2026-12-16. `docs/IDEAS.md` holds the old ideas, sorted; first: a card that counts `unsafe`.
9. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
   session's to design (history file, "STILL TO DESIGN"). zstd's were never run.
10. 2026-12-15. The revision dialog floats one column inside the frame. The map says "did not link"
    of a test with a C++ file; "0 passed, 0 failed" must never read as a pass.
11. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; one install step for three programs.
12. 2026-11-28. After Scan and "Refresh the plan" the status line lacks the command's own change
    line; `plan`'s last line can name a blocked piece; a piece says "waiting for your answer" while
    the chat's answer sits in the review dialog.
13. 2026-11-27. lz4's own C may have a fault (`LZ4F_compressBegin`, failed allocation): check, report.
14. 2026-12-16. Answering a hand-off's second turn judges the first answer again: one that timed out
    costs its 120 seconds on every resume.
15. 2026-12-16. A trial change that reads past an array is caught on one run and not on the next
    (zopfli, `BoundaryPMFinal`): a count near the pass mark could flip.
16. 2026-12-16. The Rust request shows `&raw const` only, not `&raw mut`; nor does it say that a
    callback that is also a wrapper follows both sentences.
17. 2026-12-16. The testing guide's cockpit walk (Steps 12.24 to 12.27) lacks the one-step accept.
18. 2026-12-22. The file cut (`DECISIONS.md`, "Known limits"): the lost-record message should say
    to run `harness plan` first; two untested cases; past 2,000 inputs the rest are not run.
19. 2026-12-22. Cockpit: a piece in Rust whose measure no longer counts and cannot be made again
    stops "Write the Rust program" until the tool is mended; the terminal's `export` writes it.
20. Linux: the test job has been red since September. The person's decision, not a task.

## Working here

- **Review before the gate:** a change to whether a verdict is current, what a piece is permitted,
  or what the person is told is first read by an independent reviewer; push when both clear it.
- **A change that adds a state many places read,** or a line that promises no model or no cost, gets
  in its FIRST brief the rule in a sentence and the order to list every reader of it.
- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; 23 to 35
  minutes for all six crates; in the background, under `nice`; never two at once in one checkout;
  read every line before pushing; `request_keep_awake` holds off the laptop's sleep). After a push,
  copy `harness`, `harness-tui` and `harness-mcp` from `target/debug/` to the downloads folder's
  `ruharness-bin/`, never while a run uses them (NOT the question work: Next, 1). Touch no crate
  source while it runs: a file newer than the built program makes harness-mcp's tests refuse. Timed
  tests that fail under load are re-run alone: tui `chat_e2e`, `three_screens_in_four_themes`,
  `an_exited_leaders_pipes_are_read_first`, `the_hint_line_says_what_the_selected_row_is`; core
  `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`, `full_pipeline_on_zopfli`,
  `an_ignored_sighup_stays_ignored_when_detached`,
  `with_the_memory_grant_kept_memory_is_asked_for_end_to_end`,
  `a_signal_during_a_map_leaves_no_scratch_folder`.
- **Scratch copies** (all under `~/code/ruharness-test-downloads/`; a copied project needs
  `RUHARNESS_ADOPTED=<its trust file>` on each command): `zstd-run` (tool `t-zstdcli`, trust
  `zstd-run-adopted.toml`; `zstd/` is the untouched download; `zstd-logs/` holds every log,
  the writers' notes and brief, and `q.sh`, `m.sh`, `h.sh`, which run one harness command at
  a time under a lock), `cjson-mem`, `cjson-mem2`, `cmark-speed`, `cjson-memproof/`.
  Programs built from downloads run in `sandbox-exec`.
- **Pictures:** `devtools/screens/make.py` (its README has the line). Nothing runs the
  scenes: run it after a change to the journey's words, or a scene breaks unseen.
- **Hand-offs:** `--provider external --model <the model that answers>` (on 2026-12-21
  `claude-opus-5-6`); the tool writes `<key>.request.json` and waits for `<key>.response.json`
  (check the name is free); an Opus subagent answers "from the request alone" (effort high). It
  is never told why an answer was refused; a piece refused by our fault waits; keep their notes.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt`. `bench check
  --replay` needs the gitignored `targets/tractor/.scorer-vendor/` and `.bench/` (the person
  copies them) and a quiet machine: 198 reproduce, 2 expected divergences, about 28 minutes.
