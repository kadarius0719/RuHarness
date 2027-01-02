# The cockpit as a friendly wrapper — design

**Now (2026-10-18):** Built 2026-09-25 (Build A) and 2026-09-27 (Build B); governs the
cockpit's screen, menu and dialogs with docs/SCHEMAS.md and the cockpit's Help (which the code
keeps); the chat is docs/CHAT-PANE-DESIGN.md's, built 2026-09-28; later menu items (Map the
features, Edit the workloads, Measure speed, Map the project, Ask a model, Accept as a tool) are
in their own designs; kept current.

Design status: DESIGN, reviewed (2026-09-24). **Build A is built (2026-09-25)**; its code review is
in DECISIONS.md. **Build B (the mouse) is built (2026-09-27)**; its review and three fix passes
are §R6–§R8, which govern §7 where they differ. The chat pane (§10) is built since (2026-09-28).

This design implements docs/TUI-DESIGN.md §9, "Suggested order" 1: the user's direction,
recorded in DECISIONS.md "Direction change (user)". It went through two review rounds:
- **Adversarial design review.** Four lenses: usability, safety & provenance, engine reuse,
  scope. 46 findings; the verifiers confirmed 43, partly confirmed 3 and refuted none (§R).
- **Check of the revision.** 13 more findings, 3 of them high (§R2). A second, scoped check
  confirmed all 13 resolutions against the code and found one wording slip, fixed.

Every resolution is already in the text below.

Sources:
- the §15 spike (DECISIONS.md "Cockpit wrapper: §15 spike");
- docs/TUI-DESIGN.md §2–§6, the engine this builds on — every rule there holds unless this
  document says otherwise;
- docs/MCP-DESIGN.md §0/§4: what chat may record, and the read preflight;
- docs/SCHEMAS.md "The events stream".

## 0. What it is, and is not

The same cockpit, made for people who do not use vim-style keys. It has one navigator, one
display and one activity panel.

**The navigator** is a tree of the target's C files. Under each file are its functions. Under
each unit are its crate and its attempts. The user moves through it with the arrow keys; the
mouse comes in Build B.

**The display** is the View on the right. It shows whatever is selected.

**`Enter`** opens a short menu of what can be done with the selection in its current state. A
chosen action goes through four steps:
1. It is confirmed in words.
2. It runs behind the scenes as the same spawned `harness --json …` command as today.
3. It reports in plain language in the activity panel, which is always visible.
4. Its exact command is one keypress away.

**What stays** from TUI-DESIGN §2–§6:
- The ledger is the truth. The cockpit never writes it.
- Every write is a spawned `harness --json` command, and its argv is shown before it runs.
- Nothing runs without an armed confirmation. Typed-ahead, pasted and auto-repeated input
  never confirm.
- One command at a time.
- The ledger is re-read after the child is reaped, on `g`, and on the 2 s tick while a command
  runs or a hand-off is outstanding. There is no idle watcher.
- Cancel sends SIGINT to the child's process group.
- **A hand edit is never lost.**
- The cockpit's own signal path.
- The provenance labels keep their meaning.
- Every untrusted string passes the display filter.

**Two builds, each reviewed on its own:**
- **Build A** is the keyboard-complete navigator. It starts by fixing the bugs the review found
  in the cockpit as shipped.
- **Build B** is the mouse.

**Not in this milestone:**
- The chat pane. §10 reserved its screen space and nothing more; it was built later, in its
  own design (docs/CHAT-PANE-DESIGN.md).
- Any model-driven action the cockpit does not have today: a fresh migration, driver
  generation, triage.
- A findings view, an idle watcher, a find filter, and a guided "record an outside edit" flow.
- New CLI subcommands, changes to the CLI's contract, and new crates.

## 1. The screen

The mock below is 120 columns wide:

```
┌ Files ───────────────────────┐┌ lib.c · migrated (u-lib, pipeline) ──────────────────────────────────────────────────┐
│▾ read_scalefactors_lib  ✓1/1 ││ read_scalefactors   C  src/lib.c:17  ⇄  Rust  src/ffi.rs:11  → logic::read_scalefactor│
│  ▾ Units (1)                 ││17 void read_scalefactors(bs_t *bs, uint› │ 11 pub unsafe extern "C" fn read_scalefa› │
│    ▸ ✓ u-lib         migrated││18                        int bands, flo› │ 12     bs: *mut BsT,                      │
│    Features (none yet)       ││…                                         │ …                                         │
│    Speed — not set up        ││                                                                                      │
│  ▾ test_case/            ✓1/1││ Checks  ✓ same exports  ✓ allowed calls  ✓ driver shape  ✓ the Rust builds           │
│    ▾ src/                ✓1/1││         ✓ same outputs as C  ✓ whole program  ✓ sanitizers  ✓ boundary calls         │
│      ▸ ✓ lib.c       migrated││ Crate from attempt a-13c9 (pipeline) · verdict green, fresh                          │
└──────────────────────────────┘└──────────────────────────────────────────────────────────────────────────────────────┘
 Ready. Last: Re-check u-lib — GREEN, all 8 checks passed (41 s).                                           [Details c]
 plan changed 1 unit — review `git diff migration/plan.toml` (c for the lines)
 ↑↓ move  ←→ fold/open  Enter actions  Tab pane  Esc back  c details  g re-read  ? help  q quit
```

**Files** is the pane on the left.
- It is 32 columns wide at 120 terminal columns or more, and 24 at 80–119 (the Project view's,
  §9.1, 48 and 36).
- A long name ends in `…`.
- A row shows its state word at the right edge when the word fits. The selected row always
  shows it, and the View's title repeats it.

**View** is the pane on the right.
- The C and the Rust sit side by side when the View is at least 78 columns wide. Below that
  they stack, C first (today's narrow renderer).
- A code line that is cut ends with a muted `›`.
- `←` and `→` scroll it horizontally.

**Activity** is two rows, visible at every width.
- Row 1 is the status: a spinner, the action, the current step, the elapsed time,
  `[Cancel x]` and `[Details c]`. When idle it reads "Ready. Last: …", followed by
  `[Try again t]` after a `locked` refusal.
- Row 2 holds notices (§6.2).
- `c` shows the details — today's run panel — over the lower half of the screen, or over the
  whole screen below 80 columns.

**The hint bar** is the last row. It describes the focused pane, and a notice never replaces it.

**Below 80 columns** one pane shows at a time, Files or View; `Tab` switches between them.
Activity and the hint bar stay. `--layout split|stacked` keeps its meaning for the pairs.

**Chat.** The right side was reserved at 150 columns or more (§10). The chat is built since;
where and how it is drawn is docs/CHAT-PANE-DESIGN.md's.

**Focus.** The focused pane has a bold border and a reversed title.

## 2. The file tree

### 2.1 What is listed

The tree lists the files the scanner reads. Both use one walk, which moves into harness-core
as a language-neutral function:

`walk::confined(dir, exts, limits) -> Walk { files, skipped, errors, truncated }`

How it walks:
- Each entry is canonicalized only to check containment and cycles.
- An entry that resolves outside `dir` is skipped, and so is a directory already walked. This
  is the scanner's rule today.
- The paths returned have the same form as the scanner's today: joined under `dir`, not
  canonical.
- Non-regular files (FIFOs, devices) go to `skipped` and are never returned.
- Errors are returned as data.

**harness-scan** calls it with its own extensions (`*.c` and `*.h`, which stay in the frontend)
and no limits.
- Walk errors stay fatal, as today.
- Skipped files are reported as a message. This is new: a FIFO named `a.c` no longer hangs a
  scan.
- The scanner's tests stay in harness-scan, including its symlink test.
- facts.jsonl is proven byte-identical on zopfli, on the read_scalefactors case, and on a
  synthetic copy that holds a symlink inside `source_dir`.

**The tree** calls it with limits: 20 000 files and depth 32. The limits bound the listing, not
a full count. Errors, skipped entries and truncation show as rows, for example "… more files
not listed (limit 20 000)".

The walk reads directory entries and `lstat` only, never file contents. It runs outside
`Snapshot::load`, on the worker thread that loads snapshots (§6.3), so harness-mcp's preflight
contract is unchanged.

A file the facts record but the walk did not return is checked with `lstat`:
- absent → *missing*;
- present, but beyond the limit → *not listed*.

A directory is listed only when it holds a listed file. File names are untrusted: they pass
the display filter.

### 2.2 Nodes and selection

The selection is one of:

`Project | Dir(path) | File(path) | Function(file, symbol) | Unit(id) | Crate(id) |
Attempt(id, attempt)`

It is keyed by path and id, never by row index.

The tree, from the top:
- The project is the root. It starts expanded and selected.
- Under it, the sections first: a group **Units (n)**, under each unit its **crate** node, then
  its attempts in the rail's defined order (TUI-DESIGN §2); the group **Features**; **Speed**.
- Then the source tree: directories, then files. Under a file: its functions, taken from the
  facts' symbol records in span order. Then the walk's notes (skipped, unreadable, cut short).

The sections come first so that a 30-row terminal shows all three headings without scrolling
(pass 2 of docs/reviews/2026-10-18-cockpit-usability-critique.md; before it, the tree listed every
file first and Features and Speed fell below the fold). The default folds (`tree::defaults`):
- the source tree's top-level folders start **folded once the project has units**: a unit's
  place is the Units list, and the folder's row sums up the marks of the files under it
  (`⚠1 ✓0/13`); `→` opens it. A `.c` row inside still shows its unit's mark and keeps its own
  View (its code) and menu ("Open unit …"), but it is not a second unit row;
- the units group starts folded only when its rows, with the other headings, do not fit the
  tree's height; then the features group, likewise. Speed is one row.
These defaults follow the snapshot and the tree's height (a resize, a first plan); a node the
person opened or folded keeps how it is. A selection, a jump (`Backspace` back), a link of the
summary or the chooser of an attempt opens whatever folds hide its row. The summary's Failing
and Needs attention lists jump to the unit's row; its changed and new files to the file's.

A reload keeps the selection. If the selected node vanished, the selection moves to its parent.

A jump ("Open unit u-…", a link in the project summary) pushes the current selection onto a back
stack. `Esc` in Files (or `Backspace`) goes back.

The tree is flattened into rows only when the snapshot, the expansion or the layout changes.
Only visible rows are rendered.

### 2.3 States

`harness_tui::files::build(&Snapshot, &Walk)` computes the states. It is pure and tested with
fixtures. Its inputs are explicit, and no file is hashed twice:
- the walk;
- the snapshot, with two additive fields:
  - `FactsState.stale_paths`: files whose hash differs. `Snapshot::load` already computes this.
  - `UnitView.crate_digest`: the unit crate's content hash. It is computed today and dropped.

Every state has a glyph AND a word. Colour is never the only signal.

**File states.** The first matching rule wins.

| # | word | glyph | rule |
|---|---|---|---|
| 1 | missing | `?` | a facts record whose file is absent |
| 2 | changed since scan | `!` | in `stale_paths` (headers too) |
| 3 | not scanned yet | `+` | listed, with no facts record (or no facts at all) |
| 4 | header | `·` | a scanned `.h` |
| 5 | no exported functions | `–` | a scanned `.c` with no public symbol. The planner never plans such a file, so no plan is offered |
| 6 | not in the plan | `○` | a scanned `.c` with a public symbol that no non-blocked unit's `files` holds, or there is no plan |

A file owned by a unit takes its owner's state. The owner is the non-blocked unit whose `files`
hold the file (plan pass 2 keeps a blocked unit's old `files`).

**Unit states.** Also first match wins.

| # | word | glyph | rule |
|---|---|---|---|
| 7 | needs attention | `⚠` | a cause the user can fix, each named in the View with its next step: a contradiction, an interrupted promotion ("the next command recovers it"), a stale verdict ("Re-check"), or **changed outside the harness** — the crate matches neither a recorded attempt's candidate nor what the oracle last judged ("restore it, or record it with `harness override`; see Help") |
| 8 | failing | `✗` | the current verdict is red. This includes a verified unit that `verify` demoted to `in-progress` |
| 9 | migrated | `✓` | `verified` or `merged`, with a green, fresh verdict and provenance pipeline, steered or human (tagged `steered` / `by hand`) |
| 10 | verified, origin not recorded | `✓?` | `verified` or `merged`, green and fresh, with provenance None or Ambiguous. Nothing to fix: the crate's code was judged, but no attempt bound to the current inputs produced it. zopfli's u001 is an example: the M0 layout, and the source moved on. Not counted in the migrated share |
| 11 | tried | `◐` | `pending`, with at least one attempt (red, green but not accepted, or unfinished) |
| 12 | planned | `◇` | `pending`, with no attempt |
| — | the unit's status word | | any other combination: the fallback, e.g. a verified unit whose verdict is missing |

Where the other states show:
- A unit row shows its own state.
- `⊘ blocked` shows on unit rows only.
- A function named in its unit's `symbols` takes the unit's state. Any other function is
  **internal**: muted, with no glyph.

**Rollups.** A directory and the project show non-zero counts of the action states and the
migrated share, for example `✗2 ⚠1 ✓3/11 (+1 ✓?)`.

**Busy** is not a file state. A live holder of the writer lock is shown at project level as
"Busy: <what it is doing>" in words, and every spawning item is greyed with "busy: <what it is
doing> — wait for it to finish" (`Busy::running_words`: "measuring speed", "re-checking u-lib",
"setting the speed budget", …; the command itself is in Details and the run log, never on the
screen). The holder could be the
CLI, another cockpit, or an act from chat. It comes from harness-core's `status::live_holder`,
which becomes public. The cockpit never re-implements the pid check and never guesses a unit
from the holder's text.

**Hand-offs.** An attempt this cockpit posed a hand-off for shows "waiting for your answer" on
its row. Other runs' hand-offs appear as unfinished attempts (state 11).

**Hand-rolled, not `tui-tree-widget`.** The crate is vetted and viable, but a flat row list is
what the cockpit already renders and tests. Revisit if the tree passes about 400 lines or needs
drag or multi-select.

## 3. The View: what the selection shows

| selection | the View shows |
|---|---|
| project | the summary (below) |
| directory | its files and their states |
| file owned by a unit | the pairs of its public functions (the unit screen filtered to this file's symbols), the unit's checks and provenance, and its internal functions by name |
| file owned by no unit, or a header | its C source, display-filtered and highlighted; at most 1 MiB, the rest cut with a note |
| public function in a unit | its C beside its Rust (today's pair view, one pair) and its unit's checks |
| internal function | its C only, noting "compared through the unit's exported functions" when its file is in a unit |
| unit | a summary in words, then its code folded (below) |
| crate | the unit crate's pairs (today's `Shown::Crate`) |
| attempt | the attempt's crate as pairs (today's `Shown::Attempt`), its turns, checks, provider and model, and its note |

**A unit's View** (pass 2 of the 2026-10-18 critique) leads with words, for a person who
cannot read C: its state line and Next step; its exported functions by name, each with its size
in lines of C; its files; its Rust and verdict (or "No Rust yet"); which features run it; its
speed; its attempts in one line (how many, and how they came out: the ledger keeps no order of
time between attempts, so the line tallies them); its checks once it has a verdict. The code
comes last, under the heading `▸ C source (Tab to the View, then Enter)` — with the View
focused, `▸ C source (Enter to open)`: the heading says the way that works from where the keys
are, and `→` in the tree stays the tree's own move (it opens the unit's row; a second `→` goes
into the View and opens the code). `Enter` with the View focused, `→` there, or a click on the
heading opens it — C beside Rust once the unit
has Rust, else the C alone, with no `~` column. Summary and code scroll as one list; `]f` `[f`
jump between functions; the `c`, `v` and `d` overlays are unchanged. The code folds again when
the selection changes. A file's View (a `.c` or `.h` row) keeps showing its code, as before.

