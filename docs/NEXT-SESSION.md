# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit and its line
here goes; a day's diary belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 (2,634
lines) is kept whole in `docs/history/`: not read at the start, searched by keyword.

## Where things stand (2026-12-21)

- **The journey runs end to end, in the cockpit and on the command line:** map, say how the
  project is built, accept a program, scan, plan, test program, Rust, judge, the piece holding
  `main` last, real inputs, `harness export`; `harness run` takes the whole plan, `harness
  demo` shows a first minute with no model, the cockpit opens on a start screen.
- **`docs/STATUS.md` is the honest count** of what was run and what never was: keep it
  current when a number changes. cmark and cJSON whole; lz4 8 of 10; zstd 34 of 38.
- **zstd** (`DECISIONS.md`, 2026-12-19 and both entries of 2026-12-21): all 34 re-checked
  green, the same result as the all-C program on 5,752 runs. Still in C: `u-zstdmt_compress`
  (accepted, then turned back: its result varies from run to run); `u-zstd_compress` (too large
  for one answer); `u-fileio` (signals); `u-zstdcli` (holds `main`, reads the environment).
- **In flight when this was written, not done:** runs repeated for a piece that uses threads
  (item 2, first point); a trial of cutting a large C file into several that are the same
  program (second point); the test-program question following the build, and the Rust question
  saying what to do with a C lock.
- **The plans behind the list below** (both in `docs/reviews/`): the review of 2026-12-16
  (`…-where-we-stand.md`) and the outside assessment of 2026-12-18
  (`…-ours-against-rust-anything.md`: a larger program, done; five to borrow; the licence).
- Tests on main (gate `q30`): core 483, llm 398, oracle 731, cli 259, tui 981, mcp 99;
  harness-scan 135 (not in the gate's list: `cargo test -p harness-scan`).

## Next, in order

1. After each push, copy `target/debug/harness`, `harness-tui` and `harness-mcp` to
   `~/code/ruharness-test-downloads/ruharness-bin/`, never while a run is using them.
2. **What zstd needs next** (`DECISIONS.md`, 2026-12-21, the later part, "Next"), in this
   order. SWITCH POINT: from the second point on this is design, ask the person for high effort.
   - *A piece whose result varies:* the work in flight lands (green only if every run agrees).
     Check `u-pool`, `u-fileio_asyncio`, `u-cover`, `u-fastcover` again with the repeats, then
     repair `u-zstdmt_compress` through the tool. Not before: one lucky run would pass it.
   - *A file too large for one answer* (`u-zstd_compress`, about 235,000 tokens against a limit
     of 180,000): the trial decides how.
   - *Signals and the environment* in the tool's own module, for `u-fileio` and `main`'s piece.
   - *Planted bugs for code in a header:* `u-xxhash`'s test program was never measured.
   - *The reply limit* (16,384 tokens): both large pieces came close, no room for a repair.
   - *The memory module's functions* lack the `opaque` argument zstd's custom allocators take.
   - *The cockpit's actions for missed bugs* (measure again, ask for a stronger test program,
     see them); the question for a stronger one shows every miss.
   - *Owed to the person:* `u-dibio`'s missed bugs, each with its line of C, for their ruling.
   - Smaller: `u-zstd_common`, `u-dibio`, `u-benchzstd` are refused when their recorded answers
     are judged again (being looked into); the questions' faults still open (both entries of
     2026-12-21); benchmark and training modes cannot be named; stderr lines on a timer.
3. **`harness run` on a real program with a live model**: never done (zstd: the hand-off, one
   piece at a time). Its per-step lines still say unit, attempt and oracle.
4. **Tests remove the folders they make**, left: a few sites in `view/tests/` remove by hand;
   `three_screens_in_four_themes` fails by time under load.
5. **Scale.** The map compiles several files at once and keeps its objects (zstd: 21 to
   30 s). NOT measured again: the 3,000-file probe (`devtools/scale-probe/`; map was
   550 s, accept 837 s). Each library still carries Rust's standard library, 16.5 MB.
6. **Structure**, left: typed messages for the three lines the cockpit matches; advice
   chosen by searching an error's words (`view.rs`). The start screen: a cell of its own
   for "to check".

