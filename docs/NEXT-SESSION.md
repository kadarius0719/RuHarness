# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length): a session that adds a line cuts one.
Finished work goes to `DECISIONS.md` in the same commit, a day's diary nowhere; older kickoffs: `docs/history/`, searched.

## Where things stand (2027-01-02)

- **The journey runs end to end, in the cockpit and on the command line,** from the map to `harness
  export`; `harness run` takes the whole plan, `harness demo` shows a first minute with no model.
- **`docs/STATUS.md` is the honest count:** keep it current. Whole: cmark, cJSON, zstd; lz4 8 of 10.
- **zstd, 46 of 46:** each piece last checked by the `q58` build; the real inputs, its own tests and the written program
  again by `q68`'s. 48 scenarios (the limit); 29,520 runs (820 files, 36 forms; 7,078 ended in the same error on both
  sides); nothing differs. Say with it: the session wrote the scenarios and inputs; the scenarios and the 7,200 watched
  runs were seen to run 914 of 1,563 functions, none in the files of four pieces; `unsafe` used 2,130 times in code;
  most options never compared; no signal, no review by a person. The critic: `docs/reviews/2026-12-23-…`.
- **zstd's own tests pass with the Rust as with the C** (`q55`): its main script (default form, 55 sections), all 64
  command-line tests; not with a stand-in that fails. Exit codes, twelve runs, a Mac; no large-data, fuzz or library tests.
- **Newest gate, `q68`** (`7f3fbc8f`, second run): core 673, llm 490, oracle 953, cli 396, tui 1,284, mcp 102, scan 160, detect 13.
  On a new home the first `harness doctor` works; the cockpit asks how your program is run, and an accept starts in one place.
- **Before it:** before a run the start screen says what is so, and Space does what it says (`q67`); no program is written over
  a finding (`q66`); a run waits while the project cannot be read (`q62` to `q64`); older: the index of `DECISIONS.md`.
- **The trial runs the `q68` build,** never an older one: it would not read the records.
- **For others:** the newcomer pages are on `main`; on a new home the first commands work since `q68`. `main`'s build cannot
  finish bzip2 (the rehearsal), and nothing says so before a model is paid for: `n6`, `n7`, then the model's half.

## Next, in order

1. **Gate `q69`: `n6` and `n7`,** both with their readers' yes. `n6` (a function's name inside a macro is read, or refused in
   words; yes on `d58f55f9`) was rebased on `main` since, its compile stage under way; `n7` (a file of tables goes with a piece
   that needs it; `68bc28b8`) goes onto its compiled head next; then both on scratch copies of bzip2 and zstd, no model; the
   gate. Then `n3` ("In hand", "Needs you", "Stays as C" hold what they say), `n4` (a kept piece has a way on), `n5` (the
   build's `-D`, `-I` flags are noticed): written, not compiled, to be rebased. Then, not begun, `n8` (a refusal is said before
   a run) and `n9` (planted bugs with another function's name: first count such files; a comment line like `#line 12 "x.def"` is
   taken for the compiler's marker, so code below it counts as left out of the build: its bugs are drawn last, and what the
   harness cannot read there is not refused); names and extents from the compiler's own reading (a first trial was right).
   Then the rehearsal's second half, with a model; the person's own run with a model on a fresh project; a first tagged version.
2. **The cockpit, small** (gates `q66` to `q68`, "Known"): a piece's Rust replaced from a terminal while the run waits to write;
   the end screen after a write over a difference; an ended chat's pause; Esc while the first steps' accept runs does not stop
   after it; one confirmed in the box that cannot start gives no reason. Older: `harness run` lets a report stand that marks a
   piece's C for certain; `harness project accept` accepts while a piece's question is open. Then own tests in the cockpit.