**The project summary** shows:
- the facts: N files, and how many changed, are new or are missing;
- the units by state;
- the live holder of the writer lock, if any;
- the last command's outcome;
- lists of files that need action (failing, attention, changed, new), each a jump link;
- a **Next step** line, stated as a fact. The first match wins:
  1. nothing scanned → "Nothing is scanned yet — press Enter and choose Scan the project";
  2. changed, new or missing files → "N files changed since the scan — Scan the project
     again";
  3. no plan → "No plan yet — press Enter and choose Refresh the plan";
  4. a unit whose C changed since planning → "u-…'s C changed since it was planned — scan,
     refresh the plan, then review its diff";
  5. a unit that needs attention → "u-… needs attention: <its cause and action, e.g. verdict
     made elsewhere — Re-check with the judge> — open it";
  6. a failing unit → "u-… is failing: its last check was red — open it";
  7. features not mapped, or units not re-checked on them (docs/FEATURES-DESIGN.md §8.5);
  8. a GREEN attempt waiting on a unit with no Rust → "u-… has a GREEN attempt waiting for
     you — open it and Accept it";
  9. units with no Rust that call no other unit → "N units have no Rust yet — migrate the
     first, u-…: press Enter and choose Migrate — ask in chat";
  10. every unit that can move in Rust and green → write your features, else measure speed
      (Speed, under Features in the tree), else "nothing to do".

  *As built, 2026-12-01 (the speed budget, docs/SPEED-BUDGET-DESIGN.md "As built: step 1, the
  cockpit"):* the Speed view says the budget on one line under its heading (`Budget: up to 10 %
  slower than the C`, `Budget: not set`); the rows the program's reading rests on end with
  `· over your budget` (the attention colour, unless only accepted pieces cost it), `· within
  your budget` or `· not sure`, a piece accepted as it is ends its rows with `· accepted`, and its
  heading says `slower than when you accepted it` or `its Rust changed since you accepted it` in
  the attention colour. Speed's Next step goes: behaves differently → over the budget (who costs
  it, open it) → cannot tell yet → not sure (31 runs) → not judged (measure) → busy C → a piece
  slower and not accepted → `Say how much slower is acceptable — Set the speed budget`. Before
  step 10's "nothing to do" the tool row says the same budget lines, never a piece accepted, and
  nothing at all while the program is within its budget. The acts: **Set the speed budget…** (a
  picker, Enter sets it), **Accept its speed as it is** and **Stop accepting its speed** on a
  piece.

  Model work is only ever recommended as **Migrate — ask in chat**, which types a request
  into the chat for the person to send; nothing starts on its own (pass 1 of
  docs/reviews/2026-10-18-cockpit-usability-critique.md, which also gave every other View
  its Next step line: a unit's, an attempt's, a feature's, Features', Speed's — `next.rs`).
  The needs-attention list says, under each file, its cause and action in a few words.

**Check names** are shown in words. The raw name stays in the details:

| raw | in words |
|---|---|
| `symbol-set` | same exports |
| `capabilities` | allowed calls only |
| `driver-shape` | driver shape |
| `rust-build` | the Rust builds |
| `differential-driver` | same outputs as C |
| `whole-program:*` (by prefix) | whole program |
| `sanitizers` | sanitizers |
| `boundary` | boundary calls |
| anything else | the raw name |

Failed checks come first. The verdict overlay (`v`) and the diff overlay (`d`) stay, and `Esc`
closes them.

## 4. `Enter`: the action menu

### 4.1 How it behaves

`Enter` on a tree row opens that row's menu. The item that does the View's Next step comes
**first**, focused and bold, with one line under it, "↳ recommended: <the Next step up to its
first ' — '>" (and "· uses a model" for Migrate — ask in chat, which then sits above the
model separator). A greyed item is never moved up and keeps its reason; with no such item,
the menu opens on its first item. **Open** is listed only when the View is hidden (one pane,
Files showing): elsewhere the row is already shown. **Re-read the project** comes after the
row's own items (pass 1 of docs/reviews/2026-10-18-cockpit-usability-critique.md).

The menu opens with a fresh check of the lock holder: one file, plus `live_holder`'s pid check.

Items that do not apply are not listed. Items that apply but cannot run now are greyed, with
their reason; `Enter` on a greyed item shows the full reason in the menu footer. Model-backed
items sit under a separator, "Uses a model — can take minutes". Accelerators are shown beside
their items.

Every command is project-wide or unit-wide. **No tree path ever enters an argv**, and the words
say so ("Scan the project"). File and function menus carry their owning unit's items, labelled
with the unit.

### 4.2 Items by node

Each argv follows `harness --json`, and `--target=<root>` is always attached.

| node · state | items |
|---|---|
| any | **Re-read the project** (`g`), after the row's own items · **Open** only when the View is hidden |
| project; a file in states 1–3 | **Scan the project** — `scan` |
| project; a file in state 6; a unit whose C changed | **Refresh the plan** — `plan` |
| project, file | **Find risky patterns in the C** — `detect` |
| project, when its Next step names a unit | **Open unit u-…** (a jump) |
| owned file or function | **Open unit u-…** (a jump) and the unit's items below, labelled "… u-…" |
| unit, crate, owned file or function | **Show the checks** (`v`) · **Re-check with the judge** — `verify <unit>` [`--allow-unsandboxed`] · **Accept a-… into u-…** when exactly one attempt is green, bound and not promoted; otherwise **Choose an attempt to accept…** (jumps to the unit's attempts) |
| crate, attempt | **Hand edit** (`e`) — TUI-DESIGN §4 |
| attempt | **Accept** (`a`), worded "Replace u-…'s verified crate with a-…" when `--replace` applies · **Compare with the promoted attempt** (`d`, when TUI-DESIGN §3 enables it). Then, under the model separator: **Modify with a note** (`m`), **Retry** (`r`), **Resume** (`R`) |
| project; the kept edit's unit, crate and attempts | **Continue my kept hand edit (u-…)** (`E`) · **Discard my kept hand edit** (opens the override dialog focused on Keep) |
| project; a unit that is planned, tried or failing | **Migrate — ask in chat**: puts the request in the chat's input (CHAT-PANE-DESIGN); greyed only when the chat is off (`--no-chat`), cannot start, or holds a draft. **Ask in chat…** focuses the chat |
| any, while a command runs | **Cancel the running command** (`x`) |

### 4.3 The cockpit's own gates

These gates are the cockpit's, not the CLI's. The CLI accepts any provider and does not check
that a crate is recorded code, so the cockpit checks both — **again at confirm time, on a fresh
read**.

**Busy.**
- While this cockpit runs a command: "a command is running (one at a time)".
- While another process holds the lock: "busy: <what it is doing> — wait for it to finish"
  (`Busy::running_words`, for example "busy: measuring speed — wait for it to finish"; the
  holder is read again just before).

**Refresh the plan, Find risky patterns in the C.**
- No facts: "nothing is scanned yet — scan first".
- Stale, new or missing files: "N files changed or new since the scan — scan first".

**Re-check.** Offered when the unit has a crate whose code the harness knows:
- its content hash equals a recorded attempt's candidate digest (any binding), **or**
- its file-set hash equals the stored verdict's `rust_crate` input, i.e. code the oracle has
  already judged (this includes zopfli's u001).

Otherwise it is greyed:
- "its Rust differs from every recorded attempt and from what the judge last checked —
  restore it, or record it with `harness override` (see Help)";
- when the unit's source is stale: "the C changed since the unit was planned — scan, refresh
  the plan and review its diff first".

Verifying code nobody recorded or judged stays impossible (MCP-DESIGN §R CONTRACT-2).

**Providers.** The cockpit takes a `--provider <name>` list (repeatable; default `external`
only), as harness-mcp does.
- **Modify** always passes `--provider=<the first listed>`. The target's `harness.toml` never
  chooses the provider.
- **Retry** runs only when the record's provider is on the list. Otherwise it is greyed:
  "provider `<p>` is not allowed — start with `--provider <p>`".
- Both dialogs name the provider, and the model from the target's migrate routing, in words.
  Retry's are marked "from the attempt record".

**Retry refusals**, matching harness-mcp:
- Retry is not offered on an unseeded attempt whose provider is `external`. Its retry would
  pose a blind hand-off, and only the audited protocol may answer those.
- Retry is refused on a half-seeded record: one with only one of `seeded_from` and
  `steer_note`.

**Resume** applies only to hand-offs this cockpit posed. After the Retry refusal those are all
steer attempts.

**Modify** remembers the last note typed for each attempt — cancelled, declined or refused —
and pre-fills it.

**Try again** (`t`), after a `locked` refusal or a failed start, re-opens the same dialog with
the same argv. For the Accept of a program the files are read again first, and what the person
said (the flags, the run name, the file chosen) is kept while it still fits: with nothing changed
its box opens with the same command; when something it goes by was changed, what holds now is
shown, or why it is refused. The dialog arms like any other.

**Plan approval** is unchanged: the plan is a file the user reviews and commits. "Record the
crate as it is" is not offered (§R2 CHK-3); a guided flow that shows the diff and asks "did you
write this?" is for later (§15).

## 5. Confirming

The Re-check dialog, 76 columns wide:

```
┌ Re-check u-lib with the judge? ──────────────────────────────────────────┐
│ Builds u-lib's Rust and runs it against the C in the sandbox.            │
│ Writes units/u-lib/oracle-latest.json and .md (and oracle-last-green.json│
│ when green) and u-lib's status in plan.toml: green → verified; red → a   │
│ verified unit becomes "in progress" (a merged one keeps its status).     │
│ Changes no code. The crate is unchanged since the cockpit last showed it.│
│                                                                          │
│ Command: harness --json verify u-lib --target=/…/read_scalefactors_lib   │
│                                                                          │
│        [ Cancel  Esc ]   [ Run  y ]      ready: → then Enter, or y       │
└──────────────────────────────────────────────────────────────────────────┘
```

### 5.1 Wording

The title is a question naming the object. The body names every file the act writes and what
changes:

| act | what the body says it writes and changes |
|---|---|
| Scan | rewrites facts.jsonl; a changed C file makes verdicts stale |
| Refresh the plan | rewrites plan.toml: re-approves the changed sources of every unit whose C changed, verified units included; adds and removes units; blocks units whose files left. Review `git diff migration/plan.toml` afterwards |
| Find risky patterns in the C | rewrites the observer findings |
| Re-check | as in the dialog above |
| Accept | replaces the unit crate with the attempt's candidate and verifies it in place; writes the oracle files and the unit's status in plan.toml, and marks the attempt promoted; the replace wording when it applies |
| Modify, Retry | a model call, naming the provider and model; records a new attempt; can take minutes |
| Hand edit | records a human attempt judged by the oracle; never promotes |

`--allow-unsandboxed`, when present, is named in words: "runs code WITHOUT the sandbox". No
duration is promised.

Then comes the exact argv. It is always shown whole — wrapped, never cut — and a long one must
be scrolled to its end.

### 5.2 Buttons

| dialog | buttons, with their keys |
|---|---|
| act | `[Cancel Esc]` `[Run y]` |
| override (a hand edit) | `[Keep for later Esc]` `[Record y]` `[Discard D]` |
| quit, while a command runs | `[Stay Esc]` `[Quit, let it finish q]` `[Stop it and quit x]` |
| cancel (`x`, `[Cancel]`) | `[Keep running Esc]` `[Stop it x]` |

Focus starts on the first button, the safe one, in every dialog.

### 5.3 Arming

A dialog **arms** once three things hold:
1. It is drawn whole, with its argv seen to the end.
2. At least **300 ms** have passed since the last input event was *read*.
3. `event::poll(0)` finds nothing pending at that moment (today's check, kept).

Arming is a latch: once armed, the dialog stays armed.

Before the dialog arms:
- **Scroll keys** scroll and restart the 300 ms, because the argv must be seen to its end.
- **`Esc` and `n`** cancel at any time.
- **Every other key is dropped**, never queued, and restarts the 300 ms. That includes
  `Enter`, `y`, the letter keys and the focus moves.

After it arms, the non-safe buttons can be reached in two ways:
- a button's letter key acts;
- a focus move (`←`, `→`, `Tab`) followed by `Enter` activates the focused button.

`Enter` on the safe button takes the safe choice.

So a held `Enter` is harmless. Auto-repeat arrives as `Press`, because no keyboard-enhancement
flags are enabled. Before arming, the repeats are dropped and keep restarting the wait. After
arming, `Enter` sits on the safe button, and reaching another one takes a separate move key.

**The state is visible:**
- Run (Record, Quit, Stop) is muted with "reading…" until armed.
- "↓ more below — scroll to the end" shows while the argv is unseen.
- A dropped key shows "Too soon — wait for ready" in the dialog.
- Once armed, the dialog shows "ready: → then Enter, or y" (with the dialog's own key).

`q`, `Q` and `Ctrl-C` open the quit dialog while a command runs. With no command running, `q`
and `Ctrl-C` quit at once. No key cancels or quits without arming. The quit prompt no longer
takes an unarmed `y`.

The logic lives in `app`. `main` passes it the clock and the pending-input flag, so it can be
tested.

## 6. The activity panel

### 6.1 Narration

Row 1 narrates the running command:
- a spinner, the action, the **current step**, and the elapsed time since the run started (the
  start is stored in `RunPanel`);
- afterwards, "Ready. Last: …".

`c` toggles the details: today's run panel verbatim — the argv, every event line, the stderr
tail, the exit.

A stateful `Narrator` is fed the run's argv and every event:

| input | narrated as |
|---|---|
| start of `verify` / `promote` | "Running the oracle… (the checks are reported when it finishes)" |
| `turn-start` | "Turn N: asking the model", plus " (`<model>`)" when the argv carries `--model=`, plus " for a translation", " to repair it" or " to apply your note" (other kinds: the raw word) |
| `turn-end` | "Turn N: " plus the result in words — `green` passed · `format` the reply was not in the expected form · `check` a check failed · `build` the Rust did not build · `oracle` the outputs differ from C · `crash-timeout` it crashed or timed out · `truncated` the reply was cut off · `blocked` the safety scan refused it · anything else: the raw word |
| `check` | "Checked: same outputs as C — passed" / "— FAILED" |
| `verdict` | "Verdict: GREEN — all N checks passed" / "RED — K of N checks failed: <words>", counted from this run's `check` events |
| `attempt` | "Recorded attempt a-…: <outcome>" |
| `promote` | "Promoted a-… into u-…: verified" / "rolled back — the crate is unchanged" |
| `awaiting`, on a steer attempt | "Paused: waiting for the answer to the hand-off (request next to <path>). Write the answer, then choose Resume." |
| `awaiting`, on an unseeded attempt | a guard; the cockpit's own acts cannot pose one: "Paused: a BLIND hand-off — only the audited protocol (targets/tractor/handoff-tools) may answer it; an answer written by hand is recorded as pipeline output." |
| `error` | `locked` → "Another command is changing this project (<holder>). Nothing was done." and `[Try again t]` · `stale` → "Out of date: <message>" · `awaiting` → folded into the pause · `interrupted` → "Stopped." · anything else → "The harness reported: <message>" |
| `message` | the line itself (scan, plan and detect speak only through these) |
| exit | 0 → "Done" · 10 → "Finished — red" · 1 after `awaiting` → "Paused" · 1 otherwise → "Refused: <last message>" · a signal → "Stopped (<signal>)" |

Every narrated value is filtered for display. Browsing stays free while a command runs; only
spawning is blocked.

### 6.2 Notices

Row 2 holds the notices. They are the cockpit's one-line messages: refused accelerators, note
errors, "hand edit kept", and about 28 like them.
- A notice clears on the next key or after 8 s.
- After `plan`, one summary line stays until the next command starts: "plan changed N units —
  review `git diff migration/plan.toml` (c for the lines)". A transient notice covers it for a
  while, and then it returns.

### 6.3 Freshness and loading

**Loads run on a worker thread.** One load runs at a time, and the latest request wins. The
worker runs harness-mcp's read preflight, which moves into the library, and then
`Snapshot::load` and the walk. The UI keeps answering keys meanwhile, including `x`, `q` and
`Ctrl-C`; the Files title says "reading…".
- A failed load keeps the last snapshot and shows "unreadable: <reason>" once.
- At start, an unreadable target is refused in words.

The rule that the ledger is re-read only after a child is reaped still holds: the reap is what
sends the load request.

**The pairs cache key** gains:
- the shown unit's `source_fresh`;
- the `stale_paths` among its files;
- `crate_digest`.

After a reload, an outside C edit shows "facts predate <file> — run `harness scan`"
(TUI-DESIGN §2). An outside Rust edit shows the new code.

**Unchanged since shown.** The rendered pairs remember the `crate_digest` they were built from.
When the Re-check dialog is confirmed, the cockpit recomputes the digest. If it differs, the
dialog refuses: "the crate changed on disk since the cockpit showed it — press g and look
again". The View shows each shim and its logic function, not every line of the crate, so the
claim is exactly this — "unchanged since shown" — and no more.

## 7. Mouse (Build B)

**Modes.** Only button tracking with SGR coordinates (`CSI ?1000h`, `CSI ?1006h`), enabled
through a small crossterm `Command` of our own. crossterm's `EnableMouseCapture` also sets
`?1003h` (every movement) and would flood the loop.
- It is disabled with `DisableMouseCapture`, which resets all five modes, through the terminal
  guard (§11) on every path: quit, error, the panic hook, the signal path, and `suspend` before
  the editor.
- It is re-enabled in `resume` unless the cockpit is dying.
- Mouse events outside the frame are ignored.
- Terminals without SGR support are documented as `--no-mouse` cases.

**Hit testing** uses the last frame. The view records each clickable region as it draws: a
tree row's node, a pane, a menu item, a button, a hint-bar entry, the dialog. That API exists
from Build A.

**Gestures:**
- **Left click** focuses the pane and selects the row.
- **Double click** means `Enter`: two presses on the same row within 400 ms, timed by the
  cockpit. A pair is discarded when the loop iteration between them took longer than the
  window.
- **The wheel** scrolls an open menu or dialog; otherwise it scrolls the pane under the pointer.
- **Hint-bar entries and buttons** do what their key does. Quit opens the quit dialog.
- **A click outside a menu** closes it. A click outside a dialog does nothing.
- **A click on a dialog button** acts only once the dialog is armed. It is a deliberate press
  at a position, so no prior move is needed.

**Selecting text** belongs to the terminal. A drag — a press and a release on different cells —
shows "To select text, hold Option (Terminal, iTerm2) or Shift (most others)". Help has a
"Mouse on/off" item, and `--no-mouse` starts with the mouse off. tmux needs `set -g mouse on`
and is best effort.

## 8. Keys

| key | does |
|---|---|
| `↑` `↓` | move in the focused pane (tree: a row; View and details: scroll) |
| `←` `→` | in the tree: `←` folds, or on a leaf goes to the parent; `→` unfolds, or on a leaf moves into the View (a unit's folded code opens on the way). In the View: `→` opens a unit's folded code, else horizontal scroll, and `←` at column 0 returns to Files |
| `Enter` | tree: the action menu · View: a unit's folded code opens, else the menu · menu: choose · dialog: the focused button (§5.3) |
| `Esc` | close a menu, dialog, overlay or the details; View: back to Files; Files: back along the back stack |
| `Backspace` | back along the back stack |
| `Tab` `Shift-Tab` | next / previous pane (below 80 columns: Files ⇄ View) |
| `PgUp` `PgDn` `Home` `End` | page, or go to the ends, in the focused pane |
| `?` `F1` | help: every key, the states' legend, the mouse notes, today's routes for model work |
| `c` | activity details |
| `g` | re-read the project |
| `t` | try again, after a refusal |
| `q` | quit (a dialog while a command runs) |

**Accelerators.** `a m e E r R x d v` act on the **selection** and open the same dialogs as the
menu. `D` exists only inside the override dialog. `Q` is `q`. `j` and `k` alias the arrows,
`]f` and `[f` go to the next or previous pair in the View, and `J` and `K` go to the next or
previous unit node. Nothing requires any of them.

**The hint bar** lists the focused pane's keys in priority order. When the width runs out it
drops whole entries, never cutting one. `? help` and `q quit` are always last and never dropped.

Letters typed into a note input are text.

## 9. Empty states and first run

The project is selected at start. Its View leads with the Next step: "Nothing is scanned yet —
press Enter and choose Scan the project". The menu opens focused on that item.

Help opens on a first page under twelve lines: six keys (`↑ ↓` choose a row, `Enter` what
you can do with it, `Tab` the next pane, `Esc` close or step back, `?` this help, `q` quit),
the three marks a newcomer meets (`◇` planned, `✓` in Rust, `⚠` needs attention), and "↓ more:
every key, the mouse, every mark, features, speed, the chat"; `↓` opens the full help, `↑` at
its top goes back (pass 1 of the 2026-10-18 critique).

Before the first command the activity line reads "Ready — ↑↓ to choose a row, Enter for what
you can do", and the details box "Nothing has run yet. When a command runs, its output appears
here." A selected feature's View says its mark in words ("◉ runs Rust now: …", "◌ still all
C: …"). The View's title says the tree's compact counts in words ("1 needs attention · 0 of 13
C files in Rust": files, not units).

A folder with no `harness.toml` opens, in a terminal, on the Project view (§9.1), where the first
act is to map it. Away from a terminal, and for a `--tool <id>` that names no tool of the folder,
it is refused at start in the command line's words ("<dir> is not a harness target (no
harness.toml) …", "<root> has no mapped tool <id> …"), never with a raw io error.

### 9.1 The Project view (pass 3 of the 2026-10-18 critique)

*Status (2026-10-19): the left-pane and right-pane bullets and the words are revised by §9.3; the menus, Write the build configuration, Accept's dialog, the acts' dialogs and Open tool stand.*

A project with no root `harness.toml` and no `--tool` — not mapped yet, mapped, or with several
tools — opens on the **Project view**, the same screen as a tool's: the two panes, the activity
rows, the key bar, the help, the menus and the dialogs. Nothing is asked before the terminal is
taken (the numbered text menu and its "Type a number" prompt are gone; only the adoption question
of a ledger made elsewhere still comes first, as on any target). A project with exactly one tool
and no map opens that tool, as the command line does.

- **The left pane, "Project"** (48 columns at 120 or more, 36 at 80–119: its rows say a state in
  words): before a map one row, **Map the project**. After a map, the heading "Programs (n)", each
  program a row — its id, "t-lzg", its mark and its state in words at the
  right (`✓ linked`, `⚠ held on a choice`, `✗ did not compile`, `✗ did not link`, `· incomplete`,
  `· fuzzer, not a tool`; `✓ accepted` once it is a tool) — with its file, muted, on the line under
  it with what the map knows it is ("src/tools/lzg.c (a tool, by its folder)") and a model's
  label when one fits the map; a file holding a `main` that did not compile as a note; "Libraries (n)" likewise
  (`compiles`); "Accepted tools (n)" with one row per tool, **Open tool t-lzg — src/tools/lzg.c**.
  The rows do not fold.
- **The right pane** is titled with the folder's name and where the map stands ("liblzg · a C
  project — 3 programs found"; never the full path). It leads with the **Next step**, from the
  same rules as pass 1: no map → Map; a guess → state the build in migration/map/config.toml or
  Ask for a proposal; a held choice → pick it in Accept; a program ready → Accept it; a tool →
  open it. Then the project in words: the configuration's state (a guess / proposed / stated),
  the programs, libraries and tools in full (each a link to its row), and what the selected
  program is — its file, kind, state, each held choice with its files and the model's advice.
- **Enter on a row** opens the menu, the recommended item first with its reason: **Accept this
  program** (or library) and **Accept it under a run name of your own…** on a program row (greyed
  with "Accept needs a stated configuration …" while the configuration is a guess; on a fuzzer,
  greyed with why), **Open tool <id>** on a tool's row (or an accepted program's), **Map the
  project** / **Map the project again**, once a map exists **Write the build configuration (in
  nano)** ("Edit …" once the file exists; recommended, above Ask, while the configuration is a
  guess), and, under the model separator, **Ask for a proposal — ask in chat** or **Ask for advice —
  ask in chat** (the held choices), then **Ask in chat…** (2026-10-19: model work goes through the
  chat, docs/CHAT-PANE-DESIGN.md §3.6 — the question typed into the chat's input, no dialog, as
  **Migrate — ask in chat**; `harness project ask` stays the command line's). A menu that would hold only the Next step's own item is skipped:
  `Enter` does it (the Map row before a map, the tool's row back here). The model rule is one
  everywhere: the recommended item is first, with "· uses a model" after its reason when it asks
  one; the separator heads every other model item.
- **Write the build configuration** (the newcomer's ten minutes, 2026-10-18, finding 1): no
  `harness` command writes `migration/map/config.toml`, so the cockpit does, as the workloads
  act does its file: a dialog ("Write the build configuration in nano?": what opens — the map's
  own example, `[[configuration]]`, `name`, `from`, `flags = []` with its comment, the one `project
  map` prints — what goes in flags, how to leave the editor, and that the person then chooses Map
  the project again), the editor on a private draft, the draft checked on return by the map's own
  reader (`projectmap::config::check_text`; an error offers Edit again at its line), and written
  only while the file is still what the edit started from, never through a link. The map is then
  read again: a configuration newer than the map makes the Next step "Map the project again".
- **Accept** asks each held choice first, in a menu titled "Accept <id>": the question "<id> holds
  the choice d1: two files define the same function, so keep which one?", the model's advice
  above the items when a reply fits the map, the definers as items, none recommended; a set reached
  only under a choice not made is skipped. The run-name item then asks for the name on one line.
- **Each act's dialog** keeps the command line's words: its title ("Map the project?", "Ask a
  model for a proposal?", "Accept t-lzg?"), what it does, "It takes:
  …", "It writes: …", then the exact argv (§5.1) — run without `--json`, so the details show the
  command's own screen, indentation kept. It arms and runs as every act (§5.3). Its end says
  "Map the project — done (2 s); c for details" (or "done, with a problem: <its first error
  line>", or "failed (exit N): <its first error line>" — never "done" for a run that failed; when
  the folder is then refused as made elsewhere, the adoption question opens again as a dialog and
  the menus offer "Adopt this folder…") and reads the map
  again; the 2 s tick reads nothing here.
- **Open tool** reads the tool as at the start (a refusal said in the notice) and shows its screen;
  the tool's tree then starts with a row **◂ Back to the project view**, whose Enter (menu: "Back
  to the project view") returns, the tool just left selected. Neither move is offered while a
  command runs, a hand edit or a draft is kept, or a hand-off waits (each greyed with why). A
  conversation in the chat is not a refusal (2026-10-19, the person's loop: "start a new chat
  first" with no way offered): the move asks — "Open tool t-lzg?": a chat follows one screen, so
  this conversation ends and a new chat starts for the tool; **[ Stay  Esc ] [ Go on, with a new
  chat  y ]** — and `y` moves with the chat new. The chat has its pane in the Project view too (2026-10-19):
  started there, its harness-mcp serves the project with no tool open (the map's tools only).

### 9.3 The Project view, revision 2: one list, one card, one line (2026-10-19)

The person's first real run (liblzg, three programs, the chat's first live advice) showed the
Project view of §9.1 working and unreadable at once: a screen a stranger has to *read* to find
out what to *do*. The faults, from the screenshot: the right pane is prose ("lzg-map is a C
project with no harness.toml; the cockpit shows its map."), the same fact appears three times
(the left list, the Programs list in the middle, the selected program's section), the advice's
plain-words why from the chat is shown as a tag ("reason alternative-implementation"), the
harness's internal names are on screen (`harness.toml`, `stated`, `d1`, `d1.2`, "held on a
choice"), the Next step is a two-line sentence, bold marks four unrelated things, the left pane
holds ten lines of a sixty-line window while the chat wraps at 55 columns, and the focused pane
shows only by its title. §9.1 stays as the record of pass 3; what follows replaces its left-pane
and right-pane bullets and its words. Three rules, then the screens.

**One list.** The left pane is the only list. **One card.** The right pane shows the selection,
as a card with its decision and its action inside, never the list again and never a paragraph
about the harness. **One line.** The Next step is one short line: a verb phrase and the key.

- **The left pane, "Project".** Width 36 at 120 columns or more, 30 under (§9.1's 48/36 held
  paths; the rows no longer do). Before a map: one row, **Map the project**. After a map, the
  heading `Programs (3) · 1 accepted · 2 need a decision` (the counts only for the states present;
  "did not compile" and "did not link" counted too), then one row per program: its mark, its id,
  its state word right-aligned — `✓ accepted`, `⚠ needs a decision`, `✓ links`, `✗ did not
  compile`, `✗ did not link`, `· incomplete`, `· fuzzer, not a tool`. No path line under a row
  (the card holds the path); no "(a tool, by its folder)"; no model label. An accepted program's
  row *is* its tool's row: Enter on it leads with **Open tool t-lzg** (the "Accepted tools (n)"
  group goes — a program was listed there a second time). `Libraries (n)` stays as a group only
  when there are libraries. A file holding a `main` that did not compile is one row, `✗ <file>`,
  state `did not compile`. The rows do not fold.
- **The right pane.** Titled as before (`lzg-map · 3 programs found`). Line 1: the Next step
  (below). A blank line. Then the card for the selection:
  - *A program not yet accepted:*
    ```
    t-benchmark                                   ⚠ needs a decision
    src/tools/benchmark.c · a tool, by its folder
    The model calls it “the benchmark runner” (a tool)          ← only when labelled

    Decision: two files define the same functions. Keep which?
      1  src/extra/lzgmini.c
      2  src/lib/decode.c                                   ← the model advises this one
    Why (claude-fable-5-1): both files define the same two decoder functions;
    decode.c is the library's own decoder, lzgmini.c a standalone one meant for
    other projects. A benchmark of the library should link its own decoder.
    This is advice; you pick the file when you accept.

    Enter: Accept t-benchmark — it asks for the file
    ```
    A decision asked only under another ("asked only if you keep …") says so on its own line
    under the question. "Why" is the model's own sentence (below); with no advice the two lines
    after the files are `No advice yet — Enter, then Ask for advice (the chat answers)`. A
    program with no decision and `✓ links` has a two-line card and `Enter: Accept t-lzg`. One
    that did not link or compile shows the map's first error line under the path, in the bad
    colour beside its mark, and `Enter: Map the project again` with the state's one-line
    meaning (today's gloss) as the last line.
  - *An accepted program (a tool):*
    ```
    t-lzg                                              ✓ accepted
    src/tools/lzg.c · a tool, by its folder
    Its build configuration: migration/tools/t-lzg/harness.toml

    Enter: Open tool t-lzg
    ```
  - *A library:* its path, `a library (compiled, never linked)`, `Enter: Accept t-core`.
  - *Nothing mapped yet* (the Map row selected): the two sentences of today ("nothing is mapped
    yet"; what mapping does), which are the only prose left, and `Enter: Map the project`.
  - *The configuration a guess* is not a line on the card: it is the Next step, and the menu's
    first item, as §9.1 has it. `Configuration: stated (make)` goes; a build the person stated
    needs no line. `Libraries: none` goes. The opening sentence goes. The state glosses move to
    the help (`?`), under a heading "What the states mean".
  - The last line of the pane stays the activity's `Last: …` line.
- **The Next step, one line.** `Next: <verb phrase> — <key>`. The rules of `next.rs` are
  unchanged; their words are: `Next: Map the project — Enter`; `Next: Write the build
  configuration — Enter, it is the first item` (a guess; with the chat on, `… or Ask for a
  proposal in the chat`); `Next: Map the project again — Enter` (a configuration newer than the
  map; a program that did not link after an edit); `Next: Accept t-benchmark — Enter on its row,
  it asks for the file` (a decision); `Next: Accept t-lzg — Enter on its row` (links, no
  decision); `Next: Open tool t-lzg — Enter on its row` (just accepted, or a tool selected);
  `Next: nothing here — every program is a tool; open one` when all are accepted. Under 80
  characters each; the pane wraps the rest. The label `Next:` keeps the accent; the phrase is
  bold; nothing else on the pane is bold but the card's first line.
  *Order (2026-10-21, the whole-journey check; DECISIONS of that date): work waiting in a tool
  (Rust to accept, an answer to give) first, then a tool with a piece ready to start (not
  scanned yet, or pieces to move: `Open tool t-lzg — Enter on its row (not scanned yet)`), then
  a program that links, then one that needs a decision, then a tool whose features are not
  written.*
- **Words.** On screen, never: `harness.toml` (say "its build configuration", with the path only
  on the tool's card), `stated`, `held`, `choice d1`, `d1.1`, `d1.2`, a reason tag. The decision's
  files are numbered 1, 2, … on the card and in Accept's picker (`1  src/extra/lzgmini.c`); the
  set and definer ids stay in the ledger, the reply file and `harness project accept`'s flags;
  the dialog's argv still shows the set's id, and the file by its path
  (`--keep d1=src/lib/decode.c`). Accept's picker is titled `Accept t-benchmark` and asks
  `Keep which file for the functions both define?`, the advised item marked `← the model advises
  this one`, none recommended; the highlight starts on the advised file (fix pass, 2026-10-19: nothing is picked until Enter, and a second Enter must not take the other file), and the Accept dialog says each decision in words before its command ("Keeps src/lib/decode.c for the functions both files define (the model advised this file)"). The reason tag becomes words only where the why is missing (an
  older reply): `platform` → "they are the same code for different platforms",
  `alternative-implementation` → "they are two implementations of the same thing", `cannot-tell`
  → "the model could not tell them apart".
- **The why.** The chat's answer is the best text on the screen and the view hid it. The map's
  reply format gains an optional `why`: one sentence or two, plain words, at most 300 characters,
  one line (newlines folded); `project ask`'s validators accept it (missing is fine; longer is
  refused with the limit named, as every check there), the reply file keeps it, `read_advice`
  reads it, the card shows it after `Why (<model>):`. The chat's brief says to give it ("why, in
  one or two sentences a person who has not read the files would understand"), and the prompt's
  system part names it in the format. `harness project accept`'s advice line on the command
  line shows it too. Nothing else about the ask changes; the request key does not include the
  reply.
- **Layout and focus.** The chat column, when the chat has the focus, takes half of what is left
  after the left pane (today a fixed maximum, 55 columns on the person's 200); with the focus
  elsewhere, today's width. The focused pane's border is drawn in the section colour, bold, in
  every theme (today bold alone, invisible where the border is the terminal's default); unfocused
  borders stay the border role. The reverse-video title stays. Bold is for the Next step's phrase,
  the card's first line, headings in the left pane, and the chat's own rules; "Decision:" and
  the question are plain.
- **The help (`?`) on the Project view** gains "What the states mean" (the glosses that left the
  pane) and the two sentences about mapping, so nothing explanatory is lost, only moved.
- **Tests.** The goldens of the Project view are regenerated and read by eye once; a test asserts
  the right pane holds no `harness.toml`, `stated`, `d1.` or reason tag on a mapped project with
  a decision and advice; one asserts the card's lines for the three selections; one the one-line
  Next step for each rule; one the why's round trip (reply → advice → card, and a why over the
  limit refused by the validator); one the chat column's width with the focus on the chat and
  off; one the focused border's style. The guide's quoted Project view screens (Part 12) and the
  tutorial's, the map and cockpit topics, and §9.1's mirror in docs/SCHEMAS.md follow the new
  words; the guide's gate stays green.

### 9.2 Colours and themes (2026-10-19)

*Status (2026-10-20): the default is no longer the terminal theme; §9.7 chooses dark or light from the terminal's background, and keeps `terminal` as a choice.*

The person found text hard to read: some of it blended into the terminal. The cockpit had drawn
in the terminal's named colours (yellow in 41 places, decoratively as often as for a state), dark
grey and dim text. It now draws through one palette of named roles
(`crates/harness-tui/src/theme.rs`). The default respects the terminal's own configuration;
designed palettes are the alternatives; every role can be changed.

**Delineation (2026-10-19, second pass).** On a green-on-black terminal the first pass read as
almost all green: the terminal theme left plain text, headings, notices and labels the terminal's
foreground. Colour now also tells the parts of the screen apart: pane titles and section
headings, the status line, notices and secondary labels each have a role, and each delineating
role (section, notice, accent and the three states) has a hue of its own in every coloured theme.
The light accent is 23, not the 31 first proposed: 31 is 4.1:1 on white, under the 4.5:1 floor.

| Role | What it is for | terminal (default) | dark | light | mono |
|---|---|---|---|---|---|
| text | ordinary words: the terminal's foreground | — | — | — | — |
| muted | secondary words that must still be read: code comments, a greyed item's reason, a tree row's state word (never dim, never dark grey) | — | 250 | 240 | — |
| heading | bold words that are not a section (the Next step's sentence, a dialog's command), the focused pane's frame | bold | bold | bold | bold |
| section | pane titles ("Project", "Files", the View's, a dialog's, an overlay's) and in-pane section headings ("Programs (3)", "Libraries:", "Accepted tools", "── t-benchmark ──", "Checks", the tree's groups) | blue, bold | 75, bold | 25, bold | bold |
| status | the bottom status line ("Ready…", "Last: …") and a running command's progress | — | 250 | 240 | — |
| notice | informational lines that are neither a state nor the next step: the notice row, a project-changed notice, an explanation ("Mapping finds its programs…"), the chat's own lines | magenta | 176 | 127 | — |
| label | secondary labels beside or under what they describe: a program's file, "c for details", the key bar's words, a check's note | — | 248 | 242 | — |
| accent | only the `Next:` label (`Next step:` before 2026-10-19) and the menu's recommended item | cyan, bold | 81, bold | 23, bold | bold, underlined |
| good | a state that is fine, beside `✓`, `◉` or a word | green | 114 | 28 | — |
| bad | a failed state, beside `✗`, `?` or a word | red | 203 | 160 | bold |
| attention | a state that wants a look, beside `⚠`, `!`, `◐`, `⚑`, `↻`, `–` or a word; a hand-off's pause ("waiting for your answer: …") | yellow | 214 | 130 | bold |
| selected | the selected row | reverse | reverse | reverse | reverse |
| disabled | a greyed menu item; its reason after it is muted | — | 245 | 243 | — |
| border | an unfocused pane's frame | — | 244 | 244 | — |

Contrast of the new values (WCAG, against #1e1e1e / #000000 for dark, #ffffff for light):
section 7.2 / 9.1 and 6.5; status 8.8 / 11.1 and 7.1; notice 6.6 / 8.3 and 6.1; label 7.0 /
8.8 and 5.3; accent 10.0 / 12.7 and 7.5.

**A hand-off's pause is not a failure.** A command that stops for an answer given by hand exits
1 with `awaiting response: <file>` (or, under `--json`, an `awaiting` event). The status line,
the details and the Next step say `waiting for your answer: <file> — write the reply there, then
run Ask a model again (or answer it in the chat)` — `then choose Resume` for a unit's attempt —
in the attention role; `failed (exit N)` is kept for real failures. The status line shortens a
long path to its last three parts (`…/a/b/c`) and never cuts the sentence's end after its last
`; ` (`c for details`).

(— is the terminal's own foreground. Numbers are 256-colour indexes.)

- **terminal**, the default: the terminal's own blue, cyan, magenta, green, red and yellow, so
  the person's terminal theme decides the look; status and label stay the terminal's foreground
  there (its grey is what sank before).
- **dark** and **light**: designed values, each with a WCAG contrast of at least 4.5:1 for words
  and 3:1 for frames against the background they assume (dark: #1e1e1e and #000000; light:
  #ffffff).
- **mono**: no colour; bold, underline and reverse carry everything.

The choice: `--theme NAME`, else `RUHARNESS_THEME`, else the settings file's `[theme] name`, else
mono when `NO_COLOR` is set, else terminal. Nothing is guessed from the terminal's variables.
**The settings file** `cockpit.toml` (`~/Library/Application Support/ruharness/` on macOS,
`~/.config/ruharness/` elsewhere, `$RUHARNESS_COCKPIT_CONFIG` when set) holds `[theme] name` and a
`[colors]` table, role → colour: a name (`red`, `bright-blue`, `default`), a 256-colour index, or
`#rrggbb`. It is read at start; anything wrong in it is refused by name in one sentence (on the
terminal before the screen opens, and in the notice row) and the default used for it. The
person's colours are theirs: the tests do not judge them.

