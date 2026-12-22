# What has been run, and what never was

The honest count, kept current. Every number here comes from the tool's own records of a run or
from a dated entry in [DECISIONS.md](../DECISIONS.md). Last updated 2026-12-21.

**In one line.** RuHarness has moved two small C programs to Rust whole (cmark, cJSON), most of
a third (lz4), and 35 of the 38 pieces of a large one (zstd, 150 C files). No one outside this
project has used it yet.

## Real programs

| Program | Size | How far | What proves it | When |
|---|---|---|---|---|
| **zstd** (compression) | 150 C files in the project; the `zstd` program is 39 of them, about 45,000 lines | 35 of 38 pieces, 69 lines in every 100. Not finished: three pieces stay in C, the one holding the program's start among them | Each piece against the C by its own test program; the program as it stands and the all-C program agree on 5,776 runs over 722 files, decompression included | 2026-12-21 |
| **cmark** (Markdown) | 19 C files, about 7,000 lines | All 19 pieces in Rust on a working copy; 18 of 19 on its owner's own project | Builds with cargo alone; same output as the C on 21,606 runs over 831 real files; cmark's own tests pass | December 2026 |
| **cJSON** (JSON library) | 1 file, 3,206 lines | 2 of 2 pieces | Builds with cargo alone; 107 of 107 of cJSON's own public tests | December 2026 |
| **lz4** (compression) | 12 files, about 14,000 lines | 8 of 10 pieces | Each piece by its own test program, and the program as it stands on its command-line scenarios | November 2026 |
| **liblzg** (compression) | about 1,600 lines | 3 of 4 pieces | Each piece by its own test program | October 2026 |
| **zopfli** (shipped example) | 13 files | 1 of 11 pieces | That piece by its own test program | September 2026 |

Also run: 100 small library exercises from a public test set (TRACTOR): 70 of 77 pass on the
public part and 16 of 17 on the held-back part (September 2026). They are exercises, not programs.

**What these numbers do not say.**

- *zstd:* see the section below. In short: it is not a finished Rust program, its own tests and
  its speed were never run, and nine pieces rest on their own test programs alone.
