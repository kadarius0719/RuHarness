# What has been run, and what never was

The honest count, kept current. Every number here comes from the tool's own records of a run or
from a dated entry in [DECISIONS.md](../DECISIONS.md). Last updated 2026-12-19.

**In one line.** RuHarness has moved two small C programs to Rust whole (cmark, cJSON), most of
a third (lz4), and 23 of the 30 pieces of a large one (zstd, 150 C files). No one outside this
project has used it yet.

## Real programs

| Program | Size | How far | What proves it | When |
|---|---|---|---|---|
| **zstd** (compression) | 150 C files in the project; the `zstd` program is 39 of them, about 45,000 lines | 23 of 30 pieces, 39 lines in every 100. Not finished: the piece holding the program's start stays in C | Each piece against the C by its own test program; the program as it stands and the all-C program agree on 5,752 runs over 719 real files, decompression included | 2026-12-19 |
| **cmark** (Markdown) | 19 C files, about 7,000 lines | All 19 pieces in Rust on a working copy; 18 of 19 on its owner's own project | Builds with cargo alone; same output as the C on 21,606 runs over 831 real files; cmark's own tests pass | December 2026 |
| **cJSON** (JSON library) | 1 file, 3,206 lines | 2 of 2 pieces | Builds with cargo alone; 107 of 107 of cJSON's own public tests | December 2026 |
| **lz4** (compression) | 12 files, about 14,000 lines | 8 of 10 pieces | Each piece by its own test program, and the program as it stands on its command-line scenarios | November 2026 |
| **liblzg** (compression) | about 1,600 lines | 3 of 4 pieces | Each piece by its own test program | October 2026 |
| **zopfli** (shipped example) | 13 files | 1 of 11 pieces | That piece by its own test program | September 2026 |

Also run: 100 small library exercises from a public test set (TRACTOR): 70 of 77 pass on the
public part and 16 of 17 on the held-back part (September 2026). They are exercises, not programs.

**What these numbers do not say.**

- *zstd:* see the section below. In short: it is not a finished Rust program, its own tests and
  its speed were never run, and five pieces rest on their own test programs alone.
- *cmark:* the last piece (the program's start) is moved only on the working copy. A crate that
  other Rust code can use as a library is not made.
- *cJSON:* the small program around the library takes no input, so its "real inputs" are one run
  repeated; the library's evidence is its own tests. Two later revisions that the judge passed
  crashed some of those tests: the judge alone was not enough there.
- *lz4:* never written out as a Rust program; its own tests were never run; two pieces stay in C
  (the program's start, and one for which no test program could be made).
- *liblzg, zopfli:* small, and never finished.

## zstd, the first program over a hundred files (2026-12-19)

zstd 1.6.0 (its development branch), downloaded for this run, on one Mac (Apple silicon). Nothing
was written by hand: every test program and every line of Rust came from a model (Opus) that saw
only the tool's question and, after a refusal, the tool's own words. No writer was told by us why
an answer was refused. When a refusal turned out to be the tool's own fault, the piece was set
aside until the fault was fixed, not given more turns.

**What happened to the 30 pieces**

| | Pieces | |
|---|---|---|
| In Rust and accepted | **23** | 17,518 lines of C became 16,874 lines of Rust, with no `unsafe` in any piece's logic. 21 of the 23 passed the judge on the first answer |
| The model answered "this cannot be done under the rules" | 4 | Two file helpers: the Rust has no allowed way to close or seek a file, ask whether a stream is the terminal, set C's error number or a file's times, or end the program; one also keeps a lock inside a C struct. The dictionary builder and the frame decompressor: too large for one answer, and each shares a struct or a lock with another piece |
| The question was too large to ask | 1 | The compression core, six files the tool keeps as one piece: about 308,000 tokens of question against a limit of 180,000 |
| Stay in C by rule | 2 | They read the environment or re-send signals, which the tool does not move yet. One of them holds the program's start, so zstd cannot be finished whole today |

**What proves the 23**

- *Each piece against its C.* A test program calls the piece's functions with many inputs; the
  judge runs it on the C and on the Rust, plain and under a memory checker, and compares every
  byte printed.
- *How strong those test programs are.* The tool plants small bugs in the C (a `<` made `<=`, a
  1 made 2) and counts how many the test program catches. Measured at 24 bugs a piece, 21 of the 23 test programs pass (17 to 24 caught; two small pieces have
  fewer than 24 places for a bug). One cannot be measured: the hashing piece, whose code lives
  in a header. One is a single bug short of the rule: the dictionary reader, 14 of 24 where 15
  are asked. Reading its C shows at least six of the ten misses sit where no test can see (a
  fill nothing reads, the exit code of a failed close, a bound at two billion samples), and
  two tries at a stronger test program caught fewer, so it stays accepted on its first record.
- *The whole program, ten named ways.* Compress at levels 1, 5, 9, 13 and 19, decompress four
  of the project's own compressed files, test one. All 23 pieces were re-checked against them:
  all green.
- *The whole program on real files.* The all-C program and the one with 23 Rust pieces
  ran on 719 files in 8 ways: 5,752 runs, the same result on every one. The files are three
  samples, 678 of the project's own files, and 38 files compressed by the zstd already
  installed on this Mac (version 1.5.7, four levels), which both programs then decompressed.
  1,352 of the runs end with the same error on both sides: a file that is not compressed,
  given to be decompressed.

**What it does not prove**

- **It is not a Rust program yet.** Seven pieces stay in C and they hold 61 lines in every 100,
  the compression core and the program's start among them.
- **Five pieces were never reached by a run of the whole program.** Benchmark mode prints
  timings, so two runs never match, and dictionary training needs many input files at once:
  neither can be a named way today. The pieces that serve only those two (the benchmark's two
  sample makers and its timer loop, the dictionary reader and its sorter) rest on their own
  test programs, and most of a sixth (the benchmark itself) does too.
- **zstd's own tests were never run** against the program as it stands.
- **Speed was never measured.**
- **One machine.** macOS on Apple silicon; nothing here was built on Linux.
- **The Rust is not the C line for line.** Three large pieces came out at half the C's length
  (the C repeats code through macros). What is proven is what the test programs and the runs
  show.
- **Threads were not run as a way of use.** The thread pool is in Rust and passes its own test
  program, but no named way compresses with several threads.

**What it cost, and what it found wrong with the tool.** The first set-up took three readings
of the project, two tries at accepting it and eight answers to a question the tool should not
have asked. By midday the count stood at 10 of 30, and what held it there was the tool, not the
model: how it reads a project this shape, questions too large to read, a thread rule that was
wrong, a planted-bug measure that judged some test programs on a handful of bugs and never
measured six, a memory-checker comparison that refused a right answer three times, and ten
things the questions said wrongly or not at all. Each was fixed the same day (the record is the
2026-12-19 entry in [DECISIONS.md](../DECISIONS.md)) and the pieces were asked again with no
help: thirteen more went into Rust, twelve of them on the first answer.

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
- **A whole large program**: zstd stops at 23 of 30, and the seven left need designs the tool
  does not have yet (a piece too large for one answer, a struct shared by two pieces, a wider
  grant for files, the environment and signals).
