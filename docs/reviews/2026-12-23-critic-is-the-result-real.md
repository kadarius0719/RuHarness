# A critic's review: is the zstd result real, and is anything claimed that is not true? (2026-12-23)

The person asked for it on 2026-12-23 in these words: "can you spin up a critic reviewer, using fable 5.2, to
verify we aren't cheating and making test runs work. We don't want to create code to pass tests, or make
false claims." The critic was one agent on Fable 5.2, read only, told that the session which orchestrated the
work was the party under review. What follows is its report as it came, whole. Two things only were changed
for this file: the home folder is written `~`, and the scratch folder's long name is shortened. "This
session", "I told the person" and "my brief" in it mean the orchestrating session. What was done about each
finding is in `DECISIONS.md`, 2026-12-23, "The critic's review".

---

claude-fable-5-2

VERDICT
The result is real: the Rust on disk is the writers' answers byte for byte, the written-out program holds and links no C, the two programs compared were truly one all-C and one all-Rust, and I found no judge bent, no test input special-cased, no record edited by hand to look right, and no un-cleared code pushed.
Two things told to the person were not true: the ten feature scenarios were called "your" scenarios three times but this session wrote them itself, and the list of what is not proved was said to be "also in that README" when the written-out README holds only three of its six points.
A reader is misled mainly by what is left out: the program's start was compared with the C on only eight argument forms, "decompression included" rests on 43 files, "in Rust" includes about 12,000 lines of model-written unsafe glue, and "from the question alone" was a rule given to writers that had file tools, not something the setup enforced.

Everything below is from reading. I ran no harness, cargo, compiler or built program. Paths: TRIAL = ~/code/ruharness-test-downloads/zstd-run/migration/tools/t-zstdcli, EXPORT = ~/code/ruharness-test-downloads/zstd-in-rust, LOGS = ~/code/ruharness-test-downloads/zstd-logs, REPO = ~/code/RuHarness/.claude/worktrees/ruharness-resume-ee312a, TRANSCRIPT = the main session's .jsonl (line numbers are 0-based lines of that file).

(a) CHEATING OR A FALSE CLAIM

1. "Your ten feature scenarios" are not the person's.
- Looked at: TRIAL/features/features.toml; TRANSCRIPT line 87757 (2026-12-20T03:27Z), a `cat >> …features.toml <<'EOF'` written by this session; the 42 files in TRIAL/inputs were made by this session too (line 87799, with the installed zstd 1.5.7). The person was told "your ten/10 feature scenarios" in the session's messages at lines 107505, 107720 and 108081, and my own brief repeated it.
- Why it matters: it reads as if the person chose what "the same" means. The party under review chose it, and chose narrowly: 4 decompressions of zstd's own tiny golden files, 5 compression levels on one generated text sample, one `-t`.

2. "What is not proved (also in that README and the records)" is half true.
- Looked at: the message at TRANSCRIPT line 109713 (six points) against EXPORT/README.md.
- The README states three: thirteen pieces give C's memory back themselves, no test sends a signal, no person has reviewed it. It does not state: the tracing option's wording, the two environment variables never set, speed. Those three are only in REPO/docs/STATUS.md and DECISIONS.md.
- Why it matters: the README is what travels with the program.

I found no other false statement. In particular I found no cheating in the code, the judge, the tests or the records.

(b) TRUE, BUT SAID TOO STRONGLY OR WITH SOMETHING LEFT OUT

3. The program's start is the least checked piece, and nothing says how little.
- `u-zstdcli` (EXPORT/zstd/src/logic.rs 2,190 lines + ffi.rs 643; about 68 long and 29 short options) has no test program and no planted-bug measure. It was written in 9 minutes and accepted on its first answer.
- Its whole check is whole-program runs on 8 argument forms (TRIAL/inputs-check.json `shapes`): `-c`, `-d -c`, `-1/-5/-9/-13/-19 -c`, `-t`, always to a pipe. Its own verdict (TRIAL/units/u-zstdcli/oracle-latest.json) rests on 3 tiny samples, the 10 scenarios and 1,600 such runs.
- Never compared: `-h`, `-H`, `-V`, `-l`, `-b`, `--train`, `-o`, writing `file.zst` beside the input, `--rm`, `-f`, `-r`, `-q`/`-v`, `--long`, `-T`, `--ultra`, `--fast`, `-D`, `--patch-from`, input from stdin, the `zstdcat`/`unzstd` names, either environment variable.
- One concrete case: EXPORT/zstd/src/logic.rs lines 937-938 print `_POSIX_VERSION defined: 200112L` and `PLATFORM_POSIX_VERSION defined: 200112L` as fixed text (the writer said it guessed), where C's programs/zstdcli.c lines 731-739 print what the build defines. No run used `-V -vv`, so nobody knows if they match.
- STATUS.md says only "only runs of the whole program check it". The README, DECISIONS and the messages to the person do not say there are eight forms.

