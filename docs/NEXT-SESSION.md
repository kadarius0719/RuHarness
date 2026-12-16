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
- Tests on main (gate `m3`): core 409, llm 341, oracle 631, cli 206, tui 894, mcp 99.

## Next, in order

1. Refresh the scratch programs after each push: `cargo build -q -p harness-cli -p harness-tui
   -p harness-mcp`, then copy the three to `~/code/ruharness-test-downloads/ruharness-bin/`.
2. **Stop the disk filling:** delete a finished try's build folder when its piece is accepted
   (the review, section 4, names the code that already does this at the end of a migration);
   the piece's library is stored twice (the builder reads why, changes nothing for it).
3. **Seconds beside each step of a check**: one printed line and `timings.json` in the piece's
   build folder, never in the verdict. Every later claim about speed is then measured.
   2, 3 AND THE COMMAND-LINE HALF OF 4 (`doctor`, the hints, the page) ARE AT OPUS BUILDERS
   (2026-12-16, own worktrees, from eba44888 and dd354b5a). When one reports: read the diff,
   not the report; cherry-pick; gate; push. NOT YET AT A BUILDER: the reply limit (after 3 is
   in: both touch the migrate command) and the cockpit's half of 4 (drawn screens to read).
4. **The stranger's path** (review, sections 1 and 3a): `harness doctor` says who will write the
   Rust, and says so when the answer is nobody; a "Without Claude Code" section in the user
   pages (an API key, a local model) and `--model` in the hints; the reply limit checked before
   sending, the setting named in the refusal, a larger default (it is 8,192; cJSON needs about
   25,000 tokens; only hand-offs, which have no limit, have ever answered a large piece).
5. **What the request leaves out** (open items 2 and 3 below; decided: `std::process::abort`
   is let through and said; a private `extern "C" fn` in `ffi.rs` for a callback; a plain
   declaration in the test program for a symbol no header declares; the contract sent once):
   AT AN OPUS BUILDER (from e2f8b06e). THEN PROVE IT by hand-off on cmark's `u-cmark` and a
   cJSON test program. Open item 1, decided, not yet at a builder (after 3 is in): a
   tool-owned C file linked into every test program that sets its output to line by line.
6. **The waits** (review, section 2): a test program is checked twice in full (26 s, then 28 s
   on one cmark piece); a fast set of tests for each change and the full set before a push.
7. **One run on a C program of a few hundred files**, with the seconds printed (A DOWNLOAD: ASK
   FIRST). Before it, two changes the code already shows: pass the loaded plan when reading the
   state; keep the all-C program between checks. Then fix what the run shows.
8. **Structure, small steps** (review, section 6): exit numbers and the seven sentences the
   cockpit matches as shared constants; one rule for "has the C changed since the scan" (two
   copies disagree today); typed messages for the three lines that matter; the tests out of
   `view.rs`. And the briefing: a page "what the program is today", the never-built parts out.

Left alone on purpose (the review says why): checking pieces side by side, splitting
`migrate.rs` (8,100 of its 11,169 lines are tests), a general clean-up command, Linux.

## Waiting on the person

- **Asked 2026-12-16, not answered:** add the two licence texts `Cargo.toml` names (MIT and
  Apache-2.0)? Say "macOS only, for now" in the README? May I delete a builder's build folder
  once its work is merged, and my own leftovers after each full check? DO NONE OF IT BEFORE
  THEY ANSWER. (They cleared the finished agents' build folders themselves: 247 GB free.)
- **Not asked yet:** "Find risky patterns" writes a file nothing later reads (review, section
  5): take it off the menu, or put its findings on the piece's card?
- **Their own steps on `~/cmark-map`** (they run them; a session only reads that folder, and
  never while a run is live): pull and reinstall; the Speed measurement with the hard input;
  "Make it faster" on `u-scanners`; then `u-main`, real inputs, write the program. The exact
  commands: the history file, "THE STEPS TO GIVE THEM" and "THE PERSON'S OWN LAST STEPS".

## Open items (dated; at most 20)

1. 2026-12-16. A test program that runs out of time shows only whole 4,096-byte blocks of its
   output (`harness-oracle/src/exec.rs`; parsed in `harness-llm/src/trajectory.rs`).
2. 2026-12-16. The request does not say how C's `abort()` is written (`std::process` is
   refused), nor where a `static` C function used as a callback goes.
3. 2026-12-16. A symbol the test program must call that no header declares
   (`cJSON_Duplicate_rec`) collides with "everything except main is static".
4. 2026-12-16. What three stand-ins said the memory rules leave open (pointer fields between
   structs, where the C structs live, which ways a block may be released while a caller's
   functions are installed, who owns a string reference's text): `DECISIONS.md`, last entry.
5. 2026-12-16. At the module's next change of text: add the outgoing digest to
   `PAST_CMEM_RS_DIGESTS`, and say in the items' first lines that `place` takes any `T`, that a
   misaligned block is given back, that `Allocator::new(None, None)` is C's own, and that
   `overwrite`'s result may be ignored.
6. 2026-12-16. cJSON's very first Rust passes the newest test program though it failed the one
   before it (values the caller allocated): not looked into.
7. 2026-12-16. In the cmark scratch copy 18 of 23 tries record `claude-fable-5-2`: the
   cockpit's chat (allowed), or hand-offs answered against the Opus rule? Look.
8. 2026-12-16. The ideas never taken (from rust-anything, the editors, the Messages API port,
   the review page and run record of "Do it All") sit in the history file: sort them into one
   `docs/IDEAS.md`, each checked against the code, and re-check its "Small open items" list
   (eleven, last checked 2026-10-18).
9. 2026-12-15. "Run the project's own tests on the Rust" as a step of the journey: the
    session's to design (what cJSON showed it takes: history file, "STILL TO DESIGN").
10. 2026-12-15. The revision dialog floats one column inside the frame: a letter of the view
    behind shows beside its border at 80 columns.
11. 2026-12-15. The map says a test "did not link" when one of its files is C++ (say so); a
    test run of "0 passed, 0 failed" must never read as a pass.
12. 2026-12-14. Cockpit, left open: the build trial is not kept on disk; a project's own build
    statement of the dialog's simple shape would be replaced by it; greyed items are not grey
    when the terminal does not say its background; the check-up's MISSING lines at the start;
    one install step for the three programs.
13. 2026-11-28. After Scan and "Refresh the plan" the status line does not carry the command's
    own change line; `plan`'s closing "next" line can name a blocked piece.
14. 2026-11-27. A possible fault in lz4's own C (`LZ4F_compressBegin` after a failed
    allocation), unverified: check against lz4's source and report upstream if real.
15. 2026-11-27. While the chat's answer sits in the review dialog the piece says "waiting for
    your answer"; "review the chat's answer" would be exact.
16. Linux: the test job has been red since September. A decision for the person, not a task.

## Working here

- **Checks before a push:** `devtools/gates.sh <tag> <crates…>` (its header says how; 30 to 60
  minutes for all six crates; in the background, under `nice`; never two at once in one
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
