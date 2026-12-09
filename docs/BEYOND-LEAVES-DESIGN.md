# Beyond the leaves: a piece that calls other pieces moves (design, 2026-10-21)

*Status: current — designed from the spike of 2026-10-21 (DECISIONS 2026-10-21, "Beyond the
leaves"); built in passes A (the judge) and B (the cockpit and the docs). SCHEMAS.md governs the
record shapes once built.*

## 0. What it is, in plain words

Today a piece of a program moves to Rust only if its C calls nothing in the program's other
pieces: the judge tests each piece alone, and every build it makes links the piece's own C or
Rust and nothing else, so a piece that calls another cannot even link its test program. On liblzg
two of four pieces "stay C"; on a large program almost every piece would. This design lets a piece
that calls other pieces move, in dependency order, with the pieces it calls linked **as the
program stands** — their Rust once accepted, else their C — so the judge still tests one piece at
a time and the program accumulates Rust piece by piece.

The spike (DECISIONS 2026-10-21) proved it on liblzg with no new mechanism: u-encode, which calls
u-checksum, went green on every check once the callee's code was linked; two Rust pieces linked
into one program on macOS in either order; a program with both ran byte-identical to the C on
twenty-four runs; one combined crate over both unit crates also linked and ran. The walls were
all one assumption, in six places, plus one real guard that must become an allow-list.

## 1. The rule

A piece **P** may move when the plan knows every piece it calls (its `depends_on`, transitive;
the plan already refuses unknown ids and cycles, and the planner merges mutual callers into one
piece). Nothing else gates it. The order the cockpit recommends is the plan's execution order
(leaves first, `Plan::execution_order`), so the common path accumulates Rust bottom-up; a person
may move a caller first, and its verdict simply goes out of date when a callee's Rust is later
accepted (§4).

The piece holding `main` does not move in this version: its test program would have to replace
`main`, and a program whose `main` is Rust is the end state (PROJECT-MAP-DESIGN §8, problem 5),
designed separately. Its state word is `holds main — stays C in this version`.

**The dependency inputs** of P, computed in one place (`harness_oracle::deps::inputs(prep, unit)`):
for each piece D that P calls, transitively, in execution order, **as the program stands** — D's
promoted Rust staticlib when D's status is verified or merged and its crate builds, else D's C
files (D's `replaces`). Each input carries its digest (the staticlib's hash after its build; the
C files' content digests). The same function serves every build below, so no build can forget a
callee again.

## 2. Every build the judge makes links the dependency inputs

| build | today | now |
|---|---|---|
| driver validation: `-O2`, `-O0`, sanitizer, each mutant (`validate.rs:282-296`, `:525-546`) | driver + P's C | driver + P's C + dependency inputs; **only P's own C is mutated** |
| differential C side (`lib.rs:1083`) | driver + P's `replaces` | + dependency inputs |
| differential Rust side (`lib.rs:1085`) | driver + P's staticlib | + dependency inputs |
| sanitizer build (`lib.rs:1140`) | as the C side | as the C side |
| boundary plain driver (`boundary_run.rs:411`) | driver + P's C | + dependency inputs |
| whole program, mixed (`lib.rs:1460`, `features.rs build_whole_mixed`) | all C but P, + P's staticlib | all C but every **accepted** piece and P, + each one's staticlib — the program as it stands (what `perf` already builds) |

Two staticlibs from the harness's template link on macOS in either order (`panic = "abort"`
in both, so no runtime clash; the perf design's rules for no-std and LTO stand and are checked
there). On Linux the link wraps the staticlibs in `--start-group … --end-group` (unchecked here:
no Linux machine; said in SCHEMAS).

**A failed link is a red check, never a harness error.** Today an undefined symbol in the
differential link raises an error and leaves the attempt "in-progress" with no verdict. Now the
C side failing is `differential-driver` red with "the C side does not link: <first error line>"
(a harness-side cause, so the status line says "a build problem, not the Rust's"), and the Rust
side failing is `rust-build` red with the linker's first line — a model that forgot a callee sees
a red it can repair.

As built 2026-12-08 (found on cmark, where a piece's Rust lacked a variable other files use): the
whole program's mixed build follows the same rule — when the all-C program built and the mixed
one does not link, the verdict carries one red `whole-program` check naming what is missing and
the C files that use it (SCHEMAS "Oracle checks"), runs no samples, and the judgement goes on;
the all-C program not building stays an error.

## 3. What the Rust may call, and how it is told

- **The prompt** (`harness-llm`, the migrate task) gains a section **"Functions of other pieces
  you may call"** when P has dependencies: each callee function's C prototype (from the facts'
  symbols and the headers P includes), the rule that they are declared in `ffi.rs` inside one
  `extern "C" { … }` block exactly as prototyped, called only from `ffi.rs` or through a safe
  wrapper handed into `logic.rs` as a function value (the spike's shape), and never redefined.
  No other `extern` block is allowed.
- **The source rule check** (`emission.rs:514`, the deny scan): an `extern` block is refused
  unless every declaration in it names one of P's dependency symbols (the existing allow-list
  path, `deny_scan_with`, with the dependencies' exported symbols); any other foreign
  declaration stays refused with today's words. This is the one real guard the spike met, and
  it stays a guard.
- **The capabilities check** gains an import rule: an undefined symbol of the candidate's own
  members that is a function **defined in the program's C** (the facts know every one) must be
  in P's dependency symbols; otherwise the check fails with "calls <name>, which belongs to a
  piece it does not depend on". Imports of libc and std stay as today.
- **The symbol-set check** keeps ignoring imports (a candidate may not *define* a callee: that
  stays refused as an unexpected export). It also learns LLVM's promoted constants: a defined
  symbol matching `anon.<hex>.<n>.llvm.<n>` with private-external (hidden) visibility is
  compiler-made, not an export, and is not reported (the spike's side finding; any large piece
  can produce one).

**As built 2026-12-08: a piece's exported variables.** cmark showed that a piece's interface is
not only functions: `buffer.c` defines `unsigned char cmark_strbuf__initbuf[1]`, which a header
macro hands out to seven other files that compare a buffer's pointer with its address, and
`cmark.c` defines `cmark_mem DEFAULT_MEM_ALLOCATOR`, used by `blocks.c` and `node.c`. The model
was told to export the functions only, kept a private copy, every check of the piece went
green, and the program then did not link. Now the scan records such a variable (`kind =
"global"`), the plan gives the piece `variables` and `variable_interface` (the build names them
when the project map holds the piece's files), the Rust request's `[ABI CONTRACT]` lists their
declarations and prescribes one form — `#[no_mangle] pub static mut NAME: CType = INITIAL;` in
`src/ffi.rs` beside the exported functions, the address taken with `&raw const` / `&raw mut`,
never a private copy — and "same exports" expects the functions and the variables, naming a
missing one. The test program may use the variables as the program's own code does (the
driver-shape check allows a reference to one). A piece's dependencies are still its callees'
functions only: a variable of another piece is no dependency, and the import rule does not
look at it. Known limit: nothing checks that the Rust static has the C variable's size or
layout — a static too small would pass "same exports" and fail, if at all, only in a run.
SCHEMAS "Exported variables" is the contract.

**As built 2026-12-08, later: a check made before the plan listed the variable.** On cmark,
after Scan and Plan again, `u-buffer` still offered a green try made before it owned
`cmark_strbuf__initbuf`, and Accept, judging again, was red and rolled back. A verdict that
judged a Rust crate now records the variables "same exports" expected (`inputs.variables`,
absent when none, so no other verdict changes); `state status` reads a list that differs from
the plan's today as out of date (`exports`; never for driver validation, C against C, so a test
program stays valid). The cockpit reads each try's own verdict the same way: such a try is not
offered for Accept or "change with a note", is tagged `of an older plan`, and the piece goes
back to asking for its Rust; an accepted piece says the plan now lists a shared variable its
last check never looked at, with Re-check. Its card counts and names its shared variables.
`harness promote`, `bench` and the other users of the try binding are unchanged: promote judges
the try again anyway. SCHEMAS "Verdict and driver-validation additions" is the contract.

**Design 2026-12-09: what a piece needs that another piece defines.** The first real plan run
stopped at cmark's `u-node`: `node.c` reads `DEFAULT_MEM_ALLOCATOR`, which `cmark.c` defines.
The plan gave the piece no dependency (dependencies are calls), its test linked `node.c` alone,
the variable was missing, the model defined it in the test program, the shape check rightly
refused that, and the model answered that no test program can be written: eight minutes and
$5.42 for a wall the harness could have seen. rust-anything (read again that day, on the web
only) never meets this wall: it builds the whole original program without `main` into one
library and tests every function against it. We take the idea and keep it narrow, because
"a piece is out of date when something it links changed" must stay true and cheap:

- **The rule becomes: a piece's test links everything the piece needs.** Beside `depends_on`
  (the pieces it calls, which also orders the plan and merges call cycles), the plan gives a
  piece `needs`: the other pieces that define a symbol its compiled files need and that
  `depends_on` does not already bring — a variable it reads, a function it names without
  calling. The source is the project map's `needed_symbols` per compiled file (the linker's
  own truth: it sees through macros, which the scan's call refs cannot). Every build the
  judge makes for the piece links `depends_on` and `needs`, each followed through its own
  `depends_on` and `needs`; the piece itself and the piece that holds `main` are never added
  (what calls back into the piece under test is answered by the piece under test, as in the
  program). A cycle through a variable therefore merges nothing: `node.c`, `blocks.c` and
  `cmark.c` stay three pieces.
- **`uses_variables`** names the variables of other pieces a piece's files need (`u-node`:
  `DEFAULT_MEM_ALLOCATOR`; seven cmark pieces: `cmark_strbuf__initbuf`). The test-program
  request says the test is linked with them and must not define them. The Rust request gives
  their declarations and one form: `extern "C" { pub static mut NAME: CType; }` in
  `src/ffi.rs`, the address taken with `&raw const` / `&raw mut`, never a definition; the
  source rule allows exactly these names in a foreign block, and "same exports" already
  refuses a piece that defines one.
