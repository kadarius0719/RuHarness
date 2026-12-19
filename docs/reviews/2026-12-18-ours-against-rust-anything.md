# Ours against Rust Anything and Rustify (review of 2026-12-18)

Asked for by the owner: "are we recreating the wheel, or adding real value?" Written by a reader
who was not told what the main session thinks. Nothing of theirs was cloned, installed or run:
their source and documents were read on the web. Of ours, only `harness --help` was run. A *piece*
is one part of the C that moves at a time; the *judge* compares C and Rust; a *test program* is
the small C program that calls a piece with many inputs.

## 1. The verdict

We are not recreating Rust Anything: on a real C program the two tools barely meet. Rust Anything
is a wide, well-packaged checker for ports from twelve languages whose centre is JavaScript and
Python; for C its own code takes only functions that pass plain numbers, text and byte buffers,
and says of anything that passes a pointer to a structure that it stays in C. RuHarness does the
part they leave out: whole C files with pointers, callbacks, memory and files, moved one at a
time inside a program that stays linked and running, each judged by a test program that was
itself tested. That is real value, but for a narrow reader: a person with a C command-line
program or library of tens of files, on a Mac, who wants safe Rust and wants proof at every step.
The idea itself (a model writes, a tool compares with the original, piece by piece) is not ours
alone, they are far ahead on everything that makes a tool reach people, and ours has no known
users, no licence text and no proof beyond 33 files.

## 2. What each is for

**Rust Anything** (the engine, a command-line tool). For a team with a JavaScript, Python, Go,
Ruby or Java program where one part is slow, or a Node server or tool they want as one Rust
binary. It writes no Rust itself. It finds what is worth porting, makes the glue so old callers
can call Rust, records what the original does, replays that against the Rust, and decides "done"
with a list of checks it calls the gate. A coding agent (Claude Code, Codex) or a person writes
the Rust. You walk away with a Rust module switched on behind the old names, with an off switch,
or, for a whole app, a standalone Rust binary that matched every recorded case.

**Rustify** (their Mac app, created 2026-12-17, the day before it was read). For someone who
wants one window instead of a terminal. Pick a folder, type how the program is run, pick a coding
tool, press one button. In whole-app mode it is not piece by piece: the agent is told to "Port
the entire application", the result is built and replayed, and it gets two more tries. Python,
JavaScript, TypeScript, Go, Java and Ruby. C is not offered anywhere in it.

**RuHarness** (ours). For one person with a C program who wants it in safe Rust and does not
want to trust a model's word. C only, Mac only. It cuts the program into pieces along its files,
moves leaves first, keeps the program building as a mix of C and Rust, and judges with no model.
You walk away with a folder of Rust that builds with `cargo build` alone, and a note of what
was checked.

## 3. Them beside us

Only rows where code was read on both sides. "Theirs" means their C path unless said otherwise.