The rules, each enforced by a test:
- **Colour never decorates.** good, bad and attention appear only where a state is shown, and
  always beside its mark or word, so the screen means the same in mono. Every golden screen is
  walked: a run of a state colour (a wrapped paragraph counts as one) must hold a state mark or
  word. Code is shown plain: keywords bold, comments muted, no syntax colours.
- **One accent.** On any screen it marks at most the `Next:` label and one menu item.
- **Each delineating role in its place** (checked where the role's colour is its own in the
  palette): the section colour only on a run that starts its line (a heading or a pane title);
  the notice colour only on whole lines; the label colour never on the Next step or a state mark.
- **Distinct hues.** section, notice, accent, good, bad and attention differ in every coloured
  theme.
- **Only the roles' colours.** Every cell's colour is one of the palette's roles; no background
  is set; nothing dims, nothing blinks, no dark grey.
- **Readable on its background**, for the designed themes (the terminal theme's values are the
  terminal's and cannot be measured).

Three screens (the first screen, a unit's View, the Project view) are kept per theme with their
styles in `tests/golden/styles/`, so a change of colour is a reviewed diff; the text goldens hold
the words, and are unchanged by the palette.

### 9.4 The guided path: the journey on every screen, the test program in the cockpit, dialogs that stand out, panes that fit (2026-10-20)

*Status (2026-10-20): built; where it was decided otherwise (a fourth word for an out-of-date test program, the panel's contrast darkening five light and one dark colour of §9.2's table, the 30-column floor at 100 columns) see DECISIONS 2026-10-20, "The guided path".*

The person's principle, after their first unit (2026-10-20): the cockpit drives a person through
the workflow; leaving them to find the steps makes newer users lost; design for that first, and
keep the depth for those who want it. What their run showed: a planned unit's Next step said
"ask the chat to migrate it", the migrate was refused because the unit had no test program, the
refusal spoke of `[unit.oracle] kind` and `c-abi-differential`, and the only way to the missing
step was the command line. Also seen: a dialog in the same green on the same black as the page
behind it, and a Files pane of 30 columns on a 281-column terminal with the names cut.

**The journey.** The stages a program goes through, in the cockpit's words, are fixed:

| | stage | done when | where |
|---|---|---|---|
| 1 | Map | the project is mapped | Project view |
| 2 | Configure | the build configuration is stated (not a guess) | Project view |
| 3 | Accept | the program is a tool | Project view |
| 4 | Scan | the tool's facts are fresh | tool's screen |
| 5 | Plan | the plan is current | tool's screen |
| 6 | Test program | the unit has a validated driver | unit |
| 7 | Rust | the unit has a green attempt | unit |
| 8 | Accept | the attempt is promoted and verified | unit |

Stages 1–3 are the project's, 4–5 the tool's, 6–8 each unit's. `done` means the whole tool is
verified.

- **The journey line.** Under the View's title, on every screen, one line says where the person
  is: `Map ✓ · Configure ✓ · Accept ✓ · Scan ✓ · Plan ✓ · Test program ○ · Rust · Accept` — a
  done stage with `✓` in the good colour, the current stage with `○` in the accent (the only
  accent on the line), later stages plain in the label colour. On a unit's screen the last three
  are that unit's; on the tool's screen with no unit selected they are the tool's as a whole
  (`Test program 2/4 · Rust 1/4 · Accept 1/4`, counts of units past each stage); on the Project
  view only the first three show, then `then: scan, plan, and each piece`. The Next step below it
  always names the current stage's action. At under 100 columns the line folds to the current
  stage alone: `Step 6 of 8: Test program`.
  *2026-10-21 (the whole-journey check): on the tool's own row the current stage is the earliest
  one not done for every piece that can move, even when the Next names a later piece's step —
  never "Step 8 of 8" while another piece has not started.*
- **A unit's state word says the stage**, not the mechanism: `◇ no test program`, `◇ test program
  ready`, `◐ Rust tried`, `✓? Rust green — accept it`, `✓ done`, besides `✗ failing`, `⚠ needs
  attention`, `⊘ blocked` as today. (`planned` and `tried` go: they said nothing about what to do.)
  The Files pane's unit rows, the unit's card and the tool's summary use these words.

**The test program in the cockpit.** The missing stage:

- **The driver state is read**: from the plan's `[unit.oracle]` (kind, driver, rust_crate) and
  the driver's validation record, as `harness gen-driver` leaves them; `UnitView` carries
  `driver: None | Validated | Stale`.
- **The act.** `Act::GenDriver`, "Make the test program — ask in chat", on a unit without one,
  through the chat exactly as **Migrate — ask in chat**: harness-mcp gains `harness_gen_driver`
  (the shape of `harness_migrate`: one `unit`), which asks the cockpit; the cockpit's dialog —
  "Make u-checksum's test program?": "The chat writes a small C program that calls
  `_LZG_CalcChecksum` with chosen inputs and prints what comes back. The judge runs it against
  the C to check it works, then keeps it as the unit's test program. It writes: the driver under
  migration/tools/t-lzg/units/u-checksum/ and the plan's entry for it." then the argv — arms and
  runs `harness --json gen-driver <unit> --tool <id> --requester chat` as migrate does, and the
  chat answers the hand-off through `harness_request` / `harness_answer`; `gen-driver` gains the
  same `--requester` / `--answer` / `--answer-key` flags as `migrate` (its parameters already
  hold them). The outcome line: "u-checksum's test program is ready — next, its Rust" or the
  validation's failure in words. When the unit already has a finished try at its test program
  the argv carries `--retry` (2026-10-30, the lz4 run): the harness re-verifies that try first
  and returns it when it reproduces; when the judge has changed since (a new mutation operator,
  say) the old try no longer reproduces, and without the flag the run refuses with "does not
  reproduce from its traces — pass --retry", a way out the cockpit must take itself
  (docs/REPLAY-DESIGN.md §4: the old try is superseded, a new sample recorded).
- **Migrate is greyed** on a unit with no test program: "it has no test program yet — Make the
  test program first". The Next step there is `Next: Make the test program — Enter, then ask in
  chat`. The chat's `harness_unit` reports `driver` (none / validated / stale), and the brief's
  "Migrate this" checks it first: no driver → say so, ask for the test program through
  `harness_gen_driver` (after saying so), then the migrate; never the command line for a step the
  cockpit has.
- **The refusal in words.** `migrate`'s refusal for a unit with no `[unit.oracle]` reads
  "u-checksum has no test program yet: make one first (`harness gen-driver u-checksum`, or Make
  the test program in the cockpit)"; the other shapes (a kind that is not differential, no
  driver, no crate name) say what is missing in the same words. The status line and the chat's
  outcome line show that sentence.

**Dialogs that stand out.** A terminal has no opacity; it has colours per cell:

- **The backdrop.** While a dialog, a menu or the help is open, every pane behind it is drawn in
  one new role, `backdrop`: the label grey (248 / 242 in the designed themes; `bright black` in
  the terminal theme, `dim` in mono), no bold, no state colours, no reverse — the page keeps its
  shape, the dialog holds every bright thing.
- **The panel.** The dialog's cells get a background in a second new role, `panel`: one shade off
  the page in the designed themes (235 on dark, 254 on light), none in terminal and mono (the
  backdrop alone does it there). Its border and title in the section role, bold; its body in the
  text role; the question (the title repeated when it does not fit) bold; the `Command:` line in
  the label role, not bold; the armed button in the accent role reversed, the safe button plain
  reversed. The same for menus (border, title, the recommended item in the accent).
- Both roles are overridable in `cockpit.toml` like every other, and the contrast test covers
  them (backdrop text against the page, text against the panel).

**Panes that fit.** Widths follow the content, within limits:

- **The Files / Project pane** is as wide as its longest row needs — the fold mark, the name, two
  spaces, the state word or the count — measured over the rows it holds now, clamped between
  30 and a third of the screen. The pane's title shortens the path before the tool's name, never
  the name (`…/lzg-map · tool t-benchmark`). A name that still does not fit is cut in the middle
  (`u-check…sum`), never the state word. The counts column (`✓0/4`, `+4`) moves into the state
  column's place only on group rows, where there is no state word.
- **The chat column**, with the focus, takes half of what the Files pane leaves (today's rule);
  without it, the larger of 64 and a third of the leftover.
- **The View** keeps at least 80.
- `files_width = N` in `cockpit.toml` fixes the Files pane's width (within 24 and half the
  screen); absent, the content rule.
- Goldens at 100, 120, 200 and 280 columns.

**Tests.** The journey line on each screen and its fold; the unit state words; the driver state
read from a plan with and without one; `Act::GenDriver`'s dialog, argv and outcome (synthetic
harness, as migrate's tests); `harness_gen_driver` in harness-mcp (listed, shaped, refused when
busy, like `harness_migrate`); Migrate greyed with its reason and the Next step on a driverless
unit; the refusal's words; the backdrop and panel styles per theme and the contrast test; the
pane widths at the four sizes and with `files_width`. The chat's brief changes, so the live chat
tests are the person's to run once.

### 9.5 Explain anything: the hint line and the explanation card; dialogs in one breath; the chat as a conversation (2026-10-20)

The person, after their first piece moved through the cockpit (u-checksum done, asked in chat;
u-lzgmini's test program being made): "it would be nice to get to tooltips quickly, from a user
perspective, on what something means — like how that new file for checksum was created, why a
duplicate is created". And: easy, fun, intuitive. A terminal has no hover, so a tooltip is two
things: a line that is always there for the selected row, and a card one key away.

**The hint line.** The status line under the panes (today `Ready — ↑↓ to choose a row, Enter for
what you can do`, then `Ready.`) says, whenever nothing is running and no notice or `Last:` stands,
what the selected row *is*, in one sentence that fits the width: the row's meaning, not its state
word again. Examples, each the whole sentence:

- a unit, `◇ u-lzgmini no test program`: "u-lzgmini is one piece of the program: 2 functions in
  src/extra/lzgmini.c that move to Rust together; it has no test program yet."
- its `crate` row: "The Rust for u-checksum, written by try a-fbbe (asked in chat); the C stays
  beside it so the judge can compare the two."
- a try row, `✓ a-fbbe green in use`: "A try: the Rust a model wrote for u-checksum; green means
  every check passed; in use means it is the unit's Rust now."
- `· u-encode stays C`: "u-encode calls u-checksum; in this version the judge tests each piece
  alone, so a piece that calls other pieces stays C."
- `⊖ decode.c not part of this tool`: "decode.c is in the project, but t-benchmark never calls
  into it: the map followed what benchmark.c links and this file is not reached."
- `· lzg.h header`: "A header: declarations only; nothing to move."
- `Features (none yet)`: "Your own checks of what the program must keep doing; none written yet."
- `Speed — not set up`: "How fast the program runs with its Rust against the C, on workloads you
  name; none named yet."
- the tool row `lzg-map · tool t-benchmark ✓1/4`: "t-benchmark is one program of lzg-map, built
  from the files below; 1 of its 4 pieces is in Rust."
- `◂ Back to the project view`: "The project's other programs and their decisions."
- a folder row: "src/lib/: 2 of its files are pieces of this program; the rest are not part of it."
- a check row under a unit: the check's words (`same outputs as C`) and one clause on what it
  proves.
- on the Project view, a program row: "t-unlzg: a program the map found (src/tools/unlzg.c has a
  main); it needs a decision before it can be accepted."

The first screen keeps `Ready — ↑↓ to choose a row, Enter for what you can do` until the first
move. The `Last:` line and notices keep precedence as today; a menu's focused greyed item puts its
reason there (below). One module, `explain.rs`, holds one function per row kind; a test walks every
row of the zopfli and tractor fixtures and the Project view's rows and asserts each has a sentence,
under 160 characters, with none of the internal names §9.3 banned.

**The explanation card.** `i` (and **What is this?**, the last item of every Enter menu) opens a
card titled with the row's name — three to eight short lines: what it is; where it came from
(which act or try made it, asked by whom); why it is there, when that is the natural question
(why the C file stays when its Rust exists; why a try is a separate folder; why a file is not part
of this tool); what can be done with it next (the menu's recommended item); and where its files
live (`Details: c` when a command made it). Esc or `i` closes it. It is drawn like a dialog
(panel, section frame), without buttons. The same module writes it, from the same facts, so the
line and the card never disagree; a test asserts every row kind has a card and no card holds a
banned name. In a dialog, `i` opens the act's own card (what the act does at length, what it
reads and writes, how long it takes) — which is where the dialog's prose goes:

**Dialogs in one breath.** An act's dialog body is at most three lines of prose before the
command: what happens, in one sentence ("Scans t-benchmark's C files and notes what changed");
what it writes, in one line; and, only when it applies, one line on cost ("Uses a model; can take
minutes") or on the chat ("Asked in chat by claude-fable-5-1; it answers the model's turns here,
up to 4"). Everything else — today's "Nothing is accepted without you", the sandbox note, the
ledger paths — moves to the act's card (`i`). The command stays, whole, last, in the label
colour: it is the one thing a careful person checks. The buttons' row is unchanged.

**The chat as a conversation.** The chat pane keeps its tool-call lines (the clearest text on the
screen) and loses the narration around them: consecutive reads fold into one line (`· read the
project's status and unit u-lzgmini — done`); the three lines around an act (`asks: …`, `you ran
it: …`, `… — awaiting the chat's answer to turn 1`) become two (`asks: Make u-lzgmini's test
program` and `running — the chat answers turn 1`, the second updated in place through the turns
and ending `done` or the outcome in words); the cost line stays. The chat's brief asks it to say
what it will do in one line, not a paragraph, and to answer in at most four short lines unless the
person asks for more — the tool lines already show the work.

**Menus stay narrow.** A greyed item shows its label only; its reason goes to the hint line while
it is focused (and to the notice after choosing it, as today). The recommended line stays. A
menu's width is then its longest label, which fits at 100 columns.

**Tests.** The hint line for every row kind (the walk above); the card for every row kind; the
dialog bodies of every act at most three prose lines before `Command:`; the folded chat lines; a
greyed item's reason on the hint line; the `i` key in every mode where a row is selected; the help
and the key bar name `i`. Docs: the cockpit topic (the hint line, `i`, the shorter dialogs),
TUTORIAL's keys table, the guide's quoted screens where the Ready line or a dialog body changed
(the gate stays green), SCHEMAS's mirror.

**As built (2026-12-01): Make it faster.** A slower piece whose Rust a model made offers **Make it
faster — ask in chat** under the model line, as **Make the test program — ask in chat** does: it
types `Make u-lz4hc faster.` into the chat, the chat calls `harness_steer` with `speed: true`, and
the request line reads `Make u-lz4hc faster from a-2743 — a model call, answered here in chat`;
its dialog is titled `The chat asks: Make u-lz4hc faster from a-2743?` and shows the
exact `harness migrate u-lz4hc … --from=… --steer-speed --requester=chat`; `i` there is the act's
card (what the model is told, what guards it, what it costs, what comes after). Greyed items and
the Next lines of the path after it follow the screen rules of §9.3–§9.5; the full list is in
docs/SPEED-BUDGET-DESIGN.md, "As built: step 2, the cockpit".

### 9.6 A model proposes the features and the workloads (2026-10-20)

The person, at the end of t-benchmark's journey with no features yet: "it would be good to have
the option to allow a model to write the feature and workload test" — and, for someone who has
no idea what they are doing, as a way to learn what one is. Their screenshot: asked for an
example features file, the chat could only decline (it may not write files, and its brief holds
neither file's syntax). The shape that fits is the build configuration's (§9.1 Write the build
configuration, docs/PROJECT-MAP-DESIGN.md's `config.proposed.toml`): the model writes a
*proposal*, the cockpit opens it in the person's editor as a draft, and nothing is checked until
the person saves. Writing stays the person's; proposing is the model's.

- **Two items.** On the Features row (and on the Features view's heading), under the model
  separator: **Propose features — ask in chat**; on the Speed row: **Propose a workload — ask in
  chat**. Each types its question into the chat, as the Project view's items do (§9.1): "Propose
  features for t-benchmark: what a person does with it and can see the result of" / "Propose a
  workload for t-benchmark: a run long enough to time, with a real input". Greyed with its reason
  while the chat cannot be used, never recommended by the Next step unless the Features (or
  Speed) row is the Next step's row and the chat is on — then it is the recommended item, before
  **Write your features file**, with "· uses a model" after its reason, as §9.1's one rule.
- **What the chat does.** It reads what it already can (`harness_status`, `harness_unit`, the
  program's `main` and its options through the cockpit's source reads — add a read tool
  `harness_program` giving the tool's main file, its exported symbols and the map's words for
  it, if the existing reads do not already serve the main file's text), writes the proposal with
  a new harness-mcp tool, `harness_features_propose` (`text`: the whole file in `features.toml`'s
  syntax) or `harness_workloads_propose` (`text`: `workloads.toml`'s), and then tells the person,
  in one sentence per scenario, what each one checks and why it chose it. The brief gains both
  files' syntax (docs/FEATURES-DESIGN.md §2.1 and docs/PERF-DESIGN.md §3.1, verbatim as rules),
  the rule of what a feature is ("something a person does with the program and can see the
  result of; each scenario one run of the whole program; three to six scenarios covering what
  the program is for, its options, and one wrong input"), what a workload is ("a run long enough
  to time, half a second or more of the C, with a real input in the project"), and that it
  writes a proposal the person edits and saves, never the file.
- **The tools write one file each and nothing else**: `migration/features/features.proposed.toml`
  and `migration/perf/workloads.proposed.toml`, after the same validation the save path runs
  (`harness_core::features` loader; the workloads loader) — a proposal that does not validate is
  refused with the loader's message, and the chat fixes it and proposes again (as the map's
  answer is refused by `project ask`'s validators). The file starts with a comment naming it as
  the model's proposal, the model and the date, and each `[[scenario]]` / `[[workload]]` may carry
  the chat's one-line why as a comment above it (the proposal text is the chat's; the tool only
  checks it). The tools are cockpit-mode tools: they run in harness-mcp's own process like
  `harness_map_answer`, and refuse when the target is not adopted, when `migration/features` (or
  `migration/perf`) is a symlink, when the text is over the file cap, and when a draft of the
  person's own is kept (the draft slot is theirs: "a draft of yours is kept — save or discard it
  first"). Never in a blind session (the `--cockpit` guard as for the map tools).
- **The cockpit opens the proposal.** When a proposal exists and there is no features file,
  **Write your features file** opens the proposal as the draft instead of the starter (the dialog
  says so: "The chat's proposal, 4 scenarios in 3 features, opens in nano: read it, change what
  you like, save"); when a file exists, the Features heading's menu gains **Edit from the chat's
  proposal…**, which opens the proposal as the draft against the current file's digest (saving
  replaces the file, as any edit). After a save the proposal file is removed (its text lives in
  the file now); the same for workloads with **Write / Edit your workloads file**. The Next step
  on a Features row with a proposal and no file: `Next: Read the chat's proposal — Enter, then
  Write your features file`. Everything after the editor returns is §7.2's flow unchanged
  (validation, the armed Save dialog, `harness features save --expect`).
- **For the learner.** The chat's reply names each scenario in a sentence; the proposal's
  comments repeat them in the file the person is about to edit; the Features view, once saved,
  shows each scenario's row as today. A learner's first features file is thus three good
  examples with their reasons, in their own editor, that they can change and save.
- **The command line** gets nothing new: a person on the CLI writes the file or runs `harness
  features map`; proposals are the chat's.

**Tests.** The two tools: listed in cockpit mode (COCKPIT_TOOLS gains both — the person rebuilds
harness-mcp beside the cockpit, as the out-of-date dialog says), refused when blind, on a
symlink, on a draft kept, on invalid text (the loader's message), accepted and written with the
header comment; the two items' greying, recommendation and typed question; Write opening the
proposal as the draft with the dialog's words; the proposal removed after a save; the Next step
with a proposal; the brief's syntax sections present. Docs: the cockpit and features topics, the
models topic (the chat can propose features and workloads), SCHEMAS (the two proposal files),
CHAT-PANE-DESIGN's brief summary, the guide where Part 8/9 quote the Features menu.

*Addendum (2026-10-21): the chat's fix of a scenario that cannot run, a file from the project as a scenario's input, and the brief's stability rule are docs/FEATURES-DESIGN.md §14; the **Fix the features file — ask in chat** item is specified there.*

### 9.7 A readable default: the theme chosen from the terminal's background; panes that look like places; fewer blue things (2026-10-20)

The person, two days into the colour work, with the terminal theme on a green-on-black profile:
"I still think the blue is hard to read … maybe we need to default to a different theme out of
the box? One that is easier to read, with contrasting text, and also makes the logical separation
of each area." The terminal theme (§9.2, their own idea the day before) hands the choice to the
terminal's sixteen colours, and on most profiles ANSI blue — plain or bright — is the one colour
with poor contrast on black. The designed palettes were contrast-checked for exactly this; they
were not the default because the cockpit did not know whether the page was dark or light. It can
ask.

- **The default theme is chosen from the terminal's background.** The precedence stays:
  `--theme`, `RUHARNESS_THEME`, `cockpit.toml`, `NO_COLOR` (mono). With none of them, the cockpit
  asks the terminal for its background colour before the first frame — the standard query
  `ESC ] 11 ; ? BEL` written to the tty once raw mode is on, answered within 150 ms as
  `ESC ] 11 ; rgb:RRRR/GGGG/BBBB` followed by `BEL` or `ESC \` (macOS Terminal, iTerm2, kitty,
  Alacritty, WezTerm, VS Code and most others answer; a terminal that does not simply stays
  silent). The answer's relative luminance under 0.5 → `dark`; else → `light`. No answer, or no
  tty: `COLORFGBG` when set (`<fg>;<bg>`, a background of 0–6 or 8 → dark, else light), else
  `terminal`, as today. The reply is read as raw bytes from the tty with a timeout, before the
  event reader starts, and a partial reply is drained so no byte reaches the keys. `--theme
  terminal` keeps today's behaviour for anyone whose terminal theme they prefer. The help's first
  page says which theme is on and why: "theme: dark (from your terminal's background — `--theme`
  or cockpit.toml to choose)".
- **The designed dark palette is now what most people see.** Its roles stand (§9.2, §9.4) and
  the contrast test stands; section 75 (a light blue, 7:1 on #1e1e1e) is what replaces the ANSI
  blue the person found hard. Nothing else in the palettes changes in this pass.
- **Panes that look like places.** In the designed themes each pane's top border row is a title
  band: the title's row filled across the pane's width with the panel colour (dark 237, light
  254), the title bold on it; the focused pane's band is the section colour with the title
  reversed (the tab-like look the chat's `View ─ Chat` strip already has). Unfocused borders stay
  the border role; the focused border the section colour, as §9.3. One blank column separates
  the panes. The terminal and mono themes keep today's titles (reverse for the focused one).
  The dialog and the menu are unchanged (§9.4's panel and backdrop).
- **Fewer blue things.** The section role is for pane titles and group headings only: `Files`,
  the View's title, `Units (n)`, `Features (n)`, `Speed`, `Programs (n)`, `Libraries (n)`,
  `Checks`, the piece card's `This piece`, `Where it stands`, `Functions (n)` and `Helpers (n)`
  (2026-11-21), the chat's title. Everything else that borrows it today goes back to plain text:
  the journey line's stage names (plain; the current stage in the accent, done ones in good, as
  §9.4), `Step 6 of 8: Test program` (plain, the stage name bold), `◂ Back to the project view`
  (plain), `▸ C source (…)` (plain), the `Features (none yet)` and `Speed — not set up` rows
  (rows, not headings: plain, the state word in the label role), the chat's `About:` line (label
  role). The colour-rules test gains the list of where the section role may appear, by screen,
  and fails on any other use.

**Tests.** The reply parser (`rgb:1e1e/1e1e/1e1e`, `rgb:ffff/ffff/ffff`, `rgb:1e/1e/1e`,
`#1e1e1e`, a truncated reply, garbage) and the luminance rule; the precedence with the query
mocked (flag, env, file, NO_COLOR, answer dark, answer light, no answer with and without
COLORFGBG); the live query behind a test that skips without a tty; the title bands' styles per
theme (goldens: the style goldens gain the focused and unfocused bands); the section-role
allow-list. Docs: the cockpit topic (the default is chosen from your terminal; `--theme
terminal` for the old look; what the bands mean), README's flag line, TUTORIAL's colours
paragraph, SCHEMAS's mirror; §9.2's "terminal is the default" sentence gets a status line
pointing here.

