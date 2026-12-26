# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit; a day's diary
belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 is whole in `docs/history/`: searched.

## Where things stand (2026-12-26)

- **The journey runs end to end, in the cockpit and on the command line,** from the map to `harness
  export`; `harness run` takes the whole plan, `harness demo` shows a first minute with no model.
- **`docs/STATUS.md` is the honest count:** keep it current. Whole: cmark, cJSON, zstd; lz4 8 of 10.
- **zstd, 46 of 46**, checked and written out again (`q58`). 48 scenarios (the limit); 29,520 runs, which
  are 820 files in 36 forms, 7,078 ending in the same error on both sides; nothing differs. Say with it:
  the session wrote the scenarios and inputs; the scenarios and the 7,200 watched runs were seen to run
  914 of 1,563 functions, and none in the files of four pieces; `unsafe` used 2,130 times in code; most
  options never compared; no signal, no review by a person. The critic: `docs/reviews/2026-12-23-…`.
- **zstd's own tests pass with the Rust** (`harness own-tests`, gate `q55`): its main script (default
  form, 55 sections) and all 64 command-line tests, as with the C, and not with a stand-in that only
  fails. That counts exit codes, six runs, one Mac; no large-data tests, fuzzers or library tests.
- **Newest gate, `q58`:** what the build of the benchmark's scorer starts is ended with it, in a confinement of its
  own; no piece may be a procedural macro. NOT clean in one line: a test of `harness-oracle` failed (Next, item 4);
  that crate was clean when run again on the same commit. zstd as before; the real scorer built, three cases run.
- **Before it:** a run that may be alive keeps its folders (`q57b`); a test program's processes end with its run, the
  compilers' do not (`q57`); programs under test run where all is refused by default, the tools not (`q56`).
- **The trial runs the `q58` build.** Never an older one: its records would not be read.
- **Older plans**, in `docs/reviews/`: `2026-12-16-where-we-stand.md`, `2026-12-18-ours-against-rust-anything.md`.
- Gate `q58` (`27ac41fb`): core 634, llm 490, oracle 945 (run again), cli 385, tui 1,026, mcp 102, scan 160, detect 13.

## Next, in order

