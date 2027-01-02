# What has been run, and what never was

The honest count, kept current. Every number here comes from the tool's own records of a run or
from a dated entry in [DECISIONS.md](../DECISIONS.md). Last updated 2027-01-02.

**In one line.** RuHarness has moved three C programs to Rust whole: two small ones (cmark, cJSON)
and, since the evening of 2026-12-22, a large one (zstd's command-line program, about 45,000 lines).
That one gave the same result as its C in 36 forms of its command, all of them chosen by the session
that did the work; most of its options were never compared. Since 2026-12-25 zstd's own main test
script and its command-line tests pass with it too. Most of a fourth is done (lz4). A fifth, bzip2,
was only mapped and planned, with no model, and could not be finished with the tool as it is. No one
outside this project has used it yet.

## Real programs

| Program | Size | How far | What proves it | When |
|---|---|---|---|---|
| **zstd** (compression) | 150 C files in the project; the `zstd` program is 39 of them, about 45,000 lines | All 46 pieces in Rust, the program's start among them, and written out as a Rust program of its own | Builds with cargo alone; each piece but the start against the C by its own test program; the Rust program and the C program agree on 29,520 runs: 820 files, 36 forms of the command, ten of them on standard input and one with a dictionary; 7,078 of the runs ended with the same error on both sides; zstd's own main test script (its default form) and its 64 command-line tests pass with the Rust as with the C | 2026-12-22, compared more widely from 2026-12-23 to 25, all of it run again on the night of 2026-12-25 to 26 and three times more on 2026-12-26, the runs over the files and zstd's own tests twice more that day, twice on 2026-12-27, once on 2027-01-01 and once on 2027-01-02 |
| **cmark** (Markdown) | 19 C files, about 7,000 lines | All 19 pieces in Rust on a working copy; 18 of 19 on its owner's own project | Builds with cargo alone; same output as the C on 21,606 runs over 831 real files; cmark's own tests pass | December 2026 |
| **cJSON** (JSON library) | 1 file, 3,206 lines | 2 of 2 pieces | Builds with cargo alone; 107 of 107 of cJSON's own public tests | December 2026 |
| **lz4** (compression) | 12 files, about 14,000 lines | 8 of 10 pieces | Each piece by its own test program, and the program as it stands on its command-line scenarios | November 2026 |
| **liblzg** (compression) | about 1,600 lines | 3 of 4 pieces | Each piece by its own test program | October 2026 |
| **zopfli** (shipped example) | 13 files | 1 of 11 pieces | That piece by its own test program | September 2026 |

Also run: 100 small library exercises from a public test set (TRACTOR): 70 of 77 pass on the
public part and 16 of 17 on the held-back part (September 2026). They are exercises, not programs.

Mapped and planned, and no further: **bzip2** 1.0.8, a C project the tool had never seen (2027-01-01,
with no model). Its plan has 6 pieces; none was moved. The tool as it is cannot finish it. The scan
does not read 24 of its functions, whose names are written inside a macro, and two of its files, which
hold only tables of numbers, are in no piece, though every piece's test program needs them. The scan
said that it had missed the 24; the plan, the run's list and the start screen did not say that the
program cannot be finished. Changes for both are
written and are not part of the tool yet.

**What these numbers do not say.**

- *zstd:* see the section below. In short: most of the program's options were never compared with
  the C, and the session chose those that were; of its own tests two suites were run and the others
  were not; its speed was never measured; no check of the tool sends it a signal; the Rust holds
  much `unsafe` outside the pieces' logic, and no person has reviewed it; and four pieces rest, as
  far as the records tell, on their own test programs alone. An independent critic was asked whether
  the result is real: it is, and it had been told too strongly in places ([the
  report](reviews/2026-12-23-critic-is-the-result-real.md)). This page has its numbers.
- *cmark:* the last piece (the program's start) is moved only on the working copy. A crate that
  other Rust code can use as a library is not made.
- *cJSON:* the small program around the library takes no input, so its "real inputs" are one run
  repeated; the library's evidence is its own tests. Two later revisions that the judge passed
  crashed some of those tests: the judge alone was not enough there.
- *lz4:* never written out as a Rust program; its own tests were never run; two pieces stay in C
  (the program's start, and one for which no test program could be made).
- *liblzg, zopfli:* small, and never finished.

## zstd, the first program over a hundred files (2026-12-19 to 2027-01-02)

zstd 1.6.0 (its development branch), downloaded for this run, on one Mac (Apple silicon). Nothing
was written by hand: every test program and every piece's Rust came from a model (Opus) through
the hand-off, a question file and an answer file. The writers were given the tool's question and,
after a refusal, the tool's own words, and were told to open nothing else. That was a rule and not
a lock: they were agents with file tools and a shell. No writer was told by us why an answer was
refused. When a refusal turned out to be the tool's own fault, the piece was set aside until the
fault was fixed, not given more turns. The largest answers (158 KB and 102 KB) are far longer than
the trial's settings allow a model that is called directly; since 2026-12-22 the hand-off has no
such limit. So this is a result of the hand-off.

**Why the count went from "of 30" to "of 38" and then "of 46".** The program did not grow. Files
that call each other in a circle used to be one piece, whatever their size, and three such
circles were too large to handle. The tool now cuts a circle that large into its files, so those
three pieces became eleven. On the night of 2026-12-21 it also cut one file, the main compression
file (`zstd_compress.c`), into nine parts, so one piece became nine.

**What happened to the 46 pieces**

| | Pieces | |
|---|---|---|
| In Rust and accepted | **46** | 23 went in on 2026-12-19, fifteen on 2026-12-21, one just after midnight, and the last seven between 18:50 and 23:27 on 2026-12-22. No piece's logic holds `unsafe`: the tool refuses it there. The rest of the Rust holds much of it (told below). Of the first 39, 34,458 lines of C became 36,277 of Rust (the helper modules the tool writes itself not counted; not counted again for the 46), and 37 passed the judge on the first answer of the try that was accepted. Of the last seven, three were answers written the day before, judged again after the memory checker's switch was set and the tool was changed, and four were accepted on the first answer. The run as a whole took about 132 answers; 15 test programs and 8 pieces of Rust needed a second or a third |
| Still in C | 0 | One entry of the plan is not counted: `u-parent-race`, whose file is no longer among the program's files |

**The last seven, on the evening of 2026-12-22.** The person said yes to three things: the file
handling may handle signals, the program's start may read the environment, and zstd's own switch
may be set for the builds with the memory checker (told below).

| | Pieces | |
|---|---|---|
| 18:50 | 42 | Parts 4, 1 and 2 of the main compression file: Rust answers that had been turned back through a fault of the tool, and kept. Judged again, no model asked |
| then | 41 | The clock piece (`u-timefn`) turned red when it was checked again. A real fault, told below |
| 19:03 | 42 | The clock piece, repaired |
| 21:44 | 44 | Parts 3 and 6 of the same file, each on its first answer |
| 22:21 | 45 | The file handling (`fileio.c`), 4,974 lines of Rust. Its test program caught 22 of the 24 planted bugs that were tried, out of 2,230 places; both came from a first answer |
| 23:27 | 46 | The program's start (`zstdcli.c`), 2,840 lines of Rust, on its first answer |

**The finished program.** `harness export` first wrote it at 23:30 on 2026-12-22 to a folder of
its own: 182 Rust files, 70,651 lines with the helper modules the tool writes itself, and no C
file. It builds with cargo alone. It was last written out in the night of 2027-01-02, by `harness run`
with the build of gate `q68`, after the comparison on real files and zstd's own tests had been run
again by that build, with the same outcomes. The pieces were not checked again one by one then: that was last done with the build
of gate `q58`.

**What its README says by itself, since 2026-12-23.** A person who gets the program no longer has
to be told by hand how far the checks reach. The README has a section on it, made from the tool's
own records: every run of the whole program as a person would type it (51: three samples and 48
scenarios); the runs on real files, form by form, with how many ended in the same error on both
sides; how much of the C the scenarios run, and since 2026-12-24 some of the runs on real files
too; that the program's start has no test program; how many planted bugs the test programs caught;
where `unsafe` stands; that speed was not measured; which variables the runs set; and which model
wrote the Rust, by the name given with its answers (`claude-opus-5-6` for 24 pieces,
`claude-opus-5-5` for 22), and that the tool did not call it. Since gate `q60` (2026-12-26) it
also says that the two suites of zstd's own tests pass, on which day, with how many pieces in
Rust, and what a pass means. At gate `q51` it named 13 pieces with something worth knowing (not
counted again since). It no longer says that the Rust "behaves like the C wherever it was
compared". It says that it is meant as a faithful translation, that it is not yet idiomatic Rust,
and that no person has reviewed it. Whether a fresh copy builds by a person's own command was not
tried after the last export; the export itself ended without an error.

**How much of it is `unsafe`.** The keyword is used 2,130 times in the Rust's code (the critic's
2,325 counts every mention, among them the lines that forbid it and comments). Each piece has two
files the model wrote. The 46 files of logic (39,031 lines) hold none, but they name raw pointers 397
times. The 46 files that join a piece to the others (11,858 lines) hold 597 unsafe blocks and 563
functions in the shape of C, and the pieces call each other only through such functions: 1,231
uses of the keyword. The other 899 are in the helper modules the tool writes itself. It is a
faithful translation, not safe Rust.

**A real fault that eight checks in nine had missed.** The clock piece counted time from its own
first call, so its first reading could be exactly 0, which the C's never is. It had been accepted,
and checked green again many times on the real run. On copies of the run it was checked nine
times, and turned red once. On the evening of 2026-12-22 it turned red on the real run too. The
tool asked for a repair, told what had differed; one writer mended it, and twelve checks after
that were all green. A green that rests on a few runs can be luck, for a piece that reads the
clock as for one that runs threads. Judging such a piece on twenty runs is decided and not built.

**The piece whose result varied, and what it changed.** The Rust for compression with several
threads was accepted on the afternoon of 2026-12-21, and the next re-check turned it back. Of its
first nine checks, six passed and three failed. The fault was in the test program. It printed how
many times the code had asked for memory, and with several threads at work that number depends on
which thread gets there first: it changed from run to run on the C itself. So that program could
not judge any Rust, and one run of it proved nothing, whether it passed or failed.

The tool now runs such a test program many times and accepts a result only when it is the same
every time (the rule is under "What proves the 46"). A new test program was asked for, then a new
Rust, and both were accepted. The piece was then checked three more times, all green. The first
Rust was never judged by the new test program, so whether it was right or wrong is not known.
(The count was given as "35 of 38" that afternoon, corrected to 34 within the hour, and
was 35 from that evening.)

**The file that was cut.** `zstd_compress.c` is 8,404 lines, and its question would be larger than
a model can be asked to read. The tool now cuts such a file into parts made of its own functions,
by a fixed method and not by a model. It takes the cut only when the parts compile with no new
warning, give the same names, hold no changing private value twice, and build a program that does
what the original does. Here that was 3,662 runs with the same result: the ten named ways, and
456 of the 723 files (the other 267 were not run, for time; 836 of the runs ended with an error on
both sides). That shows sameness on those runs; it does not prove it. Two costs: 61 functions that
were private to the file can now be called between its parts, and each part becomes a Rust package
of its own.

**The three that were turned back.** Built with the memory checker, zstd's C keeps 128 spare bytes
on each side of the blocks of its working memory, and marks memory as off-limits through the
checker itself. So sizes change, and Rust written from the normal build does not fit. In part 1
the C alone prints "made=1" in the plain build and "made=0" in the checked one, and no Rust can
match both. The tool had asked for them without comparing the two builds of the C first.

Since 2026-12-22 the tool makes that comparison. A test program is accepted only if the C prints
the same in both builds, and the C is asked before the Rust is blamed. zstd offers a switch that
stops its C from doing something else under the checker. The person said yes to it, and it is set
for those builds alone, but for every piece's, not only the three. It has a cost: the checker may
no longer see what zstd marks for it. With it, the three kept answers were judged again and
accepted, first on copies and then on the real run.

**What proves the 46**

- *Each piece against its C.* A test program calls the piece's functions with many inputs; the
  judge runs it on the C and on the Rust and compares every byte printed. The C also has to run
  clean under a memory checker. The Rust is run under it only for pieces whose Rust holds the
  module for C's memory: 17 of the 41 pieces checked again on a copy that stood at 42, not counted
  since. The other pieces do not have that check. The program's start has no test program of its
  own: only runs of the whole program check it.
- *The same on every run.* Thirteen of those 41 pieces have a test program that runs threads,
  their own or those of a function they call: the thread pool, compression with several threads,
  the file reading and writing in the background, the benchmark, the dictionary reader, the
  dictionary builder's three files, and five parts of the main compression file. For these, each
  build of the test program is run up to 20 times, four at once, and one run that differs is a
  refusal. For the other pieces the Rust is run twice. Twenty runs do not see everything: a fault
  that shows one time in twenty slips past them about one time in three.
- *How strong those test programs are.* The tool plants small bugs in the C (a `<` made `<=`, a 1
  made 2) and counts how many the test program catches. It is a sample, under a mild rule. Over
  the 44 pieces measured there are 30,823 places for a bug; 1,524 were tried, 1,023 of them
  counted, 882 were caught and 141 missed. A test program that misses 9 of 24 passes. The lowest
  are the dictionary reader (15 of 24), six pieces at 17 of 24, the clock piece (10 of 13) and one
  with only two places (2 of 2). The hashing piece was measured only on 2026-12-22, at 24 of 24:
  its code lives in a header, and until then the tool planted bugs only in `.c` files. The tracing
  piece has nothing to measure: its functions are switched off in this build, so all 51 bugs tried
  changed nothing. The program's start has no test program, so it has no such measure.

  The dictionary reader was one bug short of the rule, 14 of 24 where 15 are asked. A stronger
  test program was asked for and accepted at 15, just enough. The person running the tool can
  also rule out a bug that no test could see, with a reason that is kept; none has been ruled out
  on this run. The new test program for compression with several threads catches 19. The one
  before it was credited with 22, but it was a different program and each bug was tried on one
  run only, so some of the 22 may have been its own wobble.
- *The shapes of the data.* Rust and C must agree on where each value sits inside a shared block
  of memory. The model had worked out 131 such shapes itself, in the Rust accepted by the
  afternoon of 2026-12-21. 130 of them were then compared with what the C compiler says, and all
  agree; the last one copies nothing the C has. A piece asked for since then is checked when its
  Rust is built.
- *The whole program, 48 named ways (scenarios).* Each is one command on one small input, or on
  none. The session that did the work wrote them all; the person kept the first 32 on 2026-12-24
  and has not been asked about the last sixteen. The first ten, of 2026-12-20: compress one
  generated text at levels 1, 5, 9, 13 and 19, decompress four of the project's own compressed
  files (tiny ones), test one. 22 more were added on 2026-12-23, after the critic's review: help
  and version (`-h`, `-H`, `-V`, `-v -v -V`); writing a file (`file.zst` beside the input, `--rm`,
  `-o`, and `-v -c`); settings (`--ultra -22`, `--fast=3`, `--long`, `-T2`, `--no-check`, and one
  `--zstd=` with three values); an unknown option and a file that is not there; `-l`, `-l -v`, and
  `-d` to a file; and the two variables the start reads (`ZSTD_CLEVEL` as 19 and as `abc`,
  `ZSTD_NBTHREADS` as 2). On 2026-12-23 all 46 pieces were checked again with these: 1,472
  comparisons (46 times 32) of exit status, output, error output and the files left, all the same.
  Before that, the ten were part of every re-check from 2026-12-21 on. Twelve more, of
  2026-12-24, give the program its input on standard input. Six compress: `-c` as a file and
  through a pipe, no arguments at all, `-o`, `--stream-size`, and an empty input. Six are for
  unpacking: `-d -c` as a file and through a pipe, `-t`, `-l`, and `-d -c` and `-d -c -f` on a
  text that is not compressed. The last four were added late that evening. Three use a file that
  stands beside the input or in place of one: compressing one of the project's files with a
  dictionary of 1,000 bytes (`-D`), and training a dictionary on zstd's own header `zstd.h`, cut
  into blocks of 2 KiB, with `--train` and with `--train-legacy`; the dictionary the Rust makes is
  byte for byte the C's. The fourth asks for small compressed blocks
  (`--target-compressed-block-size=1024`). All 46 pieces were then checked again with the 48, and
  all are green; and so they were once more on the night of 2026-12-25, in the new confinements of
  gate `q56`, and three times on 2026-12-26 with the builds of gates `q57`, `q57b` and `q58` (all told
  below).
- *The whole program on many files.* The all-C program and the finished Rust program ran on 820
  files in 36 forms of the command: 29,520 runs, the same result on every one. The first 24 forms
  are the 8 of the first check (`-c`, `-c` at levels 1, 5, 9, 13 and 19, `-d -c`, `-t`) and the 16
  of the scenarios of 2026-12-23 that take a file: 19,680 runs. Ten more, of 2026-12-24, give the
  file on standard input: 8,200 runs. The last two are of the last four scenarios: one compresses
  each file with the dictionary beside it, the other to small blocks. That is 1,640 runs. (The
  first check, on 723 files in 8 forms, was 5,784 runs; it also agreed on the way, from 27 pieces
  on.) The files are three samples, 678 of the project's own, and 139 the session made: four
  larger ones (0.7, 3, 4 and 8.3 million bytes) put together from zstd's own source files, and 135
  compressed by the zstd already installed on this Mac (version 1.5.7). Of those, 97 were added on
  2026-12-23, from files of 64 KB to 8.3 MB. Most of the project's files are small: by the
  critic's count 449 of 676 are under 4 KB. The same 29,520 runs were made again on the night of
  2026-12-25 to 26, in the new confinements, five times on 2026-12-26, twice on 2026-12-27
  (in its first hour and in the afternoon), once on the evening of 2027-01-01 and once in the night
  of 2027-01-02, with the same numbers each time.
- *What those runs did.* Of the first 24 forms, 19 compress: 15,580 runs. The other five expect a
  compressed file: 4,100 runs. In those five, 3,395 runs ended with the same error on both sides
  (`-d -c` 680, `-t` 680, `-l` 677, `-l -v` 677, `-d` 681, of 820 each). The other 705 did the
  work: 419 really decompressed or tested a file and 286 listed one. In the first check it was 86.
  Of the ten forms on standard input, five compress: 4,100 runs, 807 of them ending with the same
  error on both sides, all with `--stream-size=30014`. The other five are for unpacking: 4,100
  runs, 2,876 of them the same error (`-d -c` 680 as a file and 680 through a pipe, `-t` 680, `-l`
  820, `-d -c -f` 16). 420 really decompressed or tested a file; the other 804 are of `-d -c -f`,
  and how many of those decompressed something was not counted. Of the last two forms, which both
  compress, no run ended with an error. In all, 7,078 of the 29,520 runs ended with the same error
  on both sides, and 22,442 without an error.
- *How much of the C these runs run.* The 48 scenarios run 781 of the 1,563 functions the tool
  could watch (the first 32 ran 555, the first 44 ran 608); 72 more could not be watched. Since
  2026-12-24 some of the runs on real files are watched too. When `harness inputs check` has
  compared the two programs and said what came of it, it makes some of the same runs again on a
  copy of the C in which each function leaves a note when it runs: every form, on the first 200
  files at most. Of zstd's 29,520 runs it watched 7,200 (200 files in 36 forms). They were seen to
  run 809 functions, 133 of which no scenario ran. Together the scenarios and these runs were seen
  to run 914 functions, about six in ten (771 before the last four scenarios). Of the other 649 no
  record says that a run of the whole program ran them; what the 22,320 other runs ran is not
  known. Watching tells what the C runs, and compares nothing.
- *zstd's own tests, since 2026-12-25.* The first thing run against this Rust that nobody in this
  project chose. `harness own-tests` ran two suites, each started as zstd's own `tests/Makefile`
  starts it, in a fresh copy of the project with no network and no terminal. One is the main test
  script, `playTests.sh`, in its default form: 55 sections, by their titles from simple tests and
  threads to a named pipe, dictionaries, round trips, `--list` and the benchmark. The other is the 64
  command-line tests of `cli-tests/run.py`. Each command ended with 0 with the C and with 0 with the
  Rust, and with 1 with a stand-in, a program that only fails. The whole call was made twelve times, by
  twelve builds of the tool (gates `q55`, `q55b`, `q56`, `q57`, `q57b`, `q58`, `q59`, `q60`, `q61`, `q66`, `q67` and
  `q68`), with the same outcome; the runs with the Rust took as long as those with the C (about 22 seconds and about one
  minute). What it counts: the exit code of each test command, on one Mac. The tool does not read what the tests print, and the
  stand-in shows only that the tests use the program somewhere. The file that says how to run the two
  suites was written by the session, and
  no person has reviewed it.

**What it does not prove**

- **No check of the tool sends it a signal.** The file handling's test program writes down which
  signals the code asks for, and the C and the Rust ask for the same. What the finished program does
  when one arrives was never compared: Ctrl-C in the middle of work, for one.
- **The program's start is the least checked piece.** It has about 2,800 lines and takes about 68
  long options and 29 short ones. It has no test program and no planted bugs: only runs of the whole
  program check it, 7,200 in its last check (200 files, 36 forms), 919 of them ending in the same
  error. Still never compared with the C by the tool's own runs: decompressing with a dictionary,
  `--patch-from` and `--train-cover`; the names `zstdcat` and `unzstd` and a folder (`-r`), which a
  scenario cannot say today; `--filelist`, `--output-dir-*`, the benchmark (`-b`); `-q` as an option
  of its own, `-k`, `-M`, `--adapt`, `--rsyncable`, `--single-thread`. `-f` was tried only with
  `-d -c` on standard input, and output straight into a file only without arguments. The features file
  holds 48 scenarios, the limit: another one needs a place. zstd's own tests use some of these, by
  the titles of their sections (recursive mode, output folders, the benchmark); which options they
  reach was not listed.
- **Dictionaries were compared narrowly.** One dictionary, of 1,000 bytes, to compress 820 files
  with. Training on one file, zstd's own header, in two of its three ways. One file is not many.
- **Standard input was given one file at a time.** Each of those runs got the bytes of one file,
  as a file or through a pipe. Nothing typed and no stream without an end was ever given, and no
  run was stopped in the middle.
- **The lines its writer guessed are right on this Mac, and still fixed text.** `-v -v -V` prints
  the same 245 bytes as the C. But the Rust always prints `200112L` for `_POSIX_VERSION`, where
  the C prints what the build defines.
- **The Rust was not run on what the trial's own C had compressed.** The compressed files were
  made by zstd 1.5.7 or came with the project. What is shown is that both programs give the same
  compressed bytes in every form that compresses.
- **The file handling reads a dictionary file into memory where the C maps it** (`mmap`). Its
  writer said so. Since the night of 2026-12-24 runs of the whole program use one dictionary, of
  1,000 bytes, with the same result; whether the C maps a file that small is not recorded.
- **Thirteen pieces give C's memory back themselves,** and can do it wrongly in a way the compiler
  cannot see. The memory checker watched them only on what their test programs do.
- **No person has reviewed the Rust,** and it reads like the C it came from. In the program's
  start the writer had no way to call the C's "is this a terminal" helper, because the question
  gives none to C's three standard streams, and it wrote the lines of one tracing option from
  memory.
- **Four pieces are reached by no scenario and by none of the 7,200 watched runs,** by the tool's
  own record: no function in their own files was seen to run. As far as the records tell, only their
  own test programs checked them; what zstd's own tests run of them nothing records. By the
  scenarios alone the count is seven. The other three are reached by at least one watched run: the
  Huffman decoder, the choice of where to split a block, and the names of the errors. The hashing
  piece stands in a header and could not be watched. By our own reading of the C, the four are
  reached by no scenario and no run on real files at all. Three of them serve only the benchmark
  (its two sample makers and its timer loop): it prints timings, so two runs never match, and it
  cannot be a scenario today. zstd's own main test script does run the benchmark, 11 times. The
  fourth is part 8 of the main compression file, which compresses data that was already taken apart
  by someone else's code: the `zstd` program never calls it. Before the last four scenarios the
  count was nine. Those four reach the five pieces that serve the training of dictionaries (the
  dictionary reader, its sorter, and the dictionary builder's three files, of one of which the tool
  could not tell before) and the piece that cuts compressed blocks to a size the user asks for.
- **Five more were only touched** (counted by hand at 39 pieces, with the first ten scenarios). Of
  part 9 of the main compression file, the first ten ways reach the few functions that look up a
  level's settings. In them most of the benchmark itself never runs, nor the ready-made decompression
  dictionary (`-d` with `-D`). The long-distance matching has its option (`--long`) among the
  forms since 2026-12-23; by the record made at gate `q51` the watched runs were seen to run 16
  functions in its file (`lib/compress/zstd_ldm.c`) and the 32 scenarios 11 (how many it has was
  not counted). The tracing piece is called and does nothing in this build.
- **The rest of zstd's own tests was not run:** the large-data tests of the main script (it skips
  them unless asked), the fuzzers, and the other test programs (`fullbench`, `fuzzer`, `zstreamtest`
  and more), which test the library; the trial does not move zstd as a library. Nor was `make check`
  run as a whole. Which of the script's gzip, xz and lz4 tests it skipped, for want of support in
  this build, was not checked.
- **A test program that hangs once in very many runs could count as good.** A run that does not end
  is first only noted, because a busy machine does that too. It is held against the test program
  when it happens in two measures in a row.
- **Speed was never measured by the tool,** neither of the finished program nor of what cutting a file
  costs: calls that stayed inside one file now cross from one part to another. One thing was seen on
  2026-12-25. zstd's own short benchmark, which its test script runs, printed the C as faster:
  compressing by 1.75 to 2.89 times (middle 2.05, 28 results), decompressing by 2.33 to 5.35 times
  (middle 5.02, 30 results), with the same compressed sizes. Those are very short runs on samples of
  64 KB, printed by the program under test. Both programs were built optimised.
- **One machine.** macOS on Apple silicon; nothing here was built on Linux.
- **The Rust is not the C line for line.** Three large pieces came out at half the C's length
  or less (the C repeats code through macros). What is proven is what the test programs and the
  runs show.
- **Compressing with several threads was little run in the whole program.** By zstd's own C, the
  program hands its work to worker threads only for a file above 512 KB. Only the four larger
  files are that large among those that are not compressed yet, so 24 runs of the first check met
  this. In the wider one of 2026-12-23 76 runs compress these four (19 forms), and some more
  compress again those of the compressed files that are as large, which nobody has counted. Two
  things limit what they show. That these runs go through the worker threads is our reading of the
  C, not something the tool reports. And by the same reading only three of the first 24 (the three
  largest files at the fastest level) cut the file into more than one job; in the others one
  worker does it all. (The largest, 8,300,000 bytes, is just under the 8,388,608 at which the
  usual level would make a second job.) Since 2026-12-23 two forms ask for two threads (`-T2` and
  `ZSTD_NBTHREADS=2`); how many of the runs since then make a second job was not worked out.
  Several workers at once rest mostly on the piece's own test program.

**What the README of an exported program can still miss.** The same Rust text, once judged wrong
under an earlier C or test program and green today, is not told. Nor is Rust that was seen to vary
by the tool's builds of 2026-12-21 and 22 (the zstd run has no such record). Speed is measured
with the program's start still in C. Two gaps are closed since gate `q60` (2026-12-26): the README
says what the tool's record holds of the project's own tests, and when the report on real inputs
came with a project from elsewhere, or is not known to have been made on this computer. The
cockpit says the second too since gate `q61` (2026-12-27). Of the project's own tests it says one thing
since gate `q66` (2026-12-27), where the program is written: a finding on record that was made on this
computer. Two more are closed since 2026-12-24: a damaged file among the notes on
runs that did not end no longer hides a finding already read, and runs cut off under a shorter
time limit than today's are told as that and not counted as a difference.

**When the README names a piece as reached by a watched run.** In one state only: when the report
of the comparison is of the program as it stands, is the report of those very runs and, since gate
`q60`, was made on this computer. Once a piece's Rust changes, or a file the check put beside the
inputs, or the check is run again without being watched to its end, the record of watched runs
counts for nothing, and the README says why. Its limits: at most 200 files are watched; `harness
run` passes over the check when its report is current, holds no difference and, since gate `q59`, was
made on this computer. Since gate `q61` it makes the check again also when the report leaves open whether
the C of an accepted piece was in the program, which only one from before 2026-12-24 can. So a project
checked by an older build may have no such record until someone runs `harness inputs check`; another
compiler does not make the record old; and the check takes longer (on zstd 13 minutes 51 seconds,
where it had been 10 minutes 24).

**When a piece's Rust builds in the program and not as a library of its own.** Until gate `q52`
(2026-12-24), once the program's start was in Rust, `harness inputs check` said of such a piece
that its C is used, though the program that ran held its Rust. Now it is counted and recorded as
Rust, and the check says only that the library did not build. If the two programs then differ, no
piece is named as the one behind it: the trial programs that look for it would hold that piece's
C, and the program's start had been blamed that way for another piece's fault. The check says so,
and what to do. The cockpit does not repeat a name that an older report may have got wrong. No
real project has shown this state: the tests make it happen by force, and on zstd every library
builds.

**Input on standard input, since gate `q53` (2026-12-24).** A scenario may say `stdin = "file"` or
`stdin = "pipe"`. With the first the program gets its input as from `program < file`: it can
measure it and jump about in it, and cannot write to it. With the second it gets it as from `cat
file | program`: in order, and in parts. The C and the Rust get the same bytes and nothing else,
and the check on real inputs gives each file that way too. Without the key the standard input is
empty as before, and no older features file, verdict or report changed by it. One limit is known:
how large the parts of a pipe are depends on timing, so a program that shows that can differ by
chance.

**More files beside the input, since gate `q54` (2026-12-24).** A scenario may say `files = […]`
and name up to 8 more files, samples or files of the project of at most 8 MiB each. They stand in
the folder the program runs in, the same for the C and the Rust, and beside every file of the
check on real inputs too, when the scenario has an input. What a run is told to have left is then
only what it made or changed. A file that is missing keeps that one scenario from being run, and
is named. Once such a file changes, the report on real inputs no longer counts as current. A
scenario may have 12 arguments, 8 before. Without the key no older features file, verdict or
report changed. Still not to be said: a run that uses what an earlier run made, the program under
another name, a folder.

**A project's own tests, since gate `q55` (2026-12-25).** A person writes their test command in a small
file, and `harness own-tests run` runs it up to three times: with the program all in C, with a stand-in
that only fails, and with the program as it stands. It says "passes" only when the command ended with 0
with the first, ended by itself and not with 0 with the second, and ended with 0 with the third, all in
one call. Each run is made in a fresh copy of the project and shut in, by a fence that refuses all but
the acts tests ordinarily need. So some honest tests cannot run there: one that needs a local port,
memory shared by name, a pretend terminal or the user's name, for example
([the page](topics/own-tests.md) has the list). It works on macOS only and for a program, not for a
library. It asks no model and changes no verdict.

**What the status says of the two checks of the whole program, since gate `q59` (2026-12-26).** `harness state
status` has a line on the check on real inputs and one for each suite of the project's own tests: what was
found, on which day, how much of the program was Rust, and what it can see to be different now. Of an old
result that is no finding it says the day and what is different, and no outcome. It does not see a change to
the C alone, to the tests or to the inputs ([the list](SCHEMAS.md)). A report that came with a project from
elsewhere is said to have come along, and nothing it found; `harness run` then makes the check on real inputs
again, and `harness own-tests run` does not keep such a result. On zstd the three lines were held against the
two reports, with all as it was. An old result, a finding, a suite taken out of the file and a report from
elsewhere were seen only in the tool's own tests. Since gate `q60` (2026-12-26) the README of an exported
program says the same of both checks, from the same function. It gives a tick only to a result that was made on
this computer, is still of the same Rust (and of the same suite, or the same files beside the inputs), compared
or ran something, found nothing, and leaves no doubt that the Rust of every accepted piece was in the program. A
suite that passed with the C and not with the Rust is counted in the README's last word and in the last line of
`harness export`. Since gate `q66` (2026-12-27) `harness run` and the cockpit's run write no program while such a
finding, made on this computer, is on record, nor when the check on real inputs compared no run: a run that comes
as far as the write ends saying so. `harness export` and the cockpit's `Write the Rust program to a folder` are
then the ways to write it all the same, each by its own check on the judge's three samples (the cockpit's dialog
says first what the checks found). After such a write the cockpit says `Done, but …` and what was found, where it
otherwise has its tick. Neither stop has been made on a real program: the tool's own tests hold them. On zstd both
suites and the real inputs have their tick; a row on them without one was seen only in the tool's own tests.
Since gate `q61` the cockpit says the same of the check on real inputs, on its Inputs row and card, and its start and
end screens count that check as done only for a clean result made on this computer. Its run of the plan goes by the
rule `harness run` goes by, or a stricter one, for when the check need not be made again. What that run does while the
project cannot be read is told next. No command on zstd shows the cockpit, so all of this was seen only in the tool's
own tests.