### 9.8 Getting around: Space for the next step, a map behind `?`, one word per thing (2026-12-02)

**Status: designed, not built.**

**Seen.** In the person's first live run of the speed budget and Make it faster (2026-12-01
and 02) every screen read as designed, and they still had to ask at nearly every step which
row to select and which menu item to choose. Their words: "it's still a little confusing on
what and how to navigate it"; they want clear documentation of what things do, "simply
stated and not overly verbose", guidance in the tool, or both. An inventory taken from the
code the same day says why: the Next line says what to do, but 44 of its sentences carry
no act, and many name an act that lives on another row's menu (Measure the C again on the
Speed row, Make it faster on the piece, the re-check on the tool row, Resume on the try);
one act goes by several names (Accept, "Replace …'s verified crate", "Go back to"; "Rust"
on the tree and "crate" in the menus; "piece" on screen and "unit" in the Help); words
such as "verdict", "hand-off", "facts" and "ledger" appear with no card that explains
them; two cards say Enter does something it does not; the Help's first page lists keys
and three marks, and the map of what the rows are is nowhere.

**The rule this pass adds: the person never has to know where an act lives.**

1. **Space does the next step, from anywhere.** (First written as `n`; changed before the
   build: `n` already means "no" in every confirmation, so a second press would have
   cancelled the dialog the first one opened.) Space does the step of the Next line on
   screen: it goes to the row that step belongs to and opens that act's own dialog; when
   the step is a choice between acts, it opens that row's menu on the recommended item.
   Nothing runs without the dialog the act already has. Clicking the Next line does the
   same. The Next line ends with `— press Space`, and `Space next step` is the first entry
   of the hint bar.
   - **Every Next line has a step.** A row with something to do names its own. A row with
     nothing to do says so and then names the tool's next step (`Nothing to do here — next:
     accept u-lz4hc's faster try`), and Space takes it. So pressing Space moves the person
     forward from any row; only when the whole tool has nothing left does it say so.
   - **No Next sentence may point where Space cannot go.** "open it under Pieces" and
     "Enter on the Speed row" become destinations Space reaches. A test walks every row
     kind and state and fails on a Next line without a step.
   - **The tool's next step covers the whole journey**, the steps after a faster try
     included (accept it, re-check, measure the piece, measure the program): today the top
     row does not show the two measure steps.
   - Enter and the menus stay as they are: Space is the guided path, Enter the free one.