- **With no project map** (an older project) nothing is known, and nothing changes.
- **A check before any model call**, for this wall and any like it: before a test program is
  asked for, the judge links the piece as its test will be linked, with an empty `main`. If
  that does not link, no model is asked and the command says what is missing: `u-node cannot
  be tested yet: its C needs DEFAULT_MEM_ALLOCATOR, which nothing its test links defines`.
- **An answer "no test program can be written" is bound to what the test was linked with.**
  The piece reads `stays C (no test found)` only while its test links the same pieces as
  when the model answered (the try records their ids); an answer from before tries recorded
  them binds only while the test links nothing else. After a plan that changes what is
  linked, the piece is asked again.

Order of work: (1) the check before the model call; (2) `needs` and `uses_variables` in the
plan and the link; (3) the requests' words and the bound answer; (4) what the Rust may name.

**As built, (1) and (2) (2026-12-09).** Both are on main, and were tried on a copy of the
person's cmark project: after a new Plan `u-node` has `needs = ["u-cmark"]` and
`uses_variables = ["DEFAULT_MEM_ALLOCATOR"]`, its empty test program links (fifteen C files:
`cmark.c` brings `blocks.c`, `html.c` and what they call), and a test program is asked for.
The new Plan added lines to seven pieces and changed no other byte of the plan file.
- *The check* is `harness_oracle::test_link`, called by `harness gen-driver` right before
  the first question is put (never on a resume, a replay or a re-check of a finished try).
  It builds in `migration/build/<unit>/test-link/`. Its refusal ends the command with exit 1,
  writes no try and leaves nothing in the piece's folder: "`u-node` cannot be tested yet:
  its C needs `DEFAULT_MEM_ALLOCATOR`, which nothing its test links defines (its own files
  and the pieces it calls or needs)". When the linker names nothing, its first line is
  quoted instead. Two choices of the builder kept: a check that cannot run at all (a
  configuration the judge refuses too) says nothing and the flow goes on, so the judge
  reports it in its own words as before; and C that did not compile was not refused at
  first (it is since step (3), below).
