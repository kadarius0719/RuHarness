# What has been run, and what never was

The honest count, kept current. Every number here comes from the tool's own records of a run or
from a dated entry in [DECISIONS.md](../DECISIONS.md). Last updated 2026-12-21.

**In one line.** RuHarness has moved two small C programs to Rust whole (cmark, cJSON), most of
a third (lz4), and 34 of the 38 pieces of a large one (zstd, 150 C files). No one outside this
project has used it yet.

## Real programs

| Program | Size | How far | What proves it | When |
|---|---|---|---|---|
| **zstd** (compression) | 150 C files in the project; the `zstd` program is 39 of them, about 45,000 lines | 34 of 38 pieces, 65 lines in every 100. Not finished: four pieces stay in C, the one holding the program's start among them | Each piece against the C by its own test program; the program as it stands and the all-C program agree on 5,752 runs over 719 real files, decompression included | 2026-12-21 |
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
| In Rust and accepted | **34** | 29,395 lines of C became 29,581 lines of Rust, with no `unsafe` in any piece's logic. 23 went in on 2026-12-19 and eleven on 2026-12-21. 32 of the 34 passed the judge on the first answer of the try that was accepted. All of zstd's decompression is now in Rust |
| Written, accepted, then taken out again | 1 | Compression with several threads (`zstdmt_compress.c`, 1,948 lines). The same check on the same Rust sometimes passes and sometimes fails: see below the table |
| Too large for one answer | 1 | The main compression file (`zstd_compress.c`, 8,404 lines). Its question alone would be larger than a model can be asked to read, and nothing cuts inside a file yet |
| Cannot be moved yet | 2 | The file handling (`fileio.c`) re-sends a signal, a message from the system such as "stop". The piece holding the program's start reads the environment (settings given from outside), and it moves last. Until both can move, zstd cannot be finished whole |

**The piece whose result varies.** The Rust for compression with several threads passed the judge
on its first answer and was accepted. The next re-check turned it back. Of its first nine checks,
six passed and three failed. What differs is a count the test program prints: how many times the
code asked for memory (for example 18 in the C and 16 in the Rust, for the same number of bytes).
Several threads work at once, and which one gets there first is not the same on every run, so the
count is not either. The C's own count was also seen to move between two of its runs. So it is not
known yet whether the fault is in the Rust or in what the test program prints, and one lucky run
must not settle it. The piece is not counted, and the program uses its C. (The count was given as
"35 of 38" that afternoon, and corrected within the hour.)

**What proves the 34**

- *Each piece against its C.* A test program calls the piece's functions with many inputs; the
  judge runs it on the C and on the Rust, plain and under a memory checker, and compares every
  byte printed.
- *How strong those test programs are.* The tool plants small bugs in the C (a `<` made `<=`, a
  1 made 2) and counts how many the test program catches. Measured at 24 bugs a piece, 31 of the
  34 test programs pass (17 to 24 caught; two small pieces have fewer than 24 places for a bug).
  The other three:
  - The hashing piece was never measured, because its code lives in a header and the tool plants
    bugs only in `.c` files. Its test program still counts, with its strength unknown.
  - The tracing piece has nothing to measure: its functions are switched off in this build, so
    all 51 bugs tried changed nothing.
  - The dictionary reader is a single bug short of the rule, 14 of 24 where 15 are asked.
    Reading its C shows at least six of the ten misses sit where no test can see (a fill nothing
    reads, the exit code of a failed close, a bound at two billion samples). The person
    running the tool can rule such a bug out, with a reason that is kept. None has been ruled out
    on this run, so the piece stays accepted on its first record.
- *The shapes of the data.* Rust and C must agree on where each value sits inside a shared block
  of memory. The model had worked out 131 such shapes itself, in the Rust accepted by the
  afternoon of 2026-12-21. 130 of them were then compared with what the C compiler says, and all
  agree; the last one copies nothing the C has. A piece asked for since then is checked when its
  Rust is built.
- *The whole program, ten named ways.* Compress at levels 1, 5, 9, 13 and 19, decompress four
  of the project's own compressed files, test one. On 2026-12-21, after the last piece went in,
  all 34 pieces were checked again one by one on the program as it stands, these ten ways
  included: all green.
- *The whole program on real files.* The all-C program and the one with 34 Rust pieces
  ran on 719 files in 8 ways: 5,752 runs, the same result on every one. (The same check agreed
  after 27 pieces, 29, 32 and 33.) The files are three
  samples, 678 of the project's own files, and 38 files compressed by the zstd already
  installed on this Mac (version 1.5.7, four levels), which both programs then decompressed.
  1,352 of the runs end with the same error on both sides: a file that is not compressed,
  given to be decompressed.

**What it does not prove**

- **It is not a Rust program yet.** Four pieces stay in C and they hold 35 lines in every 100,
  the main compression file and the program's start among them.
- **Nine pieces were never reached by a run of the whole program.** Benchmark mode prints
  timings, so two runs never match, and dictionary training needs many input files at once:
  neither can be a named way today. Eight pieces serve only those two (the benchmark's two
  sample makers and its timer loop, the dictionary reader, its sorter, and the dictionary
  builder's three files). The ninth cuts compressed blocks to a size the user asks for, an option
  no named way uses. All nine rest on their own test programs.
- **Four more were only touched.** Most of the benchmark itself never runs, nor most of the
  long-distance matching (`--long`), nor the ready-made decompression dictionary (`-D`). The
  tracing piece is called and does nothing in this build.
- **zstd's own tests were never run** against the program as it stands.
- **Speed was never measured.**
- **One machine.** macOS on Apple silicon; nothing here was built on Linux.
- **The Rust is not the C line for line.** Three large pieces came out at half the C's length
  or less (the C repeats code through macros). What is proven is what the test programs and the
  runs show.
- **Compressing with several threads was never run as a way of use.** The thread pool is in Rust
  and passes its own test program, but no named way asks for several threads, and by zstd's own
  C the program uses them only on a file above 512 KB, which none of the 719 is.
- **One good run may not be enough for a piece that uses threads.** The piece above showed it.
  Four accepted pieces also use threads (the thread pool, the file reading and writing in the
  background, and two of the dictionary builder's files). None failed a re-check on
  2026-12-21, but they have not yet been checked with many repeated runs. That is being built.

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
decompressor (2,511 lines), and a third was turned back, as told above. All eleven of the day
passed on their first Rust answer; three of the eleven needed a second test program. The record is
the entries of 2026-12-19 and 2026-12-21 in [DECISIONS.md](../DECISIONS.md).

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
- **A whole large program**: zstd stops at 34 of 38. The four left need three things the tool
  does not have yet: a way to handle a file too large for one answer, a sure judgement of a piece
  whose result varies from run to run, and the environment and signals.