2. **`?` opens a map, one screen.** What the left pane lists and what each kind of row is,
   one line each, with what can be done there; then the six keys that matter (`↑↓`, Enter,
   Space, Tab, `i`, `q`). Everything else stays behind "more".
3. **One word per thing, one label per act.** A table fixes them (Accept, Re-check, Measure,
   Rust, piece, try, the judge's check) and the menus, Next lines, cards and Help follow
   it. "Replace …'s verified crate with" becomes "Accept a-… in its place"; "unit" and
   "crate" leave the screen; "verdict", "hand-off" and "facts" are either replaced by the
   screen's words or explained on the card of the row that shows them. The two cards that
   misstate Enter are corrected.
4. **A menu says what its highlighted item does**, in one plain line under the menu, for
   every item.
5. **One page of documentation** (`docs/topics/cockpit.md`, rewritten to a page): the same
   map as `?`, then the journey in its eight steps, each with what the screen shows and the
   one key. No more.

**Proof.** After the build, a newcomer walk on a copy of lz4 with the headless driver
(`devtools/cockpit-drive`): an Opus agent that has read only the new page takes a tool from
its state to "nothing to do" by pressing Space and answering dialogs, and reports every
moment it did not know what to do. Then the person's own look.

**Order.** (a) Space, the step on every Next line, the tool's full next step, the hint
bar. (b) The map behind `?`, the vocabulary table applied, the menu's line, the two cards,
the page. (c) The newcomer walk and its fixes.

**As built (a): Space (2026-12-02).** Point 1 is built; points 2–5 are not.
- `Space` in the Files and View panes, of a tool's screen and of the Project view, and a click
  on the `Next:` line, do the line's step (`App::space`). Each `Next` sentence carries its step:
  the act (`Advice.action`), the row it lives on when that is another row (`Advice.at`), or that
  it is a choice between the row's acts (`Advice.choice`: the row's menu, recommended item
  first). An act not on the row's own menu is looked for on the piece's row, then the tool
  row's. A jump is the ordinary jump (Esc comes back) and moves the keys to Files, as a followed
  link does; at most three rows away, then it stops on the row reached. A greyed act says its
  reason, as choosing it does. While a command runs, `Space` says `a command is running (one at a
  time)`. In the chat it is typed; in a dialog, menu or overlay it keeps what it did; `PgDn`
  pages the View.
- A row with nothing to do says `Nothing to do here — next: <the tool's step>` and `Space` takes
  that step from the row it lives on; the whole tool done, `Nothing to do — this tool is done as
  far as this version goes`, also as `Space`'s notice. The line ends ` — press Space` (the hint's
  style) whenever `Space` has a step and nothing runs; `Space next step` leads the hint bar
  (after `x cancel` while a command runs); the first Help page of both screens says `Space   the
  next step, whatever it is`; a card's last line is the Next line with its suffix.
- **The tool row's order**, every step a row below shows: nothing scanned → Scan; files changed →
  Scan; no plan → Make the plan; a piece's records being written (says so); a piece's C changed →
  Refresh the plan; a piece needs attention → that piece's step; a piece failing → that piece;
  features not mapped → Map the features; pieces behind the program as it stands → re-check them
  together; a piece whose features are not checked → Re-check it; a green try on a piece with no
  Rust → Accept it; a faster or changed try over the Rust in use → Accept it; **a piece whose Rust
  changed since its speed was measured → Measure that piece** (new; here, so the Make it faster
  round finishes before a new piece moves); a piece waiting for an answer → that piece; the chat
  answering a piece (says so); the next piece to move → its test program or its Rust; no features
  file → Write your features; no workloads file → Name a workload (on the Speed row); **the
  Speed row's own step, any of them** (new: the program behaving differently, over the budget →
  the piece that costs it, more runs, not sure, not judged, the program as it stands out of date
  → Measure the program, the C measured on a busy computer, a piece raised → that piece: accept
  its speed or make it faster, no budget set), said `Speed: …`; **any piece in Rust whose own
  line still asks a step** (new: behaves differently, a faster try that failed, its accepted speed
  lapsed, never measured), named `<piece>: …`; then done.
- Sentences exempt from the rule (they only report; `Space` says `nothing to do now — the Next
  line says why`): a harness command writing a piece's records (`… is being accepted — nothing to
  do`, `… is being re-checked …`, `… records — nothing to do`, `nothing to do — wait a few seconds
  for it to finish`); `measuring speed — …`; the chat answering a piece; `waiting for your answer:
  <file> — write the reply there, then …` when the answer is written in a file first (the command
  line's try, a test program's hand-off; this session's own try goes to the try's Resume); `a try
  has not finished — it may still be running elsewhere`; the command-line way while the chat is
  off (`… (the chat is off)`) or the chat unavailable with no connection problem to check; a crate
  changed outside the harness or a missing verdict (`… harness override …`: restore or record it
  outside the cockpit); `… change its Rust as said below` (no outputs to compare; the change is
  the person's, in the words below).
- Wording: the *where* left the sentences that `Space` now reaches — `press Enter and choose X` →
  `X`; `— Enter on the tool row`, `— Enter on the Speed row`, `(on the Speed row)`, `(Enter on its
  top row)`, `— Enter on its row`, `— Enter`, `: Enter`, `— open it under Pieces`, `— open it`,
  `open it, ` and `— open {first}, then Re-check with the judge` dropped; `open its try and choose
  Resume` → `choose Resume`; `press Enter to go back to it` → `go back to it`.
- Deviations: a row's own nothing-to-do sentence is replaced, not kept beside the tool's step (an
  earlier Rust's `Go back to …`, `over your budget … by a piece you accepted`, `it stays in C`):
  the View and the card still say those. Rows that had no Next line now have the nothing-to-do
  one (a folder, a header, a file no piece owns, a Features row of a program without one main).
  Over the budget with no piece slower alone is now a choice on the Speed row (Set the speed
  budget… recommended); `measure again when the computer is quiet` carries Measure speed. The
  Help's long key list is unchanged: it never described Space.

**As built (b): the words and the map (2026-12-02).** Points 2–5 are built.
- **The vocabulary, as applied** (menus, Next lines, greyed reasons, dialogs, cards, the Help,
  the hint line, notices, the tree; internal names, `--json`, the chat's tool results and the
  Log's raw lines unchanged):

  | Was | Now |
  |---|---|
  | `Replace u's verified crate with a-x` | `Accept a-x in place of the Rust in use` (dialog: `Accept a-x in place of the Rust in use?`) |
  | `Accept a-x into u` | `Accept a-x` on the try's row; `Accept its try a-x (opens it first)` on the piece and its Rust, `Accept its try a-x in u (opens it first)` on a file or function; dialog `Accept a-x as u's Rust?`; activity `Accept a-x as u's Rust` |
  | crate (`Hand edit its crate`, `verified crate`, `… crate holds code …`, `the crate changed …`) | Rust (`Hand edit its Rust`, `the Rust in use`, `its Rust changed outside the harness`) |
  | unit (the Help) | piece (`Measure this piece's speed`, `harness migrate <piece>`, `harness override <piece> <folder>`, the skip reason `this piece's files are not part of the program`) |
  | verdict | check: `its last check is out of date`, `its record and its last check disagree`, `its last check was not made on this computer`, `its last check's record is missing`, `never changes a check's result`, `no check for what is shown` |
  | hand-off | `waits for an answer`; the Help and the map's dialogs: `a question the harness poses for a model to answer`; dialogs: `the chat's — it answers the model's questions` |
  | facts | scan: `the scan is missing or out of date — Scan the project first`, `not scanned`, `the scan predates <file>`, `not in the scan` |
  | ledger | `the project's records (the `migration` folder)` once in the Help, then `the records` |
  | `oracle-latest.json` in sentences | `its last check's record` (Next line, greyed reason, the Re-check dialog) |
  | steered, `steer ← a-x`, `done (steered)` | `note ← a-x`, `in use (with a note)`, `done (changed with a note)` (short form `done`), `from try a-x (changed with a note)` |
  | `Turns: 1 translate → green · …` | `Answers from the model: N` (`(k of them repairs)` when any) |
  | raised (the budget) | `asks for a decision` / `needs a decision` / `shown as needing a decision` |
  | executor layout | `its Rust is not in the two files a hand edit changes (src/logic.rs and src/ffi.rs)` |
  | the program as it stands | kept; the Speed card says `the program with every accepted piece in Rust` |
  | Measure labels | `Measure speed`, `Measure this piece's speed`, `Measure the program as it stands`, `Measure the C again`, each `… again with 31 runs` (`Measure u's speed again with 31 runs` on the Speed row) |
  | Re-check | `Re-check with the judge` (act name too); `Re-check the N pieces not yet checked` (menu, Next line, dialog, one function) |
  | `Ask in chat…`, act `Ask a model` | `Ask a question — ask in chat`; act and dialogs `Ask in chat` |
  | `Write your features`, `Name a workload for Speed` (Next) | `Write your features file`, `Write your workloads file` |
  | `kept edit` (Help) | `kept hand edit` |
  | map, two things | each card says which it is and names the other |
  | `harness override` | kept only in the sentences that send the person outside the cockpit; the card of a piece or its Rust needing it says what it is for in two sentences |

