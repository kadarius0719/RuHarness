# Drivers

By the end of this page you will know what a driver is, why the harness tests it before trusting it, and how to answer the driver question yourself.

## The idea

The judge cannot guess how to call a unit (one piece of the program). So each unit has a **driver**: a small C program that calls every function the unit offers, many times, with fixed inputs, and prints every result. The judge builds it once with the unit's C and once with the Rust, and compares what the two print.

A driver has rules, written into the question the harness asks: only `int main(void)` is public; inputs are fixed, with no clocks and no real randomness; it never prints a memory address (those differ between runs); and it never does **undefined behaviour** (anything C leaves open), such as reading through a **null pointer** (address pointing nowhere).

## Why it is tested before it is trusted

A driver that cannot tell broken C from the real thing could not catch a broken translation either, and every GREEN built on it would mean nothing. So what the harness receives is first a **candidate** (kept apart, unused): stored in a folder of its own until it passes seven checks, always in this order:

| Check | What it asks |
|---|---|
| `driver-build` | Does it compile, with strict warnings, and link against the unit's C (and the original C of the pieces it calls or needs)? |
| `driver-shape` | Does it define only `main` and call only the unit and harmless standard functions? Does its text pass the rule check (the lint)? |
| `symbols-called` | Does it call every public function of the unit? (Under the names the build gives them, when it renames them.) |
| `determinism` | Do three runs print exactly the same bytes, and leave the same files? For a unit whose test may run threads, 22 runs, and the next two checks run 20 times each ([why](judge.md)). |
| `opt-levels` | Does it print the same with the compiler's speed-ups off (`-O0`) and on (`-O2`)? |
| `sanitizers` | Does it run clean under the **sanitizers** (builds that catch misuse), and print there what it prints in the normal build? |
| `mutation` | The harness plants small bugs in copies of the C, called **mutants**. Does the driver print something different for at least 60 % of them ("kill" them)? |