| | Rust Anything | RuHarness |
|---|---|---|
| Languages | 12; C is one | C |
| A piece of C | One `.c` file's public functions, if each passes only numbers, `const char *`, bytes with a length, one number written back, or a structure of numbers | One `.c` file, or files that call each other in a ring, with its whole interface |
| What is refused | A pointer to anything else ("ownership must be designed"), a function pointer, a variadic function, a function that prints, a returned pointer it allocates | A piece whose C starts programs, uses the network or the environment, loads code |
| How the C is exercised | Built as a shared library, called from Python, one process per call; inputs from built-in generators and lists of awkward values | A C test program a model writes; trusted only after it catches planted bugs in the C (24 by default, 60 % must be caught) |
| What is compared | Return values and bytes written back; not what the C prints | Everything the test program prints, then the whole program's output, exit code and files |
| C that misbehaves | A crash is recorded and the Rust may then do anything; other undefined behaviour is deleted from the cases by hand | The test program must run clean under the memory checkers on the C |
| The mixed program | Advice: link the Rust library instead of the C objects. The one-command switch does not take C | Every check builds the whole program with the Rust linked in and compares it with the all-C one |
| Keeping the model honest | The recording sits where the agent works; the gate then looks for recorded values hard-coded in the Rust and for Rust that reads the recording | The model is told the inputs are hidden; the Rust may not read files, the clock or the environment unless its C does |
| Fence around model-written code | A `--sandbox` flag on recording; the agent runs with your own permissions | Every build and run in the Mac's sandbox: no network, no home folder |
| Unsafe Rust | The port file forbids `unsafe`; a generated file holds it | The same: `logic.rs` safe, `ffi.rs` and two tool-written files hold it |
| Speed | Time per call, averaged; "faster" from 1.1x, "slower" under 0.9x; no instruction count for C | Whole-program runs, C and Rust in turn 15 times each, CPU time and instruction counts, a range, a budget |
| "Is it worth it?" before the work | Yes, from one profiled run; refuses C workloads | No |
| Whole-program cases | Any language as a black box: examples from the README, your file, up to 300 awkward variants, each run twice | Three samples, your named runs, up to 2,000 of the project's own files in every way it is run |
| The end | `app lift`: a pure Rust binary (their status page: proven on Node only) | `harness export`: a cargo workspace, built and compared before it is written |
| Getting it | `cargo install rust-anything`; also npm, Homebrew, others | Clone, then three builds from source; no licence file |
| Runs on | Linux, macOS, Windows (C needs Linux or macOS) | macOS |

## 4. Where they are better than us today

- **Getting it and the first five minutes.** One install line, then `doctor`, then `analyze .`,
  which needs no model, changes nothing, and tells you what to port first and what to leave.
  `selftest` then shows a cheating port being caught. Ours: a clone, minutes of compiling three
  programs, a trust question, and a cockpit on an example whose results came with the download.
  To watch our judge catch something takes the first-hour guide.
- **Anyone may use it, on anything.** MIT licence, three operating systems, twelve languages.
  Ours names a licence in `Cargo.toml` and ships no licence text, is Mac only and C only (our
  one trial of a second language ended, rightly, in "a second product, not now").
- **Documents.** A site with one short page per idea, a page called "What it can't catch", and a
  status page that separates "ported on real code" from "fixtures only" from "has not been run".
  We have no page like that last one: our truth is spread over a briefing, a kickoff and a log.
- **"Is it worth it?"** One command profiles one real run and says how much faster the whole run
  could get if a function took no time at all. Under the target (1.3 times) it says "Keep the
  original". We have no answer of any kind before the work starts. (Theirs does not run for C,
  and its question is speed; ours would be effort and risk. The habit is what to copy.)
- **Who writes the Rust.** Any agent that is a command: `claude -p …`, `codex exec …`, or your
  own program reading the task on standard input, three rounds by default. Ours moves a piece in
  the cockpit only through the Claude Code chat, and on the command line takes two commands per
  piece; the one command for a whole plan is not on main yet.
- **Checks we do not have.** Fresh inputs at the gate that the port has never met (50 new and
  50 changed per function; JavaScript and Python only). A search of the Rust for recorded
  answers typed in as constants. A recorded failing case for every place the original fails on
  purpose. No test deleted since the last pass. A size limit (three times the original).
  Accepted differences approved again whenever they change. And noise: they run the original
  twice and blank out what differs (times, ids); we skip such an input.
- **Putting a port into something that is running.** Run both and return the old answer
  ("shadow"), an off switch per piece, a front door that counts how many requests still fall
  back to the original. We have nothing here; for a C command-line tool it matters little.
- **Speed as a decision.** A port that measures slower is not switched on, and the cost of
  crossing between languages is shown apart from the work.
- **People and pace.** As read: 17,452 stars, 1,477 forks, at least 100 contributors (the list
  stops at 100; one of them wrote 1,064 of the changes), issue numbers past 2,680, three
  releases in six days, all 33 days after the repository was made; a paid tier and consulting
  behind it. Rustify: 113 stars, one day old. This shows attention and many hands. It does not
  show a shipped port, any use of the C path, or that a star is a user.