- *The lists.* The planner's `keep_needed` (after `keep_built_variables`) fills them for a
  piece whose files are all in the map, from the names its files need (weak ones left out)
  that its own files do not define. `needs` holds every other piece that defines one and
  that `depends_on`, followed through, does not reach; `uses_variables` holds the names
  that are in another piece's `variables`, whether or not `depends_on` reaches that piece.
  Never the piece itself, never the piece that holds `main`.
- *Linked and callable are two sets now.* `deps::transitive` is what a build links
  (`depends_on` and `needs`, each followed through both); `deps::callees` and
  `deps::symbols` are what the Rust may call (`depends_on` alone, as before). The
  dependency fingerprint of a verdict covers what was linked, so a needed piece that
  changes makes the piece out of date. A plan with no `needs` gives every piece the
  fingerprint it had.
- *One thing changed for every plan:* the piece that holds `main` is never linked into
  another piece's build, even when `depends_on` reaches it. Such a build had two `main`s
  and could not link before.
- *The cockpit's words do not know `needs` yet:* a piece's card lists a needed piece among
  those it is "checked with" (true), has no sentence for a piece it only needs, and "a
  piece it calls changed" also covers a needed one. A words task, after the plan run's.

**As built, (3): the test-program side (2026-12-09).** On main.
- *The request* for a test program gains a section when the piece has `uses_variables`,
  in the first request and every repair: `[LINKED VARIABLES]`, one line per variable with
  the piece that defines it (`- DEFAULT_MEM_ALLOCATOR, which piece u-cmark defines`), then:
  the driver is linked with those pieces' original C, so each exists with its real value;
  do not define any of them in driver.c and do not name them there. A piece with no such
  variable gets the request it got before, byte for byte.
