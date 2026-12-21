# The judge

By the end of this page you will know what the judge checks, what GREEN really means and what it does not, and how to break it on purpose to watch it work.

## The idea

The judge (the files call it the oracle) is the part of RuHarness that decides whether a translation is right. It asks nobody's opinion: not yours, not the model's. It builds the unit (one program piece) twice, once with the original C and once with the new Rust, runs both on the same inputs, and demands the same output, byte for byte. Output means what a program prints normally (**stdout**) and its messages and errors (**stderr**). When the two differ, it says where: "first diff at byte 23" means bytes 0 to 22 were the same, and then the line: its number, the line or two before it, and what each side printed there (`at line 4, after "x = 1": the C side printed "sum 10", the Rust side "sum 11"`).

`harness verify` runs the judge on a unit and prints one line per check, always in this order:

| On screen | What it asks |
|---|---|
| `symbol-set` | Does the Rust offer exactly the functions the C unit did, and nothing extra? |
| `capabilities` | Does the Rust use no more of the computer than its C did? Files, other programs, the network, the environment or the clock only where its C uses them. Ending the process with `std::process::abort` (where the C calls `abort()`) is always allowed: a panic ends it too, and whether it ends where the C does is the comparison's business. |
| `driver-shape` | Is the driver (the unit's test program) still calling only the unit and harmless standard functions? |
| `rust-build` | Does the Rust compile? It appears only when it does not, and is then the only check. |
| `differential-driver` | Does every output of the driver match, C against Rust, byte for byte? |
| `whole-program:<sample>` | The whole real program, all-C and with the Rust inside, on one sample file: same exit code (closing status number) and output? |
| `sanitizers` | Does the C side of the driver run clean under the memory checkers? It checks the C and the driver, not the Rust. |
| `sanitizers-rust` | Only for a piece whose crate holds the memory module (`src/cmem.rs`): run with the Rust linked, under the memory checkers, does the driver end and print as it does linked with the C under the same checkers, with no block given back twice, too early, or that C never handed out? (Held to the C under the checkers, not to the plain run: some C prints differently when it knows it is checked. A red result says when the C does; when only the piece's own C does, it says the test program must change.) |
| `boundary` | For some units only: given memory sized exactly as the C needs, does the Rust touch nothing more? |
| `feature:<feature>/<scenario>` | Each of your own uses of the program, run both ways: same exit code, stdout, stderr and files left in its folder? |

Every check passes: **GREEN**, and the command ends with exit code 0. Anything else: **RED**, exit code 10, and a unit that was verified is **demoted** (lowered to in-progress). `[SKIP] … not run` is not a pass: it means that check was never set up.

**What the verdict remembers.** A **verdict** (the judge's recorded result) lists every check and a **fingerprint** (code from file bytes), written `blake3:` and 64 characters, of exactly the C, the driver and the Rust it tested. Change one byte of any of them and the unit shows as out of date instead of quietly staying GREEN.

**Where the time went.** After its last line, `verify` says how long the judge took and which checks took most of it, for example `verify: took 31.0 s: differential-driver 12.4 s, whole-program 9.8 s, sanitizers 6.1 s, the rest 2.7 s` (`set-up` is the time before the checks: reading the plan, building the pieces it calls). `migrate` says the same after each turn the judge checked; when it accepts a green Rust the judge runs once more, with the Rust in its place in the piece's folder, and that check has its own line, `migrate: the check again, with the Rust in its place: took …` (`promote` says the same line for its one check). `gen-driver` says it after each check of a test program; the line is for a person at a terminal and is not sent under `--json`. Each run also writes its times, check by check and step by step inside a check, to `migration/build/<unit>/timings.json`, over the last run's: the times are never part of the verdict, so a re-check of the same code stores the same verdict, byte for byte.

**The C program is built once.** Your C does not change while its pieces move to Rust, so the whole-program check keeps its all-C build, every C file's compiled part and the linked program, in `migration/build/.c-program/`, and the next check takes it instead of compiling every C file again; the program with the Rust in it takes the same compiled parts and compiles nothing, and so do the real-inputs check (`harness inputs check`) and `harness export`, which link the C program from them. It is taken only while nothing that could change it has changed: any file of the project (`.git/` and `migration/` aside), a flag, the compiler, or any file the compiler said it read (your headers and the system's), each checked by its bytes. Anything changed, or a kept file not as it was built, and the check builds it again from nothing, a few files at a time (half this computer's cores), and the folder of the old C goes. A check that takes it stores the same verdict as one that builds it. In `timings.json` the whole-program check's steps say which happened: `build the C program` or `use the kept C program`, after `look for the kept C program`. Without the sandbox (`--allow-unsandboxed`) nothing is kept: code the model wrote runs unconfined there, and could change what a later check would take.

**What the judge adds to a test program.** Every build of a unit's test program (C side and Rust side, `-O2` and `-O0`, under the memory checkers, the planted bugs, the boundary check) links one small C file of the judge's own that makes the program's output go out line by line instead of in blocks of 4,096 bytes. What it prints is the same, byte for byte; but when it hangs or crashes, every line it printed has arrived, so a time-out's words name the last line it really printed. It defines nothing the test program could call, and your own program's builds (`whole-program`, features, real inputs, speed, `harness build`, `harness export`) never get it.

**A piece that calls other pieces.** liblzg's `u-encode` calls `u-checksum`'s function. Every build the judge makes for it links the pieces it calls **as the program stands**: their Rust once you have accepted it, else their C. So `u-encode` is tested with the code the program really runs, and its verdict also records each piece it was tested with, in which form (`c` or `rust`), with its fingerprint (`jq '.inputs.dependencies' …/oracle-latest.json` shows them). When `u-checksum`'s accepted Rust changes, `u-encode` reads `out of date (a piece it is checked with changed)` until a re-check (the cockpit shows `✓ done · re-check due` on it: nothing is wrong; `harness verify --behind`, the cockpit's **Re-check the N pieces not yet checked**, re-checks every such piece at once, and a plan run does it by itself at its end). Changing `checksum.c` once its Rust is accepted does not: the program runs the Rust, not that C. The guide's Part 7 walks it.

**A piece that needs what another piece defines.** cmark's `node.c` calls nothing in `cmark.c`, but reads a variable `cmark.c` defines (`DEFAULT_MEM_ALLOCATOR`). With a project map, Refresh the plan reads what each compiled file needs and records it beside the piece's `depends_on`: `needs = ["u-cmark"]` (the pieces that define it) and `uses_variables = ["DEFAULT_MEM_ALLOCATOR"]`. Every build the judge makes for the piece links those pieces too, as the program stands, and a change to them makes its verdict out of date just as a callee's does. The plan's order does not change and nothing is merged, even when `cmark.c` calls back into `node.c`. Being linked is not being callable: the piece's Rust may name only what its C names, the functions of the pieces in its `depends_on`, the functions in its `uses_functions` (other pieces' functions its compiled C names without a call the scan sees: through header macros, like cmark's `_scan_at` and zstd's `UTIL_getTime` in `dibio.c`, or in a table of function pointers; its request lists them too) and the variables in its `uses_variables`, declared in `src/ffi.rs` and never defined there. Any other function or variable of a linked piece is a red `capabilities`, and a Rust that defines one of those variables is a red `symbol-set`. The piece holding `main` is never linked into another piece's test. Without a project map nothing is recorded, but for the calls inside a circle cut apart, next.

**Files that call each other in a circle.** They are one piece, as long as they are small enough to ask a model about at once: 100,000 bytes of C together. A larger circle is cut, and each file is a piece of its own: zstd's `zdict.c`, `cover.c` and `fastcover.c` hold 119,746 bytes, and one call closes the circle. The plan puts them in an order that leaves few calls going the wrong way, and for such a call (`zdict.c` calls a function of `fastcover.c`, which moves later) the later piece is linked into the earlier one's test (`needs`) and its function may be called (`uses_functions`), as in the paragraph above. Refresh the plan says which pieces it cut apart and why, and each names the others in `cut_with`. A circle you already worked on as one piece is never cut, and one the plan already holds in several pieces is never put together again, whatever the limit: the plan says it keeps them apart, and that deleting those pieces from `plan.toml` plans them as one. If the C changes and the files stop calling each other in a circle, a piece made of them is set aside, and each file gets a piece of its own. To change the limit, in the project's `harness.toml` (for a mapped project, the tool's: `migration/tools/<id>/harness.toml`), before you start on the pieces:

```toml
[plan]
cut_cycles_above_bytes = 200000
```

`0` never cuts.

**A piece the build renames.** lz4 builds `xxhash.c` with a flag that puts `LZ4_` in front of every function: the source says `XXH32`, the compiled program calls `LZ4_XXH32`. Refresh the plan says so (`this build puts LZ4_ in front of its 19 function names … — recorded`), and the piece card shows it under This piece. The plan keeps the source's names, but the judge holds the Rust, the test program and every caller to the built names, because those are the names the program links: a Rust that exports `XXH32` is a red `symbol-set`. When the plan cannot tell how a build renamed its functions, `migrate` and `gen-driver` refuse that piece, and every piece that calls it, before any model is asked.

**A piece that reads and writes files.** lz4's `u-lz4io` opens, reads and removes files because its C does (`fopen`), so its Rust may use Rust's own files (`std::fs`), and `capabilities` lets it: the classes a piece may use come from its C, the same list its prompt and the reply screen read. Its Rust still runs inside a program whose `main` is C, so standard output (moving within it too, as C's `fseek` on stdout does), standard input, `exit`, the processor clock and the system's error words go through C's own library, in a module the harness writes into the piece's crate (`src/sys.rs`, the same in every such piece, never the model's). When the module changes, nothing already accepted is stranded: a crate holding an older copy is judged as it is, a new try or a hand edit gets the current one, and a replay of an older try is judged on the copy it was recorded with. When the C does something to standard output or input that the module has no function for, the model is told to answer blocked and name the call, never to write a stand-in. The module exports nothing, so `symbol-set` is unchanged; its clock counts as the clock, allowed only when the C reads it. Its test program runs in an empty folder of its own, where it may make and read files, and the files it leaves are compared between the C and the Rust like its output (see [test programs](drivers.md)). A test program made before 2026-11-29 could open no files; for a piece that still has one, your features, which run the real program, are the check that matters. A piece whose C starts programs, uses the network or the environment, loads code or makes raw system calls stays C for now: `migrate` and `gen-driver` refuse it before any question, in one line.

**What a piece's C uses, when it calls through a macro.** zstd's `pool.c` starts threads and takes memory only through its own macros (`ZSTD_pthread_create`, `ZSTD_customCalloc`), which the scan does not follow. With a project map, Refresh the plan reads what each compiled file calls in C's library and records what the scan did not see: `built_calls = ["calloc", "free", "pthread_create"]`. The classes a piece may use, the refusal before any question and the requests all count those names beside the scan's, so such a piece may start threads and gets the memory module. A piece whose compiled C reads the environment stays C even when the scan never saw the read.

**A piece that starts threads.** Rust's standard library reads an environment variable when it starts a thread without a stack size, and that read can land in the piece's own code even when every thread has a size (whether it does depends on how the compiler arranged the code), where `capabilities` cannot tell it from the piece reading the environment itself. So the judge reads the piece's two files instead: when every thread is started with `std::thread::Builder::new().stack_size(…).spawn(…)` written as one chain, nothing of the piece's own is named `stack_size` or begins with `spawn`, the letters `env` appear nowhere (not in a comment either), and no code is brought in from another file or reached by a name written in a string, std's read is code that never runs and is excused. Its request says all this (2 MiB when the C sets no size, what plain `std::thread::spawn` would use). When one of these fails, `capabilities` is red and its detail starts by naming which, with the file and line, the exact names after it.

**A piece that reads a stream it is handed.** cmark's `cmark_parse_file` is handed a C stream (a `FILE *`) and reads it with `fread`; Rust's own files cannot read a C stream, so a piece whose C calls one of C's stream-reading functions (`fread`, `fgetc`, `getc`, `fgets`, `ungetc`, `feof`, `ferror`, `clearerr`) may call the same functions from its Rust, on the stream it is handed, and nothing else of C's library: it still cannot open a file or reach standard input. Its test program makes the streams it hands the piece in memory, from fixed bytes, with C's `fmemopen`, and reads what is left of them after each call; it may not open a file or hand the piece standard output, and the `driver-shape` check refuses one that never makes a stream (a piece that also opens files keeps its file grant's test program, which hands it a stream on a file in its own folder). A test program checked before 2026-12-10 for such a piece never handed it a stream: the piece reads `test program out of date`, and its test program is made again before its Rust.

## What GREEN means, and what it does not

GREEN means: on every input the judge tried, the Rust did exactly what the C did. Nothing more.

- It does not prove the Rust is right on inputs nobody tried. A weak driver passes whatever the Rust does. That is why a driver is itself tested before it is trusted.
- A whole-program run that never calls the unit proves nothing about it. liblzg's `u-version` shows this: `lzg -9 <file>` compresses and never asks for the version, so its three whole-program checks pass whatever its Rust does. Only its driver, and a run of `lzg -V` written as a feature, really test it.
- `sanitizers` passing says the test itself is clean, not that the Rust is.
- A Rust that gives memory back through C's own allocator (its crate holds `src/cmem.rs`) is also run under the memory checkers, in `sanitizers-rust`: they watch every block C's allocator hands out, so a block the Rust gives back twice, too early, or that C never handed out stops the run, and the failure says which in plain words first. The Rust's own code is not instrumented: a fault inside memory Rust owns, which never passes through C's allocator, stays unseen.
- A piece whose C is itself a wrapper around C's allocator (cmark's `xrealloc` passes its caller's pointer straight to `realloc`) resizes that pointer with the module's `resize_raw`, and a table of allocation functions the C fills with C's own `malloc` and `free` holds the module's `C_MALLOC` and `C_FREE`. A try whose Rust reaches Rust's own allocator instead (`std::alloc`, `core::alloc`, `alloc::alloc`) is refused before it is built and sent back to be repaired: what Rust's allocator does with a block C made is not promised, even when a run happens to pass.

The Rust tested is built from the very bytes the verdict's fingerprint records. Cargo, left alone, rebuilds only files newer than its last build, so a file put back from a backup with its old date (`cp -p`, `rsync -a`) could leave it testing an older build; the judge keeps a note of what it last built in each `target/` folder and makes cargo rebuild any crate whose bytes differ, whatever the files' dates.

So the judge is strong exactly where it looks, and blind elsewhere. Your features add places for it to look, and accepting a translation stays your decision. Your project's own tests are a second witness, with what the judge has no notion of (how long a run takes beside the C, memory freed the way real callers free it): [run them on the Rust](own-tests.md).

## What a passed check does not say

The judge looks at a piece from outside: the names it exports, what its test program prints, what the whole program prints. A Rust can pass all of that and still have made a choice the C did not. When the tool can see such a choice in the Rust it accepted, it says so after the green line, under `worth knowing:`, with the file and line to look at:

```
verify: u-cJSON GREEN — status set to verified
verify: worth knowing: Some memory this Rust takes may never be given back while the program runs (`Box::leak` at logic.rs:266 and `Box::leak` at logic.rs:356). C code usually gives memory back with `free`. A program that runs and ends will not notice; one that runs for hours can grow. The tool offers no revision for this yet: under its rules the Rust cannot give memory back the way C does.
verify: worth knowing: Some state in this Rust is kept once per thread (`thread_local!` at logic.rs:113). C keeps one copy for the whole program. With one thread there is no difference; with several, each thread sees its own.
verify: worth knowing: The judge compares the C and the Rust from outside, so it cannot see this.
verify: worth knowing: To ask a model to revise the state kept per thread: harness migrate u-cJSON --steer-worth-knowing --tool t-test --provider <name> --model <model>
```

Three things are looked for today: memory kept until the program ends (`Box::leak`, a `.leak()` call, `mem::forget`, `ManuallyDrop`), state kept once per thread (`thread_local!`), and memory the Rust gives back itself. Only code counts: a comment or a string that names them is not a finding. The places say where to look; how many there are says nothing about how much memory is kept (one `Box::leak` in a loop keeps everything).

The third is said only of a piece whose crate holds the module the tool writes over C's allocator (below), when its own Rust gives memory back through it (a call to its `finish` or its `release_text`). That is a trade-off you accepted with such Rust, and it is said once the piece is accepted:

```
verify: worth knowing: This Rust takes memory from C's allocator and gives it back itself (`cmem::finish` at ffi.rs:41, `cmem::finish` at ffi.rs:58, `cmem::finish` at ffi.rs:77 and 9 more). The compiler cannot check that each release is right. The judge ran the test program under a memory checker with this Rust linked, which sees what that program does and no more.
```

It is information only: nothing is offered for it. The sentence on what the judge cannot see is not said of it (its own last sentence says what the judge did): beside another note, that sentence comes right after the notes it is about, and this one after it. Alone, no line names a revision either; `--steer-worth-knowing` refuses with `u-cJSON's Rust gives memory back itself already: there is no revision to ask for`. Beside state kept per thread, the last line names that alone. A revision that moved a piece to the module says so: `the revision no longer keeps some memory; it no longer keeps state per thread; it now gives memory back itself (…)`.

The piece stays green: the exit code, its status and its verdict are what they would be without the note, and nothing is stored (the notes are read from the Rust each time). `verify`, a green `migrate` (accepted or not) and `promote` say them. In the cockpit, a finished piece says it in one line under Where it stands (`Worth knowing: keeps some memory until the program ends`), its card (`i`) gives the long form with the places, and once every piece is in Rust the Program row's View says how many pieces have something worth knowing and names up to three. `harness export` lists them in the README it writes, under Worth knowing. Whether it matters is yours to judge.

A revision of memory kept is offered only for a piece whose own C calls C's allocator (`malloc`, `calloc`, `realloc`, `free`, `strdup`, `strndup`) and does not hold `main`: every new try of such a piece gets a module the tool writes over C's own allocator, so memory that crosses to the C side can be taken from it and given back to it, and the judge also runs the test program under a memory checker with that Rust linked. For any other piece none is offered: there the Rust may not call C's own `malloc` and `free`, so it has no correct way to give back memory that crosses to the C side. A revision tried on a real library, cJSON, before that module existed, passed the judge and was broken all the same: it kept a table of every block it handed out, and when the C side freed a returned string itself (which cJSON allows), the next block at that address was freed while in use; cJSON's own tests crashed on it, where the first Rust, which keeps the memory, passed them all.

State kept per thread can be revised: run the command the last line names, `harness migrate u-cJSON --steer-worth-knowing`, with who answers in place of `<name>` and `<model>` ([Models](models.md)). The harness finds the try the Rust in use came from and writes the note itself, with the places: keep one copy of the state for every thread, leave the way the Rust takes, keeps and releases memory exactly as it is, keep every output identical and every rule of the first request. The judge checks the answer like any try; when it is green, a line says what changed (`the revision no longer keeps state per thread; it still keeps some memory (…)`), and you accept it or not as usual. One more line says what the judge does not measure about it: `worth weighing: one copy shared by every thread sits behind a lock, so a program that works on several threads at once can run slower with it` (the first such revision that was run with eight threads at once was correct, and twenty times slower than the C there; with one thread it made no difference). Should a revision no longer keep memory the Rust it revised kept (your own `--steer` note can ask for that), the line adds: `Careful: the judge does not check what happens when the program's C side frees memory this Rust handed it, and a revision that gives memory back has broken exactly there.` While the answer is awaited, the same command resumes the same try with the same note. With nothing worth knowing in the Rust it is refused and changes nothing; a Rust that only keeps memory is refused too, saying why (`u-cJSON's Rust keeps some memory, and the tool asks for no revision of that yet (…): there is no revision to ask for`), and then no line names the command. In the cockpit, the piece's menu offers **Ask for a revision of this Rust — ask in chat** only when there is state per thread to revise: the chat asks for the same command, and its dialog says what is asked, that the memory it keeps is left as it is, and that the Rust in use stays as it is until you accept the new try.

On a piece whose C calls C's allocator (above), the memory is asked about too. The long form drops its last sentence (no "The tool offers no revision for this yet"), the last line reads `To ask a model to revise this Rust: …`, and a Rust that only keeps memory is not refused. The note asks that memory which crosses the C interface be taken from C's allocator and given back to it through the tool's module, and that nothing the C frees be kept; it no longer says to leave memory as it is. What it can cost is said before and after: `worth weighing: the compiler cannot check that each release is right; the judge runs the test program under a memory checker with the new Rust linked, which sees what that program does and no more`. The `Careful: …` sentence is said only for a try without that module (nothing checked its releases). The cockpit offers the item there for memory alone too, its dialog says what each asked kind costs, and its card says how the memory is then handled and checked.

## Many real inputs

`harness verify` runs the whole program on three samples. `harness inputs check` runs it on many more, once some pieces are in Rust and the whole-program check is on:

- **What it runs.** Two programs: the original, all C, and the program as it stands, with the Rust of every piece you accepted. Each is run on the three samples, then on your own files in `migration/inputs/` (a folder you make; up to 8 MiB a file; for one program of a mapped project the folder is `migration/tools/<name>/inputs/`, and the run says which folder it looked in and how many files it took), then on every file of the project up to 1 MiB (dot folders such as `.git`, and `migration/`, left out), at most 2,000 inputs. Each input is run in every **way** the program is run: the whole-program flags, and each of your features that takes an input.
- **What it compares.** The same as for a feature: how the run ended (its exit code), what it printed on stdout and stderr, and the files it left in its folder. Each run starts in an empty folder holding only its input, in the sandbox, with 10 seconds to finish.
- **What a skip is.** A run the C program itself cannot settle: it crashed, ran out of time, printed more than the cap, or gave two different results on the same input. A skip never counts as a difference, because the C is what the Rust is held to.
- **On a difference.** It shows the first ones (where they differ and a few bytes of each side), and for the first one it puts each piece's C back in turn: the piece whose C makes the difference go away is named, so you know which piece to look at.
- **What it does not prove.** That the Rust is right on inputs it did not try. A project file the program does not understand mostly tests its error path (that is why so many runs "end with an error on both sides"), and an input that never reaches a piece says nothing about it, as with the samples. It changes no piece and no verdict: it is a report, `migration/inputs-check.json`, out of date as soon as a piece's Rust changes.

```bash
harness inputs check --target targets/lzg
```

Look for: progress lines while it runs, then a last line such as `inputs check: 120 runs (40 inputs, 3 ways): the Rust program and the C program agree on every one`. Exit code 0 when every run agreed, 10 when one differed. When every input gave the C program the same output, a line after it says so (`every input gave the same output: this program does not seem to read its input, so these runs show one behaviour, not 229`): a program that reads no input is one run, however many times it is run.

In the cockpit, the `Inputs` row under `Speed` shows the last check and **Check on real inputs** on its menu runs it (the cockpit reference says what each state means).

## The program's start

The piece holding `main` moves last. Until every other piece is accepted in Rust, `harness migrate` and `harness verify` on it refuse and name the pieces still C; `harness migrate` also refuses while the whole-program check is off. That check is the only judge this piece has, and it is on once the tool's `harness.toml` (for an accepted program, the one in `migration/tools/<its id>/`) says the flags the program is run with on a sample file:

```toml
[oracle.whole_program]
args = ["-9"]
```

For an accepted program you never write this by hand: `harness project accept` tries the program with no flags and writes `args = []` when that works, and `harness project accept <id> --run-with=-9` writes the flags you give (map page, "Accept, tool and target"). Up to four flags, flags only: the harness adds the sample's path after them. A program that takes only the file gets an empty list, `args = []`. (A folder-form target adds the section to its own `harness.toml`; in the cockpit, press `g` after.) While the check is off, the lines that find it off (verify's `[SKIP] whole-program` line, `harness inputs check`, and `harness migrate` on this piece) end with the way out: for an accepted program, "turn it on by saying how the program is run:" and the command `harness project accept <id> --run-with=<flags>`, or `--run-with=""` when it takes only the file; for a folder-form target, the section to add to its `harness.toml`.