## 5. What we do that they do not, and whether a real person needs it

- **Pieces with real C interfaces.** Needed, and it is the whole difference. Real C passes
  pointers to structures everywhere. Their code refuses them, and their own trial on a real C
  library (base64) ported 0 of 7 functions and stayed a plan. Ours has moved cJSON and 18 of
  cmark's 19 pieces, which are full of such functions.
- **The program stays whole at every step.** Needed by anyone who cannot rewrite everything at
  once. Each check links the Rust into the real program and compares it with the all-C one, and
  the many-inputs check names the guilty piece. Their whole-app path for a one-command program
  has nothing between "all original" and "all Rust".
- **A test program that is itself tested.** Needed for C: no generator can invent a valid
  parser state from a type. It costs a model call and some tens of seconds per piece. Their
  planted-bug check exists only for JavaScript ports, and it plants bugs in the Rust.
- **Misbehaving C caught by memory checkers**, not by waiting for a crash. Needed in C.
- **The fence, always on.** Needed by anyone running model-written code at home; it is also
  why we are Mac only.
- **What a green check does not see**, said after the green: memory never given back, state per
  thread, with a module for C's allocator. It came from a real failure on cJSON. Needed.
- **Speed against the C with a range and a budget.** Half needed. A person porting for safety
  needs one line: "within 10 % of the C, or not". The machinery around it in the cockpit
  (accept, undo, earlier rows) is more than one developer should carry.
- **Not ours alone:** fingerprints that make a result go stale when the source changes, a tool
  server for agents, the unsafe-only-at-the-boundary rule: they have all three. **Not value
  today:** the risky-patterns chain, which nothing on the guided path reads (our review of
  2026-12-16), and the TRACTOR score (70 of 77 public cases): evidence, not a reason to choose.

## 6. The overlap on C

Could a person with a C program use theirs and arrive where ours arrives? **No. They would
arrive somewhere else.** What they can do with it today:

1. **Get a plan, free, in a minute.** `analyze .` reads the C, lists files, includes, risks,
   and marks hardware-facing code "keep in C". This works and is worth having.
2. **Port small pure functions one at a time.** A checksum, a number parser, a character test.
   They get a Rust library with the same names and a header, checked on recorded calls, and
   link it in by hand. Their two real C runs are of this kind: nine functions of the system
   C library behind a wrapper written for the run, and ten units of ffmpeg's libavutil.
3. **Treat the program as a black box.** Record runs of the built program, have an agent write
   the whole thing in Rust, replay. This can end in a Rust program that matches the recorded
   runs. It is one jump, not steps; when a replay fails nothing says which part is wrong; and
   their status page says this path is proven on Node programs and "tested on fixtures" for the
   rest.

What they cannot do: move `cJSON_Parse` or any function that returns memory or takes a node;
keep a half-moved program linked and tested; profile, ask "worth it", run the one-command loop
or the one-command switch on C (each refuses or skips C).

Against ours they would **gain** Linux, any coding agent, an install line, the twice-run noise
handling, a licence and a project with many hands. They would **miss** pieces beyond toy
signatures, the mixed program, a named guilty piece, memory checkers, the fence, and speed
measured against the C.

## 7. Wheels nearest to ours that are neither of these

- **c2rust** (4,870 stars, active): rules, no model; turns C into unsafe Rust that mirrors it.
  A different job: it translates everything and proves nothing. (Its repository page, and what
  I already knew.)
- **SACTOR** (a 2025 paper, abstract read): a model translates C function by function, links
  Rust and C together and tests through the C interface. Our core idea, published.
- **Rustine** (a 2025 paper, abstract read): whole C repositories up to 13,200 lines, 87 % of
  the projects' own test assertions passing, people finishing the rest.
