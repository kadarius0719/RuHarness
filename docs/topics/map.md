# The project map

By the end of this page you will know how RuHarness finds the programs in a C project you downloaded, which choices it leaves to you, what accepting a program does, and what happens when the project changes later.

## Will my program fit?

The map needs a folder of C files in which one file has its own `main()`, and C that Apple's compiler can build. Your own build is not run: the map compiles each file by itself.

| Your project | What to do |
|---|---|
| passes `-D` or `-I` flags in its build | Say them: `harness project map --flags "-DNAME -Iinclude"`. Folders inside the project, no space after `-I`. `-Wall`, `-g`, `-c`, `-l…` and `-L…` are refused. |
| makes a header while it builds (`config.h`, say) | Run your build once, copy the header into a folder such as `generated/` in the project, and map again with `-Igenerated`. |
| is a library with no program | Pick a small program that uses it, such as one of its tests. A finished Rust crate with no program around it was never made. |
| needs a library beyond the system's C library | The map tries the maths library (`-lm`) and zlib (`-lz`) by itself, and has no setting to add another: such a program shows `did not link` and does not fit yet. |
| is run as `prog [flags] file` | It fits. It is tried with no flags; give up to four with `--run-with` ([below](#accept-tool-and-target)). |
| is run in another way: a sub-command, a flag with `=` in it, two files | Its pieces can move, except the one that holds `main`, so the Rust program cannot be written out yet. |
| reads the environment with `getenv`, or uses `signal` or `raise` | Such a piece waits for your yes. `harness allow` lists them; `harness allow <piece> environment` (or `signals`) says what the yes means; adding `--yes` records it. |
| starts or signals other programs, uses the network, sets environment variables (`setenv`), handles signals in other ways (`sigaction`, `alarm`), loads code while it runs (`dlopen`) or makes raw system calls (`syscall`) | That piece stays in C. The others can move, but the one that holds `main` waits for all of them, so the program is not finished. |

For a mapped project, add `--tool t-<name>` to the `harness allow` commands.

## Programs

A C project you download has no `harness.toml` (the file saying what to translate). `harness project map`, run inside the project's folder, makes one possible. It compiles every `.c` file in the **sandbox** (locked-down build space), never changing the project's own files, reads which functions each file offers and needs, and follows the needs from each `main()` (where a program starts). It compiles several files at once, as many as the computer has cores and at most eight; the map it writes is the same whatever the number. Each file is compiled once in a run: the link checks, and `project accept`'s own link, use the objects the map's compiles made.

A **program** is a `.c` file with its own `main()`, plus every file it needs. The map names it `t-` plus that file's name: liblzg holds `t-lzg` (compress), `t-unlzg` (decompress) and `t-benchmark`. For each, it lists the files and a **link check**: "linked" means every function the program calls is defined exactly once. A **shared file**, such as liblzg's `checksum.c`, is one several programs need. The map writes `migration/map/project-map.json`; it is always called the project map, and is a different thing from the feature map.

## Tests, examples and benchmarks

Many projects hold far more test programs than tools: cJSON has one program at the top and 46 under `tests/` and `fuzzing/` (20 of them did not compile under a guessed build). The map guesses each program's kind from its first folder: `tests`, `test`, `fuzz`, `fuzzing`, `ossfuzz` or `fuzzers` make a **test**; `examples`, `example`, `sample`, `samples`, `demo` or `demos` an **example**; `bench`, `benchmark` or `benchmarks` a **benchmark**; anything else is a likely **tool**. The printed map lists the likely tools in full and gives each other group one line, with real counts and where they are:

```text
tests: 2 programs under tests/ (1 linked, 1 did not compile); list them with --all
examples: 1 program under examples/ (1 linked); list it with --all
did not compile: 1 more file in test, example or benchmark folders; list it with --all
```

The files of those folders that did not compile, and the functions defined twice only among them, are counted the same way. `harness project map --all` prints every program and file. Nothing is left out of the map file or of `--json`; only the printed lines are shorter. The cockpit folds the same groups (below).

## Held choices

Sometimes two files offer the same functions. In liblzg both the library's decoder `src/lib/decode.c` and a small stand-alone one, `src/extra/lzgmini.c`, offer `LZG_Decode`. A program can link only one, and when the map cannot tell which is meant it **holds the choice**: it names it `d1`, lists the files as `d1.1` and `d1.2`, and waits for you. Both would link, and "it links" does not prove the right file was kept, so the choice stays yours. You can ask a model for advice (`harness project ask`); its answer is shown beside the choice, labelled as the model's, with one of three reasons: `platform`, `alternative-implementation` or `cannot-tell`. It never decides.

A file that only includes other files' code as text is no second owner of it. zstd's `build/single_file_libs/zstddeclib-in.c` holds no code of its own: it `#include`s eight of the library's `.c` files to make one file of them, so its compile defines everything they define. The map leaves such a file out of the choice and keeps the files it includes, and says so once under the program: `build/single_file_libs/zstddeclib-in.c only includes 8 of this program's files as text: those files are kept, it is left out`. When the program needs the combining file for something only it defines, it stays the program's file, as before. The line `… is included as text by …` under a program names only that program's own files (and the headers they include): zstd's other combining file, `zstd-in.c`, is not one of the zstd program's files, so it is not named there. A `--keep` written for a choice the map no longer holds is refused with `… the map holds no choice for it now, so there is nothing to keep; accept it again without --keep`.

A file in a test, example or benchmark folder that defines names the system already provides is a stand-in, not part of the program. zstd's `tests/cli-tests/common/parent-race.c` defines its own `fopen`, `stat` and a few more, to be loaded in front of the system's during a test. The map asks the system which of those names it provides (a few quick links), and a program that needs only such names from the file uses the system's and leaves the file out, in one line: `tests/cli-tests/common/parent-race.c defines fclose, fdopen, fopen and 3 more, which the system provides: the system's are used; the file is in a test folder and is left out`. If the program needs from it a name the system does not have, the file is taken as before. Outside those folders nothing changes: a project's own `fopen` is the program's.

## The configuration

The map also needs to know how the project is normally built: above all the **flags** (compiler options) that change which code is compiled, such as `-I` plus a folder (where to find headers) and `-D` (a definition the C can test). That is the **configuration**, four lines you write in `migration/map/config.toml`:

```toml
[[configuration]]
name = "make"
from = "make"
flags = ["-O3", "-Isrc/include"]
```

Until you write it, the map compiles under a guess with no flags: a guess may hide the very errors that matter (a program can link without the `-D` flags its build passes, and then be another program than yours, the code under `#ifdef` missing). One case is let through, because the person says so: when nothing at all states the build (no `config.toml`, no `compile_commands.json`) and a program links with no settings, `harness project accept <id>` accepts it as it builds — it writes the very `config.toml` that `--flags ""` writes below (the build adds no flags), says so in one line, and keeps the map it made again to check the program as the map under that statement, so the project is not mapped a second time. Anything else under a guess is refused. A flag the harness does not pass, such as `-Wall`, is refused with its reason. `harness project ask --build` asks a model to propose the file.

A header both the system and the project hold (zstd's `<errno.h>`, with a test folder's `linux/errno.h` beside it) asks nothing when the compile took the system's: the map added no folder to reach it, and the compiler's own list of what it read says the system's was used. The map's last lines still name it (`ambiguous include errno.h: …, system; the compile used system`). An include the compile never reached asks nothing either: zstd's `lib/common/debug.c` has `#include <limits.h>` inside an `#if` its build does not take, so its compile succeeded and read no `limits.h` at all. A compile that failed proves nothing of the kind, and its include still asks. Only when a compile took a copy from the project (a folder the file needs for another header also holds the name) does the program wait for you to say which is meant, with an `-I` flag or `system_headers = ["unistd.h"]` in `config.toml`.

When the build only passes flags, or none at all, there is no file to edit: give them to the map and it writes the file and maps in one run.

```bash
harness project map --flags ""                    # the build passes no flags
harness project map --flags "-DNDEBUG -Isrc/include"
```

The file it writes is the example the map prints, with these flags (split on blanks). A flag outside the rules above is refused and nothing is written, and so is a folder the project does not hold (`-Inowhere`: "the flag `-Inowhere` names the folder nowhere, which is not in the project"). Run it again to change the flags: a file `--flags` wrote is replaced. A file that says more than its flags (a second configuration, `system_headers`, a name of your own) is refused, nothing written: change it there, or remove it first. In the cockpit the same step is a small dialog, **How is this project built?**: type the flags, or leave the line empty, and press `Enter`; `e` on the empty line opens the file in your editor instead. Opened again, its line holds the flags you gave last.

## Accept, tool and target

`harness project accept t-lzg` checks that the map still matches the files (it maps the project again, so nothing in the map file is taken on trust), links the program once more with your picks (`--keep d1=d1.2` names the file to keep), and writes `migration/tools/t-lzg/harness.toml`. That file **is** the acceptance: you never write it by hand. A **tool** is an accepted program, which then plays the target's part (the target being the C project being migrated): it gets its own **ledger** (record folder) in `migration/tools/<id>/`, and every command names it with `--tool t-lzg` where a target is named with `--target`. A command without `--target` works on the folder you are in.

Accept also settles how the program is run for its whole-program check (verify runs the all-C program and the program with its Rust on three sample files and compares what they print). It tries the program on those samples with no flags: when every run ends well, one prints something and they do not all print the same, the check is on and accept says what it printed (`the program printed 808 bytes, 16,400 bytes and nothing, and ended well each time: the whole-program check is on, the program run with no flags`). Otherwise the check stays off, verify shows `[SKIP] whole-program — not run`, and the line says why — the program ended with an error (and what it said), printed nothing, did not finish, or printed the same for each of the three different files, so nothing shows that it read them (it may have printed its help) — and gives the way out. (A program that prints the name of its file prints three different things, and is not caught by this.) You say how it is run with `--run-with`, flags only (at most four; the sample's path is added after them):

```bash
harness project accept t-lzg --run-with=-9
```

That writes the flags whatever the trial shows, and warns when the program then prints nothing, prints the same for each file or does not end well. `--run-with=""` means the file alone. This check reads what the program prints, and in it the program may write no file beside its input: for a program that writes one (`bzip2 file` makes `file.bz2`), give the flag that makes it print instead, often `-c`. In the cockpit, an accept's ending words say what the trial found (`its whole-program check is on, the program run with its input file alone`, or `its whole-program check is off: it printed nothing on the samples`); when the check is off, the start screen asks (`One thing to say: how your program is run`), and in the detail view the Next step is **Say how t-lzg is run**: a small dialog, `How is t-lzg run?`, that shows what the trial saw and takes the flags on one line (empty for the file alone), and `Enter` accepts the program again with them, keeping its picks and run name. It stays in the program's menu, and on the tool's screen the piece holding `main` leads to it while the check is off. Accepting again without `--run-with` keeps what is there. If a piece is already in Rust when the flags change, the closing line names it and the `harness verify` command that re-checks it.

## What changes later

When the project's files change, the next map says which tools changed and how, and the tool's status starts with the same sentence. When only the tool's own C changed, it says to scan the tool; when what it needs or how it links changed, it says to accept it again. Accepting again rewrites only what the map decides (the files, folders, configuration, picks, run name and the map it came from) and keeps the rest: its ledger, and what you added, such as `[oracle.whole_program]`. The closing line names what was kept.

In the cockpit, the start screen does the map for you: on a folder with no `harness.toml`, Space checks the computer, maps the project and, when one program builds as it is, accepts and plans it. To do it by hand, press `d` (or start with `harness-tui --steps`): such a folder shows its **Project view**, the same full-screen look as everywhere else. Before a map the left pane holds one row, `Map the project`; after a map it is the one list of the project: a heading (`Programs (3)`, with its counts by state when they fit the pane on one line), one row per program with its state in words — `links`, `needs a decision`, `accepted`, `did not compile`, `did not link` — and the libraries when there are any. The project's tests, examples and benchmarks come after the likely programs, each group folded into one row (`▸ Tests (6)`): `Enter` or `→` opens it, `←` or `Enter` folds it, and its card gives the group's counts and says it can be left alone. A row inside a group starts its card by saying so (`It sits in a test folder (tests/); leave it alone unless it is the program you want to move.`), and Space never opens a group: on a program that can be accepted the Next step is `Accept <that program>`; elsewhere it is the one program outside the groups, or, with several, `Pick the program to move: ↑↓ to choose, then Space`. When nothing lies outside those folders, the first group starts open and its card says the project looks like a library: to move a library, pick a small program that uses it, such as one of its tests. The title counts the same way, each group as its row counts it (on cJSON, `… · 1 program · 53 in tests` beside `▸ Tests (53)`: its programs and libraries). The right pane starts with the **Next step** in one line (`Next: Accept t-benchmark — Enter on its row, it asks for the file`), then a card for the selected row: its file and what the map guesses it is (`src/tools/benchmark.c · looks like a tool (it is not in a test, example or benchmark folder)`), each decision with its files numbered 1, 2, the file the model advises marked and the model's why, and what `Enter` does when the Next step does not already say it. The help (`?`) opens on the Project view's own page: its keys, its marks and what each state means. `Enter` on the `Map the project` row opens a small menu, Map first (with `--no-chat`, its dialog at once). `Enter` on a row opens its menu with the recommended act first: **Map the project** (or **Map the project again**), **Say how the project is built…** while the configuration is a guess (a small dialog, `How is this project built?`: type the settings your build passes to the compiler, such as `-DNAME` or `-Iinclude`, or leave the line empty; `Enter` writes them as the build configuration and maps the project again; `e` on the empty line opens `migration/map/config.toml` in your editor instead, filled in with the example the map prints; once that file exists the item is **Edit the build configuration**, in your editor, and you map again after it), **Ask for a proposal — ask in chat** while the configuration is a guess (**Ask for advice — ask in chat** once your build configuration is written and a decision waits), **Accept this program**. Each act is the cockpit's usual dialog: it says what it does, shows the same command as above, how long it takes and what it writes, and runs only on `y`; its output is in the activity details (`c`), and the view reads the map again afterwards. While the configuration is a guess, Accept is greyed and says it waits for your build configuration — except on a program that links with no settings while nothing states the build: its Next step is `Accept t-lzg — it builds without your project's settings`, its card and Accept's dialog say it was built without your project's settings (no -D or -I flags) and that accepting it records that your build needs none, and the Accept writes that statement and no second map is made (beside a program that did not compile or asks for a file, the project's own Next step stays the build question). Accepting a program with a decision first asks, one menu per decision, `Keep which file for the functions both define?`, the files numbered (the one a model advised, if you asked, is marked `← the model advises this one`, with its why above, and the highlight starts on it; nothing is picked until `Enter`); the dialog then says each choice in words, and whether the model advised it. An accepted program's row is its tool's row: `Enter` on it leads with **Open tool t-lzg**; once the Accept ends well, the cockpit opens the tool and runs its scan and its plan by itself, and the project view opens on the tool afterwards. The tool's screen keeps a first row, **◂ Back to the project view**.

## When the scan and the compiler disagree

The map compiles every file, so it knows which functions each one really defines: `harness scan` says `scan: test.c: the compiler made 1 function the scan did not find: main — code in it will not get a piece` when the scanner could not read how a function is written (usually a macro around its name), and `plan` and `state status` say `no piece holds the program's start` when that function is the program's `main`. These are gaps in how the harness reads C, not mistakes in your code: the other pieces can still move, but report the line with the function's first lines (or write that head plainly, without the macro) so the program can be finished. A function written in a header that one C file compiles (zstd's `xxhash.c` is only `#define XXH_IMPLEMENTATION` and `#include "xxhash.h"`) belongs to that file's piece, under the name the build gives it (`ZSTD_XXH64` when `-DXXH_NAMESPACE=ZSTD_` renames `XXH64`).

## Try it

These boxes run inside `~/lzg-map`, the guide's copy of the whole liblzg download, with the configuration above written and `t-lzg` already accepted (`harness project accept t-lzg`) and scanned.

```bash
harness project map
```

Look for: `programs: 3`, `link check: linked` under `p2 t-lzg`, and `duplicate set d1 (LZG_Decode): held, … so the choice is yours`.

```bash
harness project accept t-unlzg
```

Look for: a refusal, `error: duplicate set d1 of t-unlzg (LZG_Decode, LZG_DecodedSize) is not settled: pick its definer yourself with --keep d1=…`.

```bash
harness project accept t-unlzg --keep d1=d1.2
```

Look for: a line keeping `src/lib/decode.c` over `src/extra/lzgmini.c`, then `the program ended well each time but printed nothing on any sample`, so its whole-program check stays off (the samples are not compressed files, so there is nothing for it to print), and `wrote migration/tools/t-unlzg/harness.toml`. Accepting the program again, after a new map, does not remember the pick: give the same `--keep` again (the file you kept stands under `picks` in that `harness.toml`).

```bash
cat migration/tools/t-lzg/harness.toml
```

Look for: the first line ``# Written by `harness project accept t-lzg` …``, the four files under `[target]`, and the `map = …` line that ties the tool to this map.

```bash
harness state status --tool t-lzg
```

Look for: one line per unit; after you change one of the tool's C files and map again, the first line is the map's note, such as `its own files changed since it was accepted (src/lib/version.c) …`.

The full walk: docs/TESTING-GUIDE.md Part 12. The ideas in full: docs/TUTORIAL.md section 13.
