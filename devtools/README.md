# devtools — scripts for building and testing RuHarness itself

Not part of the harness and never run by it. Python 3, standard library only; run with `python3 -I`.

## gates.sh — the checks before a push

`devtools/gates.sh <tag> <crate>...` runs the format check, clippy, the build of the three
programs, each named crate's tests and the guide's check, and prints one line per step (the
whole output of each goes to `target/gates/`). Its header says how to run it and what a clean
run reads like. Until 2026-12-16 this script lived only in a session's scratch folder.

## clean-builder-builds.sh — delete builders' build folders, and nothing else

A builder (a subagent with its own copy of the project under `.claude/worktrees/agent-<id>`)
leaves a `target` folder of 4 to 27 GB; 45 of them held 235 GB on 2026-12-21. With no argument
the script lists what would go and deletes nothing; `--delete` deletes every builder's build
folder, `--delete agent-<id> …` only those named. It deletes only a folder that is, exactly,
`<main checkout>/.claude/worktrees/agent-<id>/target`, a real folder (not a link) in a checkout
of this repository, ignored by git, with no program running out of it; `rm` gets one exact path
at a time. Anything else is named with the reason and left. Its header lists the checks.

## cockpit-drive/ — drive the cockpit headless, like a person at a terminal

Used for the liblzg walkthrough of docs/TESTING-GUIDE.md (2026-10-07, Parts 4, 6 and 9 through the
real chat). `cockpit.py` runs `harness-tui` in a pseudo-terminal of a given size with a plain
environment (HOME PATH USER LOGNAME SHELL LANG TMPDIR, TERM=xterm-256color — as from a plain
Terminal window, so a Claude Code session's own variables never reach the chat), renders the screen
with a small VT interpreter into `<dir>/screen.txt`, and takes commands from the FIFO `<dir>/cmd`.
Each screen line is followed by `<<Y:…| G:…| R:…| A:…| S:…| N:…| L:…| T:…| I:…| D:…>>` marks:
the attention (amber), good (green) and bad (red) state colours, the accent (the Next step's label,
the recommended item), a section (pane titles, headings), a notice, a label, the status line (in
the dark and light themes muted text shares its colour and is tagged `T` too), reverse video (the
highlighted row, combined with its colour as `IS`, …) and a disabled item — in the `terminal`,
`dark` or `light` theme (the terminal theme leaves status and label untagged: they are the
terminal's own foreground; `mono` has no colour, so only `I:` shows).

The example's `targets/lzg` exists only after Part 1 of docs/TESTING-GUIDE.md has made it; use
any target folder you have.

    mkdir -p /tmp/s1
    cd <repo>; PATH="$PWD/target/debug:$PATH" python3 -I devtools/cockpit-drive/cockpit.py /tmp/s1 50 160 -- harness-tui --target targets/lzg   # in the background
    python3 -I devtools/cockpit-drive/k.py /tmp/s1 --until "Ready." --plain             # the first screen
    python3 -I devtools/cockpit-drive/k.py /tmp/s1 "key Down 11" --plain --cols 32:112  # a key, then the View's columns
    python3 -I devtools/cockpit-drive/k.py /tmp/s1 "key Enter" --until "Asks:" --timeout 240 --plain --cols 112:160
    echo quit > /tmp/s1/cmd                                                             # end the driver

`k.py` waits until every `--until TEXT` is on screen (or `--gone TEXT` is not), else until the screen
has been quiet for `--quiet` seconds, never past `--timeout`. Lessons: a dialog ignores keys for a
moment after it opens (by design) — wait for its own `ready: → then Enter` line before `→` and
`Enter`, or the Enter lands on Cancel; `--until "ready"` can match other text on screen; the
highlighted menu row is the `I:` mark (a greyed row can be highlighted: `ID:`).

## screens/ — the README's pictures

Draws `docs/img/*.svg` from the cockpit's real screen: scenes of key presses, a screen with every
cell's style, SVG stills and a CSS animation. Its own README says how to make them again.

## project-map/closure.py — link closures of a C project

The spike of docs/PROJECT-MAP-INVESTIGATION.md: compiles every `.c` alone (`cc -c`, include folders
= every folder holding a `.h`, `-D` flags only when given as arguments), reads `nm -g`, and prints
JSON: each `main`'s and fuzz target's closure, outside symbols, ambiguities, files in no closure,
duplicate definitions. Compiles only — runs nothing from the project — but with **no sandbox**: `cc`
reads whatever the account can; run it on downloads you trust enough to compile unconfined.

    python3 -I devtools/project-map/closure.py <project> <scratch dir> [-DNAME ...] > map.json

## guide/gates.py — the testing guide's structure check

Used for the 2026-10-09 rewrite of docs/TESTING-GUIDE.md and after every edit to it. Checks one
Markdown file: every code fence opens and closes; every box has a label above it ("**Run**",
"**Do**", "You should see", …); every `### Step N.M` has its Run/Do, "You should see", "What it
means" and "If you do not see that" parts; the guide has 13 `## Part` headings; every "Step N.M"
reference names a step that exists; every `(#anchor)` link names a heading. Prints
`ALL GATES PASS 0`, or what failed.

    python3 -I devtools/guide/gates.py docs/TESTING-GUIDE.md

## php-trial/ — the PHP trial (outside the product; stopped 2026-12-03)

The verdict is `docs/PHP-TRIAL-VERDICT.md`. Every check of the finished hashids class
runs with `devtools/php-trial/run.sh sh hashids/checks.sh`; the commands further down are
day one's.

Not Python: a Docker image (`php:8.3-cli` with FFI and bcmath, plus a Rust toolchain), a Rust
`cdylib` (standard library only, its own `[workspace]`, all `unsafe` in `src/ffi.rs`, logic
`#[forbid(unsafe_code)]`) and PHP scripts that time calls from PHP into Rust and check a Rust
hashids core against the PHP library. Nothing is installed on the Mac; the libraries and
PHPUnit live in `~/code/ruharness-test-downloads/php-trial/` (mounted at `/dl`). Results and
method: `php-trial/RESULTS.md`.

    devtools/php-trial/run.sh sh -c 'cd rust && cargo build --release --offline'
    devtools/php-trial/run.sh php php/bench_ffi.php          # part B; add -d opcache.enable_cli=1 -d opcache.jit=tracing -d opcache.jit_buffer_size=64M for the JIT
    devtools/php-trial/run.sh php php/bench_hashids.php      # parts C and D
    devtools/php-trial/run.sh php php/check_hashids.php      # Rust core = PHP hashids on random inputs
    devtools/php-trial/run.sh php /dl/tools/phpunit-12.phar --no-configuration --bootstrap /trial/php/autoload.php /dl/libs/hashids/tests