- **EvoC2Rust, RustAssure, VERT, ENCRUST** (search summaries only), and the **DARPA TRACTOR**
  programme, whose public cases we already score against.

So the wheel exists in research several times over. What I did not find is a maintained tool an
ordinary person can point at their own C program and finish. Ours is nearer to that than the
papers, and further from it than its README sounds.

## 8. What it means

1. **Lean into the one thing that is ours: real C programs, proven larger.** Every row we win
   in the table hangs on it, and it is the row they leave empty. The next proof should be a
   program of a hundred files or more, and its result should go on one honest status page built
   like theirs: what was run, when, what was never run.
2. **Stop building breadth.** No second language, no desktop app, no more surface in the cockpit
   (the speed budget's dialogs, the chat's growing list of acts, risky patterns). One developer
   cannot match a hundred contributors on width, and width is not why anyone would pick ours.
3. **Borrow five cheap things.** (a) A writer that is any command reading the request on
   standard input, so a whole plan runs without the cockpit's chat. (b) A first five minutes
   with no model: one command that shows the judge passing a right Rust and catching a wrong
   one. (c) An honest answer before the work: how many pieces, which will be refused, which are
   too big for one reply, roughly what it costs, and "leave this in C" when that is the answer.
   (d) Inputs at the last check that no request ever showed. (e) Their twice-run noise handling
   in place of skipping an input.
4. **Build beside theirs, not on it.** Their C layer calls functions from Python and compares
   return values; our pieces cannot pass through it. Their base reached major version 6 in its
   first month, so it moves under whoever builds on it. Their recording runs original code
   unfenced unless asked. But meet them at the edges: accept the case files their recorder
   writes as our named runs, and say in our README where we begin: where theirs says a C
   function stays in C. And watch one thing: if pointer ownership lands in their C bridge, the
   overlap becomes real.
5. **Settle the two things that make the comparison academic.** The licence texts, asked for on
   2026-12-16, and Linux. Today anyone may install theirs and nobody but the owner may lawfully
   use ours.

## 9. What I could not check

- **Their code reached me through a reader.** The web tool hands each page to a small model
  that reports on at most 100,000 characters of it. Quotes of their source are that reader's,
  not bytes I saw. Read in part only (the first 100,000 characters): `profile.rs`, `harness.rs`,
  `gate.rs`, `app.rs`, `lift.rs`, Rustify's `main.rs`. Not read: `bridge.rs`, `recording.rs`,
  `process.rs` (their sandbox), `mcp.rs`, `analyze.rs`, `selftest.rs`, the paid skills.
- **Resting on their documents, not code:** every result number (Prettier, ESLint, json-server,
  ffmpeg, glibc, base64), "proven on Node only" for the whole-app path, the install channels,
  and the gate's checks as a list (the code confirmed names and limits only).
- **How their whole-app path treats a C unit that is refused** when wired into a front door. The
  parts read show no C case; I inferred "all or nothing for a one-command program". That
  "worth it" and the one-command loop stop on C is inferred too: both start with the profile
  step, and that step's code refuses C.
- **Adoption.** The counts are the repository's own on the day; whether stars are people who
  use it cannot be checked. I saw ten of the 21 open items.
- **Resting on our documents, not code:** cmark's 21,606 runs over 831 files and "all 19
  pieces" (README; the kickoff says 18 of 19 on the owner's project), the TRACTOR score, the
  list of programs proven, the scale figures, "refused before any question" for a piece that
  starts programs. Checked in code: the judge's checks and their order, the planted-bug
  defaults, the sandbox profile, the capabilities rule, how pieces are cut, the export, the
  instruction counter, the request's "hidden inputs" sentence.
- **Not traced:** whether a repair turn's evidence can leak the hidden inputs to the model.
  **Never started:** the cockpit; what it does is from its pages and our earlier review.
  **Left unread on purpose:** `docs/IDEAS.md`'s notes on these two tools, to stay independent.

## Sources

