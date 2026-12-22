# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit; a day's diary
belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 is whole in `docs/history/`: searched.

## Where things stand (2026-12-22)

- **The journey runs end to end, in the cockpit and on the command line:** from the map to
  the judge, the piece holding `main` last, real inputs and `harness export`; `harness run` takes
  the whole plan, `harness demo` shows a first minute with no model.
- **`docs/STATUS.md` is the honest count** of what was run and what never was: keep it
  current when a number changes. cmark and cJSON whole; lz4 8 of 10; zstd 39 of 46.
- **zstd** (`DECISIONS.md`, 2026-12-19, the four of 2026-12-21, 2026-12-22): its largest file is
  cut into nine parts by `harness plan`; all nine have a test program, 5, 7, 8 and 9 are in Rust.
  All green and current; the same result as the all-C program on 5,784 runs with 39 pieces.
  Still in C: parts 1, 2, 4 (refused through a fault of ours, parked: hand out none of their
  repair questions), 3 and 6 (held), `u-fileio` (signals), `u-zstdcli` (`main`, environment): the
  last two wait for the person's yes, which the tool can now record (`harness allow`).
- **Built and in review, NOT on main, so not done:** the memory-checker fix. Tried on a COPY of the
  zstd run only (42 of 46 there); the real run stands at 39.
- **The plans behind the list below**, in `docs/reviews/`: 2026-12-16 (`…-where-we-stand.md`) and
  2026-12-18 (`…-ours-against-rust-anything.md`: five things to borrow; the licence).
- Tests on main (gate `q39`, clean): core 511, llm 424, oracle 769, cli 294, tui 996, mcp 101;
  harness-scan 157 (not in the gate's list: `cargo test -p harness-scan`).

## Next, in order

1. **Land the memory-checker fix:** the review of its second round (the join with what is on main
   now), the gate (next tag `q40`), the push. `DECISIONS.md`: 2026-12-21, the night; 2026-12-22.
2. **The real zstd run, ONLY after the person answers** (the two questions below), in this order:
   the switch; `verify --behind`; measure the test programs of parts 1, 2, 3, 4 and 6 again;
   `migrate` on parts 1, 2 and 4 (their kept answers, no model); writers for parts 3 and 6; the
   two permissions; `u-fileio`; `u-zstdcli` last.
3. **`u-timefn`'s repair:** its Rust can read a time of exactly 0, the C never does. A re-check may
   turn it red; the tool then writes the repair question: hand that one out.
4. **What the writers of the parts met**, one task: the 16,384-token reply limit is tight; the
   question for a part does not say what sibling parts' functions require, nor whether a test
   program may repeat a struct defined only in the `.c`; it says asserts are live (off here);
   "-O0 against -O2" shows no line; no way to align a buffer to 64 bytes; no `opaque` allocator.
   SWITCH POINT for the limit: it is design, ask the person for high effort.
5. **Left of zstd:** `u-pool`'s Rust never drops its locks (a small leak); the cockpit's actions for
   missed bugs; `u-benchzstd`'s recorded answer refused when judged again.
6. **`harness run` on a real program with a live model**: never done (zstd: the hand-off, one
   piece at a time). Its per-step lines still say unit, attempt and oracle.
7. **Scale.** NOT measured again since the map compiles files side by side: the 3,000-file probe
   (`devtools/scale-probe/`; map was 550 s, accept 837 s). Each library carries 16.5 MB of std.
8. **Structure**, left: a few `view/tests/` remove their folders by hand; typed messages for the
   three lines the cockpit matches; advice chosen by an error's words (`view.rs`); a "to check"
   cell on the start screen. Left alone: see the review.

## Waiting on the person

- **Asked 2026-12-16, not answered, DO NONE OF IT BEFORE THEY ANSWER:** add the two licence
  texts `Cargo.toml` names (MIT and Apache-2.0; which name on the copyright line)? Say
  "macOS only, for now" in the README? May the cockpit or the command call a model itself?
- **Asked 2026-12-22, not answered, RECORD NEITHER BEFORE THEY DO:** (a) their yes, on the zstd
  trial, for `u-zstdcli` to read the environment and `u-fileio` to handle signals (`harness allow
  <piece>` shows what each means); (b) zstd's switch `ZSTD_ASAN_DONT_POISON_WORKSPACE` in the
  memory-checker builds. Its cost, in the tool's words: "the checker may no longer see what the C
  marks for it itself, so a fault there may go unseen".
- **Asked 2026-12-21, not answered:** should `CLAUDE.md`'s hand-off line name
  `claude-opus-5-6`, as the writers report, in place of `claude-opus-5-5`?
- **Leftovers, not asked yet, so kept:** the builders' worktrees, four of another session, an empty
  `/tmp/x`; downloads: `guide-check-2026-12-18/`, `zstd-run2/`, `ruharness-bin-q16/` to `-q22/`.
- **Told 2026-12-18, not answered:** a builder's slip left one entry in their trusted projects
  (`adopted.toml`, the path ending `…cc4c4eee7/target/run-scratch/demo`): harmless, not removed.
- **Also not asked yet:** "Find risky patterns" off the menu? The README's animation on GitHub
  (never checked). The PHP trial's image (1.53 GB): theirs to remove.
- **Their own steps on `~/cmark-map`** (they run them; a session only reads that folder, and
  never while a run is live): pull and reinstall; Speed with the hard input; "Make it
  faster" on `u-scanners`; wrong-use scenarios through the chat; then `u-main`, real inputs,
  write the program. The commands: the history file, "THE PERSON'S OWN LAST STEPS".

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
8. 2026-12-16. `docs/IDEAS.md` holds the old kickoff's ideas, sorted; most useful to a
   stranger, not built: the card says how much `unsafe` the Rust holds.
9. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
   session's to design (history file, "STILL TO DESIGN"). zstd's were never run.
10. 2026-12-15. The revision dialog floats one column inside the frame. The map says "did not link"
    of a test with a C++ file; "0 passed, 0 failed" must never read as a pass.
11. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; one install step for three programs.
12. 2026-11-28. After Scan and "Refresh the plan" the status line does not carry the command's own
    change line; `plan`'s closing "next" line can name a blocked piece; while the chat's answer
    sits in the review dialog the piece says "waiting for your answer".
13. 2026-11-27. A possible fault in lz4's own C (`LZ4F_compressBegin` after a failed
    allocation), unverified: check against lz4's source and report upstream if real.
