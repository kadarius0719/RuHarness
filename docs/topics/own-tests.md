# Run your project's own tests on the Rust

Your project's own tests can see what the judge cannot. The tool runs them for you: once with the program all in C, once with a program that only fails, and once with the program as it stands, your Rust in it.

## The short way

```bash
harness own-tests init --tool t-src-main
```

It writes a starter, `migration/tools/t-src-main/own-tests/suites.toml` (never over one that is there; `migration/own-tests/suites.toml` for a project with one program). Write in it the command you type to run your tests:

```toml
[[suite]]
name = "cli"
run = "sh tests/run.sh {program}"
```

`{program}` stands for the path of the program under test: write it where your tests take that path. Then:

```bash
harness own-tests run --tool t-src-main
```

Do it early. With no piece in Rust yet it runs the C and the program that only fails, and says that your tests are ready.

## What it says

For each suite it first shows what it is about to run, as your file has it: the lines, the program's name and the environment. Then, in turn:

1. **With the program all in C.** Your command must end with 0 here, or it cannot judge the Rust: the last 15 lines of its output say why.
2. **With a stand-in**, a program that prints nothing and ends with 1, whatever it is asked. Your command must end here too, and *not* with 0. If it ends with 0, it passes with a program that only fails, so a pass would not show that your tests use the program they are given. If it has not ended when the time is up, nobody can say whether it waits for the program or ignores it and is slow. The stand-in shows that your tests use the program they are given somewhere; the tool cannot see how much of them does. Tests that build a program of their own for most of their cases still pass this step if one case uses the given one.
3. **With the program as it stands**, the pieces you accepted in Rust and the rest in C.

| It says | It means |
|---|---|
| `PASSES` | Your command passes with both programs and not with the stand-in. It names how many pieces were in Rust, and the time of each run. |
| `A FINDING` | It passes with the C and not with the Rust. The last lines, both logs and both times are there. |
| `READY, NOTHING MORE TO COMPARE YET` | It passes with the C and not with the stand-in, and no piece is in Rust. |
| `CANNOT JUDGE THE RUST` | It does not pass with the C here. |
| `SAYS NOTHING OF THE RUST` | It passes with the stand-in. |
| `CANNOT SAY WHETHER YOUR TESTS NOTICE THE PROGRAM` | It passes with the C, and had not ended with the stand-in when the run's `minutes` were up. Give the test that waits a limit of its own, or leave it out of this command. |
| `COULD NOT BE PREPARED` | With the C or the stand-in, a line of `first` failed, or had not ended when the run's `minutes` were up, so your command was not run. |
| `OUT OF TIME` | With the C, your command had not ended when the run's `minutes` were up. |

"Passes" means one thing: in this one call your command ended with 0 with the C, ended by itself and not with 0 with the stand-in, and ended with 0 with the program as it stands. The tool does not read what your tests print and does not count test cases. What your tests never look at, a pass does not show.