- *cmark:* the last piece (the program's start) is moved only on the working copy. A crate that
  other Rust code can use as a library is not made.
- *cJSON:* the small program around the library takes no input, so its "real inputs" are one run
  repeated; the library's evidence is its own tests. Two later revisions that the judge passed
  crashed some of those tests: the judge alone was not enough there.
- *lz4:* never written out as a Rust program; its own tests were never run; two pieces stay in C
  (the program's start, and one for which no test program could be made).
- *liblzg, zopfli:* small, and never finished.

## zstd, the first program over a hundred files (2026-12-19 and 2026-12-21)

zstd 1.6.0 (its development branch), downloaded for this run, on one Mac (Apple silicon). Nothing
was written by hand: every test program and every line of Rust came from a model (Opus) that saw
only the tool's question and, after a refusal, the tool's own words. No writer was told by us why
an answer was refused. When a refusal turned out to be the tool's own fault, the piece was set
aside until the fault was fixed, not given more turns.

**Why the count went from "of 30" to "of 38".** The program did not grow. Files that call each
other in a circle used to be one piece, whatever their size, and three such circles were too
large to handle. The tool now cuts a circle that large into its files, so those three pieces
became eleven.

**What happened to the 38 pieces**

| | Pieces | |
|---|---|---|
| In Rust and accepted | **35** | 31,343 lines of C became 30,783 lines of Rust (the helper modules the tool writes itself are not counted), with no `unsafe` in any piece's logic. 23 went in on 2026-12-19 and twelve on 2026-12-21. 33 of the 35 passed the judge on the first answer of the try that was accepted. All of zstd's decompression is in Rust, and so is its compression with several threads |
| Too large for one answer | 1 | The main compression file (`zstd_compress.c`, 8,404 lines). Its question alone would be larger than a model can be asked to read, and the tool cannot cut inside a file yet. A trial has shown that it can be done; it is being built |
| Cannot be moved yet | 2 | The file handling (`fileio.c`) re-sends a signal, a message from the system such as "stop". The piece holding the program's start reads the environment (settings given from outside), and it moves last. Until both can move, zstd cannot be finished whole |

**The piece whose result varied, and what it changed.** The Rust for compression with several
threads was accepted on the afternoon of 2026-12-21, and the next re-check turned it back. Of its
first nine checks, six passed and three failed. The fault was in the test program. It printed how
many times the code had asked for memory, and with several threads at work that number depends on
which thread gets there first: it changed from run to run on the C itself. So that program could
not judge any Rust, and one run of it proved nothing, whether it passed or failed.

The tool now runs such a test program many times and accepts a result only when it is the same
every time (the rule is under "What proves the 35"). A new test program was asked for, then a new
Rust, and both were accepted. The piece was then checked three more times, all green. The first
Rust was never judged by the new test program, so whether it was right or wrong is not known.
(The count was given as "35 of 38" that afternoon, corrected to 34 within the hour, and is 35
since the evening.)

**What proves the 35**

- *Each piece against its C.* A test program calls the piece's functions with many inputs; the
  judge runs it on the C and on the Rust, plain and under a memory checker, and compares every
  byte printed.
- *The same on every run.* Eight of the 35 pieces have a test program that runs threads, their
  own or those of a function they call: the thread pool, compression with several threads, the
  file reading and writing in the background, the benchmark, the dictionary reader, and the
  dictionary builder's three files. For these, each build of the test program is run up to 20
  times, four at once, and one run that differs is a refusal. All eight passed on 2026-12-21,
  each with the full 20. For the other pieces the Rust is run twice. Twenty runs do not see
  everything: a fault that shows one time in twenty slips past them about one time in three.
- *How strong those test programs are.* The tool plants small bugs in the C (a `<` made `<=`, a
  1 made 2) and counts how many the test program catches. Measured at 24 bugs a piece, 33 of the
  35 test programs pass (15 to 24 caught; two small pieces have fewer than 24 places for a bug).
  The other two:
  - The hashing piece was never measured, because its code lives in a header and the tool plants
    bugs only in `.c` files. Its test program still counts, with its strength unknown.
  - The tracing piece has nothing to measure: its functions are switched off in this build, so
    all 51 bugs tried changed nothing.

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
- *The whole program, ten named ways.* Compress at levels 1, 5, 9, 13 and 19, decompress four
  of the project's own compressed files, test one. On 2026-12-21, after the last piece went in,
  the 34 others were checked again one by one on the program as it stands, these ten ways
  included, and the last piece three times: all green.
- *The whole program on real files.* The all-C program and the one with 35 Rust pieces
  ran on 722 files in 8 ways: 5,776 runs, the same result on every one. (On the first 719 of
  these files the same check also agreed after 27 pieces, 29, 32, 33, 34 and 35.) The files are three
  samples, 678 of the project's own files, and 38 files compressed by the zstd already
  installed on this Mac (version 1.5.7, four levels), which both programs then decompressed;
  and three larger ones (0.7, 3 and 4 million bytes) put together from zstd's own source files.
  1,358 of the runs end with the same error on both sides: a file that is not compressed,
  given to be decompressed.

**What it does not prove**

- **It is not a Rust program yet.** Three pieces stay in C and they hold 31 lines in every 100,
  the main compression file and the program's start among them.
- **Nine pieces were never reached by a run of the whole program.** Benchmark mode prints
  timings, so two runs never match, and dictionary training needs many input files at once:
  neither can be a named way today. Eight pieces serve only those two (the benchmark's two
  sample makers and its timer loop, the dictionary reader, its sorter, and the dictionary
  builder's three files). The ninth cuts compressed blocks to a size the user asks for, an option
  no named way uses. All nine rest on their own test programs. The three larger files change nothing
  here: they are compressed, decompressed and tested in the same eight ways.
- **Four more were only touched.** Most of the benchmark itself never runs, nor most of the
  long-distance matching (`--long`), nor the ready-made decompression dictionary (`-D`). The
  tracing piece is called and does nothing in this build.
- **zstd's own tests were never run** against the program as it stands.
- **Speed was never measured.**
- **One machine.** macOS on Apple silicon; nothing here was built on Linux.
- **The Rust is not the C line for line.** Three large pieces came out at half the C's length
  or less (the C repeats code through macros). What is proven is what the test programs and the
  runs show.
- **Compressing with several threads was barely run in the whole program.** By zstd's own C, the
  program hands its work to worker threads only for a file above 512 KB, and none of the first
  719 files is that large. The three larger ones were added for this: 18 runs compress them. Two
  things limit what they show. That these runs go through the worker threads is our reading of
  the C, not something the tool reports. And by the same reading only two of the 18 (the two
  largest files at the fastest level) cut the file into more than one job; in the others one
  worker does it all. No named way asks for a number of threads. Several workers at once rest
  mostly on the piece's own test program.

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
had been turned back went in, with a new test program and a new Rust. The record is the entries
of 2026-12-19 and 2026-12-21 in [DECISIONS.md](../DECISIONS.md).

## Never run at all

- On **Linux**: never built there. On **Windows**: not tried.
- By **anyone outside this project**.
- With a **model called directly**: every answer so far came through the hand-off (a question
  file, an answer file); the direct connection is written and has never been used.
- **A library as the finished thing** (a Rust crate with the same C interface, no program around
  it).
- **A project's own tests as a step** of the journey: twice by hand (cJSON, cmark), never by the
  tool.
- **Several pieces at once**: the judge takes one piece at a time.
- **A whole large program**: zstd stops at 35 of 38. The three left need two things the tool
  does not have yet: a way to handle a file too large for one answer, and the environment and
  signals. Both are being built.