14. 2026-12-16. Answering the second turn of a hand-off judges the first turn's answer again:
    a first turn that timed out costs its 120 seconds again on every resume.
15. 2026-12-16. A trial change that reads past an array is caught on one run and not on the
    next (zopfli, `BoundaryPMFinal`): a count near the pass mark could flip.
16. 2026-12-16. The Rust request shows `&raw const` only, not `&raw mut`; nor does it say that a
    callback that is also a wrapper follows both sentences.
17. 2026-12-16. The testing guide's cockpit walk (Steps 12.24 to 12.27) lacks the one-step accept.
18. 2026-12-22. The file cut (`DECISIONS.md`, "Known limits"): the lost-record message should say
    to run `harness plan` first; two untested cases; past 2,000 inputs the rest are not run.
19. 2026-12-22. Cockpit: a piece in Rust whose measure no longer counts and cannot be made again
    stops "Write the Rust program" until the tool is mended; the terminal's `export` writes it.
20. Linux: the test job has been red since September. A decision for the person, not a task.

## Working here

- **Review before the gate:** a change to whether a verdict is current, what a piece is permitted,
  or what the person is told is first read by an independent reviewer; push when both clear it.
- **A change that adds a state many places read** gets, in its FIRST brief, the rule in a sentence
  and the order to list every reader of it (`DECISIONS.md`, 2026-12-22: four rounds without).
- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; about 23
  minutes for all six crates; in the background, under `nice`; never two at once in one checkout;
  read every line before pushing; `request_keep_awake` holds off the laptop's sleep). After a push,
  copy `harness`, `harness-tui` and `harness-mcp` from `target/debug/` to the downloads folder's
  `ruharness-bin/`, never while a run uses them. Touch no crate source while it runs: a file newer
  than the built program makes harness-mcp's tests refuse. Timed tests that fail under load are
  re-run alone: tui `chat_e2e`, `three_screens_in_four_themes`,
  `an_exited_leaders_pipes_are_read_first`, `the_hint_line_says_what_the_selected_row_is`; core
  `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`,
  `full_pipeline_on_zopfli`, `an_ignored_sighup_stays_ignored_when_detached`,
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
  (check the name is free); an Opus subagent answers "from the request alone" (effort high). A writer
  is never told why an answer was refused; a piece refused by our fault waits; keep their notes.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt`. `bench check
  --replay` needs the gitignored `targets/tractor/.scorer-vendor/` and `.bench/` (the person
  copies them) and a quiet machine: 198 reproduce, 2 expected divergences, about 28 minutes.
