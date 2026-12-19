# Next session — kickoff

**The rule of this page: at most 150 lines** (`devtools/gates.sh` prints its length). A session
that adds a line cuts one. Finished work goes to `DECISIONS.md` in the same commit and its line
here goes; a day's diary belongs in neither. The kickoff of 2026-10-21 to 2026-12-16 (2,634
lines) is kept whole in `docs/history/`: not read at the start, searched by keyword.

## Where things stand (2026-12-18)

- **The journey runs end to end, in the cockpit and on the command line:** map, say how the
  project is built, accept a program, scan, plan, test program, Rust, judge, the piece holding
  `main` last, real inputs, `harness export`. Proven on cJSON (every piece in Rust, written out
  as a Rust program, then revised), cmark (18 of 19 pieces on the person's own project), lz4,
  zopfli and liblzg. The PHP trial was stopped on purpose (`docs/PHP-TRIAL-VERDICT.md`).
- **The memory module** (for a piece whose C calls C's allocator; `src/cmem.rs`, the `[MEMORY]`
  and `[DRIVER MEMORY]` request sections, the judge's `sanitizers-rust` step): its second
  version is on main since 2026-12-16, proved three ways (`DECISIONS.md`, 2026-12-15 entry).
- **The review of 2026-12-16** (`docs/reviews/2026-12-16-where-we-stand.md`, asked for by the
  person) IS THE PLAN: its section "What I would do first"; the list below is what is left.
- **Built from the review since 2026-12-16** (`DECISIONS.md`, last entry). ON MAIN: build
  folders freed at accept; seconds beside each check; `doctor` says who writes the Rust; the
  request's missing sentences, proved by a model on cmark and cJSON; test programs print
  line by line; a reply that cannot fit the limit is refused before it is sent; a test
  program is checked in full once; a program that builds as it is is accepted at once;
  every "Next" line has something to press; three pieces failing in a row run the check-up;
  a cut-short answer says what to raise; the trial changes several at a time; the all-C
  program kept between checks; the state read with one look-up (a mapped project of 3,000
  files: minutes to seconds); one rule for "has the C changed since the scan"; shared
  names for the red exit status, two error kinds and the answer limit; a piece's card says
  how many planted bugs its test program caught; a one-way real-inputs check reads "one
  way"; an accepted piece built once per check, several at a time; the view's tests in
  files of their own (`view.rs`: 16,189 lines to 8,169).
- Tests on main (gate `q9`): core 421, llm 348, oracle 662, cli 221, tui 921, mcp 99.

## Next, in order

1. After each push, copy `target/debug/harness`, `harness-tui` and `harness-mcp` to
   `~/code/ruharness-test-downloads/ruharness-bin/` (the scratch programs).
2. **`harness run`: the whole plan from one command.** The cockpit has "Run the plan"; the
   command line had nothing, so a person without the chat types two commands per piece. AT
   AN OPUS BUILDER (since 2026-12-17; the design goes to `DECISIONS.md` with the result):
   one rule in harness-core for which pieces a run takes and each one's step, `plan`'s
   closing line made from it, the run going on past a piece not moved, then the real-inputs
   check and the export. Mine after it: the README; `harness --help` in the journey's order.
3. **Tests remove the folders they make** (`DECISIONS.md`). Done for cli's and oracle's
   integration tests; AT AN OPUS BUILDER for the cockpit's tests and the other crates (a
   list per test thread in harness-core; no crate loosens `forbid(unsafe_code)` for it).
4. **Scale** (`devtools/scale-probe/`; `DECISIONS.md` has the tables). In gate `q10`: a
   program's C files compiled several at a time (a test program's check at piece 150: 50 s
   to 35 s). AT AN OPUS BUILDER: what a project keeps on disk (150 pieces: 7.6 GB), the
   plain waste fixed, the trade-offs brought back with prices; then the real-inputs check
   and the export taking the kept all-C program. NOT STARTED: at 3,000 files `project map`
   takes 550 s and `project accept` 837 s. A real program: a download (asked).
5. **Structure** (review, section 6), left: typed messages for the three lines the cockpit
   matches; advice chosen by searching an error's words (`view.rs`).
6. Small. In gate `q10`: the plan run's lines say "run one way only"; features stated after
   a one-way check read "more ways" and Space checks again. AT AN OPUS BUILDER: a folder
   project's new C file counted by one rule, on the command line as in the cockpit.

Left alone on purpose (the review says why): checking pieces side by side, splitting
`migrate.rs` (8,100 of its 11,169 lines are tests), a general clean-up command, Linux.

## Waiting on the person

- **Asked 2026-12-16, not answered:** add the two licence texts `Cargo.toml` names (MIT and
  Apache-2.0)? Say "macOS only, for now" in the README? May I delete a builder's build folder
  once its work is merged, and the leftovers (this checkout's `target/debug-old-2026-12-16`,
  72 GB, and `target/tmp`, 23 GB; the tests' folders in the system's temporary folder, 47 GB,
  named `harness-*` and `ruharness-*`)? DO NONE OF IT BEFORE THEY ANSWER.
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
   misaligned block is given back, `Allocator::new(None, None)` is C's own, `overwrite`'s
   result may be ignored.
3. 2026-12-16. cJSON's very first Rust passes the newest test program though it failed the one
   before it (values the caller allocated): not looked into.
4. 2026-12-17. "Run the plan?" says no cost can be told in advance: it could name the
   chat's model and what the pieces already done cost each. And: a planted bug that never
   ends costs 20 s (its limit, 10 s, paid twice; the test program runs in 0.15 s).
5. 2026-12-16. `docs/IDEAS.md` holds the old kickoff's ideas, sorted (by key words only);
   most useful to a stranger, not built: the card says how much `unsafe` the Rust holds.
6. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
    session's to design (what cJSON showed it takes: history file, "STILL TO DESIGN").
7. 2026-12-15. The revision dialog floats one column inside the frame (a letter of the view
    behind shows beside its border).
8. 2026-12-15. The map says a test "did not link" when one of its files is C++ (say so); a
    test run of "0 passed, 0 failed" must never read as a pass.
9. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; greyed items are not
    grey when the terminal does not say its background; the check-up's MISSING lines at the
    start; one install step for the three programs.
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
    one-step accept; the laptop's idle sleep pauses a gate (`request_keep_awake` holds it).
17. Linux: the test job has been red since September. A decision for the person, not a task.

## Working here

- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; about
  30 minutes for all six crates; in the background, under `nice`; never two at once in one
  checkout; read every line before pushing). Timed tests that fail under load or across a
  laptop sleep are re-run alone before they count: tui `chat_e2e`,
  `an_exited_leaders_pipes_are_read_first`, `the_hint_line_says_what_the_selected_row_is`;
  core `a_reader_never_makes_a_writer_fail`; cli `zopfli_measured_end_to_end`,
  `full_pipeline_on_zopfli`, `an_ignored_sighup_stays_ignored_when_detached`,
  `with_the_memory_grant_kept_memory_is_asked_for_end_to_end`,
  `a_signal_during_a_map_leaves_no_scratch_folder`.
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