**Theirs**, github.com/erkamyaman/rust-anything, branch `main`, read 2026-12-18; files in `src/`.
- C pieces, taken and refused: `lang/c.rs` (module comment, `classify`, `classify_params`,
  `crosses_abi`, `exports`, `printing_helpers`); the site's `docs/languages/c` and
  `docs/real-world/six-languages` (glibc: 9 functions, 1,859 cases; base64: 0 of 7).
- How the C is run and compared: `harness_c.rs` (`build_original`, the Python driver, `diff`:
  crash cases count as passed); inputs: `harness.rs` (`STRINGS`, `trap_args`; first part).
- The Rust made for C and its linking: `codegen_c.rs` (`port_rs`, `lib_rs`, `header`,
  `shadow_flags`, `cargo_toml`), `shadow.rs` (`link_switch_advice`).
- What does not take C: `profile.rs` (`Lang::C => bail!`), `enable.rs` (`is_supported`),
  `fuzz.rs` (`unsupported`), `mutation.rs` (N-API only), `docs/STATUS.md`.
- The gate: `gate.rs` (`static_checks`, `MAX_GROWTH`, `HELD_OUT_CASES`, `LITERALS_FAIL`; first
  part); the site's `docs/concepts/gate` and `docs/concepts/limits`.
- Speed and worth: `bench.rs` (`per_call`), `harness.rs` (`verdict`, `speed_phrase`),
  `worth_it.rs` (`assess`, `DEFAULT_TARGET`), `profile.rs` (`ceiling`). Agents: `go.rs`
  (`go_with_repeat_stop`, `agent_command`).
- Whole apps: `app.rs` (module comment, `find_examples`, `settle`, `MAX_TRAPS`; first part),
  `front_door.rs`, `lift.rs` (first part), `whole_app.rs` (`plan`),
  `skills/rust-anything/whole-app.md`, the site's `docs/whole-apps/overview`.
- Also `README.md`, rustanything.ai/pro, and for adoption api.github.com
  `repos/erkamyaman/rust-anything` (with `/releases`, `/contributors`, `/issues`), `/rustify`.

**Rustify**, github.com/erkamyaman/rustify: `src/whole.rs` (`migrate`: the task text, three
attempts, `matched`), `src/assess.rs` (`language`, `request`), `src/main.rs` (pages, `pipeline`;
first part), `docs/rustify.md`, `README.md`, `CHANGELOG.md`.

**Ours**, this checkout; files in `crates/`.
- The judge: `harness-oracle/src/lib.rs` (`run_verify`), `capabilities.rs` (module comment).
  Test programs: `harness-oracle/src/validate.rs` (`validate_driver`),
  `harness-core/src/config.rs` (`DEFAULT_MAX_MUTANTS`, `DEFAULT_MIN_KILL_PERMILLE`).
- Pieces: `harness-core/src/planner.rs` (`compute_units`). Fence: `harness-oracle/src/sandbox.rs`.
  The end: `harness-oracle/src/export.rs`. Speed: `harness-core/src/perf/workloads.rs`
  (`DEFAULT_RUNS`), `harness-oracle/src/perf/perfrun.c` (`proc_pid_rusage`).
- The model: `harness-llm/src/migrate.rs` (the task text, "hidden inputs"). The chat
  requirement: `harness-tui/src/app.rs` (the `chat_connected` guards).
- Documents: `docs/AGENT-BRIEFING.md` section 0, `docs/NEXT-SESSION.md`, `README.md`,
  `docs/topics/` (judge, speed, models, drivers), `docs/reviews/2026-12-16-where-we-stand.md`,
  `docs/PHP-TRIAL-VERDICT.md`, `DECISIONS.md` (2026-12-13 to 2026-12-16), `harness --help`.

**Others**: api.github.com `repos/immunant/c2rust`; arxiv.org/abs/2503.12511 (SACTOR);
arxiv.org/abs/2511.20617 (Rustine); one web search for the rest.