Then `harness migrate u-lzg --target targets/lzg` asks the model for it like any piece, with no test program first (`harness gen-driver` on it says so: migrate it). When it is the only piece left to move, `harness plan` ends with that command too: `plan: next, move the last piece, which holds the program's start (it is judged as the whole program, so it needs no test program): harness run …, or alone: harness migrate …`; `harness verify` on it before it is translated says the same. Its Rust is a small crate of its own: the model (or you, by hand) writes `src/logic.rs` and `src/ffi.rs`, which exports `main` shaped as C's; the harness writes `Cargo.toml` and `src/main.rs` itself, fresh before every build, with every piece's crate as a dependency. The first migrate writes its oracle into the plan: `kind = "program-differential"`, with no test program. A green try is accepted as any is (`harness promote u-lzg <try>`, or by migrate itself unless you pass `--no-promote`), and then `harness state status` ends `it builds with cargo alone`.

- **What judges it.** cargo alone builds the whole program from that crate, with no C compiled. It is run against the all-C program on the three samples, on each of your features, and once on many real inputs (at most 200, as `harness inputs check` gathers them), in one `real-inputs` check that names the first differences with both sides.
- **What changes elsewhere.** Every other piece is still judged inside a program whose `main` is C. Once the piece holding `main` is accepted, `harness inputs check` compares the cargo-built program, and on a difference first tries the C `main` with every piece's Rust: if that agrees, the piece holding `main` is named.
- **What it does not prove.** As for any piece: that the program is right on inputs nobody tried. There is no test program for `main` and no `capabilities` check on it, so what it may do is held only by what the runs show.

