# Understanding RuHarness

RuHarness moves a program written in C to Rust one piece at a time: a model writes the Rust, an automatic judge proves it behaves exactly like the C, and nothing replaces the C until you say yes. This page explains how and why, in plain words, for a careful reader who has never programmed.

By the end you will know what a program is made of and how it is built; what C and Rust are and why anyone moves a program from one to the other; how RuHarness splits the work into pieces, asks a model for each, and judges the answer; what that proof covers and what it does not; and how to read everything the cockpit and the commands show you.

This page is the companion of the [testing guide](TESTING-GUIDE.md). **The guide is where you type and see**: every command, what it prints, and what to do when it differs. **This page never asks you to run anything.** Each section explains one idea, in the order the guide meets it, and names the guide part it prepares: read the section, then do that part. You can also read the whole page first; it takes about an hour. The words are recapped in section 15, and section 16 is a reference to look things up in.

Which section to read before which part of the guide:

| Read these sections | Before this part of the guide | They come back in |
|---|---|---|
| 1 and 2 | Part 0 | Part 1 |
| 3 | Step 0.21, in Part 0 | Part 2 |
| 4 | Part 2 | Part 7 |
| 5 and 6 | Part 3 | Parts 4, 6 and 12 |
| 7, 8 and 9 | Part 4 | Parts 5, 6 and 9 |
| 10 | Part 8 | |
| 11 | Part 10 | |
| 12 | Part 11 | |
| 13 | Part 12 | |

Section 14 says how RuHarness itself is tested.

## 1. Programs, files and building

*Prepares the guide's [Part 0](TESTING-GUIDE.md#part-0--get-your-mac-ready) and [Part 1](TESTING-GUIDE.md#part-1--get-liblzg-and-turn-it-into-a-target).*

A **program** is a list of instructions a computer follows, written as text by a programmer: its **source code**. Nobody writes it as one long text. It is split into **functions**: named pieces of code that each do one job, such as "compute a checksum" or "compress this block", and that call each other. The functions live in many **files**: a few in a small program, thousands in a large one. In the C language a `.c` file holds functions, and a **header** (a `.h` file) lists functions and settings that several `.c` files share. One function, **`main()`**, is where the program starts when you run it; a program has exactly one.

A computer cannot run that text as it is. A **compiler** turns each `.c` file into **machine code**, the numbers a processor carries out. Then **linking** joins the pieces: every function one file asks for must be found in exactly one other file, and the result is one program you can run. Turning a whole project into a runnable program this way is called **building** it. A **library** is a collection of ready-made functions that programs use; liblzg, the guide's example, is a library that makes data smaller.

**C** and **Rust** are two programming languages: two ways of writing that text. C is about fifty years old and still runs a large share of the world's software. It trusts the programmer completely, so a C program can read or write memory it should not touch: past the end of a list, or through an address that points nowhere. These **memory mistakes** cause a large share of crashes and security holes. Rust is a newer language whose compiler refuses a whole family of them before the program ever runs.

That is why people move C programs to Rust. Rewriting a whole program at once is risky: it may do things nobody remembers, and a rewrite that differs in one corner breaks someone's work. What makes a gentler way possible is linking: compiled C and compiled Rust can be linked into one program, as long as the Rust offers the same function names, called the same way, as the C it replaces (the guide's Part 4 calls these calling rules the **C ABI**). The rest of the program cannot tell which language a function was written in.

## 2. The big idea: one unit at a time

*Prepares the guide's [Part 1](TESTING-GUIDE.md#part-1--get-liblzg-and-turn-it-into-a-target).*

RuHarness moves a program written in C to Rust one small piece at a time, and proves each piece behaves exactly like the original before it counts. You never have to read or trust the new code yourself: an automatic judge decides. Nothing replaces the C until you say yes. In the cockpit, a translation the judge passes waits for you, and until you accept it, the program keeps running the C; on the command line, typing `harness migrate` is your yes (section 8).

The program is split into **units**: one C file, or a small group of files that belong together. The rest of the program stays in C while one unit moves. The new Rust unit keeps the same function names as the C it replaces, so it drops straight into the program:

```text
before   [ lzg.c ]  [ checksum.c ]       [ encode.c ]    all C, linked into one program
after    [ lzg.c ]  [ checksum in Rust ] [ encode.c ]    same function names: the rest cannot tell
```

A unit is named `u-` plus its file's name: `u-checksum` is `checksum.c`. (The built-in example, zopfli, has one unit named by hand, `u001-katajainen`.) The C project being migrated is the **target**: a folder with a short file, `harness.toml`, that says which C files to translate and how to build them. In Part 1 you write one yourself; section 13 shows how the harness can write it for you.

## 3. The harness, the judge and the ledger

*Prepares the guide's [Part 0](TESTING-GUIDE.md#part-0--get-your-mac-ready), from Step 0.21, and [Part 2](TESTING-GUIDE.md#part-2--let-the-harness-read-the-c-and-make-a-plan).*

Three parts do the work:

- **The harness** is the tool that reads the C, works out a safe order for the units, asks an AI model to write the Rust, and keeps records. It never decides whether a translation is right. It includes no model of its own: it asks one, whichever you choose, and judges every answer the same way, so models are interchangeable.
- **The judge** (the harness's files and messages call it **the oracle**) decides. It runs the old C and the new Rust side by side on many of the same inputs and demands identical output, runs the whole program both ways, and checks the Rust does nothing it should not. Every check passes: **GREEN**. Anything else: **RED**. Section 7 names every check.
- **The ledger** is a folder of plain text files inside the target, `migration/`. Every scan, plan, attempt and verdict is written there, so the work can be picked up by anyone at any time. You save it with git like the rest of the project (a **commit** is one saved version; the guide's Part 0 explains git).

```text
targets/zopfli/              the target: the C project
├── harness.toml             which C files to translate, and how to build them
├── src/…                    the C itself: the harness never changes it
└── migration/               the ledger
    ├── facts.jsonl          what the scan found in the C (section 4)
    ├── plan.toml            the units, in the order they can move (section 4)
    ├── observer/            the risky patterns found, and the risk report observations.md
    ├── units/<unit>/        one folder per unit: its driver, its Rust, its attempts, its verdicts
    ├── features/            your features and the feature map (section 10)
    ├── perf/                your workloads and the speed results (section 12)
    ├── map/                 the project map (section 13)
    └── tools/<id>/          each accepted program, with its own ledger (section 13)
```

**Trust, and "made elsewhere".** The judge builds and runs the code a ledger holds: drivers, Rust, features and workloads. A ledger that came with a download or a copy was made on another computer, by someone you may not know. So the first time the harness meets one, it refuses: "this folder already holds migration results made elsewhere … to trust them here, add `--adopt` once". The cockpit asks the same question in words before it opens ("Adopt this folder? Type y and Enter to adopt it."), and afterwards offers to re-check every finished piece here in one action. Adopting records the folder as trusted on this computer, deletes the build folders that came with it, and marks each verdict that came with it "made elsewhere" (the unit shows `⚠` in the cockpit) until the judge runs it again here; `harness verify --made-elsewhere` runs it on every such piece in one command. It is asked once per copy: another copy of the same project is asked again. zopfli comes with one verified unit, so this is the first thing Part 0 meets.

## 4. From C to a plan

*Prepares the guide's [Part 2](TESTING-GUIDE.md#part-2--let-the-harness-read-the-c-and-make-a-plan), and [Part 7](TESTING-GUIDE.md#part-7--a-piece-that-calls-another-piece).*

A project goes through six steps, the same six the testing guide walks in its Parts 2 to 5: scan, plan, driver, migrate, verify, accept. Two of them ask an AI model to write something: the driver and the Rust. The others are ordinary code that gives the same answer every time, so the facts the AI works from, and the judge that checks it, cannot be talked into anything.

1. **Scan** reads every C file and writes down what it contains (the **facts**): each function, and which file uses which. The harness calls a named function a **symbol**: a **public** one can be called from other files, an **internal** one is private to its own file.
2. **Plan** splits the program into units and orders them so each unit moves after the units it depends on.
3. **Driver** (the command `harness gen-driver`) gets a test program for one unit, written by a model or a person, and tests it against the C before it may be used (section 5).
4. **Migrate** asks a model to write the Rust for one unit, has the judge check it, and gives the model up to three turns to repair what failed (section 8). Every attempt is kept.
5. **Verify** runs the judge on the unit and records the verdict. You can run it again at any time; if the code has changed since, the unit shows as out of date.
6. **Accept** makes a GREEN translation the unit's Rust. In the cockpit you choose; on the command line `harness migrate` does it by itself unless you add `--no-promote` (section 8).

Two more commands find the risky parts, so they are not missed:

- **Detect** flags C patterns that are known to be tricky to translate: **macros** (shorthands the compiler expands into code before compiling), **function pointers** (handing a function to another function, to be called back later), and data shared across the whole program. Each flag is a **hazard**.
- **Observe** asks a model to review each flag, keeping the real ones, and ranks the units by risk in `observations.md`. This model gives advice only: a flag it dismisses still counts until a person agrees (`harness review` records that person's word).

In the cockpit, scan, plan and detect are the project's menu items Scan the project, Make the plan (Refresh the plan once there is one) and Find risky patterns in the C; migrate is what the chat asks for; Accept is a menu item of a GREEN attempt.

**The order pieces move in.** A piece moves when the plan knows every piece it calls: first the **leaf units**, whose C calls nothing in the project's other `.c` files, then the pieces that call them, in the plan's order (the cockpit's `Next:` names the first one that can move). Every build the judge makes for a piece links the pieces it calls **as the program stands**: their Rust once you have accepted it, else their C. So a piece is tested with the code the program really runs, and its verdict records what it was tested with: when a piece it calls gets new Rust, its verdict is **out of date** until a re-check. One piece waits for the end: the one that holds the program's `main()`, where the program starts, moves last, when every other piece is in Rust; it has no test program (a test program has its own `main()`), so its Rust is checked as the whole program. Part 7 moves liblzg's `u-encode` after `u-checksum`, the piece it calls.

## 5. The driver: a test program for one unit

*Prepares the guide's [Part 3](TESTING-GUIDE.md#part-3--give-u-checksum-a-test-program-driver).*

The judge cannot guess how to call a unit, so each unit has a **driver**: a small C program that calls every function the unit offers, with fixed inputs, and prints every result. The judge links it once with the unit's C and once with the Rust, and compares what the two print.

A driver can be written by a person or by a model (`harness gen-driver`, which asks through the hand-off of section 6). Before it is used, it is tested against the original C: a driver that cannot tell broken C from the real thing is rejected, because it could not catch a broken translation either. What the harness receives is first a **candidate**: kept in the attempt's own folder, never used, until it passes. Then it becomes the unit's driver. The test has seven checks, named on screen as below and always in this order:

| Check | What it asks |
|---|---|
| `driver-build` | Does the driver compile, with strict warnings, and link against the unit's C? |
| `driver-shape` | Does it define only `main` and call only the unit and harmless standard C functions? Does its text pass the rule check (the **lint**)? |
| `symbols-called` | Does it call every public function of the unit? |
| `determinism` | Do three runs print exactly the same bytes? |
| `opt-levels` | Does it print the same with the compiler's speed-ups off (`-O0`) and on (`-O2`)? |
| `sanitizers` | Does it run clean under the **sanitizers**, special builds that stop a program the moment it misuses memory or does something undefined? |
| `mutation` | The harness plants small bugs in copies of the C (**mutants**). Does the driver print something different for enough of them (it must "kill" at least 60 %)? |

**Undefined behaviour** is something the C language does not define, such as reading through an address that points nowhere (a **null pointer**). A program that does it may do anything at all, so a test must never do it: that is what `sanitizers` and `opt-levels` catch. A driver that passes all seven is recorded in the plan, and the unit can be migrated.

## 6. The hand-off: how the harness asks a model

*Prepares the guide's [Part 3](TESTING-GUIDE.md#part-3--give-u-checksum-a-test-program-driver), and later [Part 4](TESTING-GUIDE.md#part-4--translate-u-checksum-to-rust), [Part 6](TESTING-GUIDE.md#part-6--the-second-unit-u-version), [Part 12](TESTING-GUIDE.md#part-12--liblzg-by-map-let-the-harness-find-the-program) and [Plan B](TESTING-GUIDE.md#plan-b-appendix-to-part-4--translate-on-the-command-line).*

The harness never talks to a model directly unless you set that up. By default it uses the **hand-off** (its provider name is `external`): it writes its question into a file and stops, and goes on when an answer file appears beside it.

```text
1. harness gen-driver u-checksum --model …     the harness writes its question
                                                 …/driver-traces/<key>.request.json
                                               and stops, naming the answer it waits for:
                                                 awaiting response: …/<key>.response.json
                                               (its last line starts "error:", exit code 1)
2. someone answers                             the cockpit's chat, Claude Code, or you, writes
                                               <key>.response.json beside the question
3. the same command again                      the harness reads the answer and goes on
```

Stopping with `error:` and exit code 1 is how a hand-off looks; the guide says so before every step where it happens. A migration asks several questions (one per turn, section 8), so it may stop several times: each run answers one question and stops at the next.

**The envelope.** An answer is not plain text. The harness expects the reply wrapped in a small envelope of JSON (a common way of writing data as text): `{"text": …, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"}`. The reply goes in `"text"`; the other three fields are bookkeeping a paid service would fill in (how much it read and wrote, and why it stopped), and for an answer written by hand they are `0`, `0` and `"end_turn"`. A bare answer is refused ("the response file must hold the envelope …"). The harness's own waiting message spells the envelope out, and the guide gives a box that writes it for you.

**The question's key.** Each question file is named by its **key**, eight characters such as `aaa26e46`, computed from the question itself. Asking the same question again gives the same key, which is how running the command again finds the answer. A different question (another unit, another turn) gets another key.

**Who answers.** `--model` names who answers, and the name is recorded with every attempt: `guide-written`, `my-claude-code`, or yourself. Left out, the answer is recorded as `claude-sonnet-5`'s, which would be untrue if someone else answered. Name it on the first run: the name is part of the question, so changing it later asks a new question with a new key.

**Providers.** The way the harness reaches a model is its **provider**:

| Provider | How it works | Good for |
|---|---|---|
| The chat (in the cockpit) | Your own Claude Code, signed in with your account, answers the hand-offs a migration asks. | Most people: nothing to set up beyond signing in to Claude Code. |
| Hand-off (`external`, the default) | The file hand-off above; an AI assistant or a person writes the answer file. | Any AI assistant, with no API key. |
| A local model | A model running on your own computer (for example through Ollama). | Free and private; small models usually fail, and the judge catches it. |
| A cloud model | A service such as Anthropic's or an OpenAI-compatible one, with your API key. | Unattended runs. |
| Replay | Re-checks a recorded attempt from its saved answers, calling no model at all. | Proving a past result still holds, at zero cost. |

An **API key** is a secret code that lets a program use an AI service and bills every use to a paid account. The guide never needs one. If you use one, it lives in your own settings file, never in the project, so a project you open cannot send it anywhere.

Whichever you use, the model only ever writes two files for a unit, the translated logic and the thin layer that connects it to the C (the **FFI wrapper**), and everything it writes is built and run inside a **sandbox** before the judge sees it: a locked-down space with no network, no access to your personal files, and a time limit. Work done in a chat or steered by a person is recorded as such, and the benchmark never counts it as the harness's own unassisted result.

## 7. The judge and its checks

*Prepares the guide's [Part 5](TESTING-GUIDE.md#part-5--check-it-yourself-and-read-every-check), and [Part 6](TESTING-GUIDE.md#part-6--the-second-unit-u-version).*

The judge runs a fixed list of checks, and the unit is GREEN only if every one passes. None of them relies on anyone's opinion: not yours, not the model's. Its central idea has two lanes:

```text
              ┌── driver + the unit's C ─────► output A ──┐
same inputs ──┤                                           ├──  A = B, byte for byte?  PASS or FAIL
              └── driver + the unit's Rust ──► output B ──┘

then the whole program, all C and with the Rust inside, on three sample files: same output?
then each of your features, the same way (section 10)
```

**Differential** is the word for this: the same input, two versions, outputs compared. Outputs include what a program prints normally (**stdout**) and its messages and errors (**stderr**). When they differ, the judge says where: "first diff at byte 23" means bytes 0 to 22 were the same. `harness verify` prints one line per check, in the order below; the cockpit's activity line and **Show the checks** say the same checks in words ("Checked: same outputs as C — passed").

| On screen | In the cockpit | What it asks |
|---|---|---|
| `symbol-set` | same exports | Does the compiled Rust offer (**export**) exactly the functions the C unit did, and nothing extra? So it cannot, for example, replace the system's printing function to fake its results. |
| `capabilities` | allowed calls only | Does the Rust use no more of the computer than the C did: no files, network, other programs or clocks unless the C used them too? |
| `driver-shape` | driver shape | Is the driver still only calling the unit and harmless standard functions? |
| `rust-build` | the Rust builds | Does the Rust compile? This line appears only when it does not, and then it is the only check. |
| `differential-driver` | same outputs as C | The two lanes above: does every output of the driver match byte for byte? |
| `whole-program:<sample>` | whole program | The whole real program, built all-C and C-with-the-Rust, run on a sample file: same exit code and output? One line per sample (`sample_text.txt`, `sample_rand.bin`, `sample_empty`); `[SKIP] … not run` when the target has not said how its program is run (section 13). |
| `sanitizers` | sanitizers | Does the C side of the driver run clean under the memory checkers? This proves the test itself never does anything illegal; it checks the C and the driver, not the Rust. |
| `boundary` | boundary calls | For some units only: called with memory sized exactly as the C needs, does the Rust avoid touching anything the C would not? |
| `feature:<feature>/<scenario>` | (the same name) | Each of your feature scenarios (section 10), run on the whole program both ways: same exit code, stdout, stderr and files left in its folder? They run after the other checks, and a target without features has none. |

zopfli's verify prints 16 `[PASS]` lines: eight check lines (three of them whole-program lines, one per sample) and eight feature scenarios, then `GREEN`. A GREEN verify ends with exit code 0, a RED one with 10 (section 16 lists them all). When a verified unit fails, the harness lowers its status back to `in-progress` (it is **demoted**).

**What the verdict remembers.** A **verdict** is the judge's recorded result for a unit: every check and its result, plus a **fingerprint** of exactly the code it tested (a code computed from the files' bytes, written `blake3:` and 64 characters; change one byte and it changes). If anything changes afterwards, the C, the driver or the Rust, the unit shows as needing a re-check instead of quietly staying GREEN.

**GREEN is only as good as the tests.** The judge proves the Rust matched the C on the inputs it tried, and nothing more. A weak driver, or a whole-program run that never calls the unit, passes whatever the Rust does. Part 6 shows exactly this: `u-version`'s whole-program runs never call its Rust, so only its driver tests it. That is why the driver is itself tested first (section 5), why your features add tests of their own (section 10), and why accepting stays a human decision.

## 8. A migration, its turns, and your decision

*Prepares the guide's [Part 4](TESTING-GUIDE.md#part-4--translate-u-checksum-to-rust), and [Part 6](TESTING-GUIDE.md#part-6--the-second-unit-u-version).*

An **attempt** is one try at translating a unit, named `a-` plus twelve characters. A unit can have many; every one is kept. Inside an attempt, a **turn** is one question to the model and its answer: one translation turn, then up to three **repair turns**, where the model is told which check failed and tries again. The model writes two files: `logic.rs`, the unit's work in **safe Rust** (Rust the compiler fully checks for memory mistakes), and `ffi.rs`, the FFI wrapper that lets the C call it.

What happens next depends on the verdict:

- **GREEN, not yet accepted.** The attempt waits. Look at the Rust beside the C and at the checks, then **Accept** it (the command line calls this **promote**): the harness copies it into place as the unit's official Rust and runs every check again there. Until you do, the program keeps its C.
- **RED after the repair turns.** Nothing changes in the program: the attempt is kept on record and you choose what to try next. **Modify with a note** starts a new attempt from this one with your written guidance ("keep the counts unsigned like the C"; the records call it a **steer**). **Retry** asks for the same translation again, as a new attempt. **Hand edit** lets you change the Rust yourself in an editor; the judge judges your edit like any other, and it is recorded as a human attempt (`harness override` does the same from the command line).

In the cockpit nothing is ever accepted automatically: not by the model, not by the chat, not by a GREEN verdict. `harness migrate` on the command line accepts a GREEN result by itself, because typing the command asked for it; add `--no-promote` to keep it waiting for `harness promote`, as the guide does. The model's output quality varies: the same request can come back GREEN one time and RED the next. A retry is normal, not a failure of the tool.

## 9. The cockpit and the chat

*Prepares the guide's [Part 4](TESTING-GUIDE.md#part-4--translate-u-checksum-to-rust), and [Part 9](TESTING-GUIDE.md#part-9--tour-the-cockpit-on-the-finished-project).*

The **cockpit** (the program `harness-tui`) is a full-screen view of the project inside Terminal. It does everything most people need from menus, shows the exact command behind every action on `c`, and runs the same `harness` commands underneath, so the cockpit and the command line read and write the same ledger and can be mixed.

It opens on a **start screen**: where the program is on its way to Rust, and the one thing to do next, which **Space** does. Press `d` for the view of every step, drawn below (`s` goes back); `harness-tui --steps` opens there directly.

```text
┌ Files ────────────────┐┌ View ───────────────────────────┐┌ Chat ─────────────────────────┐
│ Units, Features and   ││ What you selected, in detail:   ││ Ask for model work in plain   │
│ Speed, then the C     ││ a unit in words, its code       ││ words; it asks the cockpit,   │
│ files' folder; each   ││ folded below; a file's code;    ││ never runs anything itself    │
│ row has a state mark  ││ an attempt's turns; the         ││                               │
│ Enter: what you can   ││ project's next step             ││ Asks: Migrate u001-…          │
│ do with the selection ││                                 ││ [Review Enter] [Decline Esc]  │
│                       ││                                 ││ › your message                │
└───────────────────────┘└─────────────────────────────────┘└───────────────────────────────┘
 Activity line: what the running command is doing   [Cancel x] [Details c]
 Key bar: the keys that work right now — click one to press it
```

You work left to right: pick something in **Files**, read about it in the **View**, and ask the **Chat** for model work. Each area is a **pane**; the one your keys go to has the **focus** and a highlighted border (in the dark and light themes, the default on most terminals, each pane's title row is a band across it and the focused one's is coloured, so the drawing above is the plain frame of `--theme terminal`), and `Tab` moves it. A row with `▸` is folded and `▾` is open. The symbol beside each row is its state (section 16 lists them). Files lists `Pieces`, `Features` and `Speed` first (on screen a unit is a **piece** and an attempt a **try**), so all three are on screen even on a small window; the project's C files come last, in their folder, folded once the project has pieces (the folder's row sums up their marks, such as `⚠1 ✓0/13`, and `→` opens it). A piece is listed once, under `Pieces`. Its View says first, in words, what it is: its state and next step, its functions and how long each is, its files, its Rust, which features run it, its attempts. Its code comes last, under `▸ C source (Tab to the View, then Enter)`: `Tab` gives the View the keys (the heading then reads `▸ C source (Enter to open)`) and `Enter` opens it, the C beside its Rust once the unit has Rust, else the C alone. On a window narrower than 156 **columns** (the window's width, counted in letters) the chat shares the right side, and a `View │ Chat` tab on its border switches.

**Every action waits in a dialog.** Every View starts with a line of the eight steps a program goes through (`Map ✓ · Configure ✓ · Accept program ✓ · Scan ✓ · Plan ✓ · Test program ○ · Rust · Accept Rust`: where you are), then a **Next step** line: what to do now, in one sentence. A unit with no test program leads to it: **Make the test program — ask in chat** comes first in its menu, and Migrate waits until it is made. Select a row and press `Enter`: a short menu lists what you can do with it now, the Next step's item first and highlighted, with a `↳ recommended: …` line saying why (an item that cannot run is greyed; highlight it and the line under the panes says why), and **What is this?** last. The line under the panes always says what the selected row is, in one sentence, and `i` opens a card that says more: where it came from, why it is there (why the C file stays beside its Rust, why a try is a folder of its own), where its files are. Every item that changes something opens a dialog that says in at most three lines what happens and what it writes, and `c` shows the exact command (for a file you write, the editor's command); `i` there tells the rest. The question asked before the screen opens, whether to adopt a copied folder, has the same three lines (type `i` and `Enter` there for the rest). It starts on the safe button, must be scrolled to its end, and only after a moment whole on screen says "ready: → then Enter". Keys typed or pasted before that, and a held-down `Enter`, never confirm anything. Only one command runs at a time.

**The chat** is an AI assistant (your own Claude Code) that can look up the project's state (its units, verdicts, attempts and pending questions) and ask the cockpit to do model work for you, but never runs anything itself. The cockpit starts Claude Code when you send your first message, with the line "starting Claude Code (with its own sign-in)" (it names an API key, a token or a cloud service there instead when the Terminal you started the cockpit from sets one); it never uses a key of the cockpit's. Every model item of the cockpit goes through the chat: **Migrate — ask in chat** on a unit, and on the Project view **Ask for advice — ask in chat** and **Ask for a proposal — ask in chat** (section 13), each typing its request into the chat for you to send.

**If Claude Code is not ready.** Before the chat starts, the cockpit looks for Claude Code and runs `claude --version`; whether it is signed in shows when it starts. If something is wrong, a dialog says so in plain words, such as "Claude Code was not found", "Claude Code is not signed in" or "Claude Code stopped" ([the cockpit's reference](topics/cockpit-reference.md#the-chat) names the others), and gives the steps. For a missing sign-in: 1. Open a plain Terminal window (not the terminal inside the Claude app). 2. Type claude auth login and press Return; follow the sign-in it shows. 3. Type claude auth status and press Return: it should say loggedIn: true. 4. Come back here and choose Check again. Until then the chat's items are greyed with that reason, and the menu's **Check the chat's connection…** opens the dialog again.

| The chat can ask to… | Only you can… |
|---|---|
| Make a piece's test program | Find risky patterns in the C |
| Migrate a piece (a new translation) | Scan the project |
| Modify a try with a note | Make or refresh the plan |
| Retry a try | Re-check with the judge |
| Answer the model's questions during a migration (Continue) | Accept a try |
| Answer the project map's question (kept as advice) | Accept a program, and pick each held choice |

For anything in the right column the chat tells you which menu item to use. A request appears on a bold line above the input, "Asks: …", and ignores keys for its first second; `Enter` reviews it in the same dialog as your own actions, `Esc` declines it (while a run of the plan is on, or the re-check of all pieces checked elsewhere, `Esc` stops that instead: click `[Decline]`). Everything the chat asked for is recorded as "asked in chat".

**Letting it continue on its own.** A migration is a conversation with the model, and each turn is a hand-off. When you confirm a migration the chat asked for, the dialog says the chat will answer these turns itself; each answer then continues the run after a quiet second ("waits for a quiet moment; Esc holds it"). While a run of the plan is on, or the re-check of all pieces checked elsewhere, `Esc` stops that and the line ends without `Esc holds it`: click `[Hold]`. That permission ends as soon as you hold one, decline or cancel one, stop the chat or start a new one; after that every answer asks you first. It is never given when the cockpit runs without its sandbox, and it never accepts anything.

**What keeps you safe.** Nothing is accepted without you. The chat has no tool that writes a file or runs a command. Model-written code runs in the sandbox, and the dialog says so if the cockpit was started without it (`--allow-unsandboxed`). Every attempt, verdict and hand-off is on record in plain text. Quitting the cockpit stops the chat and any command it started.

**Claude Code in its own window.** A small connector, `harness-mcp`, lets a separate Claude Code session read the project's records, ask for attempts steered from earlier ones, and accept a GREEN attempt (with your permission in Claude Code); that stand-alone route never starts a fresh translation. Inside the cockpit, the chat can ask for a fresh Migrate. The README's harness-mcp section shows the `.mcp.json` that sets the connector up; the testing guide's Step 0.19 installs it.

## 10. Features: what a person notices

*Prepares the guide's [Part 8](TESTING-GUIDE.md#part-8--features-check-what-a-person-actually-sees).*

The judge compares each translated piece with the C one on its own. But what a person notices is the whole program: "compress this file to gzip", "show the help", "say the file is missing". Your **features** are those things, in your own words, and RuHarness checks them too.

A feature is made of one or more **scenarios**: one run of the whole program with fixed arguments and, if you like, an input: one of three sample files (a page of English text, some random bytes, or an empty file) or a small file of your project. The program runs in a folder of its own that holds only that input, and any further files the scenario asks for, so an argument is a **flag** (an option starting with `-`) or a word, never a path. You write them in the ledger's `features/features.toml`; the cockpit opens your editor on it and checks the file before saving it.

From then on, every Re-check (and every translation) runs each scenario on the C program and on the program with that piece's Rust swapped in, and compares what a person would see: the exit status and everything printed. These are the `feature:` lines of section 7. A scenario the C itself cannot run the same way twice is skipped and named: it never stops you from working.

**The feature map** records which functions each scenario actually runs. The harness makes it by running every scenario on a scratch copy of the C in which every function notes that it ran. The Features view then shows, for each feature, which units it runs, which of those are already in Rust, and whether its checks passed there; `◉ holds so far` means every check of its Rust against that feature has passed. A unit that none of your features runs is said plainly: its feature checks pass whatever its Rust does, so you may want a scenario that reaches it. A few functions cannot carry a note: they are left **unwatched**, never counted as "not run", and the cockpit shows why beside each. The feature map is a different thing from the project map of section 13, and it is always called the feature map. Each unit is still checked with only its own Rust swapped in. Commit `migration/features/` with your work.

## 11. Status, and picking up later

*Prepares the guide's [Part 10](TESTING-GUIDE.md#part-10--check-the-status-and-resume-later).*

`harness state status` is the "where am I?" command. It checks every record in the ledger against the files and prints one line per unit, such as `u-checksum [verified] plan=fresh verdict=green (fresh)`:

- `[verified]`, `[pending]`, `[in-progress]` is the unit's status in the plan.
- **Fresh** means a record still matches the files it was made from. **Out of date** is the opposite: something changed after the record was made, and the line says `out of date: …` with what changed, in words. `plan=fresh` means the C has not changed since planning; `verdict=green (fresh)` means the last verdict is GREEN and still matches today's C, driver and Rust.
- `made-elsewhere` marks a verdict that came with an adopted folder (section 3) until the judge runs it here.
- The `attempts` line lists every attempt, how it was answered and how it ended.

The cockpit shows the same: `!` on a file changed since the scan, `⚠` with its cause named in the View, and "out of date" on a result whose inputs changed. Because everything lives in the ledger, picking up another day means opening the same folder: the status line says what is next. Commit the ledger with git as you go, so your work is saved with the project. Only one command may change a project at a time; a second one is refused with the name of the one holding it ("Refused: another command is changing this project").

## 12. Speed

*Prepares the guide's [Part 11](TESTING-GUIDE.md#part-11--speed-is-the-rust-as-fast-as-the-c).*

The judge checks that the Rust does the same thing as the C. **Speed** (the command `harness perf`, so the screens say **perf**) tells you whether it does it as fast. It is never part of a verdict: a slower unit is still a correct one, and you decide whether the difference matters.

You describe a few **workloads**: runs of the whole program the way it is really used, each with your own options and, if you like, one input file of yours inside the project (a real file, at most 64 MiB, about 64 million bytes, committed with the project). perf runs each workload as the original C, then with each verified unit's Rust swapped in on its own, then with every verified unit together ("the program as it stands"). The C and the Rust take turns, many times each (15 by default), on the same computer, and perf says which was faster and by how much, or honestly that it cannot tell.

It measures **CPU time** (how long the processor worked, which varies a little from run to run, so perf repeats each run and says how sure it is) and **instructions** (how many basic steps the processor carried out, which varies much less). In the cockpit each measured row gives its own CPU time and memory first, as the C's row does, then its answer. The answers read like "about as fast (0.4 % less time)" (a difference under the 2 % line, too small to call), "slower 6.2 % (4.1–8.3 %)" (the best guess and the range it lies in; perf is at least 95 % sure of it), "can't tell: ±3.4 %" (the runs varied: measure again on a quiet computer) or "too short to time" (use a bigger input; more runs will not help). The cockpit's help lists every answer.

perf also compares what the program prints and how it ends: if the Rust prints or ends differently on one of your workloads, that row says "behaves differently". The judge's checks do not run your workloads, so this is something only perf can find. Numbers are of one computer at one time: commit `migration/perf/` with your work to keep a history, because measuring again replaces a row. Speed runs on macOS for now.

## 13. Mapping a whole C project

*Prepares the guide's [Part 12](TESTING-GUIDE.md#part-12--liblzg-by-map-let-the-harness-find-the-program).*

The example project comes with a `harness.toml` someone wrote by hand. A C project you download has none. RuHarness can make it for you, one program at a time, by mapping the project:

```text
the download: a box of .c files
│
├── lzg.c        holds main() ──► program t-lzg        needs checksum.c, encode.c, …   links
├── unlzg.c      holds main() ──► program t-unlzg      needs a decoder: which one?
└── benchmark.c  holds main() ──► program t-benchmark  needs a decoder: which one?
                                         │
                                         └── held choice d1 (LZG_Decode):
                                               d1.1  src/extra/lzgmini.c   a small decoder
                                               d1.2  src/lib/decode.c      the library's decoder
                                             you pick one; a model may advise, never choose

configuration    migration/map/config.toml: the project's name, what it is built with, its flags
accept t-lzg ──► migration/tools/t-lzg/harness.toml + its own ledger: t-lzg is now a tool
```

- A **program** is a `.c` file with its own `main()`, plus every file it needs: the files that define the functions it calls, and the files those call in turn. The map names it `t-` plus that file's name.
- A **shared file** is one that several programs need, such as a library's `checksum.c`. Each program you accept gets its own copy of the work on it.
- A **held choice** (a "duplicate set", named `d1`, `d2`, …) is a place where two files offer the same functions. A program can link only one. When the map cannot tell which is meant, it holds the choice, lists the files as `d1.1`, `d1.2`, …, and waits for you.
- A **configuration** is how the project is normally built: its name, what it is built with (`make`, `cmake`, …) and the compiler flags that matter: `-I` followed by a folder says where to look for headers, and `-D` sets a definition the C can test. You write it in `migration/map/config.toml` (or ask a model to propose one). Until you do, the map compiles under a guess with no flags, and nothing can be accepted: a guess may hide the very errors that matter.

**Advice, with its reason.** You can ask a model which file to keep in each held choice. Its answer is advice only, shown beside the choice and labelled as the model's, and it gives one of three reasons:

| Reason | Meaning |
|---|---|
| `platform` | The two files serve different platforms or builds. |
| `alternative-implementation` | They are interchangeable versions of the same thing. |
| `cannot-tell` | The facts do not tell. |

**Why "it links" does not prove the right file.** "Linked" means every function the program calls is defined exactly once. It does not mean the program is the one the project ships, that the file kept in a held choice is the right one (both a full and a small decoder link), or that your configuration matches the project's own build. That is why a held choice stays yours even when every option links.

**Tool and target.** When you accept a program it becomes a **tool**: an accepted program, which then plays the target's part. Its `harness.toml` (the acceptance itself: the program's files, the configuration, your picks and the map it came from) and its own ledger live in `migration/tools/<id>/`, exactly as the example keeps its own under `migration/`. From then on every command names it with `--tool t-lzg` where Parts 1–11 named the folder with `--target targets/lzg`. A command without `--target` works on the folder you are in, which is why Part 12 runs its commands from inside the project.

**The whole-program check.** `accept` also settles how the program is run, so verify can compare the whole program: it tries the program on the three sample files with no flags. When every run ends well, one prints something and they do not all print the same, it writes `args = []` under `[oracle.whole_program]` in the tool's `harness.toml` and says the check is on. Otherwise it leaves the check off (a commented example in the file), says why — the program's error, nothing printed, the same printed for each of the three different files (it may have printed its help), or a run that did not finish — and `verify` shows that check as `[SKIP] … not run` rather than as passed. You say how the program is run with `--run-with`, flags only, for example:

```bash
harness project accept t-lzg --run-with=-9
```

**When the project changes**, the map says which tools changed and how, and the tool's status starts with the same sentence. When only the tool's own C changed, it says to scan the tool; when what the tool needs or how it links changed, it says to accept it again. Accepting again rewrites the parts of the tool's `harness.toml` that the map decides (the files, the include folders, the configuration, the picks, the run name, the libraries it links with) and keeps the rest: its ledger, and what you added yourself, such as an `[oracle.whole_program]` section or a `model`. The closing line says what was kept.

**In the cockpit**, a project folder with no `harness.toml` opens on its **Project view**: the same full-screen cockpit, with one list on the left — the map's programs as rows, each with its state in words, such as `links`, `needs a decision` or `accepted`, under a heading (`Programs (3)`, with its counts by state when they fit the pane) — and on the right one line, the **Next step** (`Next: Accept t-benchmark — Enter on its row, it asks for the file`), then a card for the selected row: its file and what the map guesses it is (`src/tools/lzg.c · looks like a tool (it is not in a test, example or benchmark folder)`), each decision with its files numbered 1, 2, the file the model advises marked `← the model advises this one` with the model's why, and what `Enter` does when the Next step does not already say it. `?` opens the Project view's own help: its keys, its marks and what each state means. Before a map there is one row, `Map the project`: `Enter` on it opens a small menu with **Map the project** first (the chat's items under it), and `Enter` again opens its dialog; with `--no-chat` the menu is skipped and the dialog opens at once. `Enter` on a row opens its menu, the recommended act first: **Map the project**, **Say how the project is built…** (while the configuration is a guess it comes first: a small dialog where you type the settings your build passes to the compiler, or leave the line empty, and `Enter` maps the project under them; `e` on the empty line opens `migration/map/config.toml` in your editor instead, filled in with the map's example; once written, the item is **Edit the build configuration**), **Ask for a proposal — ask in chat** (while the configuration is a guess; **Ask for advice — ask in chat** about the decisions once your build configuration is written: each types the question into the chat, which answers through the harness and records its advice and why, shown on the card and in Accept), and **Accept this program**, which while the configuration is a guess is greyed with "Accept waits until you say how the project is built …". Map and Accept are the cockpit's usual dialog: it says how long it takes and what it writes (`c` shows the exact command), and runs only on `y`; its output is in the details (`c`). A decision is picked in a small menu before the dialog (`Keep which file for the functions both define?`, the files numbered, the highlight on the advised one), and the dialog says the choice in words (`Keeps src/lib/decode.c for the functions both files define`). An accepted program's row is its tool's row: `Enter` on it leads with **Open tool t-lzg**; right after an Accept it is selected and is the Next step. What each state word means is in the help (`?`, "What the states mean"). The tool's screen keeps a first row, `◂ Back to the project view`. In an open tool, project files outside it are shown greyed with `⊖`.

**Two maps, two questions.** RuHarness has two maps, and they answer different questions:

```text
the feature map  (Part 8)                        the project map  (Part 12)
migration/features/map.json                      migration/map/project-map.json
which functions each use of the program runs     which files make up each program
made by running the program and noting calls     made by compiling the files and linking them
"compress" runs u-checksum, u-encode, u-lzg      t-lzg needs lzg.c, checksum.c, encode.c, …
```

## 14. How we know it works

RuHarness is measured against a public set of C programs built for exactly this problem: DARPA's TRACTOR test corpus, 100 small C libraries. The harness migrates each one on its own, and the results are then scored on test inputs it never saw during the migration: **held-back tests**, kept aside on purpose, so passing them cannot be a fluke of the judge's own tests.

| Case set | Passed every held-back test | Share |
|---|---|---|
| Public cases | 70 of 77 scorable | 90.9% |
| Released hidden cases | 16 of 17 scorable | 94.1% |

A **blind spot** is a unit the judge passed that still failed a held-back test: exactly what the benchmark exists to find. The first full run found three. One was a real gap in the judge (it did not compare error messages), now fixed. One was undefined behaviour in the test corpus's own C, now excused and disclosed. One was a problem at the edge between the Rust and the C; it led to the `boundary` check, and since 2026-09-24 that unit passes too, so there are no blind spots today.

The benchmark also works as a safety net for changes to RuHarness itself: `harness bench check` re-runs every migration's judgement and score and fails if anything got worse. These scores come from the corpus's public inputs and a different platform, so they are **not comparable** to DARPA's official TRACTOR evaluation.

## 15. Words

Each word in a sentence, with the section that explains it.

| Word | In short | Section |
|---|---|---|
| Accept (promote) | Make a GREEN attempt the unit's official Rust; always yours in the cockpit | 8 |
| Adopt, made elsewhere | Trust a ledger made on another computer, once; its verdicts are marked until judged here | 3 |
| API key | A secret code that bills a paid AI service; never needed by the guide | 6 |
| Attempt | One try at translating a unit, `a-` plus twelve characters; every one is kept | 8 |
| Build, compile, link | Turn source code into a program: compile each file to machine code, then link them | 1 |
| C, Rust | Two programming languages; Rust rules out a family of memory mistakes | 1 |
| C ABI, FFI wrapper | The calling rules C and Rust share; the small Rust file that lets C call the Rust | 1, 6 |
| Candidate | Something the harness received but has not accepted; kept apart until it passes | 5 |
| Check | One test of the judge or of a driver; `PASS` or `FAIL` | 5, 7 |
| Cockpit, pane, focus | `harness-tui`, its areas, and the area your keys go to | 9 |
| Configuration | How a project is built: name, build tool, compiler flags | 13 |
| Driver, mutant | A small C program that calls a unit's functions and prints every result; a copy of the C with a planted bug | 5 |
| Envelope | The JSON wrapper around a hand-off answer | 6 |
| Feature, scenario | What a person does with the program; one run of it | 10 |
| Feature map, project map | Which functions each feature runs; which files make up each program | 10, 13 |
| Fresh, stale, out of date | A record still matches its files; something changed since | 11 |
| Function, file, `main()` | A named piece of code; where it lives; where a program starts | 1 |
| GREEN, RED | Every check passed; at least one failed | 3, 7 |
| Hand-off | A question written to a file, answered by writing a file beside it | 6 |
| Hazard | A C pattern that is risky to translate, flagged for care | 4 |
| Held choice | Two files offering the same functions; you pick one | 13 |
| Judge (oracle) | The part that runs C and Rust side by side and decides GREEN or RED | 3, 7 |
| Key | The eight-character name of a question, computed from it | 6 |
| Ledger | The target's `migration/` folder of plain-text records | 3 |
| Model, provider | The AI that writes; the way the harness reaches it | 3, 6 |
| perf, workload | The speed check; one real run of the whole program | 12 |
| Plan, facts, symbol | The units in a safe order; what the scan records; a named function | 4 |
| Sandbox | A locked-down space where model-written code is built and run | 6 |
| Target, tool | The C project being migrated; an accepted program, which then plays the target's part | 2, 13 |
| Turn, repair turn | One question to the model and its answer; a turn after a failed check | 8 |
| Undefined behaviour, sanitizer | Something C does not define, which a test must never do; a build that stops at it | 5 |
| Unit, leaf unit | One piece of the program that moves to Rust as a whole; one whose C calls no other unit, which moves first | 2, 4 |
| Verdict, fingerprint | The judge's recorded result: every check, plus a code computed from the exact files it tested | 7 |

## 16. Appendix: reference

**The commands** that `harness --help` lists, in its order: the order of a migration, then the rest. Every one takes `--target <folder>` (the target; it defaults to the folder you are in; `bench` takes `--suite <folder>` instead), and on a mapped project `--tool <id>` (the tool to open; `project map` takes none, it reads the whole project). `--adopt` trusts a ledger made elsewhere, once (section 3); `--json` prints machine-readable events.

| Command | What it does |
|---|---|
| `harness doctor` | Checks that this computer has what a migration needs, and says what is missing and, in most cases, what to do about it. |
| `harness project map / accept / ask` | Maps a whole C project; accepts a program as a tool; asks a model for advice. |
| `harness scan` · `plan` | Reads the C files and records what is in them; groups them into units in a safe order. |
| `harness run` | The whole plan from one command: for every unit that can move, its driver, then its Rust, one unit after another; at the end, the check on real inputs and the written-out program (when exactly, and when not: [the models page](topics/models.md#without-claude-code)). It writes no program while a check of the whole program speaks against it; when such a check stops the write, the lines it prints say which. `--list` shows what it would do and runs nothing. |
| `harness gen-driver <unit>` | Asks a model for the unit's driver and tests it against the C before it may be used. |
| `harness migrate <unit>` | Asks a model for the Rust, runs the judge, gives up to three repair turns, records the attempt; a GREEN one is accepted unless you add `--no-promote`. |
| `harness promote <unit> <attempt>` | Accepts a GREEN attempt: it becomes the unit's Rust. |
| `harness verify <unit>` | Runs the judge on the unit's current Rust and records the verdict. `--made-elsewhere` instead of a unit: every piece whose verdict came with an adopted copy, one after another. |
| `harness inputs check` | Runs the all-C program and the program with your Rust on many real inputs, and compares what the two print. |
| `harness export` | Writes the finished Rust program into a folder of its own, which builds with `cargo build` and no C compiler. |
| `harness build --to <folder>` | Builds both programs, the all-C one and the one with your Rust in it, for tests of your own. |
| `harness state status` | Checks every record against the files: what is fresh, what is stale. |
| `harness features init / save / map` | Starts or saves your features file; makes the feature map. |
| `harness perf init / save / run / show` | Starts or saves your workloads file; measures speed; shows the results. `perf budget` and `perf accept` set how much slower than the C the Rust may be, and accept one unit as it is. |
| `harness override <unit> <folder>` | Records your own edit of the Rust as a human attempt, judged like any other; never accepted by itself. |
| `harness drop-try <unit>` | Sets aside an attempt that waits for an answer nobody will write. |
| `harness detect` · `observe` · `review` | Flags risky C patterns; asks a model to review each flag and writes the risk report; records a person's review of a flag. |
| `harness bench …` | The benchmark (section 14). |
| `harness sync-runtime` | Refreshes the summary an AI assistant reads first (the project's `AGENTS.md`). |

Common options of `migrate`: `--model <name>` names who answers; `--provider <name>` chooses the provider (the default is the hand-off); `--no-promote` keeps a GREEN attempt waiting for `promote`; `--retry` records a new attempt when one is already finished; `--steer "<note>" --from <attempt>` starts a new attempt from an earlier one, guided by your note. `--allow-unsandboxed` runs model-written code with no sandbox; use it only on a computer that has none, and only if you accept that.

**Exit codes.** Every command ends with a number that says how it went:

| Code | Meaning |
|---|---|
| `0` | success, or GREEN |
| `1` | the harness refused or stopped with an error; the message says why. It also means "waiting for an answer" at a hand-off (section 6). |
| `2` | the command was typed wrong |
| `10` | the result is not a yes, and the lines the command printed say what. For example the judge said RED, the check on real inputs found a difference, a piece was not moved, or `harness run` wrote no program because a check speaks against it |
| `130` | stopped with Ctrl-C; the harness stopped everything it had started |

**The cockpit's keys.** The help's first page (`?`) shows the seven you need to start — `↑ ↓` choose a row, `Enter` what you can do with it, `Tab` the next pane, `Esc` close or step back, `i` what the selected row is, `?` the help, `q` quit — and the three marks you meet first (`◇` no test program yet, `✓` done, `⚠` needs attention); `↓` then lists them all:

| Key | What it does |
|---|---|
| `↑ ↓` | move in the focused pane (tree: a row; View and details: scroll) |
| `← →` | tree: fold / open, or to the parent / into the View (a unit's code opens on the way); View: open a unit's folded code, scroll sideways, `←` at the edge back to Files |
| `Enter` | tree: the action menu · View: open a unit's folded code, else the menu · menu: choose · dialog: the focused button |
| `Esc` | close a menu, dialog or overlay; with none open, View: back to Files; Files: back along your jumps; but while a run of the plan is on, or the re-check of all pieces checked elsewhere, stop that (pressed again, it changes nothing until that has stopped) |
| `Backspace` | back along your jumps |
| `Tab` | the other pane (below 80 columns: Files ⇄ View) |
| `PgUp PgDn Home End` | page, or go to the ends |
| `i` | what the selected row is, on a card (in a dialog: what the act does); also **What is this?** in every menu |
| `c` | the activity details: the command, every event, its exit |
| `g` | re-read the project |
| `t` | try again, after a refusal |
| `q` | quit (a dialog while a command runs) |
| `m` (in Help) | the mouse on or off |
| `a m e E r R x d v` | shortcuts for the selection's menu items (Accept, Modify, Hand edit, kept hand edit, Retry, Resume, Cancel, Compare, Show the checks) |
| `j k  ]f [f  J K` | also: move, next/previous pair, next/previous unit |

In the chat, letters are text. `Enter` sends (or, on an empty input, reviews a waiting request); `Ctrl-J`, `\` then `Enter`, or `Alt-Enter` is a new line; `Esc` declines a request, holds a waiting Continue, or stops the reply (while a run of the plan is on, or the re-check of all pieces checked elsewhere, `Esc` stops that instead); `Ctrl-C` stops, clears the draft, or quits (asked); `Ctrl-X` cancels the running command; `Ctrl-N` starts a new chat (asked); `↑↓ PgUp PgDn` scroll; `F1` is the help. With the mouse, a click selects, a double click is `Enter`, the wheel scrolls, and a click on a key in the bottom bar presses it; if clicks print odd characters, start with `--no-mouse`.

**The cockpit's colours.** Plain text, bold headings, one colour for the `Next:` label and the recommended menu item, and three for states (good `✓`, failing `✗`, needs attention `⚠`), each beside its mark or word. By default it asks your terminal for its background colour and uses the theme designed for it, `dark` or `light` (checked for contrast); a terminal that does not answer gets `COLORFGBG`'s background, else its own colours (`--theme terminal`, the earlier look). `?` names the theme and why. In `dark` and `light` each pane's title row is a band across the pane, the focused one in the section colour, with a blank column between the panes. To choose, start the cockpit with `--theme dark`, `--theme light`, `--theme terminal` or `--theme mono` (no colour; bold, underline and reverse carry everything). `RUHARNESS_THEME=light` does the same; `NO_COLOR` picks mono. A settings file, `cockpit.toml`, keeps a theme and can change any single colour: its place and an example are in docs/topics/cockpit-reference.md.

**The states**, as the help screen lists them:

| Symbol | Meaning |
|---|---|
| `✗` | failing: the judge's last check failed |
| `⚠` | needs attention: a cause you can fix, named in the View |
| `✓` | done: its Rust is accepted and checked (steered / by hand when a note or an edit made it; the card says when the cockpit does not know which try made it) |
| `✓?` | Rust green — accept it: a try passed every check and waits for you |
| `◐` | Rust tried: tries exist, none green |
| `⚑` | waiting for your answer: a try stopped at a question for a model (the chat is answering: the chat answers it now, nothing to do; waits for the project: its question goes on once the project can be read again, nothing to do for the piece; the run is stopping: it waits while the plan run is stopping) |
| `…` | being accepted (or being re-checked, or busy): a harness command is writing its records right now — nothing is wrong, it takes a few seconds (being judged: the answer to its question is being judged — nothing to do) |
| `◈` | test program ready: its Rust is next |
| `◈` | ready — the last piece: the program's start, every other piece in Rust; its Rust is next, checked as the whole program (it has no test program) |
| `◇` | no test program (or out of date): make its test program first |
| `·` | moves last (the program's start): the piece with the program's `main()`, which moves when every other piece is in Rust; also a header |
| `·` | stays C (no test found): asked for its test program, the model answered that none can check it; nothing else is affected |
| `⊘` | blocked |
| `!` | changed since the scan |
| `+` | not scanned yet |
| `?` | missing: the scan recorded it, the tree no longer has it |
| `–` | nothing to move (no functions of its own) |
| `○` | not in the plan |
| `⊖` | not part of this tool: a project file the open tool does not list |
| `✓0/13` | on a folder: 0 of its 13 C files are in Rust (`⚠1`: one needs attention); the View's title says it in words |

Beside a try row (under its piece), `✓` is GREEN, `✗` is RED, and `◐` is a try that has not finished (it stopped at a hand-off). On screen the cockpit says **piece** for a unit and **try** for an attempt; the commands and files keep `unit` and `attempt`. Beside a feature, `◉` holds so far (it runs Rust now, and its migrated units pass), `◌` still all C, `✗` a unit's check of it failed, and `↻` needs a re-check; the help screen lists the rest.

**The menu items** (`Enter` on a row; the name shows what it applies to):

| Menu item | Where | What it does |
|---|---|---|
| Scan the project · Make the plan (afterwards Refresh the plan) · Find risky patterns in the C | The project | Scan, plan and detect, section 4. |
| Make the test program — ask in chat | A piece with no test program | Puts the request in the chat; the chat writes the test program, the judge checks it against the C. |
| Migrate — ask in chat · Ask a question — ask in chat | A piece, or anywhere | Puts a request in the chat, or moves you there to ask. |
| Re-check with the judge · Show the checks | A piece, or a try with a verdict | Runs the judge again; lists every check in words, passed or failed. |
| Accept a-… · Accept a-… in place of the Rust in use | A GREEN try | Makes it the piece's Rust (only you can); on a verified unit, swaps it in for the one in use (used with Speed). |
| Compare with the accepted try | A try | What differs from the Rust already accepted. |
| Modify with a note · Retry · Resume | A try | A new try with your note; the same again; continue a paused one. |
| Hand edit · Continue my kept hand edit | A piece | Edit the Rust yourself; the judge judges it. |
| Write your features file · Map the features | Features | Section 10. |
| Propose features — ask in chat · Propose a workload — ask in chat | Features, Speed | The chat writes a proposal that opens in your editor as a draft; nothing is saved until you save. |
| Fix the features file — ask in chat | A feature with a scenario that cannot run | The chat proposes the corrected file; you read it and save. |
| Write your workloads file · Measure speed · Measure this piece's speed · Compare the outputs | Speed, or a verified piece | Section 12. |
| Map the project · Ask for a proposal — ask in chat · Ask for advice — ask in chat · Accept this program · Open tool … | A row of the Project view (a project with no `harness.toml`) | Section 13. |
| Back to the project view | A tool's first row, on a mapped project | The project's programs and acts again. |
| Open piece … | The project, when its Next step names a piece | Goes to that piece. |
| Cancel the running command · Re-read the project | Anywhere | Stop it (asked first); load the ledger again. |

**When something looks wrong.** The cockpit says what went wrong in words, usually with what to do; `c` shows the exact command and everything it reported, which is what to share when you ask for help. The common cases:

| What you see | What it means |
|---|---|
| "… made elsewhere … add `--adopt` once" | A ledger from another computer: section 3. |
| a command ends `error: awaiting response: …` | A hand-off, not a failure: section 6. |
| "the response file must hold the envelope …" | The answer needs its envelope: section 6. |
| "Refused: another command is changing this project" | Wait for it, then press `t`. |
| `migrate` refuses: `u-… has no test program yet: make one first (harness gen-driver u-…, or Make the test program in the cockpit)` | The piece has no tested driver yet: run `harness gen-driver` for it first (section 5), or choose **Make the test program** in the cockpit. (Before 2026-10-20 the same refusal read ``unit `…` is stale: its generated driver's validation is `missing` ``.) |
| `verify` or `migrate` refuses: no sandbox | Not a Mac: see `--allow-unsandboxed` in the common options of `migrate`, above. |

For every other line, the guide's [Troubleshooting](TESTING-GUIDE.md#troubleshooting) lists the message, what it means and what to do.