- **Words beyond the table**, same spirit: `Promoted …`/`Promoting … rolled back` → `Accepted a-x as u's Rust`/`Accepting a-x rolled back`; `never promotes it` → `never accepts it`; `bound to superseded inputs — re-run migrate / it cannot seed` → `made for an older version of its C or plan — a new try is needed / it cannot be changed with a note`; `perf measures a plan of at most N units` → `pieces`; preflight's refusals (`ledger`, `crate`, `unit-and-file pairs`) → records, Rust, piece-and-file pairs; the folder and function cards no longer misstate Enter.
- **Exempt sentence**: the Help's `Words: a piece is a unit in the commands and files; a try is an attempt.` (it maps the screen's words to the commands'). The `harness override` sentences hold no banned word.
- **Point 2, the map.** `?` opens `Where things are`: two lines on the panes, Space and Enter, one line per kind of row with the project's own names (the tool row, Pieces, the first piece, its Rust, its first try, Features, Speed, folders and files; on the Project view: Map the project, Programs, a program, a tool, Libraries, a decision), the four marks and the keys that matter. `↓ more` opens the long page, which now starts with the theme and `files_width` lines (and on the Project view the state glosses and what mapping does).
- **Point 4, the menu's line.** Each act's line sits beside its label (`Act::about`); every other item's in `menu::about`, beside the `Action` enum. The status row under the panes shows the highlighted item's line (a greyed one keeps `label: why`; `Why not:` on Enter stays).
- **Point 5, the page.** `docs/topics/cockpit.md` is one page; the rest moved to `docs/topics/cockpit-reference.md`.
- Deviations: the chat's tool results share two sentences with the screen, so they keep their
  words (`no facts — run …` as a snapshot's note, `perf measures a plan of at most N units`); the
  dialogs' `Writes:` lines keep their file paths; `done (changed with a note)` shortens to `done`
  in a narrow tree (its mark says the rest); there is no plain-ASCII glyph set, so the map's
  marks are the one set every theme draws; harness-core's `an Accept … was interrupted — Re-check
  u (or run harness verify u)` keeps its command; the map's key line takes two rows at 80
  columns; `Ask in chat…` became `Ask a question — ask in chat` so all three end alike.

**As built (c): a frame only when something changed (2026-12-02).** An idle cockpit drew the
whole screen about 16 times a second (the loop drew on every pass, then waited 60 ms for input):
on a person's 219 × 72 screen with the tree unfolded, 30 to 39 % of a core for hours, and a noisy
neighbour on the machine its Speed measurements time. The loop now draws only when the frame
could differ (`crates/harness-tui/src/frames.rs`): the first frame; any input read (a key, a
paste, the mouse, a resize); a finished load handed to the screen; the chat's output or a change
of its state; a child's message or its end; a command carried out, or the chat's waiting Continue
taken; a frame that rebuilt the tree's rows (drawn again from them, as the next frame always
did). Besides those reported changes, each pass compares the screen's *face*, the values that
move without one: the notice (posted or expired), a read under way, a running command's spinner
step (every 100 ms; its seconds change with every tenth), the chat's "thinking N s" and the
heartbeat's seconds, the `Last:` line's five seconds, the Log view's row count and its live row's
wall clock (once a second), an open dialog's state line and buttons (armed, seen, too small,
"Too soon", shown armed, "· or click" after the one-second settle), a chat request's settle.
The arming rules are unchanged: `arm` still runs on every pass after the frame check, so a
dialog arms 300 ms after the frame that showed it whole and the next pass draws "ready". The
input wait stays 60 ms while anything may come without a key, and is 250 ms when no command,
chat process, read, dialog or waiting Continue exists (a key still ends it at once). The
tree pane's width keeps its widest row on the app for frames due only to a clock; every other
frame measures the rows as before, and only the rows shown are drawn. Measured on a copy of
lz4-map, tool t-lz4cli, tree unfolded, Speed row selected, 219 × 72, `--no-chat`, debug build:
before, 4.18 s of processor time in 20 s (21 %; `top` read 18–24 %); after, none measurable in
20 s (`top` 0.0 %), 0.01 s in 10 s with a dialog open and armed. Not proven here: the person's
long chat transcript (`--no-chat`). A running command draws one frame a second (its spinner
steps with its seconds counter), where it drew about 16: the cockpit is open while it times
the person's programs.

**As built (d): fixes from the newcomer walk (2026-12-02).** A newcomer who had read only the
one-page guide took a copy of lz4 to "Nothing to do" with Space in nine minutes and wrote down
every hesitation; the triaged findings, one line each:
1. A comparison row names the C time it was compared with: `CPU 2.46 s against 2.35 s · 6.93 MB ·
   slower 4.5 % (4.2–4.9 %)`; narrowing drops the memory, then `against …`, the CPU time, the
   interval, never the answer; the Speed card says the percentage comes from the processor's own
   count of work.
2. Accept its speed: `Today: 17 % slower on hc9-big, 4.9 % on hc12-big.` / `It is asked about
   again only if it measures clearly worse than 19 % and 6 %, or its Rust changes.`; the accepted
   line reads `accepted as it is on <day> (asked again above …)` (the CLI's too).
3. Estimates: the C's clock time is the least of its stored rows' (a C-alone row measured on a
   busy computer read 3.40 s for 2.27 s), a crate already built counts 2 s (was 15 s, counted
   eight times for the program as it stands), a first exec 5 s (was 10 s): 132 s and 44 s now
   estimate 145 s and 50 s (were "about 5 minutes" and 74 s).
4. A piece the plan set aside reads `⊘ set aside` on its row; its step line and card give the
   plan's reason, worked out from the plan and the scan (its files belong to another piece, are no
   longer part of the program, or its functions moved with the pieces that use them); the step
   line no longer says "holds main" for every piece without stages.
5. The tool's header: `8 in Rust — none checked on this computer yet` (those pieces no longer also
   counted as needing attention); the Project view: `8 in Rust, to re-check here`.
6. A check made on another computer reads `green, but not made on this computer`; its Next line
   `Its last check was not made on this computer — Re-check with the judge`. Commands removed
   where a cockpit act does the same (the contradiction's `state status`, the interrupted
   Accept's `verify`, Measure's `perf init` blocker, the Speed heading's `scan`); kept where none
   does, and named in the word scan's exemptions: `harness override`, the model steps while the
   chat is off, `project map --adopt`, `project ask` with the chat off, a Re-check of code the
   cockpit did not record, a new try for a piece in Rust, the Help's routes.
7. The tree says `done` (`done (edited by hand)` after a hand edit); where the Rust came from is in
   the piece's View (`from try a-f021, made in a speed round` …); try tags read `from a-2743, a
   speed round` / `from a-d493, with a note`, the try's card saying what that means.
8. Tries are listed newest first: the record holds no time, so by when each try's folder was made
   (whole seconds), then by the chain of "from" links, then by id; the try in use reads `in use`.
9. `Measure the program as it stands — it was last measured before u-lz4hc's Rust changed`.
10. While a measurement started here runs: `Measuring the program as it stands — its rows appear
    as each finishes` (the C alone, a piece's speed likewise).
11. `Nothing to do — every piece that can move is in Rust and checked; 2 stay in C (i on each
    says why)`.
12. The project's next step prefers an accepted tool with something to do (`Open tool t-lz4cli —
    8 pieces to re-check`) over accepting another program; an accepted tool selected, the Next
    line is `Open tool t-lz4cli`.
13. The page and the tool's card: Space opens the tool; Enter shows what else can be done with it.
14. A menu Space opens starts `Two ways to go on — choose one:` (`More than one way …` otherwise);
    the page and the map say Space may open a menu.
15. The page: `Nothing that builds, measures or changes your Rust runs until you confirm a
    dialog.`; the budget picker's first line says where the program is now.
16. Stop accepting its speed says what will happen (with a budget, only going over it asks
    again); a slower piece within the budget says so on its card.
17. The Speed row's full words were drawn at the View's end, below the pane on a real screen:
    they now open right under the focused row, the scroll keeping both in sight.
18. Make it faster with the chat off: greyed `the chat is off — to use it, quit (q) and start the
    cockpit again without --no-chat`; a greyed item's line says what it does, then `Not now: …`
    (its `label: why` when the two rows cannot hold both); `i` on an act in a menu opens that
    act's card.
19. Going back to an earlier Rust: the button reads `Go back`, the label and `Last:` line `Go back
    to a-d493`; refusals name a try by its short id.
20. A try that is not in use shows none of the piece's speed or acceptance lines.
21. The map lists every mark a tool's tree draws (pieces, features, files), in two lines on a
    160-column screen (the map widens to 150); narrower, the pieces' marks and `↓ more`.
22. The map says what the judge is; "holds main" became `stays C (the program's start)` and `it
    holds the program's starting point, which stays in C in this version`; a feature's card says
    `7 pieces run when this feature runs; 6 are in Rust and it still behaves the same`; the Speed
    heading lost `(not checked here)` (its card explains); `built the way the judge builds them`;
    `measures clearly worse (beyond the run-to-run noise)`; the old test program's sentence
    rewritten; the Help's long page says Speed and the judge's check; the checks overlay shows the
    plain names, one sentence each on what the check proves, the internal name in the detail, and
    the check's day in its title.
23. The Log's plain view shows each check once and folds a measurement's timed runs into one
    line; the raw view and the log file are unchanged.
- Not done: the Project view's tree row keeps `⚠7 ✓1/8` on the tool row (its counts are files'),
  the code pane's `the scan predates <file> — run harness scan` note (not a Next line or greyed
  reason) and the core's CLI words for `holds main` (`state status`).

**As built (e): popups read like the panes (2026-12-02).** The person, on the map behind `?`:
nearly all of it one colour, the two main keys apart from the others, no group named, the
legend's marks not in their screen colours. The popups now follow the panes' scheme
(`crates/harness-tui/src/view/popup.rs`), in five lines:
1. Each group under a bold heading in the section role, its lines indented under it.
2. A key in the accent (bold); its meaning plain.
3. A mark drawn by the tree's own `glyph_style`, its word plain; a name or a label (`Now:`,
   `Its Rust:`, `Writes:`, a check's day, a speed word) in the label role, what it says plain.
4. A card's three parts: what the row is (plain), its labelled lines, then the Next line as the
   pane draws it, a blank row between them.
5. In mono the headings' bold and the indentation carry the grouping; nothing relies on colour.
- **The map** (both screens): its name moved to the frame (` Help · Where things are `); the
  opening lines; **Keys** (`Space` and `Enter` on their own lines, then `↑↓ Tab i L Esc ? q` in
  aligned columns, four across at 80, fewer when narrow; `? this map` is new); **Rows** (on the
  Project view **What the list shows**), each name in the label role at its tree depth, the
  Project view's `⚠` in its colour; **Marks** with `↓ more: all marks` beside the heading,
  aligned columns, three rows of all 24 marks on a wide screen. A blank row between the groups
  when the screen has the rows for it (not at 80×24, where it fills 20 of 20).
- **The long page**: keys in the accent, legend marks as the tree draws them, the skip reasons',
  speed words' and routes' terms in the label role, `Other routes for model work:` a heading.
- **The checks** (`v`): `✓`/`✗` in the state colour, the name bold, what it proves plain and
  indented four; `not run:` in the attention colour; a failed check's detail in the attention
  colour; the title's day in the label role (not bold).
- **Menus**: a choice Space opened has its `… — choose one:` as the heading; `↳ recommended:` in
  the accent with its item (the colour rule counts the two as one), the reason in the label
  role; under the menu, `Not now: …` in the attention colour — the two status rows that carry a
  menu's line are kept out of the backdrop, as the key bar is (they are the menu's own).
- **Dialogs**: a labelled body line's label in the label role (`Writes:`); words, command, state
  line and buttons unchanged.
- **The Next line in the chat**: with the keyboard in the chat its ending reads ` — Tab to the
  list, then Space` (Space types there); the hint bar shows `Space next step` only in the panes.
- Not made to fit: `Takes about N s …` is a sentence, not a label, and stays plain; the model
  separator already said `Uses a model — can take minutes`; some cards repeat their Next step in
  a line above it (`Its speed: … — accept it as it is, or change its Rust.` over `Next: … accept
  it as it is, or Make it faster`): their words were not changed here. The one-accent rule holds
  on every screen but the map and the long page, where every key is in the accent.

**As built (f): the checks in groups, the card in columns (2026-12-03).** The person's look at
three popups on the lz4 project: the checks of a piece with 8 judge's checks and 28 scenarios were
one flat list of 36 two-row entries, three of them all named "whole program", 26 ending "(its
feature does not run this piece's functions)", and the selected check's detail at the very bottom;
the piece's card was nine wrapped lines of prose; `?` in the chat typed a question mark. Now:
- **The checks** (`v`): groups under bold headings, a blank row between — `The judge's checks`;
  then, when the features map is current and complete and the record used today's features file,
  `Your scenarios that run this piece (N)` and `Your other scenarios (N)` (under the second, once:
  `Their features do not run this piece's functions; each still has to pass.`; a failed one there
  still warns on its row, `yet it failed: the map may be incomplete`), otherwise one `Your
  scenarios (N)` with why they are not split (`map out of date`, …); `Your scenarios that could not
  run` last. What a scenario proves is said once, under the first scenarios' heading. Each entry is
  one row where it fits: the mark, the name bold, then its words from a common column (a
  whole-program run names its sample, `on sample_rand.bin`, the sentence only on the first; a
  scenario its feature and command line). Failed first, then not run, then passed; the overlay
  opens on the first failed check. The selected check's record sits right under its row, labelled
  `in the judge's record (<its name there>):` — the record's own words, not reworded; ↑↓ keep it in
  view, PgDn and PgUp still scroll.
- **Cards** (`i`): from 60 columns the labelled lines are two columns, the label (no colon) padded
  to the card's widest (at most 20; a longer one on its own row), its text wrapped under itself;
  narrower, `Label: text` as before. Lines that could take a label now have one: `Calls`, `The C`,
  `Your C files`, `This C`, `This file`, `Each piece's steps`, `The program itself`, `The speed
  budget`, `Accepting it`, and `Where it came from: not recorded`.
- **`?` in the chat**: on an empty line it opens the map and types nothing; after words it is a
  question mark. `F1` still works.
- **The piece's Speed line**: `Speed: slower 17 % on hc9-big (14–18 %) · 2 of 2 workloads` on one
  row when it fits (` · ` before a count with no range), else two rows, the second under the words
  after `Speed: `.

**As built (g): the checks' box at a large screen (2026-12-04).** The person's look at the three
popups of (f) on a 248×97 terminal. The checks' box was 85 % by 80 % of the screen whatever it
held (208×77 for 47 rows), the page behind it stayed bright where every other box greys it (one
line of the pane read on beside the box), and three scenario names past 24 columns broke out of
the name column; the map's own row (`lz4-map · tool t-lz4cli`, 23 columns) did the same. Now:
- **The checks' box** is as tall as its rows, its top where the tall box's was (↑↓ never move the
  frame's top), and at most 140 columns wide. Its name column takes the longest name up to 24
  columns, or a quarter of a wide box up to 40.
- **The backdrop** (§9.4) is drawn behind every box: the checks, the diff and a note's as behind
  a dialog, a menu, the help and a card.
- **The map's name column** takes names up to 28 columns in a wide map (22 below 100 columns).

**As built (h): a program file that did not compile is a row (2026-12-08).** cmark's first map:
both `main` files stopped at `cmark_export.h`, which cmark's own build makes, and their rows
(`✗ src/main.c  did not compile`) could not be selected, so the reason was only in the details
log while the Next line said to write the build configuration, which no flag can fix. Now:
- **The rows** are selected with ↑↓ and the mouse like any other (drawn as before). The pane
  shows the file, `✗ did not compile`, why in words ("It asks for cmark_export.h (src/cmark.h,
  line 6), which is not in the project: the project's own build makes it
  (src/CMakeLists.txt).") and, under **What to do**, the way out: make every missing header —
  the reported one and those a template makes (PROJECT-MAP-DESIGN.md §9, 2026-12-08) — by
  running the project's own build once and copying them into a folder such as `generated/`, or
  write them; then Map the project again. A compile error or a compile that did not finish
  keeps the advice about flags. `i` gives the same in the card's columns (Why, What to do,
  Then); Enter offers Map again (recommended), the build configuration, Ask in chat and What is
  this.
- **The Next line**, while no program compiled and a `main` file stopped at a header not in the
  project, names every header to add and the step after ("Add cmark_export.h and
  cmark_version.h to the project — its own build makes them (i says how), then Map the project
  again"; past three headers, the first two and "N more"). Its act is Map: Space goes to that
  file's row and opens Map's confirmation, so the person who left to add the headers comes
  back and presses Space. The journey line stands at Map. Once a program links, the Next line
  is as before.

**As built (i): the Next line says Enter once its request is typed (2026-12-08).** cmark's
loading again: Space on a piece typed "Make the test program for …" into the chat and gave the
chat the keyboard, and the Next line then ended "Tab to the list, then Space" (as built (e)),
sending the person back to the list for a request that was already typed and waiting. The
cockpit now remembers the request the Next line's own step typed (by Space or by the same item
of the Enter menu) with the row it was typed for. While that row is selected, the chat has the
keyboard and the input still begins with that request (words may be added), the line ends
"press Enter to send it". On another row, with the request cleared, or with a draft of the
person's own, it names the list as before.

**As built (j): Run the plan, task 1 (2026-12-08).** docs/RUN-THE-PLAN-DESIGN.md. With the chat on
and a piece that can move with no Rust and no green try waiting, the tool row's Next line reads
`Run the plan — 17 pieces, one after another — press Space` (`1 piece`), and its Enter menu
holds `Run the plan — every piece, one after another` among the model items; a piece's row keeps
its by-hand steps, and with the chat unavailable the line leads to the connection check as the
chat's other steps do. Space opens `Run the plan?` (`[Cancel  Esc]`, `[Run  y]`). While it runs
the notice row reads `Running the plan: piece 3 of 17 — u-node, its Rust · 2 green · 0 left red ·
Esc stops after this step`; the person's acts are greyed and refused with `the plan is running —
Esc stops it after this step`; Quit, New chat and Back to the project view say `The plan run
stops.` in their dialog. A stop or the end is the `Last:` line, for example `The plan run stopped
at u-hash: two pieces in a row did not go green, u-cache and u-hash — …`. While a run is on, the
GREEN-try line gives way to the run's: after a stop Space starts a new run over what is left.

**As built (k): Run the plan accepts its own green tries (2026-12-08).** docs/RUN-THE-PLAN-DESIGN.md,
task 2. `Run the plan?` now has `[Cancel  Esc]`, `[Run and accept green pieces  y]` and
`[Run, I accept  l]` (the safe button first, as in every dialog; labels short enough for the
three to fit the one button row at 80 columns, which a test draws), and says each
choice in a line of its own; pieces whose green try already waits are counted in one line and
left to the person. With `y`, each piece that goes green is accepted by the run with the same
act as the try row's Accept, its gates kept and no dialog; the notice row reads `Running the plan: piece 3 of
17 — u-node, accepting it · 2 accepted · 0 left red · Esc stops after this step`. Esc before an
Accept began means it is not begun (the green try waits for the person). An Accept that
does not hold leaves the piece red; one a gate refuses stops the run, its green try waiting
(`… its Accept was refused: … — its green try waits for your Accept on the try's row; then …`).
A run that accepted a piece ends with the tool row's Re-check of the pieces not yet checked when
it is offered (`the last re-check`), and the `Last:` line says its result: `The plan run is done:
2 pieces are in Rust and accepted; none was left red. The last re-check is green: …`. With `l`,
everything reads as in (j).

## 10. The chat pane

Built 2026-09-28 in its own design: docs/CHAT-PANE-DESIGN.md, which governs the chat's place on
the screen, its acts, their labels and the focus order. This section only reserved the space.

## 11. Engine reuse: what changes in the code

| part | change |
|---|---|
| `model` (library) | two additive fields, `FactsState.stale_paths` and `UnitView.crate_digest`; otherwise unchanged |
| `harness_tui::files` (library, new) | `build(&Snapshot, &Walk)`: the states, the rollups, file → units and file → symbols, and the "known code" test for Re-check. Pure |
| `harness_tui::preflight` (library, moved) | harness-mcp's read preflight (MCP-DESIGN §4; `policy::preflight` uses nothing beyond std), one implementation. harness-mcp calls it as before; the cockpit's worker calls it before each load |
| `pairs`, `display`, `events`, `spawn` | unchanged |
| harness-core | `walk::confined` (new); `status::live_holder` made public; nothing else |
| harness-scan | calls `walk::confined`; its tests stay; facts proven byte-identical (§2.1) |
| harness-cli | nothing. `verify`'s R6 gate is decided separately (§15) |
| harness-mcp | calls the moved preflight; no change in behaviour |
| `app` | see below |
| `view` | the new layout: tree rows, the menu, the dialogs, the two activity rows, the hint bar, the hit record, horizontal scroll with cut marks. The pair renderer, highlighting and the verdict and diff overlays are kept |
| `main` | the worker thread for loads, and the terminal guard (below) |
| crates | none new |

**`app`:**
- `Selection` replaces `unit`, `rail` and `shown`. Those are derived from it, so the acts read
  the same values as before.
- `Focus` becomes Files, View or Activity.
- `Mode` gains `Menu`. `Confirm` gains buttons, focus and the arming latch. Quit and cancel
  become confirm variants.
- `Act` gains `Scan`, `Plan`, `Detect` and `Verify`.
- Today's argv builders stay. Added: Modify's `--provider`, and Retry's refusals and allowlist.
- The hand-edit lifecycle stays. `E` and Discard become menu items and a button.
- Also new: the `Narrator`, the per-attempt note memory, `[Try again]`, the back stack, the
  confirm-time re-checks (§4.3), and the clock and pending-input flag passed in from `main`.

**The terminal guard** (`main`). The restore paths never block:
1. The signal path and the panic hook first set an atomic `dying` flag.
2. They restore the terminal unconditionally; the restore is idempotent.
3. The signal path then waits at most 200 ms (`try_lock` in a loop) for an enable that is in
   flight — init, resume, or the mouse in Build B.
4. It restores once more, then dies.

Enables take the guard's mutex and do nothing once `dying` is set. The panic hook never takes
the mutex, so a panic inside `resume` cannot deadlock.

A changed hand edit joins the kept list that the signal path prints **before** staging and
resume.

## 12. Safety and provenance: what reviewers must be able to check

1. **Confirmation.** No act, quit or cancel happens without an armed confirmation (§5). The
   keyboard, paste, auto-repeat and the mouse all go through the same latch. Focus starts on the
   safe button. A non-safe button needs its letter, or a move plus `Enter`, after arming.
2. **Untrusted strings.** Every string from the target passes the display filter on screen. The
   only target-derived values that reach an argv are:
   - unit and attempt ids;
   - for Retry and Resume, the record's provider, model and note.

   The provider must be on the cockpit's `--provider` list. Modify's provider comes from that
   list, never from the target. The dialogs name the provider and model in words. No tree path
   enters an argv.
3. **Model work.** It is reachable only through Modify, Retry and Resume:
   - Retry never runs for an unseeded `external` attempt, nor for a half-seeded record;
   - Resume runs only for this cockpit's own hand-offs, which are all seeded.

   No fresh migration is offered.