Bugs are planted in the piece's `.c` files, and in a header when the code there is the piece's own: zstd's `xxhash.c` only includes `xxhash.h`, where all its functions are. A header is the piece's own when the piece compiles one of its functions for the rest of the program to call, or when nothing else includes it; then every function the piece takes from it can get one, a small helper other pieces copy too among them. A header that only holds helpers for many pieces gets none. When the harness cut the C file into parts, a header that was the file's own still is: each of its functions is measured in one part, the first whose code uses it. The header itself is never touched: the bug goes into a copy that only this piece's test build reads. When no such copy can be made (it does not compile, or the compiler still reads the header where it was), that header gets no bug and the line says so: `no bug was planted in its code in src/a.h (<why>), so nothing is known of how well that code is tested`. `harness state status`, `run`, `build` and `export` say it too, of a piece that is done. Only a piece left with no place at all is refused, before a model is asked. When that happens to a piece already in Rust whose test program's check no longer counts, `--measure-again` records that its strength could not be measured, so nothing asks for it again and again; `state status` then says why, and that the same command tries again once the harness can do better. It never puts that in the place of a real measure or of one that did not pass: then the command stops with the harness's own error, and the record stays. What it records there is a note, not a pass: the Rust you have can still be checked, run and exported, and nothing replaces it (`migrate`, `promote` and `override` refuse, whatever they are given) until its test program can be measured. If a later measure can plant bugs and the test program does not pass, the note stops counting and the usual way out is said. Bugs are planted inside `#if` blocks too; one in a branch your build leaves out compiles to the same machine code and is thrown out, and such bugs are drawn last. A mutant that compiles to exactly the same machine code as the original is thrown out: no test could tell it apart. 24 are drawn first; while fewer than 24 changed the machine code, more are drawn, in the same fixed order, until 24 count, the places run out, or 96 have been built. The line says it all: `caught 4 of 6 planted bugs — 181 places a bug could go, 96 tried: 88 compiled to the same code as the original (thrown out), 2 did not build, 6 counted; the rule asks at least 5 (all but one, as fewer than 10 counted)`. When fewer than 10 mutants count, the driver may miss at most one. Every one of the unit's functions with two or more counted mutants must have one caught; when none is, more are drawn in that function alone, in the same fixed order, until one is caught, its places run out, or 16 more have been tried, because a few bugs can be ones no test could catch (zstd's FSE_writeNCount, a wrapper whose two paths write the same bytes). The count above stays the first draw's. A function caught this way adds `; caught one in FSE_writeNCount after trying 3 more of its places`; one still not caught is refused with how far the draw looked: `no planted bug was caught in: FSE_writeNCount (all 5 of its places tried: 2 compiled to the same code as the original, 3 missed)`. A test program accepted before 2026-12-19 was measured the old way (24 drawn, nothing planted in `#if` blocks); it still counts, and its card says so. `harness gen-driver <UNIT> --measure-again` measures it again today's way, with no model: when it passes, the new record replaces the old; when not, the old one is kept and still counts. The mutants are built and run several at a time, half your computer's cores (`RUHARNESS_TRIAL_JOBS=<n>` sets how many for one run; 1 runs them one after another), and the record is the same either way: a mutant whose run ran out of its 10 seconds among the others is run once more alone, and only that run counts, so a busy machine never counts as a kill. When nothing is left to measure, as in liblzg's tiny `version.c`, the line reads `not measured: …`, which counts as a pass. That is said only when a second, simpler reading of the C agrees that there is nothing to change; when it does not, the harness stops with an error of its own, because a fault of the tool must never read as a pass. A driver accepted before 2026-12-21 with no bug planted in a file that has code (zstd's `cover.c`) no longer counts: `harness state status` says `its strength was never measured`, and `--measure-again` measures it, with no model. A driver that passes all seven is copied into the unit's folder, tested once more there, and recorded in the plan; only then can the unit be migrated. The test there is short when nothing can differ: when the file is the one just checked and the piece's C, the C of the pieces it calls, the compiler, the flags and the rules are the same, and no file a quoted `#include` of the driver names lies beside it in the unit's folder (the compiler would read that one first), it is built there once and run once, and when it builds, passes the shape checks and prints and leaves exactly what the check just made pinned, from the same machine code, that check's record is kept (`gen-driver: checked where it now lives: same file, same inputs, same output as the check just made`, under a second). Anything different there, or a driver this run did not check, gets the whole test again (`gen-driver: checking it once more where it now lives …`).

**A run that never ends.** A driver run that passes the time limit (`timeout_secs`, 120 seconds unless set) is stopped, and its check says how far it had got: `run 1 failed: timed out after 120s; 80412 bytes of its output had arrived by then, ending: "nest n=64 obj=1 len=385 ok=1" (its output arrives line by line, so it had printed no complete line after that)`, or `none of its output had arrived by then` when nothing had. At most its last three lines are quoted, 240 bytes in all, with machine paths written as `<home>`, `<target>`, … and unprintable characters as `?`. A C program writing to a pipe keeps its output in a buffer of 4,096 bytes until it fills, so the judge links a small file of its own into every build of a test program (never into your program's own builds) that makes its output go out line by line from the start: the last line shown is the last one it printed. It prints the same bytes as before, only sooner, and a crash no longer loses what was printed just before it. A run of your whole program that times out still says `(a program holds some output back, so it had got at least that far)`: nothing is added to it. The same words reach the judge's own runs (`candidate run failed: timed out after …`) and the model's repair question. How much had arrived can depend on the machine's speed when the program keeps printing, so these words may differ between two runs; re-checking a recorded try therefore compares a time-out's evidence without them (the seconds still count), and a try recorded before they existed re-checks cleanly.

**Where a driver runs, and what it may do with files.** Every run of a driver starts in an empty folder of its own, made for that run and thrown away after it: never your project, and never a folder another run has used. For most units that changes nothing, because a driver may not open files at all. A unit whose C opens files (lz4's `u-lz4io`) is the exception: its driver may make, read back and remove files in that folder with C's ordinary file functions (`fopen`, `fread`, `fwrite`, `remove` and their kin; no folders, no `stat`), by plain names without a `/`. The request to the model says so in a section of its own, `[DRIVER FILES]`, which only such a unit gets. What a run leaves in the folder is compared too, wherever the output is: between the three runs, between `-O0` and `-O2`, against each mutant (a planted bug that changes only a written file is caught), and by the judge between the C and the Rust (`…; 21 files identical`). Names, kinds, permissions, sizes and contents are compared, not times. At most 64 files and 256 MiB may be left. On lz4, the driver a model wrote for `u-lz4io` under these rules caught 17 of 18 planted bugs where the one written without files caught 11.

**What a driver may call, and what of it is compared.** A driver may use its own unit's functions and variables and a fixed list of C library names, nothing else: a function of another piece is refused although it is linked. (The same driver runs with the C and with the Rust, and must not be able to reach anything that could tell the two apart.) The check and the question read that list from one place, so the model is told all of it beforehand. What the unit prints to the **error stream** is compared too, byte for byte, apart from the ordinary output. To test messages, a driver calls the unit so that it prints them, and writes one line of its own to `stderr` right before, such as `case 7`, so that a message that turns up in another case is seen. It never points `stderr` elsewhere: a unit in Rust writes to the error stream itself.

**When a sanitizer refuses a driver**, the check says what the sanitizer saw and in which function: `sanitizer reported errors: AddressSanitizer: heap-buffer-overflow …`, `READ of size 1 …`, `in sum_bytes, called from main`, `… is located 0 bytes after 10-byte region …`. Addresses are written as `<address>`, because they differ from run to run.

**When the C prints something else under a sanitizer**, the driver is refused although nothing is wrong with it as a program: `built with the memory checker, the C does not do what it does without it: stdout at line 2749 …`, then both lines, `plain: "… made=1"` and `with the memory checker: "… made=0"`. Such a driver prints something that depends on how the C is built (the size of a working area, whether a size was enough), and no Rust could match both. The model is told what to leave out; or your C offers a switch against it, which `harness plan` shows ([the judge page](judge.md), "C that knows it is being checked"). The line of C it comes from is shown with it. A driver you wrote by hand is yours to edit: take those lines out, or set the switch. Once you set or change a switch, `harness gen-driver <piece> --measure-again` checks the driver you have, with no model. For a piece still in C, `harness run` does that by itself and goes on to its Rust, and so does the cockpit's plan run: a new driver is asked for only when that check does not pass. A piece whose Rust is already written and kept is different in the cockpit: its plan run leaves it to you, and its Next line and menu name the measure, then the judging ([the judge page](judge.md)).

**A unit handed a stream.** A unit whose C reads a C stream it is handed (it calls `fread`, `fgetc`, `getc`, `fgets`, `ungetc`, `feof`, `ferror` or `clearerr`; cmark's `cmark_parse_file`) and opens no file gets a driver that makes those streams itself, in memory: `fmemopen` over fixed bytes, then `ftell` and the same reading functions to print where each stream stands after the call, and `fclose`. Nothing else is added: no `fopen`, no `tmpfile`, no standard input. The request says so in a section of its own, `[DRIVER STREAMS]`, and `driver-shape` refuses a driver that never calls `fmemopen` (one that hands the unit `stdout` reads nothing and checks nothing). A unit that also opens files keeps `[DRIVER FILES]`. A driver checked before this rule (2026-12-10) reads out of date, and is made again.

**A unit that handles signals.** Once you have allowed it ([the judge page](judge.md), "A piece that handles signals"), its driver is built with a stand-in for C's `signal` and `raise` that writes each call down and sends nothing. The driver must print that record (`ruharness_signal_record()`), and may have a handler called as if its signal had arrived. The request says how in a section of its own, `[DRIVER SIGNALS]`.

A unit that calls other pieces (liblzg's `u-encode` calls `u-checksum`) has its driver linked with **the original C of the pieces it calls**, whatever Rust has been accepted for them: a driver is checked against the original program, and the planted bugs go only into the unit's own C. So accepting a callee's Rust later never makes this driver out of date; changing the callee's C does. A piece the unit needs without calling it (it defines a variable the unit reads: the plan's `needs`) is linked the same way, and the driver must not define that variable itself, nor name it. The request to the model says so in a section of its own, `[LINKED VARIABLES]`, which names each such variable and the piece that defines it; only a unit whose C reads one gets it. The judge's own runs (`harness verify`) then link the callees as the program stands (see [the judge](judge.md)).

**A piece that cannot be tested yet.** Before the first question for a driver, `gen-driver` links the unit exactly as its driver will be linked (its own C files and the original C of the pieces it calls or needs), with an empty `main` of its own. When that link fails, no driver could ever pass, whatever is written, so **no model is asked**, nothing is written into the unit's folder, and the command ends with exit code 1 and one sentence, such as: error: `u-node` cannot be tested yet: its C needs `DEFAULT_MEM_ALLOCATOR`, which nothing its test links defines (its own files and the pieces it calls or needs). With a project map the plan knows what a piece needs from other pieces (`needs`, `uses_variables`) and links it, so this is rare; without one, a variable another piece defines is the usual cause. C that does not compile the way the driver's build compiles it is refused the same way, with the compiler's first error: error: `u-x` cannot be tested yet: its C does not compile as its test builds it — `<target>/src/x.c:2:31: error: use of undeclared identifier 'y'` (the project's own folder is written as `<target>`). So is C the harness itself cannot read well enough to plant bugs in: `u-x` cannot be tested yet: the harness could not read src/x.c: it found a place to plant a bug on 0 of the 221 lines of its code that hold one. That is a fault of the harness, not of your code and not of a driver; please report it. The check costs one compile and link; it is not run again when a hand-off is resumed or replayed.

When a model answers that no driver can be written, the piece reads "stays C (no test found)" only while its test links the same pieces as when the model answered: after a new plan gives it a piece it needs (or a piece it calls), it is an ordinary piece again, and its driver is asked for anew.

## The planted bugs it missed, and ruling one out

A test program does not have to catch every planted bug, but it has to catch enough of them (15 of 24). Sometimes it falls short and is not to blame: the bug changed the program and nothing anyone could ever notice. In zstd's `u-dibio`, one planted bug changed how a few spare bytes at the end of a buffer are filled, and nothing ever looks at those bytes. No test can catch that. RuHarness cannot tell such a bug from one the test program really missed, and it does not guess. You can look, and decide.

**1. See them.** This runs nothing and asks no model:

```bash
harness gen-driver u-dibio --missed
```

Each missed bug has a short key, the place, what was changed, and under it the line of your own C:

```
  3. 0091eaab  line 243 in DiB_fillNoise: `>>` made `<<`
       ((unsigned char*)buffer)[p] = (unsigned char)(acc >> 21);
```

Read the C around that line and ask one question: *if this line were wrong in this way, could anything the program prints, returns or writes come out different?* If yes, the test program should have caught it, and a stronger one is the answer. If no, or if you are not sure, read on.

**Ask for a stronger one** with `harness gen-driver u-dibio --promote`. The question then shows the model the test program you have and every bug in this list, with its line of C, so that it knows exactly what to add; the bugs you ruled out are named with your reason, so that it does not chase them.

**2. Rule one out**, only when the answer is a clear no. Say why, in one line; the reason is kept, so that you (or someone else) can check it later:

```bash
harness gen-driver u-dibio --rule-out 0091eaab --because "a filler at the end of a buffer, nothing reads it"
```

The test program is measured again at once. The bug no longer counts, and another is planted in its place while there are places left, so that there are still 24 to judge by. The result always says what you left out: `caught 16 of 24 planted bugs; 2 more were ruled out by you as changing nothing a test can see`.

**3. Changed your mind?** `harness gen-driver u-dibio --take-back 0091eaab` counts it again, and measures again. If the test program only passed because that bug was left out, its pass stops counting: the piece's test program then reads as out of date, with the reason, until you measure it again or make a stronger one. And you cannot rule everything out: when no planted bug is left to count, the test program is refused, since nothing shows that it can catch one.

**When a check of a test program goes out of date** (its C changed, or the plan cut the pieces it is linked with apart), every command says so in the same words, and `harness state status` names the one that clears it: usually `harness gen-driver u-dibio --measure-again`, which asks no model. In the cockpit it is **Measure its test program again** on the piece's menu (Space on the piece). `harness verify --behind`, `build` and `export` go on and name such a piece, since its Rust passed, and say the command. How much that pass says is not known until the test program is measured.

`harness run` does what a piece that is still in C needs, by itself, and in the order those words give. Where they name the measure, it measures first, which asks no model: when the C changed, when only the pieces the test program is linked with changed, when the record of its check cannot be read. It asks for a new test program when the piece has none, or when the one it has did not pass on the files as they are now. One that did not pass before you mended its C, or the test program itself, is measured first. A question about a test program that somebody left open holds the piece up only while a new test program is what it needs. It leaves out two kinds, and says why: a piece already in Rust, and one that needs a decision of yours first (a switch your C offers).

**A test program that does not print the same on every run** is known to vary from then on, and one lucky run never clears it. The piece's folder keeps a list of what was found to vary (`found-to-vary.jsonl`): the C, the test program's text and the pieces it was linked with. While these three are the same as in any line of that list, `--measure-again` does not measure and says why, and a model that gives such a text back is told so and asked to mend it. That holds too when you edit something, measure it, and then undo the edit. A new test program is the way on: `harness gen-driver <piece> --promote`. Or mend what varies yourself, in the C or in the test program, and `--measure-again` measures it, asks no model, and a pass counts. Any change to one of the three counts as other files, a comment too: the tool compares the bytes and cannot tell whether your change mended anything, so change what varies, not a comment. Today the tool knows this fault by name only for pieces that run threads; for others the check says `run 2 printed something else than run 1`, does not pass, and is not put on the list.

**When a measure does not pass, or cannot be made** (the harness cannot plant a bug in a copy of your C that still compiles, say), the piece is not moved, the reason is said, and the run goes on. Such pieces do not count towards the three in a row that stop a run: after a change in a header many pieces share, several may fail one after the other, and nothing is wrong with your set-up. After three in a row the run says once that `harness doctor` checks the set-up, in case you changed nothing they share. The next run asks for a new test program where the measure did not pass, and tries the measure again where it could not be made.

If you are not sure, leave the bug in the count: a bug ruled out by mistake hides a real hole in the test program. Three things look after you. If a later test program does catch a bug you ruled out, it counts as caught, and the result says so. If the C of the piece changes, your decisions about it lapse, and `--missed` lists them as lapsed. And every decision stays in the piece's folder, in `ruled-out.jsonl`, also after you took it back.

## Answering the driver question by hand

Normally a model writes the driver. The question goes through a **hand-off** (question left in a file): `harness gen-driver u-checksum --target targets/lzg --model guide-written` writes `<key>.request.json` under the unit's `driver-traces/` folder and stops with `error: awaiting response: …` and exit code (closing status number) 1. That is waiting, not breaking. To answer it yourself:

1. Store the question's path: `REQ=$(ls -t targets/lzg/migration/units/u-checksum/driver-traces/*.request.json | head -n 1)`, and the answer's: `RESP="${REQ%.request.json}.response.json"`.
2. Write your driver into a file of your own, such as `~/lzg-practice/checksum-driver.c`.
3. Wrap it. The reply must be a line `driver.c`, a line of three backticks and `c`, the whole file, a line of three backticks, and the end line `RUHARNESS_END_OF_OUTPUT`, all inside the **envelope** (the answer's wrapper). One line does both: ``jq -n --rawfile d ~/lzg-practice/checksum-driver.c '{text: ("driver.c\n```c\n" + $d + "```\nRUHARNESS_END_OF_OUTPUT\n"), input_tokens: 0, output_tokens: 0, stop_reason: "end_turn"}' > "$RESP"``.
4. Run exactly the same `gen-driver` command again, with the same `--model` word: a different word is a different question with a new key. It ends `-> GREEN` and `promoted migration/units/u-checksum/driver.c`.

If it asks again instead, your answer was not usable: the record of that try says why (`format` for the layout, `build` for compiling, `check` or `oracle` for a broken rule or a weak test).

In the cockpit you need none of this: a unit with no test program offers **Make the test program — ask in chat** (cockpit topic). The chat answers the same question; the cockpit runs `harness gen-driver <unit> --requester=chat`, whose questions wait under the unit's `driver-traces/chat/` and whose answers the chat gives through the cockpit. `migrate` on a unit with no test program says so: `error: u-checksum has no test program yet: make one first (`harness gen-driver u-checksum --target targets/lzg`, or Make the test program in the cockpit)` (with your own `--model` repeated when you gave one).

## Try it

These boxes assume the guided liblzg run, with `u-checksum`'s driver validated. Run them from `~/code/RuHarness`.

```bash
jq -r '.checks[] | "\(.name): \(if .passed then "PASS" else "FAIL" end) - \(.detail)"' targets/lzg/migration/units/u-checksum/driver-validation.json
```

Look for: seven lines with `PASS`, in the order of the table, the last such as `mutation: PASS - killed 12/13 compiled …`.

```bash
grep -A 4 '^\[unit.oracle\]' targets/lzg/migration/plan.toml
```

Look for: `kind = "c-abi-differential"` and `driver = "migration/units/u-checksum/driver.c"`: the plan now says how to judge this unit.

```bash
REQ=$(ls -t targets/lzg/migration/units/u-checksum/driver-traces/*.request.json | head -n 1)
```

Look for: nothing printed; `REQ` now names the question the harness asked.

```bash
jq -r .user "$REQ" | grep '^\['
```

Look for: `[UNIT]`, `[ABI CONTRACT]`, `[BUILD AND MACHINE]` (the build's flags and the machine the checks run on), `[C SOURCE]` and `[TASK]`: the parts of the question a model (or you) answers; the contract the test program must follow is in the request's system part (`jq -r .system "$REQ"`).

```bash
jq -r '.turns[] | "\(.kind) -> \(.result)"' targets/lzg/migration/units/u-checksum/driver-attempts/d-*/attempt.json
```

Look for: `generate -> green`, the one turn of your accepted driver.

The full walk: docs/TESTING-GUIDE.md Part 3. The ideas in full: docs/TUTORIAL.md section 5.