1. **Round `q59`** is built, not on `main` (branch `q59`, its builder's worktree); two fresh reviewers sent it back for
   a status line that said more than the record holds; a second mend, with a test of every line the code can print
   against what each phrase may claim, is being tested; then a third; no gate before a yes. `state status` gets a line
   each for the check on real inputs and own tests; both reports go on the adoption list; `harness run` makes the first
   again for a report not made here; `own-tests run` keeps no result that came with a project or whose suite is gone.
2. **Speed on zstd, if the person asks for it:** `harness perf` on real files first (`DECISIONS.md`, `q55`).
3. **After `q59`, `q60`,** the exported README: a row for own tests; a report with no run at all, which it would call
   "all agree"; `harness run` writes the program where no run on real inputs could be compared, and the cockpit
   refuses in the same case. **Then `q61`,** the cockpit's action and line ("Run my project's own tests").
4. **The confinements:** tool, map, score turned too (with `fsgetpath`), and the scorer's build: what the tools' rules
   leave open is open to fetched code there; the harness's own tests' door (`ruharness-turns-…`); `/dev/tty`'s and
   `/dev/console`'s extended attributes; own-tests too, widened by need. **Next time in `harness-oracle`** (`q58`'s
   entry): mend the test `stale_launchers_go_but_never_one_in_use`, an open fault (ask again for a short while); stale
   comments (`heldrun.c`'s head, above `PLAIN_REFUSALS`, `built_helper`); every other tool run's group ended cheaply,
   two older group signals, two helpers' session.
5. **Left of the zstd comparison** (gate `q54`): decompressing what a run before it compressed, the program's
   name, a folder; and, the 48 places being full, `-d` with `-D`, `--patch-from`, `--train-cover`.
6. **The guide's check on the pushed commit,** also when only documents changed after a gate.
7. **The adoption list, two faults** (`DECISIONS.md`, gate `q49`): keep an entry whose folder is missing (now dropped,
   its yeses too); two at once on a NEW project: the second is told `--adopt`, which would delete build folders.
8. **Left of `__FILE__`:** which of two flags gcc takes; files a test program leaves are not looked into.
9. **Still open from zstd's writers:** C's three standard streams as values; `malloc` through a
   helper that zeroes; "logic may not release C memory" where C frees inside the creating call.
   Untested: `run`'s closing re-read; a kept answer beside an old-style request in `migrate`; Linux.
10. **Clock pieces judged on twenty runs,** as threaded ones are: decided, not built.
11. **A hand-off run that first does all the work that asks no model,** then stops at its questions.
12. **`harness run` on a real program with a live model**: never done. It still says unit, attempt.
13. **The tests' waiting:** the cli crate's take about 25 of a gate's 42 minutes.
14. **Scale.** NOT measured since the map compiles files side by side: the 3,000-file probe
    (`devtools/scale-probe/`; map was 550 s, accept 837 s). Each library carries 16.5 MB of std.
15. **Structure**, left: `view/tests/` that remove folders by hand; typed messages for three lines
    the cockpit matches; advice chosen by an error's words (`view.rs`); a "to check" start cell.
16. **Smaller:** `u-pool`'s locks never dropped; the cockpit's actions for missed bugs;
    `u-benchzstd`'s answer refused when judged again; "made elsewhere" by what THIS computer made.

## Waiting on the person

- **Asked 2026-12-16, not answered, DO NONE OF IT BEFORE THEY ANSWER:** add the two licence texts `Cargo.toml` names
  (MIT and Apache-2.0; which name on the copyright line)? May the cockpit or the command call a model itself?
- **To keep or drop, not asked yet,** the session's drafts, as the 32 they kept were: twelve scenarios on
  standard input; three of `dictionary`; `tuning/small-blocks`; the suites file of zstd's own tests (`q55`).
- **Speed on zstd, told 2026-12-25, theirs to decide:** gate `q55`'s entry has the numbers (Next, item 2).
- **Told 2026-12-26, no answer:** end every compiler's run in full too? About 1.2 to 1.4 s a check of a piece
  (reckoned). Round `q58` did the scorer's build, which no check of a piece runs.
- **Leftovers, not asked yet, so kept:** the builders' worktrees and branches (the newest `q59`), four
  of another session; the critic's `/tmp/x` and notes (`critic/` in the session's scratch folder); downloads:
  `guide-check-2026-12-18/`, `zstd-run2/`, `ruharness-bin-q16/` to `-q22/`; three small things at the end of
  gate `q55`'s entry, and what the entries of `q56`, `q57` and `q57b` list.
- **Asked 2026-12-25, not answered:** the temporary folder holds 265,843 entries of our tests (588 MiB):
  remove the 263,366 empty folders with `rmdir`, and see a list of the rest? Nothing goes before a yes.
- **Told 2026-12-18, not answered:** a builder's slip left one entry in their trusted projects
  (`adopted.toml`, the path ending `…cc4c4eee7/target/run-scratch/demo`): harmless, not removed.
- **Not asked yet:** "Find risky patterns" off the menu? README's animation (unchecked); PHP image (1.53 GB).
- **Their own steps on `~/cmark-map`** (a session only reads that folder, never while a run is live): pull and
  reinstall; Speed with the hard input; "Make it faster" on `u-scanners`; wrong-use scenarios through the chat;
  then `u-main`, real inputs, write the program (history file, "THE PERSON'S OWN LAST STEPS").

## Open items (dated; at most 20)

1. 2026-12-19. zstd, by two writers: `FSE_BUILD_CTABLE_WORKSPACE_SIZE` 2 bytes short for an odd highest symbol? Run it.
2. 2026-12-19. From the writers' notes (`zstd-logs/WRITER-NOTES.md`): how a C enum crosses into
   Rust; buffer lengths never stated; "rest of the" voids a reply from inside a comment;
   hazards read "none recorded"; `eprint!` cannot write a file name that is not UTF-8.
3. 2026-12-19. A thread piece whose own C names hold the letters `env` cannot be moved (the
   thread rule reads the text). 70 functions of `xxhash.h` the features map cannot read.
