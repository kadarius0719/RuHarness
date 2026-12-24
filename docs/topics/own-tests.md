# Run your project's own tests on the Rust

Your project's own tests can see what the judge cannot. Run them once with the C program and once with the program as it stands, and compare.

## Get the two programs

```bash
harness build --tool t-src-main --to ~/cmark-programs
```

It writes:

- `c/main`: the program all in C, as you have always built it.
- `as-it-stands/main`: the same program with every piece you accepted in Rust, the rest still C. This is Rust a model wrote and the judge checked.
- `as-it-stands/lib/`: each Rust piece as a static library, in the order to link them (it prints the order).

In the cockpit it is **Build both programs for your own tests**, on the Inputs row's menu right after Check on real inputs (and on the tool row's menu beside that check).

`main` is the program's name as the tool runs it (here the name of cmark's `src/main.c`). `harness build` only compiles and links: it runs nothing. The folder must be outside your project, and new, empty, or written by `harness build` before (a second run replaces only what the first wrote).

## A program: run its tests twice

Give your test command each program in turn. For cmark:

```bash
python3 test/spec_tests.py --spec test/spec.txt --program ~/cmark-programs/c/main
```

```bash
python3 test/spec_tests.py --spec test/spec.txt --program ~/cmark-programs/as-it-stands/main
```

What passes with the first should pass with the second, and take about as long.

## A library: link its tests against the Rust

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

**A different result, or a crash.** Put the input in the tool's `inputs/` folder (here `migration/tools/t-src-main/inputs/`) and run `harness inputs check --tool t-src-main`: it names the piece behind a difference. Then `harness verify <piece>`. If the culprit is a try you have not accepted (a revision, say), do not accept it: the piece keeps the Rust or the C it has.

The tool does not run your project's tests for you yet: you run them, with the two programs this command hands you.