- *A try records what its test linked:* a test-program try's record has `linked`, the ids
  of `deps::transitive` (absent when empty). "Stays C (no test found)" needs the newest
  blocked try's `linked` to equal what the test links today. A record from before today
  reads as linked with nothing, so an old "no test program" answer for a piece that now
  links anything is void and the piece is asked again. `state status`, the cockpit and the
  chat's gates all read the one flag.
- *C that does not compile* is refused before any model is asked, like the failed link:
  "`u-x` cannot be tested yet: its C does not compile as its test builds it — <the
  compiler's first error line>".
- *Tried on a copy of the person's cmark project as it stood after their run:* `u-node`
  read "stays C — asked for its test program, the model answered that none can check it";
  after a new Plan (which added lines to seven pieces and changed nothing else, the four
  accepted pieces still green and fresh) it is a pending piece, its empty test program
  links, the request carries the section, and the try records twelve linked pieces.

**Design 2026-12-09, after reading the new plan of cmark: a piece's Rust may name what its C
names.** The new lists showed a second gap, beside the variable. `blocks.c`, `inlines.c` and
`latex.c` call the scanner's functions through macros of `scanners.h`
(`#define scan_scheme(c, n) _scan_at(&_scan_scheme, c, n)`); the scan reads the source and
does not expand macros, so the plan has no dependency there, and `u-scanners` now arrives
through `needs`. The test links. But the Rust of `u-blocks` must call `_scan_at` and pass
`_scan_html_block_start`, and "what the Rust may call" is the `depends_on` closure, which
does not hold them: its Rust would be refused for the very calls its C makes.
- **Rejected: turn such a need into a dependency.** It is the tidy answer (one list, the
  order follows it), but a dependency found this way can close a cycle, cycles merge, and a
  merge renames pieces: accepted work in a person's project would be orphaned by a re-plan.
  Nothing a re-plan learns from the map may rename a piece.
- **Rejected: let the Rust call anything its build links.** `u-node`'s build links most of
  the program for one variable; its Rust has no business calling `cmark_parser_new`.
- **Chosen: the plan names them.** Beside `uses_variables` a piece gets `uses_functions`:
  the functions of other pieces its files need (per the map) that the `depends_on` closure
  does not already make callable. What the Rust may name is then exactly: the functions of
  the pieces it calls (as before), its `uses_functions` as foreign functions, and its
  `uses_variables` as foreign statics. Never more than its own C names. The order does not
  change and nothing merges: a piece may be moved before or after a piece it only uses,
  since each is linked as it stands.
- The Rust request lists both, with the one form for each; the source rule and the
  capabilities check allow exactly those names; "same exports" already refuses a piece that
  defines one.
- **The test program stays strict.** It may name the piece's own functions and variables
  and nothing else of the program, so it never names a variable of another piece either
  (a header macro that expands to one, like `CMARK_BUF_INIT`, cannot be used there; four
  accepted cmark pieces show a test program can do without). The request says the variables
  exist in the link with their real values, and must be neither defined nor named.

**As built, (4): the Rust side (2026-12-09).** On main.
- *`uses_functions`* is filled by `keep_needed` for a piece whose files are all in the map:
  the names its files need (weak ones left out, minus its own) that a file of another piece
  defines as a function, never the piece that holds `main`, minus what is already callable
  (compared by link name). On cmark: `u-inlines-references` (10 names), `u-blocks` (12) and
  `u-latex` (2), all the scanner's.
- *One answer:* `harness_core::deps::nameable(plan, unit)` gives the functions (those of
  the pieces it calls, plus `uses_functions`) and the variables (`uses_variables`). The
  source rule, the import check and the request all read it.
- *The source rule* (`deny_scan_naming`): a foreign block of `src/ffi.rs` may declare a
  `static` or `static mut` whose name is in the variables, beside the functions it may
  name; any other foreign item is refused and the refusal lists what is allowed. A foreign
  block's items are now cut at `;` outside brackets, so `[u8; 1]` is one type (before, any
  array type in a foreign declaration was refused with a fragment).