**When the cockpit cannot read the project, since gate `q62` (2026-12-27).** A mistake saved in `harness.toml`, or a
damaged plan, makes the cockpit's next read fail. It goes on showing the project as it was last read, and now says so in
one line for as long as that is so; the next step is to read again (Space or `g`), and `i` has the whole reason. Three
things do not start then: the run of the plan, the re-check on this computer of all pieces checked elsewhere, and the
next step of the set-up. The menus keep the other acts. Since gate `q63` (2026-12-27) a run of the plan or such a
re-check that is already going waits: a command it had started runs to its end, and after that it starts nothing and
decides nothing until a read succeeds. The cockpit tries one about every two seconds, and the run goes on by itself with
the first that succeeds, by the project as it then is. Esc stops it; its end line then says of the piece in hand only what
its command had said, or that what came of it was not known. With gate `q63` such a run could get stuck once the
project could be read again, and Esc did not stop it then: when `g` was pressed in the moment in which a command of the
chat's ended, and the reads around it fell in one rare order. That is mended since gate `q64` (2026-12-27); it was found
by reading, and one test walks the orders. All of this was seen only in the tool's own tests, which save such a mistake
and read again: nobody pressed the keys in a real terminal for these three rounds, and how long a read of a large
project takes when it fails late was not measured.