The command ends with 0 when every suite it ran passes, with 10 when there is a finding, and with 1 when a suite could not say. With `--suite` it runs one, and the others are not looked at: a finding they had is still in the report. A run without it also takes the results of suites you removed from your file out of the report, and says what each was: a suite you take out for a while has no result when you put it back. Its logs stay, in `own-tests/logs/<suite>/`. The results are in `own-tests/report.json` and the full output of each run in `own-tests/logs/`, beside your file. Nothing of your project changes outside `migration/`; there it writes those two and build files (in `.own-tests/` and `.c-program/`, both in `migration/build/` for a project with one program and in `migration/tools/t-src-main/build/` for a tool, and in each Rust piece's `target/` and `Cargo.lock`).

`harness state status` tells you later, in one line for each suite, the day of its last result and what it can see to be different now. What the result was, it says of a finding, and of any other result only while it is still of the same Rust and the same suite (while `suites.toml` cannot be read it says "passed", without knowing whether the suite is the same). When it says that your command passed or did not pass with the Rust, it also says how many pieces were in Rust in that program, and names the accepted ones whose C was used all the same. A result is what the last run of the suite came to, also when its command could not be started. For example:

```
status: own tests: cli: did not pass with the Rust (2026-12-20 UTC; 3 of 10 pieces in Rust); since then the Rust of 2 pieces changed: harness own-tests run --suite cli
```

It compares the pieces' Rust and your file of suites; when you change the tests themselves, or the C, run them again. A pass of other Rust is not told as one: the line says that the last result is from before the change. A result of a suite you took out of your file stays there, and is said to, until a run without `--suite` takes it out. A result that came with a copied project is not shown as yours: the line says that it came along, and the next run does not keep it.

The README that `harness export` writes says the same of each suite, in the same words, for a person who gets the program and not your project. A suite has a check mark there only when it passes, was run on this computer, nothing of the Rust or of the suite in your file changed since, and the Rust of every piece you accepted was in the program. The README also says that your file of suites was made for the harness and need not name every test the project has. A suite that did not pass with the Rust, in a result made on this computer, is counted in the last line of `harness export`, and the README says there is one. `harness run` does not run your tests: while their report holds such a finding, made on this computer, it does not write the finished program. A run that comes as far as the write says why, and names the commands that go on from there: `harness own-tests run`, which runs your tests again (named where your file has a suite to run), and `harness export`, which goes by its own check on the judge's three samples: with `--to` and the folder you gave the run; with `--to <folder>` for you to fill in when you gave none and no export is on record; and without `--to` when one is. In the cockpit a plan run stops before its write in the same way, and **Write the Rust program to a folder** on the `Program` row writes it.

## More in a suite

```toml
[[suite]]
name = "all"
first = ["make -C tests helper"]
run = "python3 tests/all.py"
program = "wordcount"
env = { WORDCOUNT = "{program}" }
minutes = 60
```

- `first`: lines run before the command, to build a helper it needs (at most 8). One that fails ends the run. Each must end with 0 with the stand-in too, so a line that uses the program under test belongs in `run`, before your command and joined to it with `&&`.
- `program`: the file name the program gets, when your tests care. Without it, the name the tool runs it under.
- `env`: what your tests read from the environment. `{program}` may stand here too. (Inside `"$( … )"` in a line, use such a name, `"$( "$WORDCOUNT" -v )"`, and not `{program}`: a path with a space in it would break apart there.)
- `minutes`: how long one run may take, its `first` lines included: 1 to 240, and 30 when you do not say.

At most 8 suites. `--suite all` runs one of them and keeps the other results made on this computer.

## What a run can and cannot do

Each run is made in a fresh copy of your project (all but `migration/` and `.git`), so nothing your tests write or delete touches the project. It is shut in: it may do what tests ordinarily need (start programs, compile, use files, threads and processes of its own), and macOS refuses it everything else. So: no network, not even to this computer itself; no terminal, so nothing can ask you for anything; nothing of your home folder can be read but the copy and the program; a run can write only in the copy, in `$HOME` and `$TMPDIR`, which are empty folders of its own, and in files named `/tmp/diff.XXXXXXXX` (macOS's `diff` needs one); no program of it can take control of another one or look into it. When a run ends, every process it started is stopped. There is no switch to run it otherwise.

A test that needs more does not pass with the C here either, and its log usually says "Operation not permitted". Such tests are:

- a test that writes to `/tmp` by name: use `$TMPDIR`;
- a tool installed in your home folder; one elsewhere, such as Homebrew's, is found once `env` sets `PATH` (`env = { PATH = "/opt/homebrew/bin:/usr/bin:/bin" }`);
- a server on a local port, a program that listens on a socket with a file name (a Unix socket), a download, `sudo`, `ps`, `pgrep`;
- a memory checker or a debugger that looks into another process (`leaks`, `lldb`, `sample`): refused, because macOS would ask for your password. For the same reason `ASAN_OPTIONS` and `UBSAN_OPTIONS` are set to `symbolize=0`: a sanitizer still reports, with addresses in place of names. If you set them in `env`, keep `symbolize=0` in them. A program that catches its own crashes through macOS's exception ports (a few language runtimes do) may not start either;
- a program that shares memory with another by name (`shm_open`, Python's `shared_memory`), or uses old-style (System V) shared memory, semaphores or message queues. A mapped file works, and so do named semaphores;
- a program that asks for the special memory (`MAP_JIT`) to write machine code into and run it, as some language runtimes do (whether ordinary memory can be made runnable afterwards was not tried);
- a program that opens an application, or uses the clipboard or the keychain;
- a test that needs your user's name: `whoami` and `id -un` print your user's number (such as `501`) and end with 0, and Python's `getpass.getuser()` fails unless `env` sets `USER`;
- a test that locks a file (`chflags`), sets an access rule on one (`chmod +a`) or reads a file's extended attributes (`xattr`, `ditto`). Python's `shutil.copy2` and `copytree` set the lock flags of the copy and fail too; `shutil.copy` works;
- Rust's `std::fs::copy` of some system files to a name that is new: `/etc/hosts` is refused with "Operation not permitted" (seen by hand, 2026-12-25). Rust asks macOS for a clone first, a run may clone only what lies in its own folders, and when that is refused Rust does not go on to read and write. A file of the system's own sealed disk (`/usr`, `/bin`) copies fine, for a clone cannot go from one disk to another and there Rust does go on (seen for `/usr/share/dict/README` and `/bin/ls`); so does a copy over a file that is already there. `cp` copies `/etc/hosts` too;
- a program that needs a pretend terminal, such as `expect` or `script`;
- a `git` command about your project: the copy has no `.git`;
- a link in your project that points outside it: in a run it leads nowhere, unless it gives the full path of a system file.

What a run could still do, so you know before you run tests you did not write: fill the disk (its own folders go when the run ends), use the whole computer until its time is up, read the system's files and other programs outside your home folder, and print them into its log. It can see which programs are running on your computer, by name, but not what they were started with. It can also use and remove the named semaphores of other programs you are running, and leave some of its own behind (Python's `multiprocessing` needs them, so they stay open). For `diff`'s sake it can also read, change and remove files named `/tmp/diff.` and eight letters or digits, another program's too, and leave such files behind: the tool does not remove them, because it cannot tell them from another program's. And if a program your tests start crashes, macOS itself may write a crash report into your Library folder, as it does for any program.

It works on macOS only.

## The two programs, to run yourself

For tests that cannot run shut in, and for a library, get both programs in a folder:

```bash
harness build --tool t-src-main --to ~/cmark-programs
```

It writes:

- `c/main`: the program all in C, as you have always built it.
- `as-it-stands/main`: the same program with every piece you accepted in Rust, the rest still C. This is Rust a model wrote and the judge checked.
- `as-it-stands/lib/`: each Rust piece as a static library, in the order to link them (it prints the order).

In the cockpit it is **Build both programs for your own tests**, on the Inputs row's menu right after Check on real inputs (and on the tool row's menu beside that check).

`main` is the program's name as the tool runs it (here the name of cmark's `src/main.c`). `harness build` only compiles and links: it runs nothing. The folder must be outside your project, and new, empty, or written by `harness build` before (a second run replaces only what the first wrote).