4. 2026-12-16. What three stand-ins said the memory rules leave open (pointer fields between
   structs, where the C structs live, who owns a string's text): `DECISIONS.md`, 2026-12-16.
5. 2026-12-16. At the memory module's next change of text: the outgoing digest into
   `PAST_CMEM_RS_DIGESTS`; `place` takes any `T`, and a misaligned block is given back.
6. 2026-12-16. cJSON's first Rust passes the newest test program, failed the one before (caller's values): not seen to.
7. 2026-12-17. "Run the plan?" could name the chat's model and the cost a piece. An endless planted bug costs 20 s.
8. 2026-12-16. `docs/IDEAS.md` holds the old ideas, sorted; first: a card that counts `unsafe`.
9. 2026-12-25. The cockpit counts pieces three ways: start screen, "that can move", Speed view heading.
10. 2026-12-15. The revision dialog floats one column inside the frame. The map says "did not link"
    of a test with a C++ file; "0 passed, 0 failed" must never read as a pass.
11. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; one install step for three programs.
12. 2026-11-28. After Scan and "Refresh the plan" the status line lacks the command's own change line; `plan`'s
    last line can name a blocked piece; "waiting for your answer" while it sits in the review dialog.
13. 2026-11-27. lz4's own C may have a fault (`LZ4F_compressBegin`, failed allocation): check, report.
14. 2026-12-16. A hand-off's second turn judges the first answer again: 120 s at every resume if it timed out.
15. 2026-12-16. A trial change reading past an array is not caught on every run (zopfli, `BoundaryPMFinal`): a count could flip.
16. 2026-12-16. The Rust request lacks `&raw mut`, and that a callback that is also a wrapper follows both sentences.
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
- **"All", "every", "never" or "wherever" about what was compared** is written only beside a list of
  every record that could contradict it; otherwise it is not written.
- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how and names the eight crates; about
  45 minutes; in the background, under `nice`; never two at once in one checkout; read every line before pushing;
  `request_keep_awake` holds off the laptop's sleep). After a push, copy `harness`, `harness-tui` and `harness-mcp`
  from `target/debug/` to the downloads folder's `ruharness-bin/`, never while a run uses them. Touch no crate source
  while it runs: a file newer than the built program makes harness-mcp's tests refuse. Timed tests that fail under
  load are re-run alone: tui `chat_e2e`, `three_screens_in_four_themes`, `an_exited_leaders_pipes_are_read_first`,
  `the_hint_line_says_what_the_selected_row_is`; core `a_reader_never_makes_a_writer_fail`; cli
  `zopfli_measured_end_to_end`, `full_pipeline_on_zopfli`, `an_ignored_sighup_stays_ignored_when_detached`,
  `with_the_memory_grant_kept_memory_is_asked_for_end_to_end`, `a_signal_during_a_map_leaves_no_scratch_folder`.
- **Scratch copies** (all under `~/code/ruharness-test-downloads/`; a copied project needs
  `RUHARNESS_ADOPTED=<its trust file>` on each command): `zstd-run` (tool `t-zstdcli`, trust
  `zstd-run-adopted.toml`; `zstd/` is the untouched download; `zstd-logs/` holds every log, the writers' notes
  and brief, and `q.sh`, `m.sh`, `h.sh`, which run one harness command at a time under a lock), `cjson-mem`,
  `cjson-mem2`, `cmark-speed`, `cjson-memproof/`. Programs built from downloads run in `sandbox-exec`.
- **Pictures:** `devtools/screens/make.py` (see its README): run it after a change to the journey's words.
- **Hand-offs:** `--provider external --model <the model that answers>` (on 2026-12-22
  `claude-opus-5-6`); the tool writes `<key>.request.json` and waits for `<key>.response.json`
  (check the name is free); an Opus subagent answers "from the request alone" (effort high). It
  is never told why an answer was refused; a piece refused by our fault waits; keep their notes.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt`. `bench check --replay` needs
  the gitignored `targets/tractor/.scorer-vendor/` and `.bench/` (the person copies them) and a quiet machine:
  198 reproduce, 2 expected divergences, about 28 minutes.