**What the cockpit says of Esc while a run is on, since gate `q65` (2026-12-27).** While a run of the plan, or the
re-check of all pieces checked elsewhere, is on, Esc stops that run, in the lists and in the chat. It did so before, but
the bottom row, the chat's buttons and several sentences named Esc for other things: to go back, to decline a request of
the chat, to stop its reply. Now the bottom row says `Esc stop the run` or `Esc stop the re-check`, and nothing of Esc
once the run is stopping; the buttons read `[Decline]` and `[Hold]`; and a piece's Next line and the greyed reasons name
Ctrl-C in the chat as what stops its reply, but not while a run of the plan is on, which that key would end too. No key
does anything different. Since gate `q66` (2026-12-27) a line that stays on the screen and says that the chat is
answering, or that Ctrl-C in the chat stops it, goes or says what is so by the next frame. A few words can still outlive
the moment they were written for (the entries of both gates in [DECISIONS.md](../DECISIONS.md) name them). This too was
seen only in the tool's own tests, one of which presses Esc in 67 states of a run and its chat: nobody pressed the keys
in a real terminal.

**What the start screen says before a run, since gate `q67` (2027-01-01).** It no longer says `signed in`: it names what
Claude Code will sign in with, and says that this is checked when the chat starts. A row says what a run does: a piece
that passes is accepted without asking, and Esc stops the run after the step in hand. When something is wrong with Claude
Code itself, Space shows how to fix it and starts no run. And when what Space would do has changed by itself, because a run
ended for example, Space does nothing for one second, and one pressed then is told so; where Space is refused it says why
at once. One test presses Space on the start screens it lists, in up to eight states each, and holds that something begins
where the screen offers a step and nothing where it refuses one; it does not hold that what begins is the very thing the
line names. All of this was seen only in the tool's own tests: nobody pressed the keys in a real terminal.

