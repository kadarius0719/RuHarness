# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit and its line
here goes; a day's diary belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 (2,634
lines) is kept whole in `docs/history/`: not read at the start, searched by keyword.

## Where things stand (2026-12-16)

- **The journey runs end to end, in the cockpit and on the command line:** map, say how the
  project is built, accept a program, scan, plan, test program, Rust, judge, the piece holding
  `main` last, real inputs, `harness export`. Proven on cJSON (every piece in Rust, written out
  as a Rust program, then revised), cmark (18 of 19 pieces on the person's own project), lz4,
  zopfli and liblzg. The PHP trial was stopped on purpose (`docs/PHP-TRIAL-VERDICT.md`).
- **The memory module** (for a piece whose C calls C's allocator; `src/cmem.rs`, the `[MEMORY]`
  and `[DRIVER MEMORY]` request sections, the judge's `sanitizers-rust` step, the third "worth
  knowing" note): ITS SECOND VERSION IS ON MAIN since 2026-12-16 (gate `m3` clean on all six
  crates), proved three ways the same day (`DECISIONS.md`, last entry: cmark's allocator piece
  green; cJSON from scratch green at 0.95 times the C's time and 442 MiB for the C's 428; the
  new test program sees a skipped `free(NULL)`).
- **The review of 2026-12-16** (`docs/reviews/2026-12-16-where-we-stand.md`, asked for by the
  person; its top half page was given to them) IS THE PLAN: its section "What I would do first".
  The list below is that order, with what is already done taken out.
- **Built from the review on 2026-12-16** (`DECISIONS.md`, last entry). ON MAIN: build
  folders freed at accept; seconds beside each check; `doctor` says who writes the Rust; the
  request's missing sentences, proved by a model on cmark and cJSON; test programs print
  line by line; a reply that cannot fit the limit is refused before it is sent; a test
  program is checked in full once; a program that builds as it is is accepted at once;
  every "Next" line has something to press; three pieces failing in a row run the check-up;
  a cut-short answer says what to raise; the trial changes several at a time; the all-C
  program kept between checks.
- Tests on main (gate `q4`): core 419, llm 348, oracle 661, cli 221, tui 909, mcp 99.

## Next, in order

1. Refresh the scratch programs after each push: `cargo build -q -p harness-cli -p harness-tui
   -p harness-mcp`, then copy the three to `~/code/ruharness-test-downloads/ruharness-bin/`.
2. **Reading the state without repeated work**: built (269363a4, 0c78b483; at 2,000 made-up
   pieces the cockpit's reading from 10 minutes to 8 s), LOCAL until gate `q5` is read
   (`target/gates/q5.log`, started 21:12; push when every line is clean).
   **A scaling probe with no download** runs at an Opus builder since 20:10 (a made-up C
   program of 30, 150, up to 400 files with script-written test programs and Rust, the
   whole journey timed; `devtools/scale-probe/`): read its numbers before choosing more.
3. **One run on a C program of a few hundred files**, with the seconds printed (A DOWNLOAD:
   ASKED 2026-12-16, see "Waiting on the person"). It says which of the review's scaling
   points are real: the Rust build tool started once per accepted piece at every check, the
   map's one-file-at-a-time compiles and its 30-minute limit, no search in the list of
   pieces, the cost of reading every project file at each check.
4. **Structure, small steps** (review, section 6): exit numbers and the sentences the cockpit
   matches as shared constants; one rule for "has the C changed since the scan" (two copies
   disagree today); typed messages for the three lines that matter; the tests out of
   `view.rs` (new ones go under `view/tests/`); one worker pool for the judge's three.
   (The briefing's page "what the program is today" is written: its section 0.)
5. Small, when at hand: the real-inputs check and the export take the kept all-C program.

Left alone on purpose (the review says why): checking pieces side by side, splitting
`migrate.rs` (8,100 of its 11,169 lines are tests), a general clean-up command, Linux.

## Waiting on the person

- **Asked 2026-12-16, not answered:** add the two licence texts `Cargo.toml` names (MIT and
  Apache-2.0)? Say "macOS only, for now" in the README? May I delete a builder's build folder
  once its work is merged, and my own leftovers after each full check? DO NONE OF IT BEFORE
  THEY ANSWER. (They cleared the finished agents' build folders themselves: 247 GB free.)
- **Asked 2026-12-16, not answered:** may zstd be downloaded for the scaling run (about 130
  C files, builds with plain `make`, the same kind of program as lz4 and zopfli), into
  `~/code/ruharness-test-downloads/` only? Or another program of their choosing.
- **Asked 2026-12-16, not answered:** should the cockpit's own "Migrate" and "Make the test
  program" call a model provider directly when the chat is off? Today a person with only an
  API key is sent to a terminal (the review's first point). Do not build it before they say.
- **Not asked yet:** "Find risky patterns" writes a file nothing later reads (review, section
  5): take it off the menu, or put its findings on the piece's card? Should "Run the plan?"
  name the chat's model and its likely cost, and offer a cheaper one (a cmark run spent
  $81.77 unannounced)? Does the README's animation play on GitHub (never checked)? The PHP
  trial's image (1.53 GB) and downloads are still on the machine: theirs to remove.
- **Their own steps on `~/cmark-map`** (they run them; a session only reads that folder, and
  never while a run is live): pull and reinstall; the Speed measurement with the hard input;
  "Make it faster" on `u-scanners`; wrong-use scenarios proposed through the chat (so the
  error messages are judged); then `u-main`, real inputs, write the program. The exact
  commands: the history file, "THE STEPS TO GIVE THEM" and "THE PERSON'S OWN LAST STEPS".

## Open items (dated; at most 20)

1. 2026-12-16. What three stand-ins said the memory rules leave open (pointer fields between
   structs, where the C structs live, which ways a block may be released while a caller's
   functions are installed, who owns a string reference's text): `DECISIONS.md`, last entry.
2. 2026-12-16. At the module's next change of text: add the outgoing digest to
   `PAST_CMEM_RS_DIGESTS`, and say in the items' first lines that `place` takes any `T`, that a
   misaligned block is given back, that `Allocator::new(None, None)` is C's own, and that
   `overwrite`'s result may be ignored.
3. 2026-12-16. cJSON's very first Rust passes the newest test program though it failed the one
   before it (values the caller allocated): not looked into.
4. 2026-12-16. In the cmark scratch copy 18 of 23 tries record `claude-fable-5-2`: the
   cockpit's chat (allowed), or hand-offs answered against the Opus rule? Look.
5. 2026-12-16. `docs/IDEAS.md` holds the old kickoff's ideas, sorted (checked by key words
   only). The three that matter most to a stranger: say the model and the likely cost before
   a run; the card says how much a test program proved and how much `unsafe` the Rust holds;
   the real-inputs card says "all agree" after one way only when there is no features file.
6. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
    session's to design (what cJSON showed it takes: history file, "STILL TO DESIGN").
7. 2026-12-15. The revision dialog floats one column inside the frame: a letter of the view
    behind shows beside its border at 80 columns.
8. 2026-12-15. The map says a test "did not link" when one of its files is C++ (say so); a
    test run of "0 passed, 0 failed" must never read as a pass.
9. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; a project's own build
    statement of the dialog's simple shape would be replaced by it; greyed items are not grey
    when the terminal does not say its background; the check-up's MISSING lines at the start;
    one install step for the three programs.
10. 2026-11-28. After Scan and "Refresh the plan" the status line does not carry the command's
    own change line; `plan`'s closing "next" line can name a blocked piece.
11. 2026-11-27. A possible fault in lz4's own C (`LZ4F_compressBegin` after a failed
    allocation), unverified: check against lz4's source and report upstream if real.
12. 2026-11-27. While the chat's answer sits in the review dialog the piece says "waiting for
    your answer"; "review the chat's answer" would be exact.
13. 2026-12-16. Answering the second turn of a hand-off judges the first turn's answer again:
    a first turn that timed out costs its 120 seconds again on every resume.
14. 2026-12-16. A trial change that reads past an array is caught on one run and not on the
    next (zopfli, `BoundaryPMFinal`): a count near the pass mark could flip.
15. 2026-12-16. The Rust request shows `&raw const` only (a stand-in needed `&raw mut`), and
    does not say that a callback that is also a wrapper follows both sentences.
16. 2026-12-16. The testing guide's cockpit walk (Steps 12.24 to 12.27) does not show the
    one-step accept; the cockpit cannot raise the reply limit itself (the card names the
    setting); the laptop's idle sleep pauses a gate (`request_keep_awake` holds it awake).
17. Linux: the test job has been red since September. A decision for the person, not a task.

## Working here

- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; one to two
  hours for all six crates; in the background, under `nice`; never two at once in one
  checkout; read every line before pushing). Timed tests that fail under load or across a
  laptop sleep are re-run alone before they count: tui `chat_e2e`,
  `an_exited_leaders_pipes_are_read_first`, `the_hint_line_says_what_the_selected_row_is`; core
  `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`,
  `full_pipeline_on_zopfli`, `an_ignored_sighup_stays_ignored_when_detached`,
  `with_the_memory_grant_kept_memory_is_asked_for_end_to_end`.
- **Scratch copies** (all under `~/code/ruharness-test-downloads/`; a copied project needs
  `RUHARNESS_ADOPTED=<its trust file>` on each command): `cjson-mem` and `cjson-mem2` (trust
  `cjson-mem-adopted.toml`, `cjson-mem2-adopted.toml`), `cmark-speed`
  (`cmark-speed-adopted.toml`), `cjson-memproof/` (the outside measurements: `scripts/all.sh`,
  `results/summary.txt`, rounds 1 to 8), `mem-bin4/` (the three programs built from 6c27c04f).
  Programs built from downloaded projects run inside `sandbox-exec`.
- **Hand-offs:** `--provider external --model claude-opus-5-5`; the tool writes
  `<key>.request.json` and waits for `<key>.response.json`; an Opus subagent answers "from the
  request alone" (effort high). What a brief adds beyond the request is recorded with the result.
- **Once per checkout:** `harness state status --target targets/zopfli --adopt` (the adoption
  tokens are not committed). `bench check --replay` needs the gitignored
  `targets/tractor/.scorer-vendor/` and `.bench/` (the person copies them) and a quiet machine:
  198 reproduce, 2 expected divergences, about 28 minutes.
- **Agents' worktrees** under `.claude/worktrees/` are locked by the app and each builds its own
  `target/` (5 to 8 GB): see "Waiting on the person".
