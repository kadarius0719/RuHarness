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
  and `[DRIVER MEMORY]` request sections, the judge's `sanitizers-rust` step): its second
  version is on main since 2026-12-16, proved three ways (`DECISIONS.md`, 2026-12-15 entry).
- **The review of 2026-12-16** (`docs/reviews/2026-12-16-where-we-stand.md`, asked for by the
  person) IS THE PLAN: its section "What I would do first"; the list below is what is left.
- **Built from the review on 2026-12-16** (`DECISIONS.md`, last entry). ON MAIN: build
  folders freed at accept; seconds beside each check; `doctor` says who writes the Rust; the
  request's missing sentences, proved by a model on cmark and cJSON; test programs print
  line by line; a reply that cannot fit the limit is refused before it is sent; a test
  program is checked in full once; a program that builds as it is is accepted at once;
  every "Next" line has something to press; three pieces failing in a row run the check-up;
  a cut-short answer says what to raise; the trial changes several at a time; the all-C
  program kept between checks; the state read with one look-up of the plan (2,000 made-up
  pieces: the cockpit's reading from 10 minutes to 8 s); the briefing's "what the program
  is today"; one rule for "has the C changed since the scan"; the red exit status, two
  error kinds and the answer limit named once; a piece's card says how many planted bugs
  its test program caught; a real-inputs check run one way only reads "one way".
- Tests on main (gate `q6`): core 421, llm 348, oracle 661, cli 221, tui 921, mcp 99.

## Next, in order

1. Refresh the scratch programs after each push: `cargo build -q -p harness-cli -p harness-tui
   -p harness-mcp`, then copy the three to `~/code/ruharness-test-downloads/ruharness-bin/`.
2. **A full check takes 30 minutes now** (it took over two hours: the build folder held
   787,000 stale object files; `DECISIONS.md`). `debug = false` in `Cargo.toml` stops the
   growth: d29769a7, LOCAL until gate `q7` is read (`target/gates/q7.log`), then push.
   At a third builder: every test removes its temporary folder when it passes.
3. **Scale: each new piece costs more the more pieces are accepted** (a made-up program of
   150 pieces, `devtools/scale-probe/`: 2 hours; 1,000 would take days; `DECISIONS.md` has
   the table). AT TWO OPUS BUILDERS since 2026-12-17 00:00, each to be read (the diff and
   its numbers, not the report), cherry-picked, gated, pushed: (a) an accepted piece built
   once per check and several at a time, the judge's three worker pools made one, and
   `migrate` printing its second check's time; (b) the state read with one include look-up
   per reading (`state status` took 15 s at 1,000 files with nothing accepted). MINE TO
   DECIDE after (a) reports: may the second check after an accept be a short one; the
   callees' C compiled once per check instead of once per planted bug; a piece's build
   folder is 16 to 50 MB. A real program of that size is still a download (asked).
4. **Structure, small steps** (review, section 6), what is left: typed messages for the
   three lines the cockpit matches; the tests out of `view.rs` into `view/tests/` (fold in
   the two test files declared by `#[path]` from `explain.rs` and `inputs.rs`); advice
   chosen by searching an error's words (`view.rs`).
5. Small, when at hand: the real-inputs check and the export take the kept all-C program;
   the plan run's closing line says "831 real-input runs agree" without "one way only";
   features stated after a one-way check do not prompt a new check; in a folder project
   the cockpit counts a new C file as unscanned and the command line's count does not.

Left alone on purpose (the review says why): checking pieces side by side, splitting
`migrate.rs` (8,100 of its 11,169 lines are tests), a general clean-up command, Linux.

## Waiting on the person

- **Asked 2026-12-16, not answered:** add the two licence texts `Cargo.toml` names (MIT and
  Apache-2.0)? Say "macOS only, for now" in the README? May I delete a builder's build folder
  once its work is merged, and my own leftovers (this checkout's
  `target/debug-old-2026-12-16`, 72 GB of stale files, and `target/tmp`, 23 GB of folders
  the tests left)? DO NONE OF IT BEFORE THEY ANSWER.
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
4. 2026-12-17. "Run the plan?" says no cost can be told in advance: it could name the
   chat's model and what the pieces already done cost each (the chat reports both).
5. 2026-12-16. `docs/IDEAS.md` holds the old kickoff's ideas, sorted (checked by key words
   only). Most useful to a stranger and not built: say the model and the likely cost before
   a run; the card says how much `unsafe` the Rust holds.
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