Once it is accepted, `harness export --to <folder>` hands you the program as a cargo workspace of its own, outside the project: its crate under the program's name, every piece's crate under `pieces/`, a short README with a table of what was checked and what is worth knowing of each piece, and the project's licence files. It first refuses while any piece is behind, then builds that folder with cargo alone and compares its program with the C program on the three samples, and writes nothing unless they agree.

## Try it

These boxes assume the guided liblzg run, with `u-checksum` verified and your work committed (`git status --short` prints nothing), so the last box can put everything back. Run them from `~/code/RuHarness`.

```bash
harness verify u-checksum --target targets/lzg
```

Look for: every line `[PASS]`, and the last ending `u-checksum GREEN — status set to verified`.

```bash
cat targets/lzg/migration/units/u-checksum/oracle-latest.md
```

Look for: `Verdict: **GREEN**`, then under `Inputs tested:` the fingerprints of the C, the Rust and the driver.

```bash
nano -w targets/lzg/migration/units/u-checksum/u_checksum_rs/src/logic.rs
```

Look for: the line where `a` is set to `1` (such as `let mut a: u16 = 1;`); change that `1` to `0`, save with Ctrl-O and Return, leave with Ctrl-X. One character, and the Rust is now wrong.

```bash
harness verify u-checksum --target targets/lzg
```

Look for: `[FAIL] differential-driver — outputs differ (lens 2936 vs 2936, first diff at byte 23) at line …` (then the line each side printed), the whole-program checks with data failing at byte 11 (where the checksum sits in the compressed file, and `feature:compress/text` too if you wrote features), `sample_empty` still passing because it never calls the checksum, and the last line `u-checksum RED — status demoted verified -> in-progress`.

```bash
git checkout targets/lzg
```

Look for: `Updated 4 paths from the index`; run the first box again and it is GREEN once more.

The full walk: docs/TESTING-GUIDE.md Part 5. The ideas in full: docs/TUTORIAL.md section 7.