Left alone (the review says why): pieces side by side, `migrate.rs`'s size, Linux.

## Waiting on the person

- **Asked 2026-12-16, not answered, DO NONE OF IT BEFORE THEY ANSWER:** add the two licence
  texts `Cargo.toml` names (MIT and Apache-2.0; which name on the copyright line)? Say
  "macOS only, for now" in the README? May the cockpit or the command call a model itself?
- **Asked 2026-12-21, not answered:** should `CLAUDE.md`'s hand-off line name
  `claude-opus-5-6`, as the writers report, in place of `claude-opus-5-5`?
- **Leftovers, not asked yet, so kept:** the builders' worktrees, four old worktrees of another
  session, an empty file left by accident at `/tmp/x`, and in the downloads folder
  `guide-check-2026-12-18/`, `zstd-run2/` and `ruharness-bin-q16/` to `-q22/`.
- **Told 2026-12-18, not answered:** a builder's slip left one entry in their list of
  trusted projects (`~/Library/Application Support/ruharness/adopted.toml`, the `[[root]]`
  whose path ends `agent-a71e8126cc4c4eee7/target/run-scratch/demo`): harmless, not removed.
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
5. 2026-12-16. At the memory module's next change of text: add the outgoing digest to
   `PAST_CMEM_RS_DIGESTS`; say `place` takes any `T` and a misaligned block is given back.
6. 2026-12-16. cJSON's very first Rust passes the newest test program though it failed the one
   before it (values the caller allocated): not looked into.
7. 2026-12-17. "Run the plan?" could name the chat's model and what the pieces done cost
   each. A planted bug that never ends costs 20 s (a 10 s limit paid twice).
8. 2026-12-16. `docs/IDEAS.md` holds the old kickoff's ideas, sorted; most useful to a
   stranger, not built: the card says how much `unsafe` the Rust holds.
9. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
   session's to design (history file, "STILL TO DESIGN"). zstd's were never run.
10. 2026-12-15. The revision dialog floats one column inside the frame. The map says a test
    "did not link" when one of its files is C++; "0 passed, 0 failed" must never read as a pass.
11. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; one install step for three programs.
12. 2026-11-28. After Scan and "Refresh the plan" the status line does not carry the command's
    own change line; `plan`'s closing "next" line can name a blocked piece; while the chat's
    answer sits in the review dialog the piece says "waiting for your answer".
13. 2026-11-27. A possible fault in lz4's own C (`LZ4F_compressBegin` after a failed
    allocation), unverified: check against lz4's source and report upstream if real.
14. 2026-12-16. Answering the second turn of a hand-off judges the first turn's answer again:
    a first turn that timed out costs its 120 seconds again on every resume.
15. 2026-12-16. A trial change that reads past an array is caught on one run and not on the
    next (zopfli, `BoundaryPMFinal`): a count near the pass mark could flip.
16. 2026-12-16. The Rust request shows `&raw const` only (a stand-in needed `&raw mut`), and
    does not say that a callback that is also a wrapper follows both sentences.
17. 2026-12-16. The testing guide's cockpit walk (Steps 12.24 to 12.27) lacks the one-step accept.
18. Linux: the test job has been red since September. A decision for the person, not a task.

## Working here

- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; about
  23 minutes for all six crates; in the background, under `nice`; never two at once in one
  checkout; read every line before pushing; `request_keep_awake` holds off the laptop's
  sleep). Touch no crate source while it runs: a file newer than the built program makes
  harness-mcp's tests refuse. Timed tests that fail under load are re-run alone: tui `chat_e2e`,
  `an_exited_leaders_pipes_are_read_first`, `the_hint_line_says_what_the_selected_row_is`;
  core `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`,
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
  (check the name is free first); an Opus subagent answers "from the request alone" (effort
  high). A writer is never told why an answer was refused; a piece refused by a fault of ours
  is set aside until the fault is fixed; keep the writers' notes.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt`. `bench check
  --replay` needs the gitignored `targets/tractor/.scorer-vendor/` and `.bench/` (the person
  copies them) and a quiet machine: 198 reproduce, 2 expected divergences, about 28 minutes.
