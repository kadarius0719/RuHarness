# Ideas, sorted out of the old kickoff on 2026-12-16

The ideas, known gaps and open questions of `docs/history/KICKOFF-2026-10-21-to-2026-12-16.md`,
each checked against the code by its key words only (a search, not a reading or a run). Nothing
here is a plan: a session picks from this page only when `docs/NEXT-SESSION.md` says so.

## The user's path, from a new program to the finished folder

- Before a plan run, say which model will answer and roughly what it will cost, and offer a
  cheaper one: the third cmark run spent $81.77 on Fable unannounced. (history line 1441)
- A review step before a run: the choices only the owner can make, asked in rounds with a
  recommended answer each, the rough cost, a forecast of the result. (history line 2536)
- `harness setup`: register harness-mcp and a skill with the person's own Claude Code, so any
  session can drive a migration; the owner chose to wait on it. (history line 717)
- "Open in my editor" on every file row (VS Code, Zed or `$EDITOR`, at the line): the `vi`
  fallback traps a newcomer. Reading is free; changing goes through the judge. (history line 696)
- `harness answer <piece> <file>`: wrap a plain file into the hand-off's envelope; its shape is
  for the owner to decide. (history line 128)
- Learn the program's real name from the build system: the tool is `t-src-main` and the export
  must ask for `--name`. (history line 1644)
- The real-inputs card should say when it ran one way only for lack of a features file, offer
  "Propose features", and estimate the time left. (history line 1567)
- The chat copies the project's own test inputs into the tool's inputs folder (a chat tool
  with limits, the owner confirming); a difference found becomes a scenario. (history line 2421)
- Rust that reads like Rust: an "Improve" ask on a done piece, a steered try toward idiomatic,
  safer code, the chat saying what it changed and why. (history line 434)
- A real stranger's first hour, the first-hour page redone, and a real build identity
  (`--version`): the check-up tells builds apart by file dates. (history line 2474, 1711)

## The cockpit's screens

- A second "Drop …?" dialog opens a second after a drop when Space is pressed again.
  (history line 1557)
- A try an earlier chat left reads "waiting for your answer"; better "ask the chat to finish
  it" (the same ask resumes it), and a run could take such a piece. (history line 1524)
- The Details pane shows records of unknown kinds as raw lines (`[export] {…}`).
  (history line 1698)
- A run's end line should lead with its outcome (cut at 80 columns); a stopped run's report
  repeats the whole stop line in its head. (history line 1726, 2491)
- "Step 3 of 8: Accept program" beside an accepted tool; with the chat off a piece's menu
  leads with something else; a finished copy counts programs unlike a fresh map.
  (history line 2043, 2353)
- The screen for an accepted piece a re-check turns red has never been seen. (history line 359)
- A card sentence for a piece that only needs another to link; while a run is paused, the
  owner's own acts refused in the run's words. (history line 2493)
- The tool's screen keeps prose where the project view has a card; "run the project's own
  build once" does not say how. (history line 93, 1037)