- *The import check* looked at functions only; it now also refuses a reference to a
  variable another piece defines that is not in `uses_variables`: "uses the variable NAME,
  which belongs to another piece and is not one its C uses". A Rust that defines such a
  variable is refused by "same exports", as before.
- *The request* gains `[WHAT THIS PIECE'S C USES OF OTHER PIECES]` when either list is not
  empty: the functions with their C prototypes; the variables with the piece that defines
  each, the one form (`extern "C" { pub static mut NAME: CType; }` in `src/ffi.rs`, read or
  written only through `&raw const` / `&raw mut` inside `unsafe`), never a definition or a
  private copy. Without the lists the request is what it was.
- *Not checked, known:* the Rust type of a foreign static against the C variable. A wrong
  size or layout links; only the comparison run can show it.

## 4. Freshness: a changed callee makes the caller out of date

A verdict's inputs (`oracle-latest.json`, SCHEMAS "verdict inputs") gain `dependencies`: the
list of (piece id, kind `c` | `rust`, digest) the build linked. The driver-validation record gains
the same. `state status` and the cockpit compare them as they compare `unit_source`: a
mismatch is **`out of date (a piece it calls changed)`** (since 2026-12-09: "a piece it is
checked with changed", and on an accepted green piece the calm `✓ done · re-check due`, not the
attention colour: the person's second cmark run showed it on every piece just accepted), with Re-check
as the Next step. So accepting u-checksum's Rust makes u-encode's verdict out of date: the next
Re-check tests u-encode against u-checksum's Rust, which is what the program now runs.

## 5. The cockpit

- `stays C` is only for the piece holding `main` (`holds main — stays C in this version`) and
  for a piece whose callee is unknown to the plan (never, after `plan`); every other piece has the
  journey's stage words. The tool's counts and the journey line count every movable piece.
- The Next step on the tool's row recommends the first piece in execution order that can move;
  a piece's card says, when it calls others: "It calls u-checksum: its test program and its Rust
  are checked with u-checksum as the program stands — its Rust once accepted, else its C."
- The hint line and the `i` card of a piece whose verdict is out of date say which callee
  changed. The migrate refusal "calls …, so in this version it stays C" goes; the greyed reasons
  with it.
- The whole-program check and the features run the program **as it stands** (§2): the tool's
  card and the Project view's tool row say "the program runs with 2 of 4 pieces in Rust" from the
  same facts (the first half of the "program works" stage; the stage itself is its own design).

## 6. Docs

TUTORIAL "Why some units wait" becomes "The order pieces move in"; the judge topic says a
piece is tested with its callees as the program stands; the guide's Part 7 (today the u-encode
refusal) walks u-encode moving after u-checksum, its screens re-verified with cockpit.py and the
CLI; SCHEMAS: the verdict's and the driver record's `dependencies`, the import rule, the two red
details, the Linux link note; PROJECT-MAP-DESIGN §8 problems 2 and 3 marked "built: BEYOND-
LEAVES-DESIGN"; FIRST-HOUR unchanged (u-version is a leaf). docs/README.md gains this document.

## 7. Tests

A two-piece fixture (callee and caller, the caller's C calling the callee's function) through
the whole judge: the caller's test program validates with the callee's C linked; the caller's
Rust with an `extern` block for the callee goes green; the callee promoted, the caller's verdict
is out of date and goes green again against the callee's Rust; a mutant touches only the caller's
C; an `extern` block naming a non-dependency function is refused by the source rule; an import of
a program function outside the dependencies fails capabilities; a Rust side that forgets the
callee is `rust-build` red, not an error; the whole-program mixed build links every accepted
piece's staticlib; the `anon.…llvm.…` symbol is ignored; the cockpit's words, order and card; the
guide's Part 7 gate green. Then a live walk on liblzg, in the cockpit, moving u-checksum, u-encode
and u-version in order with hand answers, and `perf run` on the result.

## 8. Order of work

Pass A — the judge (harness-core, harness-oracle, harness-llm): §1's inputs function, §2, §3, §4,
the fixture and its tests, SCHEMAS. Pass B — the cockpit and the docs (§5, §6), after A. Then the
live walk. The combined crate (one staticlib per program, LTO: 381 KB against 1.42 MB in the
spike) and the piece holding `main` are the end-state design, later.