Then give your test command each program in turn. For cmark:

```bash
python3 test/spec_tests.py --spec test/spec.txt --program ~/cmark-programs/c/main
```

```bash
python3 test/spec_tests.py --spec test/spec.txt --program ~/cmark-programs/as-it-stands/main
```

What passes with the first should pass with the second, and take about as long.

## A library: link its tests against the Rust

`harness own-tests` needs a program to hand to your tests, so for a library it refuses. If the project also has a program that uses the library, `harness build` on that program gives you the Rust pieces to link.

Build the project's test programs as you always do, but give the linker the files in `as-it-stands/lib/`, in the order printed, in place of the C files of those pieces (keep the C files of pieces still in C, and the libraries the project already links, such as `-lm`). A piece whose Rust did not build as a library is not in that list, and the command says so: keep its C files too. On Linux, put the libraries between `-Wl,--start-group` and `-Wl,--end-group`.

One catch: a test that includes the C file itself (cJSON's tests all do, through `tests/common.h`) tests the C whatever you link it with. Make it include the header (`cJSON.h`) instead. A test that reaches into the C file's private functions cannot test the Rust at all.

## Why it is worth it

- **cmark.** Its own tests passed on the program as it stands, all but one: a speed test. One input made to be hard (an unclosed `<!--`) took 6 to 12 seconds where the C took 0.07. Given that input, Speed named the one piece behind it, Make it faster fixed it, and the test passed.
- **cJSON.** Its own tests passed on the Rust first accepted. A later revision of the same piece, which the judge had passed, crashed three of its test programs: they free memory in a way the judge's test program never does.

The judge compares outputs on its own inputs. It does not ask how long the Rust takes beside the C, and it does only what its test programs do.

## What to do with what you find

**Slower.** Make that input a workload (`harness perf init` gives a starter file; [Speed](speed.md) says how), measure, then ask for a faster version of the piece Speed names:

```bash
harness perf run --tool t-src-main
```

```bash
harness migrate u-scanners --steer-speed --tool t-src-main
```

**A different result, or a crash.** The finding names the log of each run: lay the two side by side to see the first line that differs. Put the input in the tool's `inputs/` folder (here `migration/tools/t-src-main/inputs/`) and run `harness inputs check --tool t-src-main`: it names the piece behind a difference. Then `harness verify <piece>`. If the culprit is a try you have not accepted (a revision, say), do not accept it: the piece keeps the Rust or the C it has.

The tool runs your project's tests for you when they test a program (`harness own-tests run`); a library's tests you link and run yourself, with the files `harness build` hands you.