4. **Provenance.** The ledger records no provenance; it is computed from the attempts.
   - Re-check runs only on code the harness knows: a recorded candidate, or what the oracle
     last judged.
   - Unrecorded code shows `⚠ changed outside the harness`.
   - Verified code with no attributable attempt shows `✓? origin not recorded`, which is not
     counted in the migrated share.
   - These gates are the cockpit's own, and they are re-evaluated at confirm time on a fresh
     read.
5. **The terminal** is restored on every path through the non-blocking guard, and this is
   tested under a pty (§13).
6. **Reads are bounded.**
   - The preflight runs before every load, off the UI thread.
   - The walk reads entries and `lstat` only, within its limits.
   - There is no idle watcher.
7. **Known gaps outside this milestone** (§15):
   - the crate hash does not cover files outside `src/`;
   - harness-detect's walk follows symlinks out of `source_dir`;
   - `verify` has no R6 gate.

## 13. Tests

**Walk** (core):
- the limits;
- errors returned as data;
- a symlink out of the directory; a cycle;
- a FIFO and a device, both skipped;
- the path form matches the scanner's.

**Scanner:** facts.jsonl is byte-identical on zopfli, on read_scalefactors, and on a synthetic
copy with an internal symlink. The existing symlink test still passes.

**Files:**
- zopfli: u001 shows `✓?` and allows Re-check through the verdict's `rust_crate`; 10 units are
  planned; a 3-file unit; headers.
- the tractor case: `✓`.
- synthetic copies:
  - a new file, an edited `.c`, an edited header, a deleted file;
  - a static-only `.c`, an unowned `.c`;
  - no facts, no plan;
  - a red verdict with `in-progress` status;
  - a pending unit with red attempts;
  - a blocked unit whose file is also owned by a new unit;
  - a merged unit with provenance None;
  - a crate edited outside the harness;
  - more than 20 000 files;
  - a control character in a file name.

  There is one test per rule, plus these conflicts: a header edit together with a stale
  verdict; a verified unit with provenance None.

**Menus:** table-driven over each `Selection` and state — the items, their argv, and the greyed
reasons. Properties:
- no tree path appears in any argv;
- a greyed item never spawns;
- Retry is absent for an unseeded `external` attempt and refused for a half-seeded record;
- Retry is greyed for a provider not on the list;
- Modify always carries `--provider=`;
- Re-check is greyed on unknown code;
- the busy state is re-read when the menu opens and at confirm.

**Confirm and arming** (with an injected clock):
- a key before arming is dropped and restarts the wait;
- pending input blocks arming;
- the latch holds once armed;
- one press, then 600 ms of silence, then repeats every 30 ms: nothing runs;
- after arming, `Enter` on the safe button takes the safe choice;
- after arming, a move followed by `Enter`, or the letter, runs;
- `D`, `q` and `x` inside their dialogs need arming;
- `Q` and `Ctrl-C` never act directly;
- goldens of a dialog before and after arming.

**Narrator:** the recorded fixtures, plus new ones recorded from the CLI's end-to-end runs:
verify (green and red), plan, detect, a `stale` refusal, awaiting.

**Freshness:**
- an outside C edit followed by a reload shows the stale label;
- an outside Rust edit refreshes the pairs;
- a crate edited between display and confirmation is refused;
- a slow fake load keeps the keys answered;
- a failed reload keeps the last snapshot.

**Terminal guard:**
- a panic during `resume` does not hang;
- a SIGTERM while an enable is blocked still restores and dies.

**Goldens (6):**
- 120 columns wide;
- 80 columns;
- a tree showing every glyph;
- a menu with a greyed item and its footer reason;
- the activity panel while running;
- the details.

**pty tests** (`script`):
- rewrite signals.rs for the new keys: it currently waits for "units", types `\t j \r e` and
  expects "run this?";
- a keyboard end-to-end run: Enter → Scan the project → wait for ready → `→` → Enter → "Done",
  and the facts are rewritten;
- a SIGTERM during `resume` after an edit: the shell is restored and the kept edit is announced;
- Build B: mouse-off sequences after SIGHUP, and around the editor.

**Mutation-checked rules**, named up front:
- the arming latch drops early input;
- a held `Enter` never runs anything;
- no tree path in an argv;
- greyed items never spawn;
- no unseeded `external` Retry, and no half-seeded Retry;
- Modify's provider comes from the list;
- Re-check is greyed on unknown code;
- the crate must be unchanged since shown;
- no enable after dying;
- the kept edit is announced before resume;
- (Build B) the mouse is off on every exit path.

## 14. Order of work

**Build A**

0. Fix the bugs in the cockpit as shipped. Each fix starts from a failing regression test:
   - `Q` and the quit prompt get arming (SAFE-11);
   - the non-blocking terminal guard, with the kept edit recorded before resume (SAFE-10,
     CHK-5);
   - the Retry refusals and the provider list, with Modify's `--provider` (SAFE-3, SAFE-12,
     CHK-1, CHK-13);
   - the preflight moves into the library, and the cockpit's loads move to a worker thread
     (SAFE-6, CHK-10).

   Commit.
1. The dialogs, arming and buttons (clock injected), and the menus' argv table. Test and
   mutation-check them.
2. In harness-core: `walk::confined` and the scanner's switch to it (facts byte-identical),
   `status::live_holder`, and the two model fields. Then `files` and its tests.
3. The navigator:
   - `Selection`, the tree, and the View by selection;
   - the activity rows and the `Narrator`, notices, the hint bar, help, and the empty states;
   - the hit-record API;
   - goldens, the rewrite of signals.rs, and the keyboard pty end-to-end test.
4. Update README and TUI-DESIGN §3. Then an adversarial code review, a fix pass, a verification
   of the fix pass, mutation checks, the DECISIONS handoff, commit and push.

**Build B**

1. Mouse modes through the guard, starting with their pty restore test.
2. Gestures, and the help toggle.
3. Review, fixes, verification, push.

## 15. Later, and decided separately

**Decided separately**, each in its own DECISIONS entry:
- `verify`'s R6 gate (its remedy, `gen-driver`, is model work);
- a crate-shape gate for `verify` and `promote`, or a crate hash over the whole directory
  (SAFE-5; suggested as its own task);
- switching harness-detect's walk to `walk::confined` (suggested as its own task).

**With the chat pane:**
- an idle watcher, which must re-read off the UI thread and fingerprint every file the snapshot
  reads;
- how chat's acts reach the activity panel.

**Later:**
- a findings view, using `observer::finding_state`, `load_annotations` and `affected_units`,
  with `facts_records_hash` moved into core;
- a guided "record an outside edit" flow that shows the diff and asks "did you write this?",
  then stages the closed file list;
- a find filter;
- a wide-View zoom;
- a "show all files" toggle;
- NO_COLOR;
- `harness review` from a file;
- right-click;
- scrollbar drag (`?1002h`).

## R. Design review — 46 findings (43 confirmed, 3 partly, 0 refuted) and their resolutions

Four lenses, run independently. A separate verifier checked every finding against the code.

**Safety & provenance**

| id | sev | finding (short) | resolution |
|---|---|---|---|
| SAFE-1 | high | Enter on a Run button focused by default: a held Enter confirms after the OS repeat delay | the safe button has default focus; after arming only a move plus Enter, or the letter, confirms (§5.3) |
| SAFE-2 | med | arming by "time since input arrived" drops today's `poll(0)` check | three conditions and a latch (§5.3) |
| SAFE-3 | high | Retry of an unseeded `external` attempt poses a blind hand-off; an answer is scored as pipeline output (today too) | not offered; Resume only for the cockpit's own seeded hand-offs; a guard narration (§4.3, §6.1); Build A step 0 |
| SAFE-4 | high | `verify` from a menu verifies unlabelled edits; §12.4 claimed the verdict records provenance | Re-check only on known code; `⚠ changed outside the harness`; `✓?` for unattributed code (§2.3, §4.3, §12) |
| SAFE-5 | med | the crate hash skips files outside `src/` — existing | decided separately; a task is suggested (§15) |
| SAFE-6 | high | the cockpit's reads are unbounded — existing | the preflight moves into the library and runs before every load, on a worker (§6.3); Build A step 0 |
| SAFE-7 | med | the View could show old Rust while Re-check verifies new code | `crate_digest` in the pairs key; the confirm-time check (§6.3) |
| SAFE-8 | med | dialogs understated their writes; hints skipped "review the diff" | a per-act write list; the plan summary notice (§5.1, §6.2) |
| SAFE-9 | med | a walk with caps truncates the scanner or lies; FIFOs hang | the walk returns data; the scanner stays fail-fast and skips non-regular files (§2.1) |
| SAFE-10 | med | a signal right after the editor races `resume` — existing | the non-blocking guard; the kept edit recorded first (§11) |
| SAFE-11 | low | `Q` and the quit prompt act unarmed — existing | armed dialogs (§5) |
| SAFE-12 | low | Retry takes its provider from the committed record — existing | the provider list; words in the dialog (§4.3) |

**Engine reuse**

| id | sev | finding (short) | resolution |
|---|---|---|---|
| ENG-1 | high | `files` cannot be pure over an unchanged `Snapshot` | explicit inputs; additive model fields (§2.3, §11) |
| ENG-2 | high | the state table misread `in-progress`, had no precedence, and "plan predates facts" could not be computed | ordered rules with a fallback; the Next step restated (§2.3, §3) |
| ENG-3 | high | the pairs cache showed old C after an outside edit | the key gains freshness and the digest (§6.3) |
| ENG-4 | high | "one implementation" could not serve both scanner and tree; tests could not move | a language-neutral walk; extensions and tests stay in the frontend (§2.1) |
| ENG-5 | med | per-unit write-in-flight and hand-off states not derivable | busy at project level via `live_holder`; the cockpit's own hand-offs only (§2.3) |
| ENG-6 | med | the idle watcher missed new files and blocked the UI thread | no watcher; loads on a worker; double-click discarded across stalls (§6.3, §7) |
| ENG-7 | med | narration did not match the events | a stateful narrator; the table corrected (§6.1) |
| ENG-8 | med | acts depended on a rail the tree replaces; the crate node unreachable | `Selection`; accelerators act on it; the crate node (§2.2, §4, §8) |
| ENG-9 | med | `E` and `D` did not fit | the kept-edit items; a three-button override dialog (§4.2, §5.2) |
| ENG-10 | med | timing logic untestable; signals.rs broken; fixtures missing | the clock injected; the rewrite and fixtures listed (§5.3, §13) |
| ENG-11 | med | static functions had no pair; static-only files never plan | internal functions; state 5 (§2.3, §3) |
| ENG-12 | low | a findings view ignored triage and reviews; §12.6 overclaimed | findings view cut (§15); §12.6 made true |

**Usability**

| id | sev | finding (short) | resolution |
|---|---|---|---|
| USE-1 | high | the tab layout below 110 columns hid progress | one layout down to 80 columns; Activity always visible (§1) |
| USE-2 | high | "Show" was a no-op and nothing opened a file | Open; recommended focus; a C view for unowned files (§3, §4.1) |
| USE-3 | high | dropped presses gave no feedback | visible arming states (§5.3) |
| USE-4 | med | `Q` quit and cancelled without confirming; Ctrl-C quit | armed quit and cancel dialogs (§5.2) |
| USE-5 | med | refusals meant retyping; kept edits reachable only by key | busy greying; `t`; the note memory; kept-edit items (§4) |
| USE-6 | med | notices had no home | Activity row 2 (§6.2) |
| USE-7 | med | file menus lacked unit actions; no way back | unit items on file menus; the back stack (§4.2, §2.2) |
| USE-8 | med | failures not visible at a glance | action counts; words on rows; lists (§2.3, §3) |
| USE-9 | med | states hid who must act | busy separated; ⚠ only for causes the user can fix (§2.3) |
| USE-10 | med | code cut without a marker; stuck ←/→ | horizontal scroll and `›`; `→` into the View, `←` back (§1, §8) |
| USE-11 | med | double-click cancelled dialogs; the wheel could not reach a dialog | outside clicks never cancel a dialog; the wheel scrolls the dialog; the drag hint (§7) |
| USE-12 | med | misleading menu items | greyed reasons; state 5; replace wording; the model separator (§4) |

**Scope**

| id | sev | finding (short) | resolution |
|---|---|---|---|
| SCOPE-1 | high (partly) | one build and one review | Build A and Build B (§0, §14) |
| SCOPE-2 | med (partly) | §10 pre-decided the chat architecture | reserved space only (§10) |
| SCOPE-3 | med | the order put risk last | reordered (§14) |
| SCOPE-4 | med | the walk move contradicted itself; the detector's walk diverges | the walk returns data; the detector's walk decided separately (§2.1, §15) |
| SCOPE-5 | med | the R6 gate on verify is a deferred CLI contract change | decided separately (§15) |
| SCOPE-6 | med (partly) | findings in the file View | cut; the file View shows the file's pairs (§3) |
| SCOPE-7 | med | the idle watcher was not asked for | deferred (§15) |
| SCOPE-8 | med | the second (tabbed) layout | one layout down to 80 columns (§1) |
| SCOPE-9 | med | goldens heavy, behaviour tests thin | 6 goldens; named mutation-checked rules (§13) |
| SCOPE-10 | low/med | extras; Next step suggested a refused migrate | cut; Next step restated from facts (§3, §15) |

## R2. Check of the revision — 13 findings, all resolved

One checker went over the §R resolutions against the code and the direction. Its findings,
three of them high:

| id | sev | finding (short) | resolution |
|---|---|---|---|
| CHK-1 | high | Modify has no `--provider`, so the target's `harness.toml` picked it (today too) | Modify passes `--provider` from the cockpit's list; the dialogs name the provider and model; Retry's greyed reason names the flag (§4.3) |
| CHK-2 | high | rule 7 put ⚠ on states nothing clears; zopfli's u001 (M0 layout) could never be re-checked | Re-check also on code the oracle judged (the verdict's `rust_crate`); `✓? origin not recorded` is its own non-action state; ⚠ only for fixable causes (§2.3, §4.3) |
| CHK-3 | high | "Record the crate as it is" staged two files only, hit dead ends (identical attempt, R6, plan staleness), needed an unsaid `--replace`, and relabelled unknown authorship as human | cut; Help names `harness override`; a guided flow is for later (§4.3, §15) |
| CHK-4 | med | the confirm-time check had no reference digest; "nothing verified unseen" overclaimed | `UnitView.crate_digest` in the pairs key; the digest the pairs were built from; "unchanged since shown" (§6.3) |
| CHK-5 | med | the terminal guard could deadlock (a panic in `resume`; a blocked write) | restores never block: `dying` first, unconditional restore, a bounded `try_lock` wait (§11) |
| CHK-6 | med | keyboard confirmation under-specified (per-key quiet, Enter on Cancel, other buttons, quit choices) | a latch; the safe button first; letters and move plus Enter after arming; keys per button (§5.2, §5.3) |
| CHK-7 | med | busy greying went stale | the holder re-read at menu open and at confirm (§4.1, §4.3) |
| CHK-8 | med | `[Try again]` had no key; the plan notice was persistent and multi-line in one row | `t`; a one-line plan summary, lines in `c`; notice precedence (§6.2, §8) |
| CHK-9 | med | the diff and Accept were hard to reach from a file; Esc in Files did nothing; "Show C beside Rust" was a no-op | Compare on attempt menus; Accept on file and unit menus; Esc goes back; the no-op removed (§4.2, §8) |
| CHK-10 | med | the preflight on the UI thread with a server's budget | loads on a worker; the last snapshot kept on failure; refusal in words at start (§6.3) |
| CHK-11 | low | holes in the state table (merged with no provenance, ⊘ on files, a doubly owned file) | a fallback row; ⊘ on unit rows only; the non-blocked owner wins (§2.3) |
| CHK-12 | low | the layout rules and mocks contradicted each other | words on rows when they fit; mocks redrawn at 120 and 76 columns (§1, §5) |
| CHK-13 | low | "the CLI re-checks everything" was false for these gates; a half-seeded record was retried unseeded | the gates declared as the cockpit's own, re-checked at confirm; a half-seeded Retry refused (§4.3) |

## R3. Code review of Build A — 51 findings, verified, resolved (2026-09-25)

Four lenses (safety & provenance, process & terminal, engine & state, usability & design
conformance) over c39c9b6, then two independent verifiers that read the reviewed commit
only: 51 findings, 49 distinct — 33 confirmed, 13 partly, 3 real but as this design asked,
0 refuted (overlaps merged below). Every fix has a regression test that fails
without it, and the rules are mutation-checked. Where a resolution changes this design, the
text above is not rewritten; this table governs.

