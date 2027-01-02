<div align="center">

# RuHarness

**Move a C program to Rust, one piece at a time, and prove every piece.**

An AI may write the Rust. It never decides whether the Rust is right:<br>
a judge runs the C and the Rust side by side and compares what they do.

[Try it](#try-it-in-five-minutes) · [Your own program](#your-own-program) · [What it can do yet](#what-it-can-and-cannot-do-yet) · [How it works](#how-it-works) · [Pick your door](#pick-your-door) · [Questions](#questions-people-ask)

</div>

<img src="docs/img/cockpit.svg" alt="An animation of the RuHarness cockpit in a terminal, on cmark, three screens in turn: the judge checking the project's 18 Rust pieces one after another, the first three ticked green and the rest still amber; further on, more than half ticked; then all 18 ticked green, with the program's start, the last piece, marked ready." width="100%">

<p align="center"><i>A real screen: the judge at work on cmark, the CommonMark reference program. Each of its 18 Rust pieces is built and compared with the C, one after another, with no model involved; one piece to go, the program's start.</i></p>

## How it works

```mermaid
flowchart LR
    A([Your C project]) --> B[Map it<br/>find its programs]
    B --> C[Plan it<br/>cut it into pieces]
    C --> D[Test program<br/>pins down what the C does]
    D --> E[Rust<br/>a model writes it]
    E --> F{The judge<br/>same as the C?}
    F -- no, try again --> E
    F -- yes --> G[Accepted]
    G -- next piece --> D
    G -- last piece --> H[Whole program<br/>on real inputs]
    H --> I([A Rust program<br/>cargo build])
```

<img src="docs/img/journey.svg" alt="An animation of the cockpit, seven screens in turn: cJSON opened for the first time; mapped, its one program found and the tests set aside; its program accepted; the plan cutting it into two pieces, the program's start last; both pieces in Rust and checked, with a line on what is worth knowing; the whole program compared with the C on 229 real inputs, all agreeing, with a note that the program does not read its input, so they show one behaviour; and the Rust program written out to a folder of its own." width="100%">

| | |
|---|---|
| 🧩 **One piece at a time** | The program keeps working the whole way: the pieces already in Rust run together with the pieces still in C. |
| ⚖️ **A judge, not a promise** | Every piece is built both ways and run on the same inputs. A difference is a red, shown with the bytes that differ. |
| 🛟 **Your C is never touched** | Everything goes into one folder, `migration/`, inside your project. Delete it and nothing happened. |
| 📦 **It ends in something real** | A folder of plain Rust that builds with `cargo build`, with no C compiler, and a note saying what was checked. |

<img src="docs/img/result.svg" alt="A terminal in the written-out folder: cargo build --release, then the Rust program runs and prints the end of its JSON output; piped into cmp against what the C program printed, it says: same output as the C program, byte for byte." width="100%">

## Try it in five minutes

**What you need**

| | |
|---|---|
| **A Mac** | Every C program we moved was moved on one Mac, with Apple silicon. |
| **Apple's developer tools** | `xcode-select --install` puts them there. |
| **Rust 1.90 or newer** | From [rustup](https://rustup.rs), not from Homebrew. If yours is older: `rustup update stable`. |
| **Something that writes the Rust** | Not for the demo, only for your own program: [Claude Code](https://claude.com/claude-code), signed in (`claude auth login`), or [another way](docs/topics/models.md#without-claude-code). |
| **Time and disk** | Building the three programs took under two minutes on our Mac; a first build can take several minutes for each. Moving a made-up program of 30 pieces took about 1 GB of disk. |

**Install it**

```bash
git clone https://github.com/kadarius0719/RuHarness.git ~/code/RuHarness && cd ~/code/RuHarness
```

```bash
cargo install --locked --path crates/harness-cli && cargo install --locked --path crates/harness-tui && cargo install --locked --path crates/harness-mcp
```

```bash
harness doctor
```

`harness doctor` looks at your computer and says, line by line, what is there and what is missing. Its last line says where you stand:

| The last line, after `doctor: ` | What now |
|---|---|
| `this computer is ready to migrate a C program` | Go on. Something that can write the Rust was found; if that is Claude Code, whether it is signed in was not checked. |
| `this computer can map, plan and judge a C program, but nothing here can write the Rust yet: …` | Go on too: the demo needs no model. Before your own program, set up one of the ways the line names. |
| `1 thing is missing; …`, or a larger number: `3 things are missing; …` | Look at the lines that start `doctor: MISSING`, put that right, and run it again. |

**See the judge at work,** in half a minute, with no model and no account:

```bash
harness demo
```

It writes a small made-up C program into a new folder, `harness-demo`, and moves it to Rust with the tool's own steps. The Rust was written beforehand, and the first answer is wrong on purpose: the judge says no, with the line where the C and the Rust differ, then passes the right one. It ends with a Rust program in `harness-demo-rust`.

**Open the cockpit** on zopfli, the example that comes with the download:

```bash
harness-tui --target targets/zopfli
```

It first asks whether to trust the example's results that came with the download: type `y` and Enter. Then the start screen shows where the program is on its way to Rust and the one thing to do next, and **Space** does it.

1. One of zopfli's 11 pieces came already in Rust, so the first screen says `One thing first: check 1 piece on this computer`. Space has the judge check it here; no model is asked.
2. The next screen says what a run would move. **Space there starts the run, with no question first,** and Claude Code does the run's model work on whatever it is signed in with (an API key is billed). For a first look, stop here.

`d` shows every piece and every step, `s` comes back to the start screen, `i` lists the pieces, `?` is help, `q` quits. If the cockpit does not find Claude Code, the second screen says so, and Space there shows how to fix it and starts no run: the pieces that are left each need a model.

<img src="docs/img/start.svg" alt="An animation of the cockpit's start screen in a terminal, on cJSON, four screens in turn. First: the name RUHARNESS in block letters, a small crab on a track of five stations from C to Rust (check this computer, read your C, move the pieces, real inputs, write it out), the two steps that ask no model, and 'press Space to begin'. Second: the first station ticked and the crab at the second, reading the C. Third: the project's name in block letters, two stations ticked, and 'One thing to say: how your program is run', because cJSON's test program printed the same for each of the three sample files. Fourth: the card 'Before you start': 2 files cut into 2 pieces, what would move, who writes the Rust, where the Rust program would be written, and that time and cost are not measured yet." width="100%">

<p align="center"><i>A real screen, on a project the tool had never seen: one key checks the computer and reads the C. Here it then asks the one thing it could not see by itself, how the program is run (Space, then Enter on the empty line: only the input file), and stops to say what moving it would take. This picture was taken with the chat switched off, so "Who writes" carries a warning; with Claude Code installed it names it.</i></p>

<details>
<summary><b>Rather type commands than use the cockpit?</b></summary>

Everything the cockpit does is a `harness` command, and one of them, `harness run`, moves a whole plan by itself. [docs/FIRST-HOUR.md](docs/FIRST-HOUR.md) walks through them by hand: map a small real project, move one piece, then break it on purpose and watch the judge catch it.

</details>

## Your own program

```bash
cd ~/path/to/your-project && harness-tui
```

Your C files stay as they are; what the tool writes goes into a new folder, `migration/`, inside your project.

**Two things to look at first:**

- **Does your Makefile pass `-D` flags?** A program that builds without them is taken without asking, and is then not quite your program. Say them first: `harness project map --flags "-DNAME -Iinclude"` in your project, with your own flags, then open the cockpit: your C is read already, so Space goes on from there.
- **Is your program run as `prog [flags] file`?** The tool tries it on three sample files, with no flags. When that does not show how it is run, the start screen may ask you (step 2 below); while nobody has said it, a run leaves out the piece that holds `main`. When it ends well on all three and prints something, not the same for each, you are not asked. If it needs flags all the same, say them when you reach step 3 below, before the run: press `d`, go to the row that says `tool t-<name>`, press `Enter` and choose `Say how t-<name> is run…`; type the flags and press `Enter`. When that has ended, `s` brings you back. If your program is run in another way (a sub-command, two files), its pieces can still move, but the one that holds `main` waits, so the program cannot be finished yet.

Then:

1. **Press Space.** It checks this computer, finds the programs in your C, and cuts the one to move into pieces. No model is asked.
2. **It may need one thing from you first:**

   | The screen says | What to do |
   |---|---|
   | `One thing to decide: which program?` | `↑↓` to choose, then Space. |
   | `One thing to say: how your project is built` | Space, then type the settings your build passes that change which code is compiled, such as `-DNAME` or `-Iinclude`. Leave out `-Wall`, `-g` and the like. None at all? Leave it empty. `Enter` ends it. |
   | `One thing to say: how your program is run` | Space, then type the flags your program takes before its input file, such as `-c`. If it writes a file beside its input, it needs the flag that prints instead. Only the input file? Leave it empty. `Enter` tries it. |
   | `One thing needs you` | The screen says what, for example a header your own build makes. Space goes there. |

3. **Read `Before you start`.** It says how many pieces would move, who writes the Rust and, when it can, where the finished program would go. Space there starts the run: it uses your model ([what that has cost](docs/topics/models.md#what-a-run-has-cost)) and accepts each piece the judge passes, with no further question. `Esc` stops it after the step in hand.
4. **Your first piece is there** when the screen says that it `is in Rust and accepted`.

Rather one piece at a time? At step 3 press `d`, go to a piece, and Space takes its next step. No Claude Code? From step 3 on, `harness run --tool t-<name> --provider <name> --model <model>` in the terminal is the way on with another model; [the models page](docs/topics/models.md#without-claude-code) says what to put for the last two. Without a provider it stops at each question and waits for an answer file.

Read on: [Will my program fit?](docs/topics/map.md#will-my-program-fit) · [The cockpit on one page](docs/topics/cockpit.md)

## What it can and cannot do yet

**It has done this.** Three C programs moved to Rust whole: cmark, cJSON (a library, with a small program around it) and zstd (about 45,000 lines). Each result builds with cargo alone. lz4, liblzg and zopfli are part done.

**Not yet, or never tried:**

- Nobody outside this project has used it.
- Other computers: every program above was moved on one Mac. Windows was not tried. On Linux there is no safety box (the locked-down space where a model's code runs), and our automatic tests there have failed since September 2026.
- A C library as a finished Rust crate, with no program around it, was never made.
- `harness run` with a model answering by itself was never done on a real program, and an Anthropic API key was never tried. The answers came from the cockpit's chat, or from question and answer files.
- zstd's Rust is a faithful translation, not safe Rust, and no person has reviewed it.
- The checks cover what was run. On cJSON the judge passed two revisions that crashed some of cJSON's own tests: run your tests too.
- No check sends your program a signal, such as Ctrl-C.
- Speed is not promised. In zstd's own short benchmark the C was about twice as fast compressing and five times as fast decompressing.
- It is slow, one piece at a time: one run on ten pieces of cmark took 2 hours 23 minutes and moved eight of them.

[The full count](docs/STATUS.md) has every program tried and what the numbers do not say.

## Pick your door

| I want to… | Go here |
|---|---|
| 🚀 get it running and move one piece myself | [The first hour](docs/FIRST-HOUR.md) |
| 🗺️ move my own C program | [Your own program](#your-own-program), then [Mapping your project](docs/topics/map.md) |
| ⚖️ know how the judge decides green or red | [The judge](docs/topics/judge.md) |
| 🖥️ find my way around the cockpit | [The cockpit on one page](docs/topics/cockpit.md), then [the rest of it](docs/topics/cockpit-reference.md) |
| 🧪 name the runs that must keep working | [Features](docs/topics/features.md) |
| ⏱️ time the Rust against the C | [Speed](docs/topics/speed.md) |
| 🧾 run my project's own tests on the Rust | [Your own tests](docs/topics/own-tests.md) |
| 🤖 choose who writes the Rust | [Models](docs/topics/models.md) |
| 🔬 understand the small test programs | [Test programs](docs/topics/drivers.md) |
| 🔧 fix something that went wrong | [Troubleshooting](docs/TESTING-GUIDE.md#troubleshooting) |

The long walk with every screen is [docs/TESTING-GUIDE.md](docs/TESTING-GUIDE.md); the ideas in full are [docs/TUTORIAL.md](docs/TUTORIAL.md). Nobody has to read either first.

## Questions people ask

<details>
<summary><b>Does the AI decide whether the Rust is right?</b></summary>

No. A model writes the Rust, and that is all it does. The judge is ordinary code with no model in it: it builds the C and the Rust, runs both on the same inputs, and compares. Green means they agreed on everything it tried. Red comes with the first difference.

</details>

<details>
<summary><b>What does "the same as the C" mean exactly?</b></summary>

For each run: how it ended (its exit code), what it printed, and the files it left behind. Each piece is checked on its own with a small test program, then inside the whole program, then on your own named runs (features), and at the end on as many real input files as you give it.

What it does not prove: that the Rust is right on inputs nobody tried. The judge says so itself, and [its page](docs/topics/judge.md) says what each check can and cannot show.

</details>

<details>
<summary><b>What do I end up with?</b></summary>

A folder of its own, outside your project, holding the program in Rust. `cargo build --release` there gives you the program, with no C compiler involved. Its README says what was checked and how many runs agreed with the C, and what the tool's record says of each suite of your project's own tests, if you had the tool run them.

</details>

<details>
<summary><b>Has it worked on a real program?</b></summary>

Yes. On a working copy of cmark, the reference program for CommonMark (Markdown), all 19 pieces were moved, the program's start among them. The result builds with cargo alone and gave the same output as the C on 21,606 runs over 831 real input files.

On zstd (150 C files; the `zstd` program is about 45,000 lines) all 46 pieces were moved, the program's start among them. The result is about 70,000 lines of Rust and builds with cargo alone, with no C left. It gives the same output as the C on 48 named runs of the program (help, version, writing and removing files, threads, wrong uses, listing, the environment, input on standard input as a file and through a pipe and, since 2026-12-25, compressing with a dictionary and training one) and on 29,520 runs over 820 files in 36 forms of the command. Read those numbers with care. 7,078 of the runs end with the same error on both sides. By the tool's own count the 48 named runs reach 781 of the 1,563 functions it could watch in the C, and in 7 of the 46 pieces no named run was seen to run a function (one more piece has no function the tool could watch). So the tool watched 7,200 of the runs over real files (the first 200 files, in all 36 forms): with those, 914 of the 1,563 functions were seen to run, and 3 of the 7 pieces are reached, the Huffman decoder among them. Four pieces are reached by no named run and no watched run (the benchmark's own functions and the makers of test data among them, by their names): as far as the records tell, those rest on their own test programs. About four in ten of the functions the tool could watch were not seen to run in any of these runs; the other 22,320 runs over real files were compared and not watched. The runs were chosen by the session that did the work, widened after a critic found the first comparison (eight forms, 86 runs that really decompressed) too narrow. The dictionary runs are narrow too: one dictionary to compress with, and training in two of its three ways on one file, zstd's own header. And decompressing with a dictionary, `--patch-from`, folders and the benchmark were never compared by the tool's own runs. Since 2026-12-25 the tool runs a project's own tests too (`harness own-tests`), and zstd's own pass with the Rust program: its main test script in its default form (55 sections: folders, a named pipe, dictionaries, round trips and listing among them) and all 64 of its command-line tests end with 0, as they do with the C, and fail when given a stand-in that only fails. That counts each test command's exit code, twice run, on one Mac; zstd's large-data tests (its script skips them unless asked), its fuzzers and the test programs of its library were not run, and the file that says how to run the two suites was written by the session that did the work. Speed was never measured by the tool. One thing was seen: in zstd's own short built-in benchmark, which its test script runs on 64 KB samples, the Rust program printed about half the C's speed compressing and about a fifth decompressing, with the same compressed sizes. It is a faithful translation, not safe Rust: about 12,000 of its lines are glue that holds `unsafe`. And every answer came from a model through the hand-off (a question file and an answer file); the tool did not call a model itself. The README the tool writes beside a finished program says the tool's own counts itself, under "How far the checks reach"; it does not yet say anything of a run of the project's own tests.

[What has been run, and what never was](docs/STATUS.md) keeps the honest count: every program tried, how far it got, and what the numbers do not say. An independent critic was asked whether any of this is cheating or claimed falsely; [its report](docs/reviews/2026-12-23-critic-is-the-result-real.md) is kept whole.

It is young. zstd is the largest program it has finished whole; the others are small command-line tools. zstd showed where it needs you: C that behaves differently under a memory checker (a switch you set for it), and signals and the environment (a yes you give). It took all three to finish zstd, and each was a person's decision. What no check saw is written into the finished program's own README: no test sends a signal, and some of the Rust gives C's memory back by hand. It is built to say so rather than guess.

</details>

<details>
<summary><b>Where does it run, and what does it touch?</b></summary>

- **Where.** macOS only, for now. On Linux it has no safety box (a locked-down space for running code a model wrote), and its automatic tests fail there. Windows has not been tried.
- **What it touches.** One folder, `migration/`, inside the project, plus one small trust file in your Library folder. Your C files are never changed.
- **Who it is for.** Anyone with a C program they want in Rust without reading every line of the translation. A careful non-programmer can follow the guides.

</details>

<details>
<summary><b>Something went wrong. Now what?</b></summary>

`echo "exit=$?"`, typed right after a command, prints its exit code:

| Code | Meaning |
|---|---|
| `0` | success, or green |
| `1` | the harness refused or stopped (the message says why); also "waiting for an answer" at a hand-off |
| `2` | the command was typed wrong |
| `10` | the result is not a yes, and the lines the command printed say what. For example the judge said red, the check on real inputs found a difference, a piece was not moved, or `harness run` wrote no program because a check speaks against it |
| `130` | you stopped it with Ctrl-C, and it stopped everything it had started; run it again |

For any other line, [Troubleshooting](docs/TESTING-GUIDE.md#troubleshooting) says what to do, and [Known quirks](docs/TESTING-GUIDE.md#known-quirks-in-this-version) lists the few out-of-date messages.

</details>

## For developers

The tables below are reference, written for people working on or scripting the harness. Open what you need.

<details>
<summary><b>Command reference</b></summary>

Every command is `harness <command>`; `cargo run -p harness-cli -- <command>` is the same program
run from the source. Each takes `--target <folder>` (default: the current folder) and, on a mapped
project, `--tool <id>`; `harness <command> --help` lists every option.

| Command | What it does |
|---|---|
| `doctor` | Checks this computer, before anything else and with no project: the C compiler, its memory checks (ASan/UBSan, the judge's flags), Rust under the pinned toolchain, a small C program calling a Rust staticlib built as the judge builds a piece, `nm`; exit 1 when one is missing, its line saying what is wrong and, in most cases, what to do about it. Then, never failing: the sandbox, the chat's `claude`, and `harness-tui` and `harness-mcp`. It builds only its own few lines, in a temporary folder it removes; on a Mac, the small helper that runs test programs stays in `~/Library/Caches/ruharness`. Takes no `--target`. |
| `demo [--to <dir>]` | A first minute with no model and no project of yours: a small made-up C program is written into a new folder and moved to Rust by the tool's own steps, with answers written beforehand; the first one is wrong on purpose, so the judge's no and the repair after it are seen. Records name who answered (`demo`, `written-beforehand`); no other command can use that writer. |
| `scan` | Parses the C (tree-sitter) into `migration/facts.jsonl`: files with include edges, symbols with canonical ids and signatures, call refs. |
| `plan` | Clusters files into units (cycles collapse into one), hashes each unit's include closure (`source_hash`), and reconciles `migration/plan.toml`: statuses, comments and unknown fields survive; order is re-derived from `depends_on`. |
| `run [--list] [--to <dir>]` | The whole plan from one command: every piece that can move, one after another (its test program, then its Rust, judged and accepted when green); at the end, the check on many real inputs and the written-out program (when exactly, and when not: [the models page](docs/topics/models.md#without-claude-code)). It writes no program while a check of the whole program speaks against it; when such a check stops the write, the lines it prints say which. A piece the judge says no to is not moved and the run goes on; it stops (exit 1) when a step waits for a hand-off answer, the model provider fails, or three pieces in a row are not moved. The same command again goes on from there; `--list` says what it would do and runs nothing. |
| `gen-driver <unit>` | Asks a model for the unit's differential driver, then validates it against the original C only: strict build, `driver-shape`, every symbol called, three identical runs, `-O0` == `-O2`, ASan/UBSan, mutation adequacy (broken copies of the C must change its output; equivalent mutants discarded). Green: `units/<id>/driver.c` + `driver-validation.json`. |
| `migrate <unit>` | Asks the provider for exactly `src/logic.rs` (safe Rust) and `src/ffi.rs` (the C-ABI shim) in a harness-owned crate whose `lib.rs` confines `unsafe` to the shim and to the modules the harness itself writes (`src/sys.rs` for a piece whose C opens files, `src/cmem.rs` for one whose C calls C's allocator); runs the oracle; up to three stateless repair turns. Each attempt is recorded under `units/<id>/attempts/<id>/` (turns, tokens, candidate, `prompt_digest`). Green is promoted (crash-safe two-rename) and re-verified in place. Refuses a unit whose driver is not freshly validated. |
| `verify <unit>` | Refuses if the source changed since planning; else runs the oracle (symbol-set, capabilities, driver-shape, differential driver, whole program all-C vs mixed, sanitizers, features) and writes a content-bound verdict, `oracle-latest.json` (blake3 digests of all it tested). Red demotes `verified → in-progress` and keeps `oracle-last-green.json`. |
| `verify --behind` / `verify --made-elsewhere` | Many pieces in one go, in plan order. `--behind`: every piece in Rust whose check is not yet made on the program as it stands; stops at the first that is not green. `--made-elsewhere`: every piece whose verdict came with an adopted copy; a failure does not stop the others, and one line ends it (`verify: 17 of 18 pieces checked on this computer; u-x failed: …`). |
| `promote <unit> <attempt>` | Promotes a recorded green attempt and verifies it in place: the explicit act a review's Accept is (`--replace` over a verified unit). |
| `override <unit> <dir>` | Records a hand edit (exactly `src/logic.rs`, `src/ffi.rs` of `dir`) as a labelled `human` attempt, judged like a model reply; never promotes. |
| `state status` | Staleness: facts, plan hashes and verdict digests vs the tree; contradictions; verdicts "made elsewhere". Once there is a report, also a line on the last `inputs check`, and on your own tests suite by suite: as a rule what it found, its day, how much of the program was Rust, and what the status can see to be different since. It says less of an old result that is no finding, of one not known to have been made on this computer, and of one that did not come as far as a program with Rust in it. docs/SCHEMAS.md "What the status says of the two checks of the whole program". |
| `features init\|save\|map` | Named runs of the whole program, checked on every `verify` (`feature:<name>/<scenario>`); `map` records which functions each runs. Guide Part 8; docs/FEATURES-DESIGN.md. |
| `inputs check` | The all-C program and the program with its Rust pieces, run on the built-in samples, your own files (in `migration/inputs/`; the run names the folder it looked in) and the project's own files (up to 2,000), in every way the whole-program check and your features run it, and compared; on a difference, names the piece. Writes `migration/inputs-check.json`; changes no piece or verdict; exit 10 when a run differs. docs/topics/judge.md. |
| `export [--to <dir>] [--name <name>]` | Once every piece and the program's start are in Rust and none is behind: the program as a cargo workspace of its own in `<dir>`, outside the project (the program's crate, `pieces/`, a README in plain words, the project's licence files, a `.ruharness-export` marker). Built there first and compared with the C program on the judge's three samples; nothing is written unless it agrees (exit 10 when not). A second export into the same folder replaces the first one's files. The ledger records where and under which name (`migration/export.json`): without `--to` or `--name` the next export uses them, and `state status` says where the program was written and whether a piece changed since. docs/SCHEMAS.md "`harness export`". |
| `build --to <dir>` | The all-C program (`c/<name>`) and the program as it stands (`as-it-stands/<name>`), built as `inputs check` builds them, with each Rust piece's static library in `as-it-stands/lib/` in the order to link them, written into a folder of yours outside the project, so you can run your project's own tests on both. Compiles and links only; runs nothing. A second run into the same folder replaces only what the first wrote (a `.ruharness-build` marker). docs/topics/own-tests.md. |
| `own-tests init\|run [--suite <name>]` | Your project's own test command, run by the tool up to three times: with the program all in C, then with a stand-in that only fails (to see that your tests notice what they are given), then with the program as it stands. Each run is made in a fresh copy of the project and shut in: no network, no terminal, nothing of your home folder readable but that copy and the program (macOS only). It says "passes" only when, in one call, the command ended with 0 with the C, ended by itself and not with 0 with the stand-in, and ended with 0 with the program as it stands; it does not read what your tests print. Asks no model and changes no verdict. docs/topics/own-tests.md. |
| `project map\|accept\|ask` | A whole C project's programs, files and held choices; `accept` writes a tool's `harness.toml`, trying the program to settle how it is run (`--run-with` to say it). docs/PROJECT-MAP-DESIGN.md. |
| `perf init\|save\|run\|show` | The C against the Rust on your workloads (CPU time, instructions, memory), information only, in `migration/perf/`. Guide Part 11; docs/PERF-DESIGN.md. |
| `detect` | Deterministic hazard detectors (macros, function pointers, unions/bitfields, setjmp/signals/threads, variadics, mutable globals, allocator ownership) into content-keyed findings; what the suite cannot see (pointer arithmetic, aliasing) stays a standing caveat. |
| `observe` | Model triage of findings per unit (confirm/dismiss/uncertain; nonce-delimited code, content hashes binding each verdict) into `triage.jsonl` and `observations.md`, ranked by a deterministic risk score. |
| `review <finding>` | A person's review: `--uphold-dismiss` or `--reinstate`. A dismissal keeps full risk weight until upheld. |
| `bench …` | The benchmark: `vendor`, `verify-corpus`, `init`, `status`, `score [--write]`, `boundary`, `check [--replay]` (the regression suite, exit 10 on a regression; `--replay` re-judges every recorded trajectory from its evidence, zero tokens; docs/REPLAY-DESIGN.md). targets/tractor/README.md. |
| `sync-runtime` | Regenerates the managed block of the target's `AGENTS.md`; `--check` for CI. |

| Flag | Meaning |
|---|---|
| `--adopt` | Trust a ledger made on another computer, once per checkout: deletes its build folders, writes a fresh token; its verdicts show "made elsewhere" until verified here (`harness verify --made-elsewhere` checks them all). |
| `--target DIR`, `--tool ID` | The project; on a mapped project, which accepted tool. With two or more tools and no `--tool`, the command refuses (exit 1) and names them: "… pick one with --tool (t-a, t-b)"; the cockpit opens on its Project view, a row to open each tool. |
| `--provider NAME` | `external` (file hand-off, the default), `replay`, `anthropic` (`ANTHROPIC_API_KEY`), or a profile from `$RUHARNESS_PROVIDERS`. A target's `harness.toml` can only name a profile; endpoints and keys live in your file. |
| `--model NAME` | The model sent to the provider; with `external`, who answers (recorded). |
| `--retry` | Records a new sample; finished attempts are never overwritten. |
| `--promote`, `--no-promote` | Replace a verified unit's Rust with a new green candidate; or record green without promoting (`[llm.migrate] promote_on_green = false` makes that the only path). |
| `--steer <NOTE> --from <ATTEMPT>` | A new attempt seeded from a finished one (its code, verdict and your note on every turn); a note starting with `-` is attached: `--steer='- keep the loop'`. Never counted as unassisted. |
| `--steer-worth-knowing` | Asks for a revision of what a passed check does not see and a revision can change: a steer attempt over the try the Rust in use came from, with a note the harness writes, naming the places. State kept per thread is always asked about. Memory never given back is asked about only for a piece whose own C calls C's allocator (`malloc`, `free`, …): its new Rust then takes and gives back memory through a module the harness writes (`src/cmem.rs`), and the judge runs the test program under a memory checker with that Rust linked. For any other piece the note tells the model to leave memory as it is, and a Rust that only keeps memory is refused. |
| `--requester=chat` | Labels the attempt as asked in a chat (hand-offs in `traces/chat/`, never scored); with `--answer=FILE --answer-key=KEY` (`-` reads stdin, framed by `--answer-bytes=N`) files the answer to pending request KEY and resumes, else `answer-refused`. |
| `--attempt ID` | With `--provider replay`: which recorded attempt to re-check. |
| `--allow-unsandboxed` | Where no sandbox exists (Linux): accept running untrusted code unconfined. |
| `--json` | Global: stdout becomes newline-delimited `ruharness-events` (docs/SCHEMAS.md "CLI hardening"); human logs stay on stderr. |

Exit codes as above; for `migrate`, `10` also means blocked, truncated or format. Machine consumers
read the ledger, not stdout. Writing commands hold a writer lock on the target's ledger
(`migration/.lock`, or `migration/tools/<id>/.lock` for a mapped tool; `project map`, `project
accept` and `sync-runtime` take the project lock `migration/map/.lock` first); a second writer fails
fast naming the holder. Ctrl-C ends a test program, or a run of your own tests, with what it started
(when that takes more than two seconds the command says so, and it waits a minute at most), kills
every other live sandboxed process group, and the harness dies by the signal. Target and model code builds and runs under `sandbox-exec` (no network,
no reads of your home folder, writes confined to the build folder, scrubbed environment, timeouts),
and the symbol-set check rejects a candidate exporting more than the unit's symbols or a pre-main
constructor. Since 2026-12-25 a program built from your project runs in a confinement that refuses
whatever its rules do not name; the compilers' confinement still allows what it does not refuse.
Since 2026-12-26, when a piece's test program ends, whatever it started is ended with it, before the
judge looks at what it left (not yet so for what a compiler starts); for that the judge builds a
small helper of its own, with a compiler that belongs to the system (Xcode or the Command Line
Tools). `docs/SCHEMAS.md` says what each may do ("The confinements of what the harness runs"), and
`docs/topics/judge.md` what that means for your program.

</details>

<details>
<summary><b>The cockpit (<code>harness-tui</code>)</b></summary>

```bash
harness-tui --target targets/zopfli
```

It opens on the start screen (one screen, the next thing, Space; `d` shows every step and `s` comes
back; `harness-tui --steps` opens on every step). There: files and units on the left, the selection
on the right, a chat pane; `Enter` opens a menu of what can be done now, and `i` a card saying what the selected row is (the line under the panes says it
in one sentence). On a ledger not yet adopted it first asks `Adopt this folder? Type y and Enter to
adopt it.`, and then offers to re-check every finished piece here in one action. Keys, menus and symbols: [docs/TUTORIAL.md](docs/TUTORIAL.md); the walk: guide Parts 4 and 9.
Flags (`harness-tui --help`): `--target DIR` (default `.`), `--tool ID`, `--harness PATH` (default
on PATH, else next to the cockpit), `--provider NAME` (repeatable, default `external`; the target
never chooses it), `--allow-unsandboxed`, `--layout split|stacked`, `--no-mouse`, `--theme
NAME` (`dark` or `light`, designed palettes, the default being the one that fits your terminal's
background, which the cockpit asks for (else `COLORFGBG`); `terminal` uses your terminal's own
colours, the earlier look and the default when the background is unknown; `mono` has none; also `RUHARNESS_THEME`; `NO_COLOR` picks `mono`; a settings file
`cockpit.toml` can keep the theme, change any colour and fix the Files pane's width with `files_width`: [docs/topics/cockpit-reference.md](docs/topics/cockpit-reference.md)), `--no-chat`,
`--chat-runtime PATH` (the `claude` to run), `--harness-mcp PATH` (default next to the cockpit,
else on PATH), `--chat-model NAME`. `cargo build` at the root skips it. Without installing,
build the three programs together and run the cockpit from the build folder:
`cargo build -p harness-cli -p harness-tui -p harness-mcp && target/debug/harness-tui --target
DIR` (built apart, a cockpit newer than its `harness-mcp` says so in the chat's connection dialog,
with the rebuild line to paste). Install the three programs (`harness`, `harness-tui`, `harness-mcp`) with the three
`cargo install --locked --path crates/…` lines of the testing guide's Step 0.19
([docs/TESTING-GUIDE.md](docs/TESTING-GUIDE.md), Part 0); reinstall the cockpit whenever you
reinstall harness-cli, as it uses the `harness` first on your PATH.

The chat's safety rule: the chat is your own Claude Code, reading the project through
`harness-mcp --cockpit`, with no tool that writes. Every act it wants waits until you review it in
the same armed dialog as any act; it is labelled `requester: chat`, never scored (docs/CHAT-PANE-DESIGN.md).

</details>

<details>
<summary><b>The ledger in chat (<code>harness-mcp</code>)</b></summary>

A stdio MCP server (the Model Context Protocol: how an agent runtime such as Claude Code calls
outside tools). It reads the ledger as data and poses labelled review acts (`harness_status`,
`harness_unit`, `harness_steer`, `harness_request`, `harness_answer`, `harness_retry`,
`harness_promote`), each a spawned `harness --json …` under the writer lock, sandbox and oracle. It
records steer attempts only, never a fresh translation, and refuses every pending blind hand-off.
Protocol and design: [docs/MCP-DESIGN.md](docs/MCP-DESIGN.md). Install it with the testing guide's Step 0.19
(`cargo install --locked --path crates/harness-mcp`), and adopt the target first (the `--adopt` step there, or the cockpit's question): it refuses a ledger made
elsewhere and never adopts. In the project's `.mcp.json`; on a mapped project, add the tool:

```json
{ "mcpServers": { "ruharness": { "command": "harness-mcp", "args": ["--target", "targets/zopfli"] } } }
```

```json
{ "mcpServers": { "ruharness": { "command": "harness-mcp", "args": ["--target", ".", "--tool", "t-lzg"] } } }
```

Flags (`harness-mcp --help`), all yours, none reachable from a tool argument: `--target DIR`,
`--tool ID`, `--target-root DIR` (repeatable; a call may name a target strictly inside one; never
`/` or `$HOME`), `--harness PATH`, `--provider NAME` (repeatable; default `external` only: no
credentials, no spend), `--allow-unsandboxed`; `--cockpit` is the cockpit's mode (reads, and acts
that only ask). **Never serve `targets/tractor/cases` to a chat agent:** the blind protocol answers
hand-offs there and the committed tree holds a pending one. Close the ledger to the runtime's own
file tools (best effort: a shell can still write any file), in `.claude/settings.json`:

```json
{ "permissions": { "deny": ["Edit(/targets/**/migration/**)", "Bash(harness *)", "Bash(cargo run -p harness-cli *)"] } }
```

</details>

<details>
<summary><b>Project status and benchmark</b></summary>

| Milestone | Scope | Status |
|---|---|---|
| **M0** end-to-end thread | One leaf unit migrated and differentially verified | ✅ |
| **M1** ledger + schemas | Fact model, plan, content-bound verdicts, multi-unit ordering, workspace, CI | ✅ |
| **M2** observer | Hazard detectors, risk scoring, model triage, human review loop, runtime view | ✅ |
| **M3** executor + provider #2 | `migrate` (translate → oracle → repair), sandboxed execution, two wire adapters live | ✅ |
| **M4** benchmark | TRACTOR B01 library suite (100 cases), driver generation with C-vs-C self-validation, held-out scoring, scores as regression suite | ✅ |
| **M5** extension proof | External detector plugin + `EXTENDING.md` | — |
| **M6+** Phase 2 spike | Second language frontend, golden-test oracle | — |

Since M4: the cockpit and its chat, harness-mcp, features, perf and the project map. zopfli is
vendored at a pinned commit (DECISIONS.md). Benchmark: DARPA TRACTOR public corpus v2, Battery-01
library cases, macOS arm64, `targets/tractor/scores.json`; per-case strict pass (every non-UB
held-out vector passes) over scorable cases.

| Split | Strict pass | Oracle-verified | Blind spots | Non-UB vectors |
|---|---|---|---|---|
| public (80 cases) | **70/77** (90.9%) | 70 | 0 | 908/950 |
| released-hidden (20 cases) | **16/17** (94.1%) | 16 | 0 | 86/87 |

A *blind spot* is a unit the oracle verified that still fails a held-out vector. M4 found three,
diagnosed in DECISIONS.md: an oracle hole (stderr not compared), fixed; the corpus's own undefined
behaviour, excused with disclosure (`unmarked-UB`); an FFI-boundary bug, closed 2026-09-24 when
`read_scalefactors_lib` was re-baselined. Public-vector scores (the vectors predate the models'
training cutoff), **not comparable** to the First TRACTOR Evaluation Report; see
targets/tractor/README.md.

</details>

<details>
<summary><b>Repository layout and working on the harness</b></summary>

```text
crates/harness-core/    fact model, schemas, plan, verdicts, observer, risk, planner, adoption
crates/harness-scan/    C frontend (tree-sitter): facts, mutation sites, driver lint
crates/harness-detect/  built-in hazard detectors (c-treesitter-v1)
crates/harness-llm/     provider profiles + adapters, triage, the trajectory engine
crates/harness-oracle/  c-abi-differential oracle: sandbox, gates, validate_driver, scorer
crates/harness-cli/     the `harness` binary
crates/harness-tui/     the cockpit: read model + events reader (a library) and front end
crates/harness-mcp/     the stdio MCP server (reuses harness-tui's library)
devtools/               scripts for testing RuHarness itself: cockpit driver, map spike, guide gates
devtools/screens/       the picture maker: draws docs/img/ (the pictures above) from the cockpit's real screen
docs/                   FIRST-HOUR.md (the one-hour start), topics/ (eight short pages),
                        SCHEMAS.md (normative ledger schemas), TESTING-GUIDE.md, TUTORIAL.md,
                        AGENT-BRIEFING.md; designs: TUI, CHAT-PANE, MCP, CLI-HARDENING, FEATURES,
                        FEATURES-PROBE-REDESIGN, PERF, PROJECT-MAP (+ -INVESTIGATION),
                        ORACLE-HARDENING, REPLAY, M4, COCKPIT-WRAPPER; NEXT-SESSION.md; reviews/; history/;
                        README.md (what every document is for, current or history)
providers.example.toml  example provider profiles (user-level; never read from a target)
targets/tractor/        TRACTOR B01 suite: suite.toml, corpus.lock, cases/, heldout/, scores.json,
                        handoff-tools/
targets/zopfli/         the example: harness.toml, AGENTS.md (generated), migration/ (the ledger)
DECISIONS.md            engineering log: spikes, decisions, milestone handoffs
```

Unit crates under `targets/` are not workspace members: the oracle builds them via
`--manifest-path`, so a broken unit never bricks the harness's own build. Stable Rust (pinned in
`rust-toolchain.toml`) and a C compiler with ASan/UBSan. CI (GitHub Actions, macOS + Ubuntu; the Ubuntu job has
been red since 2026-09-17, DECISIONS.md 2026-10-03):
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`
(including an end-to-end migrate-and-verify of u001 in a temp copy), `cargo deny`; `Cargo.lock` is
committed. Every dependency is justified in DECISIONS.md ([docs/AGENT-BRIEFING.md](docs/AGENT-BRIEFING.md)
§11): serde/serde_json, toml/toml_edit, blake3, thiserror, tree-sitter (+C and Rust grammars),
clap, anyhow, signal-hook, libc, ureq (provider HTTP); the cockpit adds ratatui (on crossterm),
similar, tree-sitter-highlight and unicode-width. Working on RuHarness: the briefing first, then
docs/NEXT-SESSION.md and DECISIONS.md's last entries.

</details>

## License

Harness crates: MIT OR Apache-2.0, whichever you choose: [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE). `targets/zopfli/` is Google's zopfli, Apache-2.0 (see its
`COPYING`); `katajainen_rs` is a derivative of it and stays Apache-2.0.