**When the cockpit asks how a program is run, since gate `q68` (2027-01-02).** When a program is accepted, the tool
tries it on three sample files. Until this gate a program that printed the same for all three, its help text for
example, counted as understood, and the check of the whole program was switched on. Now the command says that this does
not show how the program is run, and the check stays off until somebody says it. Two things this rule gets wrong: a
checker that prints one fixed line for every file is caught by it, and a program that prints its file's name or the time
is not. Once there is a plan, the start screen asks that one thing where it is not said, before the check of pieces that
came with the folder and before a run; `not now` lasts until the cockpit is started again, or until flags given later
end in an error or print nothing. An accept that a person starts in the cockpit now reads the project's files again just
before. Where another terminal has changed meanwhile what the person was shown, nothing starts and what holds now is
shown; and where an accept is refused, the reason is on the screen whole. On a real project the question was seen once,
on cJSON, whose test program prints the same for every sample file: the script that draws the README's pictures pressed
the keys and left the line empty. The rest was seen only in the tool's own tests, and no person pressed the keys in a
real terminal. On zstd nothing of it shows, for how that program is run was said long ago.

**The fence a person's program runs in, since gate `q56` (2026-12-25).** The fence of a project's
own tests refuses whatever it does not allow. Now the three others that a person's program runs in do too:
for a piece's test program, for the whole program in a scenario or on real inputs, and while speed is
measured. What a C or Rust program ordinarily does works there, about forty things that tests run one by
one; the rest is refused, with the C and with the Rust alike. Two losses a person can meet. In a closed
folder (the home folder, the project, the shared temporary folders) a file that is not there reads
"Operation not permitted" and not "No such file", so a program that goes on only after "No such file"
stops. And other disks (`/Volumes`) and `/tmp` are closed: a file or a library a program needs from there
must be brought to where a run may read it ([the judge's page](topics/judge.md) says how). Three fences
still allow what they do not refuse, with plain refusals added: the compilers' and other tools', the
project map's compiler's and the benchmark scorer's; since gate `q58` a fourth, for the build of that scorer
(below). On zstd nothing that passed before fails in the new
fences: 46 pieces, 48 scenarios, 29,520 runs, both of its own suites. That does not show that they hold
against a program that tries to get out. For that there are the tests that ask macOS about each act, the
texts of the fences held by tests, and ten readings by reviewers, for one version of macOS on one computer.
What this gate still left open, a second process that outlives its test program, is closed since gate `q57`:

**When a test program's run has ended, since gate `q57` (2026-12-26).** A piece's test program may start a
second process, and its C may do that. When the test program ends, or runs out of time, every process it
started is ended with it, also one that had left its group, before the harness looks at, reads or removes
what the run left. The same holds for whatever else runs in that fence, the whole program on the judge's three
samples for one, and for the benchmark's scorer. When the harness cannot make sure of it, it says so, gives
neither GREEN nor RED, leaves the run's folder as it is, and says that restarting the computer ends what may
still run ([the judge's page](topics/judge.md) has the words). Three things to know with it. It does not hold
for the compilers and other tools, nor for a run without a fence (`--allow-unsandboxed`); in a scenario and
while speed is measured a program cannot start a second process at all. A piece's check now needs a compiler
that belongs to the system, from Xcode or the Command Line Tools put there by Apple's installer: the harness
builds a small helper with it, and runs no test program without that helper. And a chain of processes that
each start the next and end, faster than they are found, could in theory still be missed; it stays in the
fence. On zstd nothing changed: 46 pieces, 48 scenarios, 29,520 runs, both of its own suites, with the same
results. That shows that the new way disturbs nothing there. It does not show that a second process is ended,
for zstd's test programs, as far as we know, start none. For that there are the tool's own tests, with ten ways
of making one, and three readings by reviewers, two of which found something to mend first; all of it on
one version of macOS on one computer.

**When a command is stopped, since gate `q57b` (2026-12-26).** A stop (Ctrl-C) waits until a test program or a run
of the project's own tests has been ended with all it started: ordinarily a moment, a minute at most, and after two
seconds the command says so. A folder in which processes of a run may still be alive is left alone and named at the
command's end, with what to do. On zstd nothing reached this, and the results were the same again; it rests on the
tool's own tests, which do not try a stop that really takes long. Found by reading and not mended: the tool removes
its folders by their full path, so a process that is still alive, one that a compiler left for example, could put a
link in the place of a folder above, and what has the same name behind it would be removed. Nothing shows that it
ever happened.

**When the benchmark's scorer is built, since gate `q58` (2026-12-26).** The scorer is built from crates the
person fetched, and code of some of them runs during that build. What it starts is now ended with the build, as
a test program's processes are with its run, and the build has a fence of its own: the tools' fence, with one
temporary folder of its own in the place of the shared ones, and a few more refusals. What it leaves in the
place of its folders is not followed. The real scorer was built in that fence by the `harness` command itself,
started by the session and not by a test, and three cases came out as they did before. That does not show that
the fence holds against code that means harm; for that there are the tool's own tests and two readings by
reviewers. What the tools' fence leaves open is open to that code too. And a piece whose manifest calls it a
procedural macro, a crate that the compiler loads and runs while it builds another, is refused before cargo sees
it. On zstd nothing changed. The checks of this gate were not clean in one line: one test of the tool's own
(`stale_launchers_go_but_never_one_in_use`) failed, and passed when its crate was checked again on the same
code. It has failed now and then since October, in code this gate does not change. Since gate `q60` the test
asks again for up to 2 seconds, because a child that another test is just starting may hold a copy of the lock:
the mend is in the test, not in the tool. Nine gates have passed with it (`q60` to `q68`), which does not show that it
is gone.

**The tool's own tests and the person's list of adopted projects, since gate `q61` (2026-12-27).** The tool keeps a
file, in the home folder, that lists the projects a person has adopted. Some of the tool's own tests could read that
real file when no other test had set a scratch one first. They only read it. It was seen on 2026-12-26, when one of them
was run alone; every gate before `q61` may have done it too. 22 tests now set a scratch list, seven of them only to be
safe, and the script that runs a gate gives every test run one. Not covered: a test that a person runs by hand with
cargo. More tests may have the gap, for not every one that could was looked at.

**How many pieces, since gate `q55b` (2026-12-25).** The first run of zstd's own tests said "46 of 47
pieces" where the status said 46 of 46: it counted a unit that is no piece of the program any more, as
`harness build --to` did too. Now each command that says it gives the status' number, and says "all" or
"the Rust program" only when no piece of the program stays in C. Before that, `harness inputs check`
could call a program the Rust program while a piece outside its count, one set aside or one no test
program can check, was still C. On zstd there is no such piece, so what it said there was true. A
report of `inputs check` written before this gate reads as if none stayed C, until the check is run
again.

**What it cost, and what it found wrong with the tool.** On the first day the set-up took three
readings of the project, two tries at accepting it and eight answers to a question the tool
should not have asked. By midday the count stood at 10 of 30, and what held it there was the
tool, not the model: how it reads a project this shape, questions too large to read, a thread
rule that was wrong, a planted-bug measure that judged some test programs on a handful of bugs
and never measured six, a memory-checker comparison that refused a right answer three times, and
ten things the questions said wrongly or not at all. Each was fixed the same day and thirteen
more pieces went into Rust.

On 2026-12-21 the first half of the day brought two walls down: a circle of files too large for
one question is cut into its files, and a piece's Rust may reach what its C calls in C's library
(closing a stream, C's error number, a file's times). Nine pieces went in.

The second half repaired the tool where those nine had shown it wrong. Bugs are now planted in
code the tool had skipped without saying so: it had found no place for a bug in the 1,347 lines
of `cover.c`, and there are 646. The C compiler's own sizes and positions are given to the model
and checked when its Rust is built. The questions now say what the C does in this build, and
which rules a test program is held to. Two more pieces went in, `cover.c` and the frame
decompressor (2,511 lines), and a third was turned back, as told above. All eleven of these
passed on their first Rust answer; three of the eleven needed a second test program.

In the evening the tool learned that one run is not proof where threads run, and the piece that
had been turned back went in, with a new test program and a new Rust.

In the night the largest file was cut into nine parts. All nine have an accepted test program
(18 to 24 of 24 planted bugs caught; two needed one repair), and four are in Rust, each on its
first answer. The night also cost three Rust answers that no judge could accept, for the fault
told above; they were accepted a day later. The record is the entries of 2026-12-19 to 2026-12-22
in [DECISIONS.md](../DECISIONS.md).

## Never run at all

- On **Linux**: no program was moved there. The project's automatic tests are set to run there, and
  that job has failed since 2026-09-17; no record says whether the tool itself builds. (One small Rust
  library from the PHP trial of December 2026, not the tool, was built and run in a Linux container.)
  On **Windows**: not tried.
- By **anyone outside this project**.
- With **a paid model service called directly**. The direct connection was used twice, on 2026-09-19,
  on one piece of zopfli with a very small local model; neither try gave Rust that passed.
  Every accepted answer came through the hand-off (a question file, an answer file).
- **A library as the finished thing** (a Rust crate with the same C interface, no program around
  it).
- **A library's own tests by the tool:** `harness own-tests` needs a program to hand to the tests.
  cJSON's were run by hand; a program's own tests, by the tool, on zstd only (cmark's by hand).
- **A project's own tests from the cockpit:** the command line only, so far. The cockpit runs none of them; since gate
  `q66` it says a finding they left on record.
- **The whole benchmark in the fence its scorer has since gate `q56`,** and under the helper that ends its
  processes since gate `q57`: the real scorer was run there on 2026-12-26, for three cases, one of which gives a
  score. In the new fences `harness perf` ran only in the tool's own tests. One new project was mapped in
  them, bzip2 on 2027-01-01 (above).
- On **a computer the tool has never run on**, or under a new account. What was tried are new, empty home folders on our own Mac.
  There the first `harness doctor` failed from gate `q57` (2026-12-26) to gate `q68` (2027-01-02): the tool made its own
  folder in the home folder readable by others, and a moment later refused it because it was not private. That is mended.
  On such home folders the tool's own tests now run the doctor and the helper that failed; by hand `harness doctor` and
  `harness demo` ended well; and the script that draws the README's pictures took the cockpit from its first screen to the
  one before a run. The tests that were there before still use the home folder of the account they run in.
- **Several pieces at once**: the judge takes one piece at a time.
- **A signal that really arrives,** in any program: no check of the tool's ever sends one, so what the
  Rust does then has never been compared.