| finding (ids) | resolution |
|---|---|
| dialog focus wrapped: one `←` from the safe button reached Discard, Run, Stop (USE-1, SAFE-6) | focus clamps: `←` stays on the safe button; a destructive button is reached only by moving right to it |
| Try again rebuilt the command without its unit, attempt and note: Re-check and Retry retries always refused, dialogs said "the unit" (USE-2, ENG-1, SAFE-4) | the run keeps the confirmed command whole; Try again offers it; the "Last:" line says "another command is changing this project (…) — nothing was done" |
| confirm-time gates read the last snapshot's crate and did unbounded reads on the UI thread (SAFE-1, SAFE-2, PROC-6) | confirm runs the preflight first, re-reads the plan (refuses when it names another crate), then hashes; the migrate model is read by the loader, not the dialog |
| "unchanged since shown" compared against a digest a background load replaced (SAFE-3, ENG-8) | the digest shown is captured into the command when the dialog opens |
| Resume: no gate at confirm; a blind hand-off could be tracked (SAFE-4, SAFE-12) | Resume re-checks at confirm (in progress, seeded, this cockpit's, response present); an `awaiting` of a run without `--steer` is never tracked |
| a stale tick read applied after a reap pruned the new hand-off (PROC-1) | `app::fold_loaded`: a read superseded by a later reaped or asked-for read is dropped, its reasons carried over |
| restores could block on the stdout lock of a stalled terminal; a helper-thread panic froze the process; drawing outside the guard; a window after the editor where a signal named no edit; the mirror updated after deletion (PROC-2…5, PROC-11) | cooked mode first, then bounded writes on a helper (as harness-cli does); a helper-thread panic interrupts the child and exits 101; `park()` is bounded; frames draw under the guard; the edit joins the kept list before the editor starts; the mirror is updated before any deletion |
| a verified unit whose C `plan` re-approved stayed "C changed — scan, refresh" (ENG-2) | SourceChanged only while the plan is stale; a verdict stale on its source is StaleVerdict ("Re-check it") |
| Next step stuck on blocked units and on a plan with no units; missing files counted twice (ENG-3, ENG-6) | blocked units skipped; "No plan yet" only without a plan file; the stale paths already hold the missing files |
| Re-check offered where the View shows C source, then always refused (ENG-4) | greyed: "open the unit (or its crate) first — the cockpit re-checks only code it shows" |
| Accept from a unit, crate or file promoted a candidate the View never showed (ENG-5; this design's §4.2 listed it) | **changed**: the unit-level item is "Accept a-… into u-… (opens it first)": it selects the attempt, whose code the View shows; Accept is confirmed there |
| Accept and Hand edit offered on a crate changed outside the harness (SAFE-8, SAFE-9) | both greyed until the crate is restored or recorded with `harness override` |
| Discard offered while the override recording that edit ran (SAFE-7); the lock read failing open (SAFE-10) | Discard greyed while a command runs; an unreadable lock file is busy |
| source_dir unchecked: the tree could list files outside the target (SAFE-11) | a source_dir that leaves the target, by path or link, makes the read refuse |
| invisible format characters passed the filter; 4-hex short ids in dialogs; ids unchecked in argv (SAFE-13) | U+200B–D, U+2060–64, U+FEFF, U+00AD, U+2028/9, the tag block shown as `?`; full ids in dialog titles; ids must be plain path segments |
| a dialog could arm on the frame that first showed it after a stall; tiny terminals (SAFE-5) | the quiet time also runs from the first full draw; a dialog never arms on a terminal too small to show it (it says so) |
| a deleted verdict called an M0 crate "changed outside" (ENG-11) | a new cause: "its verdict is missing, so the harness cannot tell whose code the crate is"; Re-check stays greyed (unknown code is never verified) |
| owned headers showed "header"; a function of a changed file showed the file's word (ENG-12) | an owned file takes its owner's state, headers too; an in-unit function takes its unit's state |
| duplicate definitions (`#if`/`#else`) made identical rows and stuck `↓` (ENG-7) | one row per name |
| the model's fallback caught every error (ENG-10) | only a missing input binds nothing; harness-mcp now reports such a target instead of refusing it (MCP-DESIGN §4) |
| `v` missing on attempts (ENG-9, USE-5); the hint bar ignored menus and dialogs (USE-3); functions opened at line 1 (USE-4); the fallback glyph was the header's (USE-6); ⊘ on a file in a golden (USE-7); names squeezed to `…` (USE-8); sandbox words contradicted (USE-9); no Open on the project (USE-10); `E` only on some nodes, Discard titled "Record" (USE-11); "Too soon" hid "scroll" (USE-12); Enter in the View jumped to a link on first run (USE-13); unbounded sideways scroll, Space paging the tree, Ctrl-C ignored in overlays (USE-14) | Show the checks on attempts; the hint bar lists the open overlay's keys (`? help`/`q quit` only in the panes); a function opens at its line; the fallback has no glyph; the golden fixed; the name keeps half the row and the C heading its line number; sandbox words follow the flag; Open on every node; `E` from anywhere, the discard dialog says what it is; "scroll to the end" first; Enter jumps only to a chosen link; sideways scroll stops at the widest line; no Space in the tree; Ctrl-C closes overlays |
| an empty quarter of the screen from 150 columns (USE-15; this design's §1/§10) | **changed**: the View takes the width until the chat exists |
| pty tests: UTF-8 split across reads, restore order unchecked, cooked mode unchecked, reused pids killed, temp dirs leaked; the loader test timing-dependent (PROC-7…10) | bytes decoded across reads; the restores asserted LAST; the shell records `stty -a` after a TERM (icanon, echo); only live pids reaped; temp dirs in drop guards; the loader test waits on the first read |

## R4. Verification of the §R3 fix pass — resolved (2026-09-25)

Three checkers over c089575: two re-checked every §R3 resolution (most complete; SAFE-8,
SAFE-9, SAFE-13, PROC-2, ENG-5, ENG-6, USE-6 partial; the pty Reaper change ineffective), one
hunted regressions the fixes introduced (12, none a panic). Resolved, each with a regression
test, all mutation-checked (18 more mutations, killed):

| finding | resolution |
|---|---|
| a dialog drawn once on a terminal too small overwrote its own words for good, then armed without them (NEW-1, found by all three) | the too-small note is drawn in place of the words for that frame only; the words are never changed |
| Accept had no confirm-time check, so an outside edit after the menu (or Try again) replaced unknown code (SAFE-8 partial, NEW-2) | Accept confirms on the crate as it is now: a recorded candidate or what the oracle last judged, else refused |
| a hand edit started from the last read of the crate (SAFE-9 partial) | the crate is re-hashed first; changed since the read, or unknown code, refuses |
| the Modify dialog named the model of the last read while the command took `harness.toml`'s current one (NEW-3) | Modify passes `--model=` — the model the dialog names is the one that runs |
| the preflight before EVERY confirm refused the Scan that could repair a broken file, and ran on the UI thread (NEW-4/NEW-6) | only where confirm reads: Re-check, Accept, Retry, Resume |
| Try again of a Re-check re-captured the digest from the View, now elsewhere, and refused with a false reason (NEW-2/NEW-8) | Try again keeps the digest it was shown; a Re-check with nothing shown opens no dialog and says "open u-… first" |
| a stale link swallowed `Enter`; the hints promised "go there" with no link chosen (NEW-5, NEW-6) | `Enter` goes to a link only when one is chosen and exists, else the menu; the hints follow |
| a missing or empty `source_dir` refused the whole read (NEW-6/NEW-7) | empty is the root; missing lists nothing, the tree saying why; only a path leaving the target is refused |
| every re-read snapped a function's source back to the function (NEW-3/NEW-7) | only selecting it does |
| the plan/detect gate still counted a missing file twice (ENG-6 partial) | counted once |
| an owned header with no function showed an empty pairs view, with Re-check offered (NEW-5/NEW-10) | its source; Re-check waits for the unit |
| `public` computed after the one-row-per-name cut (NEW-11) | before it |
| ChooseAttempt's filter differed from the menu's (ENG-5 partial) | the menu's item already carries the attempt it names: the jump selects the first acceptable one by the same rule (green, last turn green, bound, not promoted) |
| discarding a kept edit left its Try again (NEW-8) | dropped with it |
| the panic hook chained ratatui's (an unbounded write) and a helper thread's panic did not wait for a frame in flight (PROC-2 partial, NEW-3, NEW-12) | our own hook only: a helper thread's panic interrupts the child, restores with the guard's bounded wait, prints bounded, exits 101; every exit message bounded |
| more invisible characters (SAFE-13 partial) | the Default_Ignorable set (variation selectors, Hangul fillers, the Mongolian selectors, the tag block, …) shown as `?` |
| a glyph-less state showed nothing when its word did not fit (USE-6 partial); long titles clipped (NEW-9) | a unit or file with no glyph always shows its word; a title too long for the border is repeated whole in the dialog |
| pty tests: the Reaper still killed reused pids; an empty `stty` file raced; the hangup test's edit dir outside its temp dir (PROC-10, NEW-4/5/10) | a pid is killed only while it runs the program recorded for it; the read waits for `icanon`; `TMPDIR` under the test's dir |
| wording: the Re-check reason without a verdict; the menu's footer vs its hints; the summary repeating the CLI's "run `harness scan`" | worded for the case; "↑↓ move · Enter choose · Esc close"; the note dropped (the Next step says it) |

## R5. Check of the second fix pass — resolved (2026-09-25)

One checker over 2d6a662: 14 of the 19 §R4 rows complete, 5 partial, 7 findings — resolved,
each with a regression test, mutation-checked (8 more, killed):

| finding | resolution |
|---|---|
| the crate's menu hashed the crate on the UI thread, outside the preflight: a FIFO in it froze the cockpit (N2-1, SAFE-9 partial) | the menu greys from the last read (and says so when that read failed); the edit's start runs the preflight's crate checks (`preflight::check_crate`), then re-hashes |
| Accept skipped its check when the last read saw no crate (N2-2) | Accept resolves the crate from the plan now and checks it on disk |
| exit and a panic's unwinding dropped the terminal — ratatui's drop shows the cursor with an unbounded write (N2-7, PROC-2 partial) | the terminal is never dropped (`ManuallyDrop`); `restore_terminal` shows the cursor, bounded |
| a dialog armed earlier still acted while too small to show (N2-4) | a dialog acts and arms only on a frame big enough to show it |
| Try again of a Re-check whose crate changed refused forever (N2-5) | the offer goes; "choose Re-check from the menu again" |
| `known_now` parsed every record on the UI thread (N2-6) | the last read's digests pick the candidates; each is confirmed fresh |
| U+206A–U+206F passed the filter (N2-3, SAFE-13 partial) | filtered |
| the confirm-time preflight still runs on the UI thread for Re-check, Accept, Retry and Resume (NEW-4 partial) | kept, bounded by the preflight's own caps; revisit (move the confirm to the loader) when a real target makes it slow |

## R6. Code review of Build B — 48 findings, verified, resolved (2026-09-27)

Four lenses (safety & confirmation, process & terminal, usability & conformance, tests &
engine) over 9e54cf2, then two independent verifiers that read the reviewed commit only:
48 findings, 0 refuted (overlaps merged below; "partly" and "as designed" noted where both
verifiers said so). A real pty drive before the review found one more (E2E-1). Every fix has
a regression test; 55 mutations of the Build B rules and fixes are killed. Where a resolution
changes §7 (or §1), this table governs.

| finding (ids) | resolution |
|---|---|
| **high** — the activity row's buttons were recorded as hint keys in every mode: a click on `[Cancel x]` under an ARMED quit dialog was its `x`, "Stop it and quit" — a click outside a dialog answered it; under a note they typed their letter into it; under a menu they missed "outside" (SAFE-B-1, SAFE-B-8, USE-B-2, ENG-B-1…3) | `Hit::Activity`: answered only in the panes (and the details); under a dialog or note nothing, under a menu or read-only overlay a click outside; recorded only when drawn whole (ENG-B-5) |
| **med** — the second press of a slow double click on a menu item found the dialog it opened armed (300 ms quiet < 400 ms window < the OS double-click time) and pressed the button drawn under it: Run of "Find hazards" at every odd height; `[Stop it x]` of "Cancel the running command" at every size swept (SAFE-B-2, verification NEW-1) | **changed**: a dialog button answers a press AND release on it, never within `CLICK_SETTLE` (1 s) of the dialog opening, and only once a frame showed it armed (SAFE-B-7); the safe button once settled, armed or not (USE-B-5). A refused click on an armed dialog says "Too soon — click again" |
| clicks acted on the press: a press dragged off could not be undone, and the release report of a click that quit or opened the editor reached the shell or the editor (SAFE-B-6, ENG-B-6, PROC-B-1) | keys, buttons and menu items act on the release on the same spot (rows, links, panes and ▸ on the press); before suspend and on exit the mouse is turned off while still raw and its last reports are read for ≤ 100 ms |
| the double-click and swallow rules: exact-cell swallow; a triple click = Enter plus a click on the menu under the pointer (it reached Hand edit); a dismissing double click opened the menu beneath; a refused click swallowed the next, allowed one; a key between two presses did not break the pair; pairs up to ~800 ms apart after a stall (E2E-1, SAFE-B-3, USE-B-3, USE-B-8, USE-B-9, PROC-B-2, PROC-B-5, ENG-B-7) | doubles only on rows and links, the first press timed with how long it may have waited in the queue (`QueueClock`); a key clears the pair; a quick press inside what a press just did is swallowed (a key, a menu item, a double click — or the whole frame after a press or release that opened or closed an overlay), and a swallowed burst stays one gesture; a refused button press swallows nothing |
| a click on Quit with nothing running quit at once, and the hint bar shifts under the pointer when a run ends (SAFE-B-4, USE-B-6; the spec read both ways) | **decided**: a click on Quit is asked first, running or not (`Kind::QuitIdle`: Stay / Quit). The key `q` still quits at once when idle |
| Ctrl/Alt clicks acted like plain ones (SAFE-B-5) | ignored, as with keys |
| the mouse could not fold: functions, crates and most attempts were keyboard-only (USE-B-1) | **new gesture**: a click on `▸`/`▾` folds or opens the row; the hint bar's `←→` does it to the selection; `↑↓` says what moves |
| below 80 columns the details covered the hint bar: no click could close them (USE-B-4; §1 says both) | **changed**: they cover the panes; the activity rows and hint bar stay |
| a greyed item's footer re-centred the menu, moving the next item under the pointer (USE-B-7) | the footer grows the menu downward |
| the drag hint fired on a one-cell slip and covered the press's own words; it claimed Option works in Apple's Terminal (USE-B-10, USE-B-16, NEW-2) | a drag is two cells or more, never over a notice its press set; the words: Shift (most terminals), Option (iTerm2), ⌘R in Terminal (Apple documents only ⌘R — "Allow Mouse Reporting"; Option-drag there is a rectangular selection), or `m` in Help |
| the wheel dropped a list's chosen link; any key, or the wheel in an overlay, snapped a wheeled tree back (USE-B-12, USE-B-13, ENG-B-4) | the list keeps its link where wheeled; the tree follows again on a key in the tree or a click on it |
| a crashed editor could leave `?1002h`/`?1003h` on (a flood restarting every dialog's quiet time); a failed resume left the mouse off for good; other fatal signals skipped the restore; `bounded` could skip it; a zero coordinate panicked debug builds (PROC-B-3, -4, -9, -8, -6) | `EnableMouse` resets 1003/1002/1015 first; the loop re-applies the mouse state after every hand edit (and turns it on first, under the guard); QUIT/USR1/USR2/ALRM go through the signal path; `bounded` runs inline if no thread starts; crossterm's overflow checks are off in dev |
| tests took click targets from the hit record itself; the swallow, the loop's per-event step, the stall rule, the clip boundary and a dozen §7 behaviours had no killing test; the pty double click and trailing checks could flake (TEST-B-1…7, PROC-B-7) | every hit is checked against what the buffer shows under it (a scrolled tree, a scrolled list, the activity row, Help, a menu, a dialog); `App::on_event` is the loop's step; `QueueClock` is tested; the pty double click is re-sent until the menu shows and trailing bytes are waited for |
| wording: Help's `m` line and hint, jargon, README claims (USE-B-15, USE-B-17) | reworded; README describes what the mouse does now |
| the hint bar's `↑↓`/`←→` did nothing on a click, and crowd out clickable entries at narrow widths (USE-B-11) | `←→` folds the selection, `↑↓` says what moves; the ranking and the overlays' border prompts stay (accepted) |
| **accepted** — hits are the last frame's: a reload that shifts rows within the user's reaction time can put another row under the pointer (NEW-3); the checks' rows, the notice row and the Next step are not clickable, and a double click on the View's code does nothing (USE-B-14); a stop (TSTP) is not handled — raw mode makes Ctrl-Z a key | effects limited to selection and menus (every act still asks, armed); revisit with the chat pane |

## R7. Check of the fix pass — resolved (2026-09-27)

Three checkers over 2a05443: two re-checked every §R6 row (most complete; the rows on
activity buttons and dialog buttons partial through one hole, several rows partial on tests,
USE-B-11 missing from the table — added above), one hunted regressions (1 medium, 8 low). The
medium was found by all three. Resolved, each with a regression test; the mutation list now
holds 67 mutations of the Build B rules and fixes: 65 killed, 2 equivalent (a second guard
covers each: the held press's screen-and-dialog check behind the key that drops it; the wheel
no longer touching the follow state either way).

| finding | resolution |
|---|---|
| **med** — a press held while a key opened something survived: its release answered the new screen — a held `[Cancel x]` + `q` quit and stopped the command; an accepted press on a button + Esc, `x` answered an unarmed Cancel dialog (N-C1-1 = N-C2-1 = N-C3-1) | any key or paste drops a held press; a release answers only the screen and the dialog (by when it opened) it was pressed in |
| the settle and the swallow were timed at read time: a press read late after a stall could have come inside them (N-C2-2); the queue clock charged an idle press the poll's wait (N-C1-4) | both allow for how long the press may have waited; a poll that waited saw the event as it returned |
| a swallow chained: steady clicks < 400 ms apart were all eaten, with no word (N-C1-3, N-C3-2); a double click on ▸ opened and folded (N-C1-5, N-C2-4, N-C3-4); the drag hint showed on a click that slipped along a key and acted (N-C2-3, N-C3-6) | **changed**: the window runs from the gesture and never extends; only a press or release that opened or closed something (the frame), a double click and ▸ (their region) swallow — repeated clicks on a key that opens nothing all count; no drag hint on a click that acted |
| follow came back on a key judged before it: Tab into a wheeled tree hid the selection; Help in and out snapped it back (N-C3-3) | judged after the key: a key in the panes that leaves the focus in the tree (or the View, for a list's link) |
| "Too soon — click again" stayed, and showed after a key refused on a small frame (N-C3-7), in the ready colour (N-C1-6); the dialog's hint bar moved Esc when it armed (N-C1-2); the arrows' notice spoke of rows inside a dialog (N-C2-6) | a flag of its own for a refused click, cleared by an accepted press or a key, in yellow; Esc first in the dialog's hints; the notice fits the screen; "· or click" on the ready line |
| a menu's footer still moved its items on a frame with no room below (N-C2-5) | the footer is cut instead |
| the drain ate keys typed after a keyboard quit or `e` (N-C3-5); clicks during the signal path's wait for the command reached the shell (PROC-B-1 d) | the drain runs only while the mouse is in use (a press down, or an event in the last 500 ms); the signal path turns the mouse off before it waits |
| stale comments (N-C3-9); `bounded`'s inline fallback can wait on the stdout lock (N-C3-8) | comments brought up to date; the trade-off written at `bounded` (two failures at once) |
| **accepted** — keys on an armed dialog need no armed frame (SAFE-B-7's key half: Build A's rule); the overlays' border prompts and the notice row are not clickable; a double click on the View's code does nothing | as decided in §R6 |

## R8. Check of the second fix pass — resolved (2026-09-27)

One checker over 2a05443..7fe0440: no high or medium; one low-medium regression and lows.
Resolved, each with a regression test. The final mutation list holds 75 mutations of the
Build B rules and every fix of the three passes: all killed (the two equivalents of §R7 were
replaced by tests that tell the guards apart). This third pass was not checked again: its
fixes are lows, each mutation-checked.

| finding | resolution |
|---|---|
| low-med — "Stop it and quit" waited up to 1.5 s for the command with the mouse on and nothing read; the exit drain, decided by the last mouse event, then skipped what came meanwhile: the shell got it (N2-1, a regression of the §R7 drain rule) | the mouse off before that wait; its reports marked as still coming, so the exit reads them away |
| the queue clock took "the poll took ≥ 1 ms" as "the queue was empty when it began" — a slow poll returning an old press charged it ~nothing, and the settle could be defeated after a stall (N2-3) | a zero-time poll first; only a queue proved empty counts a waited event as new (charged the whole wait: doubles stricter by ≤ 60 ms, the settle never looser) |
| the dialog's `Enter press` hint skipped the settle when a key had moved the focus to Run (N2-4); the key-drop guard alone had no test (N2-9, p8) | the hint is a click on the focused button (the safe one at any time); both tested |
| Esc first in the dialog's hints sat under the panes' `x cancel`: a slow double click on it closed the Cancel dialog it opened (N2-6) | Esc after `↑↓`, where arming still never moves it |
| keys the details pass to the panes no longer followed the tree (N2-7) | the details count as the panes for follow |
| wording: "· or click" before a click answered, and with the mouse off untested; the arrows' notice spoke of rows or the wheel where neither fits; README/Help on the safe button; a paste did not break a pair; stale comments (N2-8, N2-9) | "· or click" once settled and only with the mouse on; a notice per screen; reworded; a paste breaks a pair; comments fixed |