- The build dialog would replace a project's own build statement when that statement has the
  dialog's simple shape; the cockpit cannot raise the reply limit itself, its card names the
  setting. (the kickoff's open items of 2026-12-14 and 2026-12-16)

## What a model is given

- A catalogue of awkward inputs by parameter type (NULL, zero lengths, type edges, NaN, -0,
  non-ASCII) in the test-program request, the judge checking each is reached. (history line 452)
- A rules file per project, approved by the owner and read into every request, so a second
  piece does not hit the first piece's wall. (history line 760)
- May a test program call the functions of pieces its piece is linked with, to build inputs?
  Six cmark turns were lost to that rule. A design question. (history line 1505)
- Sentences still missing: a piece that is all pointer work on a linked tree; two
  state-changing calls in one `printf`; what to pass for a `FILE *`. (history line 1255)
- With an API provider, ask for the rest of a reply cut at the limit (designed, not built);
  a repair answered as edits instead of both files again. (history line 1843)
- A piece too large for one chat's memory, when its summary does not help. (history line 2495)
- Tables the tool carries: strings and arrays of structs; a table in an include-guarded
  header. (history line 1422, 1542)
- File pieces: a macro hiding a file call; a piece that only reads stdin or exits; a `FILE *`
  across the boundary; the stream names never run on Linux. (history line 266, 1466)

## The judge and what it cannot see

- Say where, not at which byte: name the first labelled line that differs, to the model and on
  the card. (history line 756)
- The card says how many planted mistakes the test program caught, not only "ready", and
  which lines of the C it reached (coverage). (history line 607, 534)
- Before Accept, count what the compiler cannot check (unsafe in `ffi.rs`, helpers turning
  numbers into references); only kept memory and per-thread state are noted. (history line 776)
- No panic in a function whose C returns an error code unless marked why; every error return
  of the C reached by some case. (history line 458)
- A known-differences file: a deliberate difference with its exact result and reason, never an
  input excluded silently. (history line 548)
- A self-test planting cheating Rust (answers written into the code, an empty port) for the
  named check to refuse; a second model reading for shortcuts. (history line 594, 764)
- One fingerprint per failure ("the same failure as try 2"); stop on lack of progress, not on a
  count of repairs. (history line 790, 544)
- Run twice and sort the noise (times, ids, order) for output that holds timings: why the
  benchmark piece stayed C. (history line 463, 223)
- A foreign static's type and size are not checked against the C. (history line 2501)
- Should the run flags enter what makes a verdict out of date? (history line 1756)

## Speed

- The earlier figure kept across a restart, "no clear gain", the C's quietest reading, a try
  measured before it is accepted; "put it back in C", its own design. (history line 425)
- Say when a workload does not run a piece; time a fast program under the 64 MiB input cap.
  (history line 361)
- Link-time optimisation on a slow piece's crate, a lever with no model call. (history line 591)
- Pieces in parallel in a plan run. (history line 2472)

## Larger programs, and beyond C

- Remove the C seam between neighbouring pieces that are both Rust. (history line 795, 2470)
- A risk list per piece (static helpers, debug-only `#if`, inline assembly, bitfields, packed
  layouts) and a plan page with "Start here". (history line 512, 567)
- One numbering and one set of names across cockpit, commands, chat tools and docs, kept in
  step by a test. (history line 509, 565)
- Editors: a native extension only when users ask (history line 719). The person asked,
  2026-12-27: a plugin for VS Code or Zed "would make it easier for folks to try out the
  harness". From a researcher's reading that day, nothing tried: for VS Code a very small
  extension (two commands and the registration of the chat's tools); for Zed, settings to
  paste. A "learn" mode. The "optimise" mode has its own part below.
- From reading Rustify and Rust Anything's source on the web, 2026-12-18 (never run; the
  person likes Rustify's one screen): a verdict before any porting ("what moving this would
  take", theirs is a speed ceiling, `1 / (1 - share of the run)`, against a target of 1.3x);
  a check that the Rust does not carry the test's expected values as literals (theirs fails
  at three); a run that stops when two checks in a row fail the same way; the closing words
  "Performance was not measured. Matching outputs do not show it is faster." What they do
  not do: their desktop app hands a whole program to the coding tool as one task (three
  attempts, 4,000 characters of feedback) and measures no speed for it; their speed switch
  for one function is one timing loop per side with no margin; their profiler refuses C.

## After the move: a map of the Rust, and improving it

The person, 2026-12-27: "once move to Rust, how to optimize and improve the Rust too", with
"someway to map the Rust code, the libraries being used", and "build a code ontology as we
build the Rust code" as the base for that stage. Nothing of it is built. A direction, not a
design:

- **The map** is made by ordinary code (a parser, the compiler, the judge), not by a model,
  and kept as plain files in the project, one per piece, with a small fixed list of kinds:
  program, piece, C function, Rust function, type, library; who calls whom; which check ran
  it; what was measured. A model's words (a name, a guess about a pointer) are marked as a
  claim. The tool reads the map and hands a model the few facts for one spot.
- **It starts during the move:** which Rust function came from which C function is known when
  a piece is written, and hard to find afterwards.
- **First, what the checks reach.** On zstd the scenarios and the watched real runs were seen
  to run 914 of the 1,563 functions the tool could watch. A function no check runs is not
  offered for change. Plant faults on purpose and count how many the checks catch.
- **Then, in this order, each change judged before it is kept:** build settings across
  pieces; the C seams between pieces and duplicate types; raw pointers into references, with
  a speed check each time, since safer can be slower; known slow patterns, only where time
  was measured. Each trade-off is shown to the person, who decides.
- **Where the time goes, with nothing attached to a process:** time the whole program with
  one piece at a time back in C. Untried.
- **In the way today** (a reader's findings of 2026-12-27, by reading the code and the
  records): the writer's rules demand the C shapes; speed is measured against the C only,
  piece by piece, and the finished program is never timed; "Make it faster" does not check
  that the result is faster; writing the program out again replaces the folder without
  looking for edits; on cJSON two revisions passed the judge and broke cJSON's own tests.
- **Read on the papers' own pages, 2026-12-27:** a study of why machine-translated Rust is
  slower than its C, which repairs only the busy functions and keeps a change only if output
  and speed both pass ([arXiv 2610.23044](https://arxiv.org/abs/2610.23044)); and a re-test
  that found wrong translations in all eleven published systems it could run, in 81 of 86
  accepted ones because the system's own check never tried an input that shows the fault
  ([arXiv 2611.23839](https://arxiv.org/abs/2611.23839)). What else a researcher gathered
  that day came through summaries of pages and is not checked.

## The project's own tests, tools and documents

- Bring the bench's records up to this computer: case 017 and `colourblind_lib` replay
  differently, and the replay reads "INCOMPARABLE" since the compiler update. (history line 2482)
- The launcher timing test `stale_launchers_go_but_never_one_in_use` flakes. (history line 1156)
  Its test was mended with gate `q60` (it asks again for up to 2 seconds); the gates `q60` to `q63`
  were each clean in one run, which does not show the fault gone.
- `uses_functions` is proved on a fixture only. (history line 1260)
- An accepted stream piece with an older test program reads "done" until a re-check refuses
  it; `fmemopen` under strict C99 on Linux. (history line 1463)
- No warning on the command line before Scan or Refresh while a question is open; a repair's
  request is found by time, not by a key. (history line 680, 686)
- The old "small open items", ten still true by keyword (ask-prompt field order, re-linking at
  accept, the map's read allow-list, include hashing, scanner tree walks, …). (history line 2587)
- Pages: what the judge cannot catch; which stages are proved on real code; pitfalls to hand
  every brief; the exported README in the new style. (history line 490, 552, 555, 1903)
- Two more possible faults in lz4's C, unverified: a file name shorter than its suffix, a
  suffix over 19 characters (`…MultipleFilenames`). (history line 239)

## Already in the kickoff

- A provider called directly with the chat off; licence texts; "macOS only": Waiting on the person.
- A resumed hand-off judging an earlier turn again: open item 13.
- The project's own tests on the Rust: built for a program (`harness own-tests`, 2026-12-25); a library's
  own tests by the tool are left (`docs/STATUS.md`, "never done").
- The map and C++ tests, and a "0 passed" run: open item 8.
- The build trial not kept, greyed items, the check-up's MISSING lines, one install: item 9.
- The status line after Scan and Refresh; `plan` naming a blocked piece: open item 10.
- lz4's `LZ4F_compressBegin`: item 11. "Review the chat's answer": item 12.
- The revision dialog one column off: item 7. The memory module's first lines: item 2.
- A trial change caught on one run only: item 14. Linux: item 17.
- One worker pool, shared sentences, one "has the C changed" rule: Next, step 4.
- The kept C program for the real-inputs check and the export: Next, step 5.

About 60 more were built since they were written (the decisions of their dates say where) and
about 10 dropped (the PHP trial, and what the old text itself turned down).