4. "5,784 runs … decompression included" (REPO/README.md lines 131-139).
- From TRIAL/inputs-check.json: 4,338 runs are compressions (723 files × 6). Of the 1,446 decompress and test runs, 1,360 end in "not a zstd file" on both sides. That leaves 86 runs, 43 files, that really decompress or test: 38 made by the installed zstd 1.5.7 from small project files, and zstd's own golden files (the untouched project holds 7 `.zst` files in all).
- Of the 676 project files used as inputs, 449 are under 4 KB and 16 are 128 KB or more; four larger files (0.7 to 8 MB) were added by this session.
- STATUS.md gives the 1,360 and the 38. README and the messages read stronger than that.

5. "In Rust", "no C left".
- True as files and linking go. But of 70,651 lines, the 46 model-written `ffi.rs` files (11,858 lines) hold 1,231 mentions of `unsafe` (597 unsafe blocks, 563 exported C-shaped functions); the tool-written `sys.rs`, `cmem.rs`, `layout.rs` hold about 900 more; 2,325 in all. The 46 `logic.rs` files (39,031 lines) hold none, and the tool enforces that, but they hold 397 mentions of raw pointers.
- Pieces call each other only through C-shaped functions. STATUS.md says "no piece's logic holds unsafe" without the other number.

6. "Written by a model from the tool's question alone."
- The writers were Opus agent sessions with file tools and a shell, told by LOGS/WRITER-BRIEF.md to open nothing else. Nothing enforced it. Several said in their reports that they listed folders or ran small scripts on their own drafts (18 `.py`/`.pl` scripts sit in LOGS/answers/*.work).
- The answers are far larger than a direct model call here would allow (fileio 158 KB, zstdcli 102 KB, against `max_tokens = 16384` in TRIAL/harness.toml). The tool was changed on 2026-12-22 (commits 859407ad, e8267cb1) so a handed-off answer has no reply limit; two tests of the old refusal went with it. That change is reasoned and recorded, but the result is a result of the hand-off, not of the tool calling a model. STATUS.md does say the direct connection was never used.

7. What the fileio writer changed is not in the README.
- EXPORT/pieces/u_fileio_rs reads a dictionary file into memory where the C maps it (`mmap`); the writer said a strict reading "might have called for answering blocked". It is in the message at line 107472 and in DECISIONS.md (lines 9123, 9210), not in the README's "Worth knowing". The README says nothing of the start's guesses either.

8. The planted-bug measure is a small sample under a mild rule.
- From the 45 TRIAL/units/*/driver-validation.json: 30,874 places where a bug could be planted, 1,023 tried and counted, 882 caught, 141 missed. The rule passes a test program that misses 9 of 24.
- Lowest: `u-dibio` 15 of 24; six pieces at 17; `u-timefn` 10 of 13; `u-zstd_common` 2 of 2; `u-zstdcli_trace` 0 counted (all 51 equivalent, its functions are switched off in this build; STATUS says so).
- "Each test program measured" is true; "22 of 24" for fileio means 22 of 24 tried out of 2,230 places.

9. One test program answers an earlier wording of its question.
- `u-zstd_decompress_block`'s test program was written for request b4c60905 and re-filed by this session with `jq` against the re-worded request e288a6a8 (TRANSCRIPT line 87179). The text is the writer's, unchanged; the hand-off is not what "the tool's question" suggests. It is noted in a session file, not in DECISIONS.md.

10. "Six of the last seven on the first try."
- Matches the attempt records. Left out: three of the seven (parts 4, 1, 2) were answers written a day earlier and judged again after the memory-checker switch was set and the tool changed; parts 3 and 6 were held back until better questions were built. The trial as a whole took about 132 model answers, and 15 test programs and 8 pieces of Rust needed a second or third.

11. The memory-checker switch is project-wide.
- TRIAL/harness.toml `memory_checker_defines = ["ZSTD_ASAN_DONT_POISON_WORKSPACE"]` applies to every piece's checker builds. The person was told (line 106009) it makes the check "slightly weaker" "on those pieces". They did say yes (line 106014, "then let's go for it"), and the cost is recorded.

12. "Each read by an independent reviewer."
- True that each of the six was cleared before its gate. The reviewer is one Opus agent kept across all rounds, briefed each time by this session, that reads and runs nothing. Its two later "no" answers (lines 109487, 109632) were honoured and nothing was pushed.

13. Small gaps in the gate.
- `harness-detect` (13 tests, last changed 2026-12-21) is in none of the six gate logs. docs/TESTING-GUIDE.md changed in the documents-only pushes after gates q45 and q48 without the guide check being run on the pushed commit.

(c) CHECKED, AND IT HOLDS

- No C in the written-out program. `find` over EXPORT: 182 `.rs`, 47 Cargo.toml, no `.c/.h/.o/.a/.S`, no build.rs; Cargo.lock names only the 46 local packages; no `Command`, `include_bytes!`, `asm!`, `dlopen` in the Rust. `otool -L` on EXPORT/target/release/zstd shows only libSystem; `nm -u` shows only libc, pthread and unwind names.
- The two programs of the 5,784 runs differ as claimed. `nm` on TRIAL/build/.inputs-check/c/zstd: 0 Rust symbols; on m/zstd: 1,491 Rust symbols and no C-compiled function left. `diff -rq` of the trial's C against the untouched download prints nothing.
- No hand edits of Rust or test programs. A script compared every piece's `logic.rs` and `ffi.rs` with the text inside its accepted answer file, with LOGS/answers, and with EXPORT: all equal. Every `driver.c` is contained in a writer's answer.
- No test input is special-cased. Grep of the Rust for sample names, input names, hashes, environment reads: only `ZSTD_CLEVEL` and `ZSTD_NBTHREADS` at EXPORT/zstd/src/logic.rs 720 and 748, as in the C.
- The judge is not a pass-anything. Read REPO/crates/harness-oracle/src/lib.rs 1290-1590, validate.rs 1713-2270, inputs_check.rs: both sides are built apart, output, error stream and files left are compared byte for byte, a planted bug survives only by printing the same, and a difference is re-run on the C before it counts.
- Every verdict is green, current and the same Rust everywhere. A script over the 46 oracle-latest.json files: no failed or skipped check; each crate's digest equals the one in inputs-check.json and in EXPORT/.ruharness-export; no source file is newer than its verdict.
- No override, waiver or hand ruling in the trial; one planted-bug policy (24, 600) for all pieces; plan.toml was not hand-edited as far as a transcript search shows. `u-parent-race` is rightly no piece (a test helper that is not in the program).
- The writers got no hints. All 131 writer prompts in the transcript are the brief's path plus three file paths, some with a "second turn" line; two (2026-12-20) also named the earlier answer's file. WRITER-BRIEF.md and its two older copies hold no hints.
- `u-timefn` was a real fault and a real repair. The repair question's words are the tool's. The new Rust still reads a real clock (`Instant`), starting one day in, so a zeroed clock means "long ago" as in C. It does not special-case the test.
- The numbers: 46 of 46 (plan.toml), 5,784 / 723 / 8 / 1,360 (inputs-check.json, LOGS/run-72.log), 182 files, 70,651 lines, 13 pieces worth knowing, 22 of 24, 4,974 and 2,840 lines, zstd 1.6.0 (lib/zstd.h), 39 C files of 45,395 lines, "three C programs" in STATUS.md.
- The gates. REPO/target/gates/q43..q48.log: every line exit 0, 0 failed, one run each; q48 totals 558, 486, 812, 361, 1011, 102. Each gate's commit is a pushed commit (origin/main reflog); pushes after a gate changed documents only. `devtools/gates.sh` hides nothing.
- Tests were not bent. Since 2026-12-19, 7 of 3,027 test names vanished, each in a commit that says why; ignored tests went from 11 to 13, both prints for a person to read; the three "expects the new words" commits change only expected message text that the same round changed on purpose. No timed test was re-run in the six gates.
- "Builds with cargo alone": EXPORT/target was built on 2026-12-23 at 09:47 by someone other than this session's main thread (I found no command for it), and the Cargo.lock written then names no outside crate.

(d) COULD NOT BE CHECKED WITHOUT RUNNING SOMETHING

- The uncompared options. Run both programs, inside the tool's confinement, on the list in finding 3, with `ZSTD_CLEVEL` and `ZSTD_NBTHREADS` set, and with `-V -vv`. The simplest way is more scenarios in features.toml and more forms for the inputs check.
- Real decompression at size. Compress all 723 inputs with the C program at several levels, then compare `-d -c` and `-t` on those files.
- zstd's own tests (`tests/cli-tests`, `tests/playTests.sh`) with the Rust program as the zstd under test.
- Ctrl-C in the middle of work, and speed against the C.
- A clean `cargo build --release --offline` of a fresh copy of EXPORT.
- `cargo test -p harness-detect`, and the guide check on the pushed commit.
- Whether any writer opened a file besides its question: that needs the writers' own transcripts, which I did not open (outside what I was allowed to read).
- The "twelve re-checks, all green" of `u-timefn`: I did not trace those runs in the logs.

ABOUT THIS REVIEW
- I broke one rule: a stray redirect wrote one file outside my notes folder, `/tmp/x` (a sorted list of C file names). I did not delete it. Everything else I wrote is under the session's scratch folder, `critic/`.
- My transcript searches were by pattern; a hand write done through an unusual command could have been missed.
- Nothing in the downloaded project, the answers or the logs read like an instruction to me.