3. **After the move** (the person's idea): a map of the Rust made during the move; later editor extensions. Not built (`docs/IDEAS.md`).
4. **The confinements:** tool, map, score turned too (with `fsgetpath`), and the scorer's build: what the tools' rules
   leave open is open to fetched code there; the harness's own tests' door (`ruharness-turns-…`); `/dev/tty`'s and
   `/dev/console`'s extended attributes; own-tests too, widened by need. In `harness-oracle` still: every other tool
   run's group ended cheaply, two older group signals, two helpers' session.
5. **Left of the zstd comparison** (gate `q54`): decompressing what a run before it compressed, the program's
   name, a folder; and, the 48 places being full, `-d` with `-D`, `--patch-from`, `--train-cover`.
6. **The guide's check on the pushed commit,** also when only documents changed after a gate.
7. **The adoption list, two faults** (`DECISIONS.md`, gate `q49`): keep an entry whose folder is missing (now dropped,
   its yeses too); two at once on a NEW project: the second is told `--adopt`, which would delete build folders.
8. **Left of `__FILE__`:** which of two flags gcc takes; files a test program leaves are not looked into.
9. **Zstd's writers, open:** C's standard streams as values; `malloc` by a helper that zeroes; "logic may not release C
   memory" where C frees in the creating call. Untested: `run`'s last re-read; a kept answer beside an old-style request; Linux.
10. **Clock pieces judged on twenty runs,** as threaded ones are: decided, not built.
11. **A hand-off run that first does all the work that asks no model,** then stops at its questions.
12. **`harness run` on a real program with a live model**: never done. It still says unit, attempt.
13. **Scale.** NOT measured since the map compiles files side by side: the 3,000-file probe
    (`devtools/scale-probe/`; map was 550 s, accept 837 s). Each library carries 16.5 MB of std.
14. **Structure**, left: `view/tests/` that remove folders by hand; typed messages for three lines
    the cockpit matches; advice chosen by an error's words (`view.rs`); a "to check" start cell.
15. **Smaller:** `u-pool`'s locks never dropped; the cockpit's actions for missed bugs;
    `u-benchzstd`'s answer refused when judged again; "made elsewhere" by what THIS computer made.

## Waiting on the person

- **Asked 2026-12-16, not answered, NOT BEFORE THEY ANSWER:** may the cockpit or the command call a model itself?
  The licence texts are in (their yes, 2026-12-27); the copyright line says `The RuHarness authors` until they name one.
- **To keep or drop, not asked yet,** the session's drafts, as the 32 they kept were: twelve scenarios on
  standard input; three of `dictionary`; `tuning/small-blocks`; the suites file of zstd's own tests (`q55`).
- **Speed on zstd, told 2026-12-25, theirs to decide:** `q55`'s entry has the numbers; if yes, `harness perf` on real files.
- **Told 2026-12-26, no answer:** end every compiler's run in full too? About 1.2 to 1.4 s a check of a piece (reckoned).
- **Leftovers, not asked yet, so kept:** the builders' worktrees and branches (the cockpit rounds' in use), four of another
  session; the critic's `/tmp/x` and notes (`critic/` in the session's scratch folder); downloads `guide-check-2026-12-18/`,
  `zstd-run2/`, `ruharness-bin-q16/` to `-q22/`; three small things at the end of gate `q55`'s entry, and what the entries of
  `q56` to `q68` and of the rehearsal list (bzip2's folders, `zstd-scan-n7/`, `ruharness-bin-n7/`, `fresh-home-q67/`).
- **The temporary folder (their yes, 2026-12-27):** the 263,479 entries of our tests that held no file went, by `rmdir`.
  Left then: 2,785 entries, 538 MiB (232 young ones without a file): a list for them first; none goes before a yes.
- **Told 2026-12-18, not answered:** a builder's slip left one entry in their trusted projects
  (`adopted.toml`, the path ending `…cc4c4eee7/target/run-scratch/demo`): harmless, not removed.
- **Not asked yet:** "Find risky patterns" off the menu? README's animation (unchecked); PHP image (1.53 GB).
- **Their own steps on `~/cmark-map`** (a session only reads that folder, never while a run is live): pull and
  reinstall; Speed with the hard input; "Make it faster" on `u-scanners`; wrong-use scenarios through the chat;
  then `u-main`, real inputs, write the program (history file, "THE PERSON'S OWN LAST STEPS").

## Open items (dated; at most 20)

1. 2026-12-19. zstd, by two writers: `FSE_BUILD_CTABLE_WORKSPACE_SIZE` 2 bytes short for an odd highest symbol? Run it.
2. 2026-12-19. Writers' notes (`zstd-logs/WRITER-NOTES.md`): how a C enum crosses into Rust; buffer lengths never stated;
   "rest of the" voids a reply from inside a comment; hazards read "none recorded"; `eprint!` fails on a non-UTF-8 file name.
3. 2026-12-19. A thread piece whose own C names hold the letters `env` cannot be moved (the
   thread rule reads the text). 70 functions of `xxhash.h` the features map cannot read.
4. 2026-12-16. What three stand-ins said the memory rules leave open (pointer fields between
   structs, where the C structs live, who owns a string's text): `DECISIONS.md`, 2026-12-16.
5. 2026-12-16. At the memory module's next change of text: the outgoing digest into
   `PAST_CMEM_RS_DIGESTS`; `place` takes any `T`, and a misaligned block is given back.
6. 2026-12-16. cJSON's first Rust passes the newest test program, failed the one before (caller's values): not seen to.
7. 2026-12-17. "Run the plan?" could name the chat's model and the cost a piece. An endless planted bug costs 20 s.
8. 2026-12-25. The cockpit counts pieces three ways: start screen, "that can move", Speed view heading.
9. 2026-12-15. The revision dialog floats one column inside the frame. The map says "did not link"
    of a test with a C++ file; "0 passed, 0 failed" must never read as a pass.
10. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; one install step for three programs.
11. 2026-11-28. After Scan and "Refresh the plan" the status line lacks the command's own change line; `plan`'s
    last line can name a blocked piece; "waiting for your answer" while it sits in the review dialog.
12. 2026-11-27. lz4's own C may have a fault (`LZ4F_compressBegin`, failed allocation): check, report.
13. 2026-12-16. A hand-off's second turn judges the first answer again: 120 s at every resume if it timed out.
14. 2026-12-16. A trial change reading past an array is not caught on every run (zopfli, `BoundaryPMFinal`): a count could flip.
15. 2026-12-16. The Rust request lacks `&raw mut`, and that a callback that is also a wrapper follows both sentences.
16. 2026-12-16. The testing guide's cockpit walk (Steps 12.24 to 12.27) lacks the one-step accept.
17. 2026-12-22. The file cut (`DECISIONS.md`, "Known limits"): the lost-record message should say
    to run `harness plan` first; two untested cases; past 2,000 inputs the rest are not run.
18. 2026-12-22. Cockpit: a piece in Rust whose measure no longer counts and cannot be made again
    stops "Write the Rust program" until the tool is mended; the terminal's `export` writes it.
19. Linux: the test job has been red since September. The person's decision, not a task.

## Working here

- **Review before the gate:** a change to whether a verdict is current, what a piece is permitted, or what the person is told
  is first read by an independent reviewer, before the compile; push when both clear it. A round with its yes waits for no other.
- **A change's FIRST brief orders a list.** For a state many places read, or a line that promises no model or no cost:
  the rule in a sentence, and every reader of it. For what a key does in some state: every line on any screen that names
  that key, whether it can show then and is true then. For a state that lasts (a wait): every stored sentence and every
  clock that can span it, with one test that walks the states and collects what every place says.
- **A builder's brief says how many processes a test may hold:** one per case, collected before the next, also on a panic.
  A test signals only its own uncollected child, or one whose number and start time the system confirms right before. Test
  runs of `harness-cli`, `-core` and `-oracle` keep the usual temporary folder (under `target/` 36 of cli and core fail).
- **"All", "every", "never" or "wherever" about what was compared,** or a page's sentence on how a command ends in general,
  is written only beside the list of every record or state that could contradict it; else a summary that points to one page.
- **Checks before a push:** first `cargo check -p harness-mcp` by itself (so too whoever changes a module that `harness-tui`
  also builds without its `tui` feature); then `devtools/gates.sh <tag> <crates…>` (its header says how, and the crates; about
  47 minutes, 26 the cli crate's; before it, as before every long run, `pmset -g batt` must say `AC Power`; in the background,
  under `nice`; never two at once in one checkout; every line read before a push; `request_keep_awake` holds off the laptop's
  sleep). Touch no crate source while it runs: harness-mcp's tests would refuse. After a push, run the gate's build step again
  (its tests leave another `harness` in `target/debug/`), then copy `harness`, `harness-tui` and `harness-mcp` from there to the
  downloads folder's `ruharness-bin/`, never while a run uses them. Tests run by hand: set `RUHARNESS_ADOPTED` first. Timed ones
  failing under load are re-run alone: tui `chat_e2e`, `three_screens_in_four_themes`, `an_exited_leaders_pipes_are_read_first`,
  `the_hint_line_says_what_the_selected_row_is`; core `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`,
  `full_pipeline_on_zopfli`, `an_ignored_sighup_stays_ignored_when_detached`,
  `with_the_memory_grant_kept_memory_is_asked_for_end_to_end`, `a_signal_during_a_map_leaves_no_scratch_folder`.
- **Scratch copies** (in `~/code/ruharness-test-downloads/`; a copied project needs `RUHARNESS_ADOPTED=<its trust file>`
  on each command): `zstd-run` (tool `t-zstdcli`, trust `zstd-run-adopted.toml`, `zstd/` untouched; `zstd-logs/` holds
  every log, the writers' notes and brief, and `q.sh`, `m.sh`, `h.sh`, one command at a time under a lock), `cjson-mem`,
  `cjson-mem2`, `cmark-speed`, `cjson-memproof/`. Programs built from downloads run in `sandbox-exec`.
- **Pictures:** `devtools/screens/make.py` (see its README): run it after a change to the journey's words.
- **Hand-offs:** `--provider external --model <the model that answers>` (now `claude-opus-5-6`); the tool writes
  `<key>.request.json` and waits for `<key>.response.json` (check the name is free); an Opus subagent answers "from the
  request alone" (effort high), is never told why one was refused; a piece refused by our fault waits; keep the notes.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt`. `bench check --replay` needs
  the gitignored `targets/tractor/.scorer-vendor/` and `.bench/` (the person copies them) and a quiet machine:
  198 reproduce, 2 expected divergences, about 28 minutes.
