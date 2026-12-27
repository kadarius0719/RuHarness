# Harness Engineering Decisions

Running log, newest last. Each entry: decision, rationale, alternatives rejected, revisit-when trigger.

## Index

Every entry below, oldest first, one line each: the date, the title as its heading spells it
(search the title to jump to the entry), and what it holds. A new entry adds its line at the end.

- 2026-09-17 — **M0 kickoff: research spike (§15)** — the first landscape check: zopfli archived (a stable target), tree-sitter, c2rust, the TRACTOR corpus.
- 2026-09-17 — **M0 target: Zopfli, unit: katajainen.c** — zopfli pinned and vendored; `katajainen.c` as the first unit; the exact judge command.
- 2026-09-17 — **M0 scope reductions (deliberate, to be lifted at M1+)** — what M0 left out on purpose (sandbox, the facts file, the workspace shape) and when to add it.
- 2026-09-17 — **Dependencies added (§11.1 justifications)** — tree-sitter chosen over libclang for M0; no `clap` yet.
- 2026-09-17 — **M0 complete; state at session end (§17 handoff)** — M0 done: one unit verified with zero human-written Rust; what the judge found.
- 2026-09-17 — **M1 state-backend research spike (§14.1) — findings and decisions** — why the ledger is plain committed files: `facts.jsonl` not SQLite, `plan.toml` not `plan.yaml`.
- 2026-09-17 — **M1 complete; verification-review findings; state at session end (§17 handoff)** — M1 done: the workspace crates, the ledger schemas frozen in SCHEMAS, zopfli's plan of 11 units.
- 2026-09-17 — **M2 research spike (§15) — findings and decisions** — what tree-sitter can and cannot detect; how risk is scored; how the model's triage is hardened.
- 2026-09-17 — **Risk score v1 normalization caps (normative for scoring stability)** — the fixed caps of risk score v1, summing to 100.
- 2026-09-17 — **M2 complete; verification-review findings; state at session end (§17 handoff)** — M2 done: the detectors, the provider adapters (`anthropic`, `replay`, `external`), triage, `sync-runtime`.
- 2026-09-19 — **M3 research spike (§15) and design decisions** — the second adapter is OpenAI-compatible Chat Completions; what the first live run taught.
- 2026-09-19 — **M3 complete: the agnosticism proof, stated precisely; handoff (§17)** — M3 done: the second provider added with one new file; what that proves and what it does not.
- 2026-09-23 — **M4 research spike (§15), design, and the adversarial design review** — the TRACTOR corpus pinned, the scorer, driver generation; the M4 design and its review.
- 2026-09-23 — **M4 run protocol, incidents, and bugs the run found** — who answered the hand-offs (Sonnet drivers, Haiku translations), blindness audited, bugs the run found.
- 2026-09-23 — **M4 code review (4 lenses) and fix pass** — M4's code review and fixes: a sandbox floor for scoring, the asm ban, slow drivers.
- 2026-09-23 — **M4 state at session end (§17 handoff) — READ THIS FIRST (superseded; see the index)** — a mid-M4 hand-off: preliminary scores and three blind spots diagnosed (later entries close it).
- 2026-09-23 — **M4 complete: final scores (recorded) and the regression suite demonstrated** — M4 done: the scores recorded in `scores.json`; the regression check demonstrated.
- 2026-09-23 — **Post-M4: the stderr oracle hole, fixed and demonstrated end to end** — the judge now compares stderr as well as stdout; the prompt and an executor gap fixed.
- 2026-09-23 — **Carry-forward closed: confinement setup failures are harness errors** — a sandbox that cannot be set up is a harness error, never evidence for a model.
- 2026-09-23 — **Research spikes (§15) for the two remaining blind-spot classes** — the two remaining blind-spot classes: out-of-bounds C passing by luck, and the FFI boundary.
- 2026-09-23 — **Unmarked-UB vectors: the sanitized-C scoring pass (design A, implemented)** — a vector the C fails under a sanitizer is excluded as undefined behaviour, not scored.
- 2026-09-23 — **Session end (§17 handoff) — READ THIS FIRST (superseded; see the index)** — a session hand-off after the oracle hardening (later entries close it).
- 2026-09-23 — **PROPOSAL (awaiting user decision): prompt edits vs recorded-trace replay** — a prompt edit orphans every recorded attempt; the options for replay put to the person.
- 2026-09-23 — **DECIDED (user): evidence-first replay; the prompt edits it unblocked** — replay verifies recorded evidence first; the prompt edits that this unblocked.
- 2026-09-23 — **Design B: research re-check, design, adversarial review; DECIDED (user): mechanical** — design B (the C ABI boundary check) researched, designed, reviewed; the person chose mechanical.
- 2026-09-23 — **Design B implemented (mechanical, §B.R-2); gates green; calibration next** — design B built: the boundary runtime and its Rust half; every gate green.
- 2026-09-23 — **Design B calibration (§B.R-10): `bench boundary` over the whole suite, zero tokens** — `bench boundary` over all 100 cases: every red a real one, none false.
- 2026-09-23 — **Design B code review (4 lenses, 20 verified findings) and the fix pass** — design B's code review: 20 findings, all fixed with tests.
- 2026-09-23 — **Design B calibration, re-run after the fix pass (zero tokens)** — the boundary calibration re-run after the fixes: vacuous passes now named as such.
- 2026-09-23 — **`read_scalefactors` re-migrated on the boundary-aware oracle (the blind spot closed)** — `read_scalefactors` migrated again under the boundary check: green after three rounds.
- 2026-09-24 — **read_scalefactors re-baselined: the blind spot is closed (hidden 16/17, blind spots 0)** — the hidden split re-baselined: 16 of 17, no blind spots left.
- 2026-09-24 — **TUI track: §15 research spike (four time-boxed spikes, Sonnet subagents, verified against crates.io/RustSec/repos and this workspace)** — the cockpit's research: ratatui, side-by-side review, CLI hardening mechanisms, the MCP server.
- 2026-09-24 — **CLI hardening: design and adversarial design review (15 confirmed, 0 refuted)** — the CLI hardening design reviewed: the writer lock, promote, cancellation, `--json` events.
- 2026-09-24 — **CLI hardening IMPLEMENTED (writer lock, `promote`, cancellation, `--json` events)** — CLI hardening built: the writer lock, `harness promote`, cancellation, `--json` events.
- 2026-09-24 — **harness-tui: design and adversarial design review (20 confirmed, 0 refuted)** — the review cockpit's design reviewed: steer and override, a hand edit never scored as the pipeline's.
- 2026-09-24 — **review acts implemented (steer, override, provenance in core); harness-tui read model; session split** — steer, override and provenance built in harness-core; the cockpit's read model.
- 2026-09-24 — **§R2 fix pass (steer/override/provenance), and its own review** — the step 1–2 review's fixes: provenance means authorship, steer fields bound to integrity.
- 2026-09-24 — **harness-tui: the terminal front end (TUI-DESIGN §8 step 4)** — the cockpit's terminal front end built, reviewed and fixed twice.
- 2026-09-24 — **harness-mcp: design and adversarial design review (20 confirmed, 1 refuted)** — harness-mcp's design reviewed: a chat-answered hand-off must never be recorded as blind.
- 2026-09-24 — **Direction change (user): the cockpit becomes a user-friendly wrapper with chat inside** — the person's direction: the cockpit becomes a friendly wrapper (arrows, mouse, file tree, chat inside).
- 2026-09-24 — **harness-mcp: the stdio MCP server (MCP-DESIGN, built, reviewed three times)** — harness-mcp built with zero new crates, reviewed three times; the `harness_answer` decision.
- 2026-09-24 — **Reconciliation of the parallel sessions (harness-tui front end ∥ harness-mcp)** — two parallel sessions (cockpit front end and harness-mcp) checked against each other: nothing lost.
- 2026-09-24 — **Cockpit wrapper: §15 spike (approachable TUIs; mouse and trees in ratatui)** — research for the wrapper: arrow/Enter/Esc keys, a hint bar, mouse and tree widgets in ratatui.
- 2026-09-24 — **Cockpit wrapper: design, adversarial design review (46 → 13 → 1), design only** — the wrapper designed (a file tree, menus on Enter, a narrating activity panel) and reviewed.
- 2026-09-25 — **Cockpit wrapper, Build A: built, reviewed, fix pass verified twice** — Build A, the keyboard-complete navigator: built, reviewed, fixed in three passes.
- 2026-09-27 — **Cockpit wrapper, Build B (the mouse): built, reviewed, three fix passes** — Build B, the mouse: built, reviewed, fixed in three passes.
- 2026-09-27 — **Chat pane: §15 spike (an embedded agent runtime; chat in ratatui)** — research for the chat: Claude Code headless spoken to directly; zero new crates for the pane.
- 2026-09-27 — **Chat pane: the design (three reviews) and Build C (the requester label)** — the chat pane designed and reviewed three times; Build C, the requester label, built.
- 2026-09-28 — **Chat pane, Build D (the pane): built, live-tested, reviewed, four fix passes (three checked)** — Build D, the chat pane itself: built, tested live, reviewed, fixed in four passes.
- 2026-09-29 — **Feature-workflow view: §15 spike (what "a feature" is here); DECIDED (user): scenarios + verify** — what "a feature" is here: the person's scenarios checked on every verify (the call-path idea failed).
- 2026-09-29 — **Feature-workflow view: built, reviewed, four fix passes (paused before the last check)** — the features track built, reviewed and fixed in four passes; paused before the last check.
- 2026-09-30 — **C-vs-Rust performance baselines: §15 spike** — research for the speed baselines: measuring instructions, cycles and time on macOS.
- 2026-09-30 — **Features map: PROPOSAL for review — let the compiler decide which functions the probe can watch** — proposal to let the compiler decide which functions the features probe can watch.
- 2026-09-30 — **Features map, compiler-guided probe: the design, reviewed and checked twice; built from revision 3** — the compiler-guided probe designed, reviewed and checked twice; built from revision 3.
- 2026-09-30 — **Compiler-guided probe: built (steps a–f), paused for its code review** — the compiler-guided probe built in six steps; paused for its code review.
- 2026-10-01 — **Compiler-guided probe: code review closed after seven fix passes; performance design closed** — the probe's code review closed after seven fix passes; the speed design closed.
- 2026-10-03 — **C-vs-Rust performance baselines: built, reviewed, fixed; merged to main** — the speed baselines built, reviewed, fixed and merged; why speed runs on macOS only.
- 2026-10-07 — **Project map: the spike on real downloads, and the person's answers to its open questions** — the map's spike on lz4 and liblzg: the build's flags decide the program; the person's answers.
- 2026-10-07 — **Speed work, fix pass 2: the twelve leftovers fixed; the liblzg walkthrough run** — speed fix pass 2: twelve leftovers fixed; the liblzg walkthrough run.
- 2026-10-07 — **Speed work, fix passes 3 and 4: the check round's findings fixed, checked, fixed again** — speed fix passes 3 to 5, each checked; what was decided in them.
- 2026-10-08 — **Project map: design revision 1, and the person's decisions** — the map design's revisions 1 to 2.1; the person's rule "simplicity means usability".
- 2026-10-08 — **Project map, step (a) built: the walk, adoption, objsyms, the sandbox and work folder, the first `project map`** — map step (a): the walk, adoption of a ledger made elsewhere, objsyms, the first `project map`.
- 2026-10-08 — **The map's step (c), parts 1 to 3, built and merged** — map step (c): mapped tools under `migration/tools/<id>/`, the file-list target, `--tool`.
- 2026-10-08 — **The map's step (b) built; the review of steps (a) and (c) and its fix passes** — map step (b): configurations, programs, closures, link checks; the review of (a) and (c).
- 2026-10-08 — **The check round over step (b) and the fix passes; fix passes D, E and F** — the check round over step (b) and fix passes D, E and F.
- 2026-10-08 — **The map's steps (d) and (e) built; the check round over them** — map steps (d) `project ask` and (e) `project accept` built; zopfli accepted byte for byte.
- 2026-10-08 — **Fix passes G and H, the cockpit's narrator, the docs of step (f): the map is complete** — accept recomputes everything from a fresh map; README, tutorial and guide quote the real screens.
- 2026-10-08 — **The wording pass, and how close the program is to a beta** — eight sentences reworded to say what is true; the "about two-thirds of a beta" answer.
- 2026-10-09 — **The testing guide rewritten for a non-technical reader** — one shape for every part, every step says what you should see; `devtools/guide/gates.py`.
- 2026-10-09 — **The README and the tutorial rewritten for a non-technical reader** — which document owns what (the README's Quick start, since moved); the same words everywhere.
- 2026-10-15 — **The documentation reshaped for a person in a hurry** — FIRST-HOUR.md, seven topic pages and a four-door README; the `harness answer` idea.
- 2026-10-18 — **The documentation cleaned up: three kinds of document, three files removed** — docs/README.md names every document's kind; NEXT-WEEK-PLAN, FEATURES-PROGRESS and the map roadmap removed after their content moved; the brief and the kickoff made true.
- 2026-10-18 — **The cockpit made easy for a newcomer: four passes** — one vocabulary and a Next step on every screen; Units/Features/Speed first; the Project view replacing the text menu; the newcomer's seventeen snags.
- 2026-10-19 — **The cockpit's colours: roles, four themes, a settings file** — named roles; terminal (default), dark, light, mono; `--theme`, `RUHARNESS_THEME`, `cockpit.toml` overrides; contrast and rule tests.
- 2026-10-19 — **Sections, status and notices get their own hues; a hand-off pause is "waiting"** — section, notice, status and label roles with their own hues; a hand-off pause says "waiting for your answer", never "failed".
- 2026-10-19 — **Model work in the cockpit goes through the chat, with a sign-in walk-through** — the Project view's Ask items type their question into the chat; harness-mcp's two map tools; the connection check and its dialog.
- 2026-10-19 — **An old harness-mcp beside a newer cockpit is said as a rebuild, not a sign-in** — its own dialog, with the rebuild line to paste as step 2; the init check returns the problem itself.
- 2026-10-19 — **A conversation in the chat asks before a move, and a new chat ends it** — Open tool / Back ask and start a new chat; a conversation is this chat's own messages, not the screen's old lines.
- 2026-10-19 — **The Project view, revision 2: one list, one card, one line** — the left pane the only list; the right pane a card with the decision and the model's why; the Next step one line; the reply's optional `why`.
- 2026-10-20 — **The guided path: the journey on every screen, the test program in the cockpit, dialogs that stand out, panes that fit** — the stage words and the journey line; Make the test program asked in chat; migrate's refusal in words; the backdrop and panel roles; panes as wide as their rows.
- 2026-10-20 — **The chat can read a test program's hand-off; the terminal theme's sections are bright blue** — the first-request check knows driver attempts; plain blue was navy on black.
- 2026-10-20 — **Explain anything: the hint line, the explanation card, dialogs in one breath, the chat as a conversation** — every row says what it is in a sentence and a card (`i`); dialogs hold three lines; menus stay narrow; the chat folds its reads.
- 2026-10-20 — **A model proposes the features and the workloads** — two cockpit-mode harness-mcp tools write a checked proposal beside the person's file; Propose items on the Features and Speed rows; Write opens the proposal as the draft; the brief holds both files' syntax.
- 2026-10-20 — **A readable default: the theme chosen from the terminal's background, title bands, fewer blue things** — the cockpit asks the terminal for its background and picks dark or light; panes get title bands and a gap; the section colour only on titles and group headings.
- 2026-10-21 — **A project file as a scenario's input; the chat's fix** — `input` may name a small file in the project (the workloads' rules, 8 MiB), read once, copied under its basename; a file the run cannot use is the scenario's `input-unusable`; the brief's stability and real-input rules; Fix the features (workloads) file — ask in chat, with read tools for both files.
- 2026-10-21 — **Beyond the leaves: the leaf cap was an assumption, not a rule** — the spike moved a calling piece green with the callee linked; BEYOND-LEAVES-DESIGN; callees as the program stands, an extern allow-list, callee digests in the verdict.
- 2026-10-21 — **Beyond the leaves, pass A: the judge** — every build links the callees as the program stands through one function; a failed link is a red check; callee digests in the verdict and the driver record; the extern allow-list, the import rule, the main holder stays C; the whole program links every accepted piece; promoted constants ignored.
- 2026-10-21 — **Beyond the leaves, proven on a fresh copy; four gaps for pass B** — three pieces moved in order, the program with three Rust pieces the same as the C; a stale callee not reported on the caller, the features' program digest, the status line's words.
- 2026-10-21 — **The cockpit after the whole-journey check: eighteen snags** — the plan's summary yields to the hint; one count about moving; a waiting test program; the Project view's order; dialogs of three lines; piece and try on every screen; greyed reasons never cut.
- 2026-10-21 — **Beyond the leaves, pass B: the cockpit, the command line and the docs** — only the piece holding main stays C; callers move in the plan's order; which callee changed and which is out of date itself; the program line; the features' digest folds in the other pieces' Rust; the guide's Part 7 on a side branch.
- 2026-10-27 — **The lz4 run's first wall: a planted bug nothing could notice** — the `literal-zero` mutant so a constant flag flips; `TIME_getTime` listed five times from `#if` branches, open.
- 2026-10-30 — **The lz4 run's second day: a sign-in the chat could not see, and a retry the cockpit must pass** — sign in from a plain terminal, not the app's; Make the test program carries `--retry` once a try exists; the walls list.
- 2026-10-30 — **Functions written in headers: a header is never a piece, its helpers move with the files that include it** — the scanner reads `#define X static`, resolves helper calls through includes; the plan skips headers; the prompt's helpers section; zopfli's facts corrected.
- 2026-10-30 — **The lz4 run's fifth wall: the runtime's own words taken for a stranger's** — a reply cut at the output limit brings a `user` line Claude Code writes itself (`isSynthetic`); the cockpit knows those sentences and keeps the turn's permissions; the output ceiling raised to 128 000.
- 2026-11-07 — **The run log: the cockpit's one write into the ledger, a Log view, the chat's heartbeat** — `migration/build/cockpit.log` (append-only, link-safe, never read back) as the exception to "the cockpit never writes the ledger"; the Log view on `L`; the status row and the chat's title say how long the reply has been thinking; Details says a pause is normal.
- 2026-11-07 — **The lz4 run's sixth wall: the SDK's own settings file taken for a read outside the project** — clang 21 lists `SDKSettings.json` in every dependency list; the map withheld every symbol and found no program; the SDK and toolchain roots now count as the toolchain's.
- 2026-11-08 — **The lz4 run's seventh wall: a refreshed plan kept its old signatures, and a macro static in one `#if` branch emptied a piece** — the plan refresh now rewrites `interface` with `symbols` and lifts its own blocks; a specifier macro is static only when every definition of it is; the judge's "calls every symbol" rule meets a debug-only function (`LZ4HC_hexOut`), left open.
- 2026-11-11 — **The lz4 run's first full piece, and two cockpit finds: a stale hand-off with no way out, and a wheel burst drawn one notch per frame** — u-lz4 (49 functions) went through the whole journey; a waiting try from an older contract blocked the piece with no cockpit way out (removed by hand, an action to design); the main loop now applies a whole input burst before it draws.
- 2026-11-19 — **A function the build does not compile is left out of its piece: the compiler has the last word when it clearly agrees with the scan** — the plan step reads what each compiled file defines from the project map; `LZ4HC_hexOut` and `BufPool_releaseBuffer` go to `not_built`; xxhash.c's renamed functions are flagged in `build_only` and nothing is left out; preprocessing the scan rejected for now.
- 2026-11-21 — **The piece card comes in titled groups** — This piece, Where it stands, Checks, Functions (n), Helpers (n): a blank line between groups, rows indented, the function names in columns with their lines of C; the headings take the section colour, body text stays plain so colour on words still means a state.
- 2026-11-25 — **The outer loop turned on for lz4, and a ninth wall on the way** — Anthropic's Messages API port read; the whole-program check and 15 scenarios pass on a copy with the three accepted pieces; `features map` stopped on lz4's macro-static helpers and now takes a function's identity from the facts; the scenarios run 9 of u-lz4's 49 functions, which is what the program uses.
- 2026-11-27 — **One Re-check for every piece the program has left behind** — an accept changes the program as it stands, so every other piece in Rust goes `features=behind(program)`; `harness verify --behind` and one cockpit action re-check them all, in plan order, stopping at the first that is not green; the rule itself is kept.
- 2026-11-27 — **A build that puts a prefix in front of a piece's functions is followed, not just flagged** — the scanner reads xxhash.c's two `_update` heads; the plan step records lz4's `LZ4_` rename in `link_names`; `symbols` stay the source's and every place a name meets the linker asks for the built name; a rename the plan cannot explain stops `migrate` and `gen-driver` before any model time.
- 2026-11-28 — **A waiting try can be dropped: set aside, never deleted** — `harness drop-try` moves a try in progress and its unanswered request to `units/<id>/dropped/`, keeping the answered turns for a free replay; "waiting" and the answer file come from the try's record; the cockpit's Drop the waiting try, Keep it first.
- 2026-11-28 — **A piece that reads and writes files: Rust's own files, C's own streams** — the model's rules, the reply screen and the judge read one list of what a piece may use, made from its C; a piece whose C opens files may use `std::fs`, and reaches standard output, standard input, `exit`, the processor clock and the system's error words through a small harness-owned module, because the C still in the program shares them; a piece needing what cannot be granted is refused before any question.
- 2026-11-29 — **A feature check compares the files a run leaves, and a helper that lacks something means blocked** — every scenario run's folder is looked at before and after; the mixed run must leave the C run's files (bytes, permissions, the times the C sets itself); a scenario may ask for its stdout to be a file; 32 scenarios; `sys.rs` gains a seek on stdout and the model is told to answer blocked, never to write a stand-in
- 2026-11-29 — **A piece no test program can check stays C, read from the record** — a pending piece with no test program whose newest test-program try was answered blocked on today's C stays C, is left out of the pieces that can move, and says so with the model's reason on its row, card, Next line, `state status`, the `migrate` refusal and the chat's read; nothing new is recorded, and asking again stays possible
- 2026-11-29 — **A test program runs in an empty folder of its own, and a file piece's may use files** — every run of a test program starts in a fresh empty folder, never the project; a file piece's request lifts the ban on files in a section of its own and its test program may use C's stdio file functions there; the files a run leaves are compared between runs, against mutants and between C and Rust; older test programs stay valid; on lz4 the new one caught 17 of 18 planted bugs for 11
- 2026-11-30 — **Speed on lz4: a slower piece is the person's decision, shown with its numbers** — lz4's first Speed run found one piece, u-lz4hc, 35 % and 63 % slower than the C and the other seven as fast; two notes to the model, each guarded by the judge, brought it to 10 % and 19 % with no `unsafe`; the rule the person set: the harness shows the finding and the choices and the person decides; rows show their own numbers, a re-measure shows what each row was, busy lines name no command
- 2026-11-30 — **The speed budget: one number per program, three readings, a piece accepted as it is** — an optional budget (2 % at the least) judged on the program as it stands, read as within, over or not sure and never "within" from a stale or noisy row; a slower piece is raised until it is made faster or accepted with the day's figures; a note written by the harness from the measurement alone proven twice on lz4; `unsafe` is not offered and "put it back in C" waits for its own design
- 2026-12-02 — **An idle cockpit draws nothing: a frame only when something changed** — the loop drew the whole screen on every pass (about 16 a second: 30 to 39 % of a core idle on the person's screen, 21 % measured here); it now draws on a reported change (input, a load, the chat, a child, a command) or when a clock or state on screen moved, at the step it is shown; the input wait is 250 ms when nothing is under way; the tree's widest row is kept for clock-only frames; idle use from 21 % to none measurable
- 2026-12-03 — **The PHP trial stopped after three steps: yes for a small library, no PHP product now** — hashids moved whole to Rust behind the same PHP class: its own 89 tests, a 2,078-call test program and 329,278 random calls all the same, 210 of 220 planted bugs caught (the library's tests: 192), 4.6 to 26 times faster; Parsedown read and measured, not moved: no piece smaller than the whole conversion pays, and the same output means copying the limits of PHP's pattern engine; the person stopped the trial; the verdict page says where PHP to Rust pays, what a product would be and what would reopen it
- 2026-12-08 — **"Run the plan" brought forward: one confirmation covers a whole run's expected steps** — the person, on their second piece of the second C program: the key presses per piece will make users give up; the cockpit, never the model, walks every pending piece in plan order and confirms by itself only the step it expects for the current piece; everything else stops the run with the piece selected; design in docs/RUN-THE-PLAN-DESIGN.md
- 2026-12-08 — **A try is made for a plan too: the judge records the shared variables it expected; and the run's own Accept as built** — a green try judged before the plan listed a piece's shared variable was still offered for Accept and then refused; the verdict now records the variables, and a try or an accepted piece judged under another list is out of date; the run accepts only the try it made, Cancel stays the dialog's first button, and Esc before an Accept begins starts none
- 2026-12-09 — **A plan run goes on past one piece's trouble; a piece's test links what the piece needs** — the first real run stopped at a variable another piece defines: the run's new stop rule, a new chat per piece, `needs` / `uses_variables` / `uses_functions`, the check before any model is asked.
- 2026-12-09 — **What the second real run showed: the chat's own summary, a mutation check unfair to tables, and "needs attention" on pieces just accepted** — the runtime's compaction is its own message; a green piece is accepted whatever its chat does next; a table entry is mutated by flipping every bit; a "no test program" answer binds only under the rules it was given under; `done · re-check due`; the run's report is the cockpit's own record.
- 2026-12-10 — **What the third real run showed: one Re-check for everything behind, the model's own words on a piece not moved, a stream a piece is handed, tables the harness should carry** — the first run to reach its own end (8 accepted, 2 not moved, $81.77); both failures traced to the harness, each with its decision; the order proposed for getting to other people
- 2026-12-11 — **Tables carried by the harness: the design** — which C tables the harness copies into a piece's crate itself (exact or nothing, 512 values or more), where they live, what the model is shown, and what was left out on purpose; and a try an earlier chat left gets a key to press
- 2026-12-13 — **The whole program on many real inputs: `harness inputs check`** — why the product needed its own answer to "does the finished program behave like the C", what the command runs and compares, the proof on cmark, and what waits for a real difference
- 2026-12-13 — **The finish line is within reach: cmark built by cargo alone, by hand** — a spike: the 18 pieces as they are plus a hand-written Rust `main` build with no C compiler and match the C on 17,775 runs; what that settles for the end-state design and what it leaves open
- 2026-12-13 — **The program's start in Rust: the design** — the piece holding `main` becomes a piece like any other whose crate is the program and whose judge is the whole program; what the harness owns, what the model writes, when it may move, and what is left
- 2026-12-14 — **The first program never seen: cJSON, run cold** — what the first cold run decided: a scan that can no longer be wrong quietly, accept trying the program to learn how it is run, a reply longer than one answer (parts in the chat, asking for the rest on an API), what a time-out should say, and that a library needs its own finish line.
- 2026-12-15 — **A revision the judge passed breaks the library's own tests: what the judge cannot see about memory** — cJSON's own test suite run against the Rust: the first Rust passes all 107 public cases, both revisions that release memory crash; the offered revision no longer asks for memory to be released; the project's own tests and C's own allocator are the two things to build next.
- 2026-12-15 — **The memory module is built: a piece whose C uses C's allocator may give memory back through it** — the person said build it; who gets `src/cmem.rs`, what the request says, what the judge adds (`sanitizers-rust`), and that accepted pieces stay as they are. Proved the same evening with the tool's own request on cJSON (green first turn; outside: its own tests, plain `free()`, threads, nothing kept, 1.27 times the C's time); two blemishes said plainly; the offer and the test program's part built after it. On 2026-12-16 its section "The second library, and the module's second version": cmark's allocator piece green and what it lacked, the cJSON measurement (the larger process was one growing list), and the second version decided from both.
- 2026-12-16 — **The review of where we stand, and the first changes from it** — a Fable lead and seven Opus readers read the whole project; its order of work is the plan; what was decided and built the same day (the one-page kickoff, build folders freed at accept, seconds beside each check, the check-up saying who writes the Rust, what the request left out, test programs printing line by line), the cockpit's half of a newcomer's path, the judge's speed (trial changes several at a time, the all-C program kept, a test program checked once), the state read with one look-up, one rule for "has the C changed", two cards that say what was checked, what a made-up program of 150 pieces showed about scale, why a full check took two hours (a build folder of 787,000 stale files), and what was turned down
- 2026-12-18 — **The start screen: one screen, one Start, the cockpit behind it** — asked for by the person after they pointed at Rustify; the four states, what Space does in each, where it plugs into the cockpit, what it must never do; what reading Rustify and Rust Anything's source showed.
- 2026-12-18 — **`harness run`: the whole plan from one command** — the command line could only move one piece at a time; one rule (`harness_core::plan_run`) now says which pieces a run takes, read by `plan`, `harness run`, the cockpit's run and the start screen; what stops a run and what does not; where the command's run and the cockpit's differ on purpose
- 2026-12-18 — **`harness demo`: a first minute with no model** — a newcomer could see nothing move without a model and an account; one command now writes a small made-up C program, lets the judge catch a wrong Rust written beforehand and pass the right one, and ends with the program in Rust; who answers is a writer no other command can reach; the story fits one screen.
- 2026-12-19 — **zstd: the first program over a hundred files, and what it made us fix** — 150 C files, 30 pieces, 23 in Rust with nothing written by hand; the same result as the all-C program on 5,752 runs over 719 real files; the walls it met in the tool (reading a large project, questions too large, threads, the planted-bug measure, the memory-checker comparison, what the questions said) and what was decided at each; what is left to design before a program this size can be finished whole
- 2026-12-21 — **zstd again: a large circle of files is cut, a piece's Rust reaches what its C calls, and the person rules out a planted bug** — 32 of zstd's 38 pieces in Rust, nine more in one day, each on its first Rust answer; the three changes behind it, their limits, and a fault of our own design caught before the push; what the writers showed about the questions; naming the model that really answers; the rule for deleting builders' build folders; what is left, in order
- 2026-12-21, the later part — **zstd at 34 of 38: the tool stops taking its own blindness for a pass, and a piece whose result varies is not counted** — two more pieces in Rust (`cover.c` and the frame decompressor), a third accepted and turned back because its result depends on timing between threads; bugs planted in code the tool had skipped; the C compiler's sizes and positions given to the model and checked; two questions that now say what they held back; what was decided about varying results and about a test program calling other pieces; what is being built and what is next
- 2026-12-21, the evening — **zstd at 35 of 38: a result counts only when it is the same on every run** — the compression with several threads was turned back because its test program gave different results on the C itself; test programs that run threads are now run up to 20 times; the piece accepted with a new test program and a new Rust; three larger input files and how little they show; two questions corrected (what the C does in this build, what stands for a C lock); a trial that cuts one large C file into parts, its proof, its price and the design decided from it; what is being built and what is next
- 2026-12-21, the night — **zstd at 39 of 46: a file too large for one question is cut, and the memory checker turns out to judge a different C** — `harness plan` cuts a C file above 110,000 bytes into parts, with four checks and what they do not show; a clean gate on a version with a real fault, and the rule that came from it (an independent review before the gate); zstd's main compression file in nine parts, four of them in Rust; three Rust answers no judge could accept, why, and the fix designed; permissions and four small gaps built and in review; what is next
- 2026-12-22 — **Permissions a person gives, one answer on whether a test program counts, and a third answer that took four rounds** — `harness allow` for the environment and for signals, what a yes covers and what independent reviews found after our own tests had passed; a test that passed or failed by luck; the four gaps closed and the hashing piece measured at last (24 of 24); the rule "a note is never a pass" and the working rule from it: a change that adds a state many places read gets its rule and a list of its readers in the first brief; the memory-checker fix built and tried on a copy, not on `main`; what waits for the person
- 2026-12-22, the morning — **The memory-checker fix is on `main`: a check with no verdict is neither green nor red, and a line that promises "no model" keeps it everywhere** — the C is asked before the Rust is blamed; an answer that was paid for is kept and judged later; the search for the piece behind a failure says only what it saw; `harness run` measures test programs again by itself; five readings by a reviewer and the rule from them; 42 of 46 on a copy, 39 on the real run; known limits; clock pieces to be judged on many runs; what is in review and why its programs must not reach the trial yet; the order of what is left
- 2026-12-22, the afternoon — **What once varied varies for good, and a run that did not end proves nothing the first time** — a list in the piece's folder of every test program found to vary, only added to; a time-out is first a note, then a result; the free measure before a paid question once the files were mended; when what the judge finds of a test program is recorded, and a decision reversed the same day; in a question of trust every doubt answers "made elsewhere" (not on `main` yet); gates `q41` and `q42`; the copies and the real run (still 39 of 46); known limits; what is in review; the order of what is left
- 2026-12-22, the evening — **zstd is whole in Rust: 46 of 46 pieces, and the same result as the C on 5,784 runs** — the person's three yeses; gates `q43`, `q44` and `q45`, each after an independent review; a set-aside unit whose C is nobody's own any more is no piece of the program, why, and what still holds the last piece back; the count from 39 to 46 and a real fault in the clock piece that a re-check caught; what the finished program does not prove; what the writers met in the questions; the order of what is left
- 2026-12-23 — **What finishes a program asks for a current scan, and a unit that is no piece is refused by every command that could accept it** — gate `q46`; the reviewer's six smaller findings built; one way left to finish with C nobody checked, next.
- 2026-12-23, the morning — **What a writer had to guess is kept and shown as its own word, and the questions give facts from the C as built** — gate `q48`; `RUHARNESS_NOTES`; `assert` as built; macro values; a map that cannot be read is asked for first.
- 2026-12-23 — **The critic's review: the result is real, two things said were not true, and the numbers were read too strongly** — the person asked for an independent critic; the verdict; thirteen corrections of the record with their numbers (who wrote the scenarios, eight forms of the command, 86 runs that really decompress, `unsafe` used 2,130 times in code, writers that had file tools, planted bugs in sum); what held; what only a run can tell; three rules on how a result is told.
- 2026-12-23 — **The C's own file name is the same on every computer (gate `q49`)** — `__FILE__` is the path from the project's root in the judge's builds; its value is read from the build; `full_file_paths` as the way on; a test program whose output holds the project's folder is refused; what two refusals before the gate caught; a race in the tests' set-up; two faults of the adoption list a person can meet; what is not proved.
- 2026-12-23 — **The wider comparison: 32 scenarios and 19,680 runs, nothing differs, and a false sentence of the tool's own** — the comparison the critic asked for, on the finished zstd: whose the scenarios and inputs are, what each number counts, what is still never compared; the tool said of a program that writes a file that it does not read its input; the program is not written out again until that is mended.
- 2026-12-23 — **The tool says by itself how far its checks reach (gate `q50`)** — a section in every exported README, made from the tool's own records; missing, out of date and unreadable are three things; what four reads before the gate caught; the sentence "behaves like the C wherever it was compared" is gone, and why; one place that knows which differences are on record; what the new README says of zstd (555 of 1,563 functions, 705 runs that did the work); known and not mended.
- 2026-12-24 — **The tool records what the runs on real inputs reach of the C (gate `q51`)** — `harness inputs check` watches at most 200 files' runs on a copy of the C that notes its functions, after the comparison and apart from it; `features/real-inputs.json`; it counts only beside the report of the same runs, and why; what four reads before the gate caught; zstd: 4,800 of 19,680 runs watched, 765 of 1,563 functions with the scenarios, 3 of the 13 pieces reached and 10 not; an older fault with `in_use`, known and not mended.
- 2026-12-24 — **Three answers from the person** — all 32 zstd scenarios stay (the session's drafts, kept as they are); `CLAUDE.md`'s hand-off line names `claude-opus-5-6`; the README says "macOS only, for now"; the licence and the leftovers are still open.
- 2026-12-24 — **A piece in the program cargo built is never called C (gate `q52`)** — what `harness inputs check` and `build --to` say of a piece is what is in the program that ran; a library that did not build is said as that; a second fault from the same root (the program's start blamed for another piece's fault), so no piece is named when the search cannot tell; `no_library` in the report; an older report's name that may be wrong is not repeated; zstd as before; known and not mended.
- 2026-12-24 — **A scenario may give its input on standard input (gate `q53`)** — `stdin = "file"` or `"pipe"`, the same bytes for the C and the Rust; nothing older changes a byte; 48 scenarios, 32 before; a run is shown as a person types it, its variables first; zstd: twelve new scenarios of the session's (44), 27,880 runs in 34 forms agree, 771 of 1,563 functions seen, nine pieces reached by neither; chance on a pipe, known and not mended.
- 2026-12-24 — **A scenario may put more files beside its input (gate `q54`)** — `files = […]`, 1 to 8, the same for the C and the Rust; 12 arguments, 8 before; nothing older changes a byte; only what a run made or changed is told as left; a third state for the report on real inputs; four reads and four false sentences before the gate; zstd: four new scenarios of the session's (48, the limit), a dictionary used and trained, 29,520 runs in 36 forms agree, 914 of 1,563 functions seen, four pieces reached by neither; known and not mended.
- 2026-12-25 — **The tool runs a project's own tests (gate `q55`)** — `harness own-tests init | run`: the person's own command, with the C, with a stand-in that only fails, with the program as it stands; what "passes" needs; the first confinement that refuses by default, and two facts about how macOS reads one; four reads, three of them no; what an honest test loses in it; zstd: its main test script (default form) and all 64 command-line tests pass with the Rust; a speed observation for the person; leftovers on the disk; known and not mended.
- 2026-12-25 — **Every count of a program's pieces says the status' number (gate `q55b`)** — "46 of 47" where the status says "46 of 46"; one count for `build --to`, `own-tests`, `inputs check` and the status; "all" and "the Rust program" only when no piece stays C, `stay_c` beside the count; `inputs check` had called a program with a piece in C the Rust program; known and not mended.
- 2026-12-25 — **A program under test runs in a confinement that refuses by default (gate `q56`)** — the judge's test programs, the whole program in a scenario and the measured program on the own-tests profile's lists, held against all 210 acts macOS 27.0.1 knows; the tools', the map's and the scorer's still allow by default, with plain refusals added; a clone of a folder brings what is closed inside it, and what `main` allowed until then; the harness no longer follows a link a run left; ten reads, nine of them no, and a gate started too early; what a real program loses in it; zstd: 46 pieces, 48 scenarios, 29,520 runs and both of its own suites as before; leftovers on the disk; known and not mended, first the second process that outlives a run (`q57`).
- 2026-12-26 — **When a run has ended, nothing of it is alive (gate `q57`)** — a launcher ends every process of a test program's run, and of the scorer's, before the harness looks at, reads or removes what it left; a witness proves the system's answers first; every doubt is an error, never a verdict; a guard on every signal, a removal that follows no link; a fault on `main` since `q55` (the search after own tests could have ended a program of the person's), mended; three reads of the code, two of them no; a near-miss of the builder's; a piece's check needs a compiler the system owns; zstd as before; known and not mended: six things for `q57b`, two older signals to a group, the compilers not covered.
- 2026-12-26 — **A run that may be alive keeps what it is known by, and a stop waits for it (gate `q57b`)** — while a run is live, or not known to have ended, its folder and its two empty folders stay, for a project's own tests too; a stop waits up to 60 seconds, where it was 25, and says so after two; a folder left on purpose has a line of its own; closed folders are opened up together; two reviewers said yes, and the session's own two sentences on the page were refused four times; zstd as before, and why the checks took longer; known and not mended, first: the harness removes by a full path, and a link above the folder is followed (`q58`).
- 2026-12-26 — **What the build of a benchmark's scorer starts is ended with it, and no piece is a procedural macro (gate `q58`)** — both builds of the scorer, in which code of the fetched crates runs, go through the launcher that ends a run, in a confinement of their own; what a build leaves in the place of its folders is not followed; a piece whose manifest calls it a procedural macro is refused before cargo sees it; a temporary folder that a run may write is an error; a table of whose code runs where a tool is started; a first reviewer said no, a second yes; the gate was not clean in one line (a test older than the round, an open fault), and that crate was clean when run again; zstd as before, and the real scorer built and run on three cases; known and not mended.
- 2026-12-26 — **The status says what the two checks of the whole program last found, and no more (gate `q59`)** — `state status` has a line on the check on real inputs and one for each suite of the project's own tests, with the day, how much was Rust and what it can see to be different now, held by a guard of every phrase a line may use; both reports are on the adoption list, `harness run` makes the first check again for a report not known to have been made here, and `own-tests run` keeps no such result; six readings, five noes, and a limit of 100 columns that was the fault; the gate clean in one run; the pieces of zstd not checked again, the rest as before; known and not mended.
- 2026-12-26 — **The exported README says of the two checks what the status says, and `harness run` what it looked at (gate `q60`)** — the README of an exported program has a row on the check on real inputs and one for each suite of the project's own tests, made of the same parts as the status's lines; a tick only for a result made on this computer, of what is there now, that ran something, found nothing and leaves no accepted piece's C open; a suite that did not pass with the Rust is counted in the last words; `run` says that the check on real inputs agrees, and no longer that every check does; one yes on the first reading and five small mends after it, and one no on a sentence the session wrote in `README.md`; the launcher test, long an open fault, mended in the test; the gate clean in one run; the pieces of zstd not checked again, the rest as before; known and not mended.

## 2026-09-17 — M0 kickoff: research spike (§15)

Time-boxed landscape check (run in a cheap-tier subagent, sources verified live):

- **google/zopfli**: archived by Google 2025-10-14, read-only, Apache-2.0, last release 1.0.3
  (2019). *Implication:* frozen upstream is a feature for us — a stable, reproducible target.
  https://github.com/google/zopfli
- **tree-sitter**: 0.27.0 (Aug 2026), active. Grammars expose `LANGUAGE: LanguageFn`;
  `set_language(&Language)` takes a reference; callers need `.into()`. tree-sitter-c 0.24.x.
- **c2rust (Immunant)**: actively maintained (v0.21, Oct 2025). Reference point for
  rule-based translation, not a dependency.
- **DARPA TRACTOR public corpus**: available —
  https://github.com/DARPA-TRACTOR-Program/PUBLIC-Test-Corpus/ (Battery 01; P00 Perlin
  noise, P01 SPHINCS; new battery every 6 months). Target for M4.
- **SOTA systems to re-check at M2+**: Syzygy (dual code+test translation, ICSE LLM4Code
  2025), EvoC2Rust (skeleton-guided, ICSE 2026 SEIP), ORBIT, His2Trans.

**Revisit when:** M2 observer design starts (re-check translation-system literature), M4
benchmark setup (re-check TRACTOR battery status).

## 2026-09-17 — M0 target: Zopfli, unit: katajainen.c

- **Target library:** google/zopfli, vendored at commit
  `ccf9f0588d4a4509cb1040310ec122243e670ee6` (2024-04-11, upstream HEAD at archive time)
  under `targets/zopfli/`. The vendored copy's `.git` was removed so this repo can track
  the migration ledger and Rust units inside the target tree; provenance is the pinned
  hash above (re-fetchable; verify by re-cloning and diffing).
- **Leaf unit:** `katajainen.c` — single public symbol `ZopfliLengthLimitedCodeLengths`,
  callees are only libc (`malloc`/`free`/`qsort`) and same-file statics. Narrowest real
  interface in the codebase; pure-function semantics (no globals, no I/O).
- **Oracle (exact command):** `cargo run -p harness-m0 -- oracle` from the repo root. It:
  1. builds a differential driver (`driver.c`) twice — linked against original
     `katajainen.c` and against the Rust staticlib — runs both over ~500 deterministic
     generated cases, and byte-diffs stdout;
  2. builds the full `zopfli` binary twice (all-C vs. mixed C/Rust with `katajainen.c`
     replaced) and byte-compares compressed output over sample inputs;
  3. additionally runs the C-side driver under ASan+UBSan.
- **M0 scan:** `cargo run -p harness-m0 -- scan` parses `src/zopfli/*.c` with
  tree-sitter, builds a function-level call graph, and ranks leaf units. Known gap
  (recorded deliberately): calls made through function pointers (e.g. the qsort
  comparator) are invisible to naive call extraction — this is exactly gotcha-taxonomy
  material for M2 detectors.

## 2026-09-17 — M0 scope reductions (deliberate, to be lifted at M1+)

- **Sandboxing (§12.2):** M0 runs builds/tests as plain subprocesses (explicit argv, no
  shell, paths confined to the checkout). Containerized/network-disabled sandboxing is
  deferred to M1. Revisit when: first LLM-generated code runs without a human reading it
  first.
- **No `facts.db` yet:** M0 state is ad-hoc files under `targets/zopfli/migration/`.
  M1 promotes to the neutral schema after the §14.1 storage spike.
- **Single-crate-per-purpose workspace shape (§10.1) deferred:** M0 is `harness-m0`
  (one binary) + the unit crate. M1 splits into `harness-core`/`-scan`/etc.

## 2026-09-17 — Dependencies added (§11.1 justifications)

- `tree-sitter` 0.27 + `tree-sitter-c` 0.24: approved baseline (§11.2) parsing path;
  chosen over libclang for M0 because it needs no `compile_commands.json` and has no
  system-library setup cost. Revisit at M1: libclang gives real type/ABI facts that
  tree-sitter cannot; the scanner frontend trait must not assume either.
- No other non-std dependencies in M0. `clap` deliberately skipped (two subcommands,
  plain `std::env::args` suffices at this size).

## 2026-09-17 — M0 complete; state at session end (§17 handoff)

**M0 is done.** `cargo run -p harness-m0 -- oracle` is GREEN (5/5 checks): 500-case
differential driver byte-identical, whole-program zopfli (mixed C/Rust link)
byte-identical gzip on 3 samples, ASan+UBSan clean. Unit u001-katajainen is
`verified`; zero human-written Rust. Quality gates pass: fmt, clippy -D warnings,
cargo test.

Two real findings the oracle produced (details in targets/zopfli/migration/DECISIONS.md):
1. Implicit contract `maxbits ≤ 15` — C baseline SIGBUSes beyond it (`counts[16]`).
2. C qsort comparator is not a total order for frequencies ≥ 2^22 (UB per C11
   7.22.5p4); Rust port uses the true total order, differential domain constrained.

**Next actions (M1):** state-backend research spike (§14.1) → freeze `facts.db` +
`plan.yaml` schemas → promote m0/ into the §10.1 workspace shape
(harness-core/-scan/-detect/-llm/-oracle/-cli) → multi-unit ordering. Also carried
forward from M0: function-pointer calls invisible to the scanner (M2 detector
material); CI for the §10.2/§11.3 gates not yet set up.

## 2026-09-17 — M1 state-backend research spike (§14.1) — findings and decisions

Five parallel web-research passes (embedded stores, git-native state, content-addressed
storage, runtime conventions, plan-file format), all claims source-verified as of Sept
2026. Full transcripts in the session workflow logs; condensed findings:

- **Binary SQLite in git is an anti-pattern** (no diffs, unmergeable, byte-
  nondeterministic pages). Projects that commit DBs rely on textconv/`.dump` hacks.
  The beads project (Yegge) is the cautionary case study: JSONL-in-git ledger hit
  rebase conflicts from non-idempotent writers and sequential-ID collisions across
  branches, then retreated to a derived-export model.
- **rusqlite 0.40.2** requires system SQLite ≥ 3.45.3; Ubuntu 24.04 LTS ships 3.45.1
  and macOS lags — so when we ship the facts.db export, `bundled` is justified
  (identical behavior everywhere; this answers §11.2's "justify bundling").
  redb 4.3 is credible but KV-only; **sled is still not shippable** (no stable
  release since 2021, README says use SQLite).
- **serde_yaml is dead** (archived 2024-03); its popular successor serde_yml was
  flagged AI-generated/unsound with a security advisory. TOML tooling is at peak
  health (toml 1.x, toml_edit format-preserving edits — cargo-adjacent maintainers).
- **Committed plain files beat git notes/refs** for reviewable tool state
  (git-appraise dormant; Gerrit NoteDb works only behind a daemon; the 2025-26 agent
  tool wave — spec-kit, OpenSpec, Backlog.md — all chose plain files). Proven
  patterns: file-per-record, canonical serialization, content-derived IDs, regenerate-
  don't-hand-merge for derived files, worktrees for parallel builds.
- **CAS shape** (for when artifacts exist): in-repo `cas/<2hex>/<blake3-hex>`, atomic
  temp+rename writes, mark-and-sweep GC from unit-record roots — never mtime-LRU for
  tracked files (git destroys mtimes). blake3 is the incumbent in this niche
  (ccache, Buck2). Design recorded; no code until the LLM loop produces artifacts.
- **Runtime view** (§14.3, for M2): one small generated managed block in AGENTS.md
  (BEGIN/END markers + content hash), CLAUDE.md bridging via `@AGENTS.md`; expose
  state via CLI/MCP *tools*, never MCP resources (~28% client support, Claude Code
  effectively doesn't consume them). Evidence that context files must carry only
  non-derivable info (ETH study: verbose/derivable content costs ~20% and *lowers*
  success) — ledger state qualifies.

**Decisions** (schemas frozen in docs/SCHEMAS.md, reviewed by a 4-lens adversarial
design panel whose two blockers — unbound verdicts, unspecified staleness — are fixed
in the spec):

1. Canonical fact model = deterministic sorted **facts.jsonl, committed**; SQLite
   facts.db becomes a derived gitignored export, **deferred to its first query
   consumer (M2)** with its SQL schema frozen on paper. Deviation from the briefing's
   "facts.db (SQLite)" wording, sanctioned by §14.1's own spike clause; cold-resume
   is strengthened, not weakened (text is diffable/mergeable and regenerable).
2. **plan.toml, not plan.yaml** (§11.2 invited this; the YAML ecosystem rupture
   decides it). Reconciliation semantics, writer model, advisory ordering, and closed
   enums per SCHEMAS.md.
3. **Verdicts are content-bound**: blake3 digests of every oracle input; `harness
   state status` is the staleness detector; `verify` refuses on stale plans and
   demotes status on red. No timestamps in committed canonical files.
4. **Unit crates leave the harness workspace** (`[workspace] exclude` targets/);
   the oracle builds them via `--manifest-path`, so a broken in-progress unit can
   never brick the harness's own tooling on a fresh clone.
5. Traits at M1: `LanguageFrontend`, `OracleStrategy` (now threaded with a
   `TargetContext` so implementations receive config). `PlannerStrategy` demoted to
   a plain function until a second planner exists. `Detector`/`ProviderAdapter`
   defined at M2/M3.
6. Symbol identity is frontend-canonical (`file::name` for C statics) — the fact
   model no longer assumes C's global-uniqueness of external names.

**Dependencies added (§11.1):** `serde`/`serde_json` (canonical JSONL), `toml` +
`toml_edit` (plan read + surgical mutation — the only mainstream format-preserving
editor), `blake3` (committed content hashes need a stable keyed-nowhere hash; std
hashers are per-process-random and release-unstable), `thiserror` (core/scan/oracle
typed errors, §10.2), `clap` + `anyhow` (harness-cli — reverses M0's no-clap note:
the CLI now has four subcommands with flags and §13.4 makes it a stable documented
interface; threshold genuinely crossed). **proptest deferred** (§10.2 pushback,
recorded: M1 ships seeded-PRNG round-trip/idempotence tests + a golden byte fixture;
proptest lands when hand-edited plan files warrant fuzzing). **rusqlite deferred**
to the facts.db export milestone.

**Revisit when:** facts exceed ~10^5 records or cross-unit queries appear (facts.db
export + rusqlite); a second planner strategy appears (re-promote the trait); YAML
interop is ever demanded (serde-saphyr, never serde_yml).

## 2026-09-17 — M1 complete; verification-review findings; state at session end (§17 handoff)

**M1 is done.** Workspace promoted to crates/{harness-core,-scan,-oracle,-cli}; ledger
schemas v1 frozen in docs/SCHEMAS.md and implemented; zopfli plan holds 11 units in
dependency order (one genuine 3-file SCC merged: blocksplitter/deflate/squeeze);
u001-katajainen re-verified GREEN under the content-bound verdict regime. Gates green:
fmt, clippy -D warnings, 18 tests incl. an e2e that runs the full pipeline plus a red
oracle run in a temp copy. CI authored (macOS+Ubuntu + cargo-deny). m0/ deleted.

**Pre-commit adversarial review (4 lenses) found and fixed — all with regression
coverage where testable:**
1. *Split-cycle plan corruption* (blocker): adopt_existing_ids let two clusters claim
   one existing id → plan corrupted on disk. Fixed: claim-once + self-dep drop +
   duplicate-id rejection + `harness plan` validates the reconciled document BEFORE
   writing.
2. *Stem-collision unit loss* (blocker): u-util from src/x and src/y collided and one
   unit silently vanished. Fixed: path-slug fallback ids + hard duplicate check.
3. *Candidate crash ≠ red* (blocker): a crashing/non-building Rust candidate exited 1
   with stale green evidence left standing. Fixed: crate build failures and run
   crashes are now failed checks in a red verdict (exit 10, demotion, last-green kept).
4. *`-lm` before objects* (blocker): whole-program link would fail on Ubuntu
   (--as-needed). Fixed: link args after inputs (cflags/libs split).
5. *CARGO_TARGET_DIR false-green* (blocker): redirected builds left a stale staticlib
   where find_staticlib looks. Fixed: explicit --target-dir.
6. Should-fixes applied: rust_crate digest is now a CLOSED list (Cargo.toml +
   Cargo.lock + src/**, spec amended); atomic writes everywhere (temp+rename);
   structural plan validation on every CLI load; contradiction detection in both
   directions incl. merged; red-on-merged warns without auto-demote; stale-refusal
   recovery advice corrected (scan→plan→verify) and `plan` refuses stale facts;
   status distinguishes missing/unreadable/newer-schema verdicts; EPIPE-safe stdout;
   exit codes 0/1/2/10 all pinned by e2e; SCHEMAS example allowlist includes rustc;
   CI runs the verified unit crate's clippy+tests via --manifest-path (interim until
   the harness drives per-unit gates itself).

**Next actions (M2 — observer):** research spike (translation-literature re-check per
§15); Detector trait + built-in detectors from the §6 gotcha taxonomy (function-
pointer calls are already a known scanner gap); LLM triage pass writing
observations.md; `harness sync-runtime` (§14.3 design already recorded, spike gave the
exact pattern); consider harness-driven per-unit crate gates replacing the CI interim.
Carried forward: facts.db SQLite export deferred to first query consumer; proptest
deferred; [state] profiles config deferred until artifacts exist.

## 2026-09-17 — M2 research spike (§15) — findings and decisions

Three parallel source-verified sweeps (hazard-detection landscape, translation
literature, LLM triage hardening). Condensed:

- **Tree-sitter honestly covers 8/12 taxonomy categories** (Semgrep's GA C support —
  pre-expansion tree-sitter/GLR — validates the substrate). Pointer arithmetic, type
  punning, aliasing, and indirect-call resolution genuinely need type info: recorded
  as libclang-frontend material, carried as standing caveats in observations.md.
  clang-tidy's check list is the M3+ reference oracle; weggli (dormant) is the
  architectural cousin; Coccinelle rule idioms noted.
- **TRACTOR Round-1 report (MIT-LL, Feb 2026)**: six performers, 48–98.7% functional
  correctness; failures dominated by *semantic comparison* not compilation —
  vindicating the oracle-is-the-product principle. Unsafe residue: raw-pointer
  deref/arith > mutable statics > unions. Macros/conditional compilation are the
  cross-performer pain point. Battery difficulty is staged; harder batteries every
  6 months. **No published per-unit risk score exists** — ours is novel; TRACTOR
  per-test failure data is the M4 calibration set.
- **Risk signals (evidence-ranked)**: pointer-role complexity, oracle availability
  (deferred — no coverage data yet), size×coupling (degradation >50 LoC; SCC as
  blast radius), UB/impl-defined flags (most-failed TRACTOR tests), macro density +
  mutable globals. Threading/setjmp/signal = binary blockers, not points.
- **LLM triage**: production systems (Semgrep Assistant >95% agreement, Copilot
  Autofix, Datadog) all ship ADVISORY triage with human review; agentic triage can
  suppress 22% of true positives → asymmetric authority is mandatory. Spotlighting/
  datamarking cuts injection success >50%→<2%; frontier models resist comment-based
  attacks (Feb 2026, 9,366 trials) so slices keep comments. ≤10 findings/call,
  ID-keyed verdicts, rationale-before-verdict field order.

**Design decisions** (schemas in docs/SCHEMAS.md "M2 additions"; 3-lens adversarial
review found 8 blockers, all fixed in the spec):

1. Finding ids are content-keyed (spanned-source hash + occurrence index) — the beads
   id-churn failure mode, avoided a second time. Verdicts keyed by finding id alone;
   shared-header findings triaged once, joined per-unit at render.
2. findings.jsonl is a pure function of (tree, detector suite): freshness-bound to
   facts via header hash + per-file hashes; observe refuses on staleness (M1 refusal
   pattern). Unit attribution + risk computed at render time, never committed.
3. Behavior travels on records (`blocker`, `human_mandatory` flags) — open category
   enum stays fail-safe for unknown categories.
4. Human review surface: reviews.jsonl via `harness review`; dismissals keep full
   risk weight until a human uphold exists. annotations.jsonl ingests oracle/human
   findings (M0's comparator-UB + maxbits-contract are the founding entries).
5. Injection posture: nonce-delimited untrusted regions, `<` escaped, no source-
   derived text in the trusted prompt region, harness-computed content hashes,
   response schema validation. Order: RNG-free blake3 sort (determinism chosen over
   position-bias mitigation; recorded tradeoff).
6. ProviderAdapter trait = name + complete only (Capabilities deferred to first
   consumer, the facts.db precedent). Adapters: anthropic (ureq/rustls, key from env,
   never persisted), trace-based replay/external (one trace format = record = replay
   = external hand-off; external mode is how a driving agent runtime supplies triage
   without an API key — provider-agnostic by construction, and M3's second live
   adapter plugs into the same seam).
7. Risk formula v1: capped weighted sum, fixed absolute caps, blocker pinning ≥90.
   Weights are the M4 calibration hypothesis, recorded not sacred.
8. Model default claude-sonnet-5 (briefing §16 Tier-2 for triage); config-overridable.

**Deps added (§11.1):** `ureq` (approved baseline §11.2, rustls TLS, blocking —
sync-first policy §10.3 upheld; no tokio). No other additions.

**Revisit when:** libclang frontend lands (pointer/punning/aliasing detectors);
M4 TRACTOR calibration (risk weights); per-unit test coverage exists (oracle-
availability signal); canary injection set (recorded as future hardening).

## 2026-09-17 — Risk score v1 normalization caps (normative for scoring stability)

Fixed absolute caps (changing any is a schema-visible scoring change): signature
pointer density 40 `*`s → 25 pts; LoC 2000 → 15; SCC files 5 → 5; fan-in 10 → 5;
dependency depth 5 → 5; UB/impl-defined findings (all annotations count here, plus
bitfield/union/ub-reliance/impl-defined/impl-contract categories) 5 → 20; macro +
global-mutable findings 10 → 15; alloc-ownership findings 10 → 10. Sum = 100; each
signal appears in exactly one term (the M2 review caught an alloc double-count that
summed to 110 — fixed before any score was committed to main). Any `blocker` finding
pins the unit at ≥ 90. Dismissed findings keep full weight until a human
`uphold-dismiss` review exists.

## 2026-09-17 — M2 complete; verification-review findings; state at session end (§17 handoff)

**M2 is done.** Observer stage shipped: `harness-detect` (c-treesitter-v1 suite, 8
taxonomy groups, content-keyed findings freshness-bound to facts), `harness-llm`
(ProviderAdapter trait; `anthropic` live adapter via ureq/rustls, `replay`/`external`
trace adapters — one trace format), the triage pass with its injection posture,
deterministic risk scoring, `observations.md` rendering, the human review loop
(`harness review`), annotations for oracle/human findings, and `harness sync-runtime`
(§14.3). Zopfli run: 31 findings + 2 founding annotations, all 31 triaged (24 confirm,
5 dismiss, 1 uncertain — via the external provider path, since this environment has no
API key), 11 units risk-ranked; the 3-file SCC tops at 51. Gates: fmt, clippy -D
warnings, 50 tests incl. e2e covering detect/observe/review/sync-runtime and all M2
refusal exit codes. Stage-2 done-criteria (every finding triaged; units ranked) are
enforced by the renderer, not by convention.

**Pre-commit review (4 lenses) found and fixed:** 2 blockers — `webpki-roots`'s
CDLA-Permissive-2.0 license missing from deny.toml (CI would have failed) and
`sync-runtime` silently deleting human prose on a corrupted marker (now a hard error);
plus: alloc double-counted in the risk formula (weights summed to 110 — fixed to 100),
annotations not feeding the UB signal, `sync-runtime` swallowing newer-schema refusals,
retry traces recorded under the wrong key (replay would fail), unvalidated finding
fields reaching the trusted prompt region, model rationale able to forge markdown
structure, `api_key_env` exfiltration via hostile harness.toml (now must start with
`ANTHROPIC_`), detector gaps (const-qualifier level on globals, missing
`sigsetjmp`/`_longjmp`/`cnd_`, unnamed fn-pointer params, typedef chains, fn-pointer
struct fields, `__attribute__`-defeated pointer-return heuristic, macro span
off-by-one), and spec/impl drift on trace keys and per-group identity bytes (spec
amended). All with regression tests.

**Live-call status:** the Anthropic adapter is implemented per the current API
(x-api-key + anthropic-version 2023-06-01, no temperature/thinking params, stop_reason
gating, 1 retry on 429/5xx) but has NOT been exercised against the live API in this
environment (no key). First live run should be done deliberately with
`provider = "anthropic"` and its trace pair inspected; it will produce byte-identical
triage.jsonl on replay by construction.

**Next actions (M3 — provider adapter #2):** second live adapter (any OpenAI-compatible
or local endpoint) behind the same trait with zero changes outside harness-llm +
config; prove the same triage run through both; record/replay determinism across
providers. Carry-forwards: canary injection set for the triage prompt (recorded as
future hardening); `state status` does not yet report observer freshness (observe
refuses instead — acceptable, documented); per-unit oracle-availability risk signal
awaits per-unit tests; facts.db export + proptest still deferred; libclang frontend
for the 4 undetectable categories.

## 2026-09-19 — M3 research spike (§15) and design decisions

Three source-verified sweeps (second-provider landscape, translation/repair-loop
evidence, code-emission formats). Condensed:

- **Adapter #2 = OpenAI-compatible Chat Completions.** Still the universal lowest
  common denominator in Sept 2026 (OpenAI, Ollama, llama.cpp, vLLM, LM Studio, Groq,
  Together, OpenRouter, Mistral, Gemini-compat all serve it; the Responses API has not
  displaced it). The one unsafe field is the max-token NAME (`max_tokens` vs
  `max_completion_tokens`); sampling params must be omitted (reasoning models 400 on
  them); errors can arrive inside HTTP 200; ureq 3 has NO default timeouts.
- **Executor evidence:** 1 translate + ≤3 repairs (5th iteration ≈ 0% gain, PtrTrans/
  CRUST-Bench); stateless repair turns with the full current candidate; whole-file
  emission beats diffs at this size (aider: 99.6% vs 71.6% well-formed on a weak
  model); a `<blocked>` escape hatch cut cheating 54%→9% (ImpossibleBench); models
  special-case visible test inputs, so evidence must be bounded; safe-first with a
  mechanical FFI shim (ENCRUST pattern).
- **Environment:** no cloud API keys; Ollama 0.30.10 local with `llama3.2:1b`, which
  serves BOTH the OpenAI and the Anthropic wire formats. A derived 32k-context model
  (`llama3.2-1b-32k`, Modelfile `PARAMETER num_ctx 32768`; no download) avoids silent
  server-side prompt truncation (`ollama ps` confirmed CONTEXT 32768).

**Decisions** (spec: docs/SCHEMAS.md "M3 additions"; a 3-lens design review returned
"flawed" from the security lens — all three blockers fixed in the spec before code):

1. `harness migrate`: translate → parse → deny-scan → harness-owned scaffold → oracle →
   stateless repair, ≤3 repairs; attempts ledger with content-derived ids, per-turn
   atomic journaling, nullable token usage, `prompt_digest` so equal digests prove the
   same migration was posed to different providers.
2. Trust boundaries: target-owned files are hostile (plan path fields validated at
   load; `extra_link_args` is `-l<name>` only; endpoints/credentials live in USER-level
   provider profiles, never the target's harness.toml; LLM spend clamped). Model output
   is untrusted code: harness owns Cargo.toml + lib.rs so the COMPILER confines
   `unsafe` to ffi.rs; symbol-set check (incl. pre-main constructor sections) and the
   sandbox are the security boundaries; the deny-scan is quality feedback only.
3. Sandbox (M0's deferred item; its revisit trigger fired): `sandbox-exec` around
   every build and run, scrubbed env, wall-clock timeouts with process-group kill,
   home reads denied; on `sandbox: none` platforms every code-executing command
   refuses without `--allow-unsandboxed`.
4. Promotion: record-first, stage, two renames, in-place verify, evidence-aware
   recovery.
5. Cut per YAGNI (enum strings reserved so deferral costs no schema bump): held-out
   corpus + driver seeds, escalation tiers, budget enforcement, `harness usage`, thrash
   detection, retry-with-doubled-tokens, Linux unshare/Landlock, syn-based checks.
   Deferred with recorded design: LLM driver/test generation (§3.5 step 1), RESET
   trajectories, deny-by-default sandbox profile, nightly `-Zsanitizer` for the shim.

**What the live run taught (run #1, first sample, discarded pre-commit):** the 1B model
parroted the prompt back, including the contract's own `<blocked>reason</blocked>`
example, which the parser took for a verdict. Fixed: blocked detection is by content
(placeholder/echoed instruction rejected; markdown-wrapped genuine verdicts accepted).
Exactly the class of bug only a weak live model surfaces.

**Pre-commit code review (3 lenses) — 1 blocker + fixes, all with regression tests:**
live re-runs destroyed prior evidence (now immutable; `--retry` records sample
`.rN`, per-sample live traces); pre-main constructor forgery reproduced by the
reviewer (`__mod_init_func` printing forged output before main) — now rejected by the
symbol-set boundary; promotion recovery could roll back a verified promotion (now
evidence-aware); unbounded target-controlled `max_repairs` (clamped); trace dirs
could be redirected through a committed symlink (level-by-level real-dir check);
absolute paths leaked into committed evidence (scrubbed at the oracle source);
the sandbox gate only covered live providers (now every code-executing command);
`observe` skipped the context/truncation checks (shared `checked_complete`); replay
verified nothing against the ledger (now compares every turn, digest, and outcome).

**Recorded runs so far (unit u001-katajainen, identical `prompt_digest`
`blake3:991d2768…` on both):**
- `a-d6b377fb9257` — provider kind `anthropic` (the M2 adapter, base_url → local
  Ollama `/v1/messages`), model `llama3.2-1b-32k`, LIVE: format → format → build
  (model-written Rust compiled in the sandbox and failed) → truncated. Outcome
  `truncated`. ~19.4K input / 5.3K output tokens.
- `a-ef81857896e5` — `external` hand-off answered BLIND: a fresh subagent restricted
  to two tool calls (read the request JSON, write its answer), which never saw the
  existing verified crate. GREEN on the first turn under the full sandboxed oracle.
  The `model` field (`claude-sonnet-5`) is the configured string; the answering model
  was this session's Claude model via the subagent; usage unmeasured (null).

Commit sequencing is deliberate: THIS commit contains the executor, the seam, the
sandbox and run #1 through the pre-existing Anthropic adapter. The next commit adds
ONLY the OpenAI-compatible adapter + its registration + config, then records run #2 —
so `git diff --stat` between them is the literal proof of "zero code changes outside
the adapter and config".

## 2026-09-19 — M3 complete: the agnosticism proof, stated precisely; handoff (§17)

**The literal proof** (`git diff --stat 9a83b34..4cc5724` — commit A → commit B):

```
 crates/harness-llm/src/lib.rs                      |    1 +
 crates/harness-llm/src/openai_compat.rs            | 1057 ++++++++++++++++++++
 crates/harness-llm/src/providers.rs                |   22 +-
 providers.example.toml                             |    9 +
 .../attempts/a-82a651aef9fa/attempt.json           |   34 +
```
One new adapter file, one `mod` line, one `kind_builder` arm (+ the single existing test
that asserted the kind was unsupported), one user-level config profile, and the
evidence of the run. No executor, oracle, core, or CLI code changed between the run
through provider #1 and the run through provider #2.

**What the evidence supports — and what it does not.** M3 shows provider-agnostic
*plumbing*, not provider-independent migration *success*. One harness build drove unit
u001-katajainen with a byte-identical translate prompt (`prompt_digest
blake3:991d2768…`, identical on all three attempts; the translate turn reported 4552
input tokens on BOTH wires) through two independently written wire adapters —
Anthropic Messages (`/v1/messages`) and OpenAI Chat Completions
(`/v1/chat/completions`) — both LIVE against local Ollama 0.30.10 running
`llama3.2-1b-32k` (CONTEXT 32768 confirmed via `ollama ps`). The runs differ only in
the user-level provider profile. Both ended `truncated` (a 1B model cannot hold the
emission contract; run #1 did get one candidate as far as a sandboxed build failure).
That proves two wire formats, not two vendors, and it proves transport + executor +
ledger, not translation quality. The only GREEN came through the `external` hand-off,
answered BLIND by a fresh subagent limited to reading the request and writing its
reply (it never saw the verified crate; green on turn 1 under the full sandboxed
oracle); its token usage is unmeasured (`null`). **No cloud endpoint — including
api.anthropic.com — has been exercised by this harness yet.**

**Cheapest next strengthening (needs the user's consent — a multi-GB download):** pull
one capable local coder model (the spike names Qwen3.6-27B / Devstral Small 2 /
Qwen3-Coder-class, Apache-2.0) and re-run both wire adapters with `--retry`; a green
through BOTH live adapters is what "reproduced" in §8.3 ultimately means. Or set
`ANTHROPIC_API_KEY` and run the built-in `anthropic` profile.

**State:** gates green (fmt, clippy -D warnings, 288 tests incl. the e2e that drives
migrate → external hand-off → green → replay-verify → promotion → wrong translation →
repair request, all under `--allow-unsandboxed`-aware gating). Ledger: u001 verified
(verdict now records `symbol-set` and `sandbox: sandbox-exec`), three attempts
recorded with source-only evidence bundles, 10 units pending.

**Next actions (M4 — TRACTOR benchmark):** spike the corpus layout (Battery 01; P00
Perlin, P01 SPHINCS) → a second target under `targets/` → the missing executor stage
the corpus will force: LLM **driver/test generation** (§3.5 step 1 — today `migrate`
refuses units without a driver) with C-vs-C self-validation → scores as the regression
suite. Carry-forwards: held-out oracle corpus (revisit trigger: first live repair turn
that flips red→green); escalation tiers + budget enforcement + `harness usage` (§16,
enum strings already reserved); deny-by-default sandbox profile; Linux sandbox
(Landlock/unshare); nightly `-Zsanitizer` for ffi shims; canary injection set;
facts.db export; proptest.

## 2026-09-23 — M4 research spike (§15), design, and the adversarial design review

Two source-verified sweeps (corpus + scorer mechanics; LLM test/driver generation) and
direct verification of the corpus and its scorer:

- **Corpus:** `github.com/DARPA-TRACTOR-Program/PUBLIC-Test-Corpus` (MIT, Distribution A),
  tags `v1` (6ec7ae6, 2026-02-20) and `v2` (**37960ee08a7c…**, 2026-09-14, pinned). No
  upstream checksum manifest, no Cargo.lock. 346 case dirs; 150 non-SPHINCS library
  cases; B01 = 80 public library cases + 20 `Hidden-Tests` library cases (released with
  v1 — public since Feb 2026, i.e. NOT post-cutoff for any model used here).
- **Scorer:** the corpus's own `cando2` runners — one vector per invocation, `dlopen`s
  `lib<library>.dylib` from `build-ninja/` (C) or `translated_rust/target/release/`
  (Rust), compares serialized state + stdout/stderr patterns; `has_ub` vectors → Skip.
  42/42 B01 synthetic runners override `library:`/`symbol:`. First Evaluation Report:
  150 B01 tests (incl. 51 executables, hidden tests, Linux containers), best performer
  98.7% — our number is NOT comparable (different set, platform, and scorer harness).
- **Driver generation evidence:** determinism re-runs, sanitizers and mutation adequacy
  are supported; line coverage is a poor gate (advisory only); same-model test+code
  generation risks correlated blind spots → different model per stage.

**Design** (docs/M4-DESIGN.md): three layers that cannot see each other — a generated
driver (the oracle's test, pinned by the ORIGINAL C), the Rust translation, and the
corpus's public vectors, which never gate anything and never reach a prompt: they
MEASURE how good "oracle-green" is. **Adversarial design review (4 lenses):** security
**flawed**, measurement validity **flawed**, architecture and feasibility sound-with-
fixes; twelve resolutions R1–R12 (authoritative §R) — driver forgery gate
(`driver-shape`: object symbol allowlist + source lint) and run confinement (built
binaries read nothing under the target root — this also closed a latent M3 hole: a
candidate could read the previous turn's `drv_c.out`); held-out material never inside a
target root + capability parity for candidates; per-runner library/symbol names;
`-ffp-contract=off` everywhere (measured: Apple clang fuses FMA even at -O0; the -O0
`hsv_to_rgb` baseline failed 1/80 vectors until disabled); mutation gate hardening;
scorer supply chain (vendored, checksum-verified, `--frozen`); per-case strict pass as
the headline; replay-stable contracts.

**Dependencies (§11.1):** no new crates.io dependency in the harness. `harness-oracle`
gains `serde_json` (already a workspace dependency; parses the scorer's report) and a
path dependency on `harness-scan` (mutation sites + driver lint have one tree-sitter
owner). The corpus scorer's ~147 crates are the CORPUS's, locked in
`heldout/Cargo.lock`, vendored into a gitignored dir and built offline — never linked
into the harness. One portability patch to a scorer DEPENDENCY (`process-fun-core`
uses Linux-only `pipe2`; `cando2` cannot build on macOS without it) is hash-locked and
documented in `targets/tractor/heldout/patches/PATCHES.md`.

## 2026-09-23 — M4 run protocol, incidents, and bugs the run found

**Who answered.** No cloud keys; the local 1B model cannot hold the contract (M3). All
model calls went through the `external` hand-off, answered by Claude subagents:
**drivers by Sonnet 5** (`claude-sonnet-5`), **translations by Haiku 4.5**
(`claude-haiku-4-5-20251001`), escalating ONE tier to Sonnet 5 only after a Haiku
attempt exhausted its 1+3-turn budget red (a documented simplification of §16.2's "after
2 failed iterations": the harness cannot close an attempt early without forging a
reply). `--model` is the ACTUAL answering model this time (M3 recorded a placeholder).
Token usage per request is unmeasured (`null`); as logged by the agents' transcripts,
answering cost ≈ 1.63 M Sonnet output tokens (drivers), 0.79 M Haiku + 0.36 M Sonnet
output tokens (translations) — ≈ 22 K Sonnet-class and ≈ 9 K Haiku output tokens per
verified unit, agent overhead included (approximate).

**Blindness, audited mechanically.** Requests are rendered into isolated batch dirs
outside the repo (index kept outside too); each answering agent may only Read/Write
there; its transcript is audited before ANY answer is imported
(`targets/tractor/handoff-tools/`, results in `targets/tractor/handoff-audit.jsonl`):
51 batches, 687 tool calls, **0 breaches**, 4 deviations (an agent listing its own
batch dir, editing its own answer — recorded verbatim, blindness preserved), 296
answers imported. What it does NOT prove: anything about training data (vectors and
organic C are public), or the orchestrating session (which had read some vectors while
building the scorer; it only ever sent the fixed template in the tools README).

**Incident — workflow agents are not blind.** The first driver round used Workflow
agents; those are framed with the user's latest chat message and all ten answered the
chat instead (0 answers, every tool call out of protocol, some listing repo paths). The
audit caught it; nothing reached a ledger. Hand-offs use plain subagents since.

**Bugs the run found (each fixed with a regression test that fails without the fix):**
1. *Mutation gate vs equivalent mutants* (7cd8a52): tiny units (4–6 sites) had mutants
   that compile to byte-identical objects (`char`→`unsigned char` on a memcpy buffer, a
   pointer-cast deletion) — unkillable, so the small-n rule made units unvalidatable.
   **Trivial Compiler Equivalence** (Papadakis et al., ICSE 2015) now discards them:
   117 of 1447 compiled mutants suite-wide.
2. *Replay path leak — latent since M3* (0122106, 627224f): replay verification runs in
   `.replay-<id>/` but compiler evidence quotes the candidate's path; no attempt with
   build-failure evidence could ever reproduce. Alias applied in the scrub stage, BEFORE
   evidence is bounded (the paths differ in length, so truncation moved).
3. *Rust panic thread ids* (644f9c5): Rust 1.94 prints the OS thread id in panic
   messages; the evidence changed every run, so three attempts re-requested turn 2 on
   every resume and never progressed (15 orphaned answers). Scrubbed in the oracle.
4. *Raw stderr cut before any alias* (543660e): length-preserving replay scratch names.

**Findings recorded, not papered over:** `ima_decode_lib`'s turn-2 candidate has UB in
its unsafe FFI shim and dies with SIGABRT or SIGBUS nondeterministically; the signal is
repair evidence, so that finished attempt only replays when the crash repeats (the final
verified crate is deterministic). `043_iso646_and_digraphs_lib` is written with C
digraphs, which tree-sitter-c cannot parse (no unit; stays in the denominator).

## 2026-09-23 — M4 code review (4 lenses) and fix pass

Security: bench scoring had no sandbox floor (fixed: refuses without
`--allow-unsandboxed`); the inline-assembly ban was bypassable by a renaming import
(`use core::arch::asm as z; z!(…)` compiled under the scaffolding — fixed: any
asm-family identifier or `::arch` path fails `capabilities`). Correctness: a slow weak
driver bought mutation kills with the clock (7/22 → 22/22; fixed: a driver run over 3 s
fails determinism — all 91 drivers run < 0.4 s); raw-cut replay divergence (bug 4);
`bench check --replay` false failures (shared hazard helper; stale records skipped).
Measurement integrity: "verified" for scoring now requires a fresh green verdict and a
validated driver (`stale-verified` otherwise); harness failures are `infra-error`, never
a blind spot; the unsound "oracle false negative" class became `vector-pass/oracle-red`
over finished behavior-rejected attempts only; `bench check` judges regressions per case
(changed inputs elsewhere never mask them) and `score --write` re-verifies first.
Contracts: implementation matched SCHEMAS.md exactly; README was stale (updated).
Carry-forwards from review (MINOR): confinement setup failures surface as run failures;
`crash-timeout` label can be triggered by driver stderr text; `evaluate_mutation`'s
all-equivalent n/a is suite-wide, not per file; `interface` lines reach the trusted
`[ABI CONTRACT]` region un-fenced (length-capped, printable) — injection hardening.

## 2026-09-23 — M4 state at session end (§17 handoff) — READ THIS FIRST (superseded; see the index)

**Branch:** `claude/rust-migration-harness-02116f` (worktree), all work committed through
93cd89b. NOT yet merged to `main` / pushed — do that after the final score lands.

**Results so far (preliminary `bench score`, oracle as run, macOS arm64):**
- public split: strict-pass **70/77** scorable cases (90.9%), 70 verified, **0 blind
  spots**, 908/950 non-UB vectors; unscorable 2, C-baseline-invalid 1 (007 errno_pow).
- released-hidden split: strict-pass **14/18** (77.8%), 17 verified, **3 blind spots**,
  81/89 vectors; unscorable 1, C-baseline-invalid 1 (016 switch_arith: glibc `rand`).
- Pipeline: 91/99 drivers validated (8 blocked: UB-only units + 007/017), 89/99 units
  verified; float2half unfinished (Sonnet escalation mid-repair), 043 digraphs no unit.
- **The 3 blind spots, diagnosed** (the key M4 finding): `decorrelate` — the vector
  exercises UNMARKED C UB (writes residuals[5] of a [5] array); `014_pow_subfunction` —
  the unit reports on **stderr and the differential oracle compares only stdout**
  (a real oracle hole; fix next); `read_scalefactors` — verified Rust segfaults on 3
  vectors: its FFI shim sizes slices from struct fields in ways the driver never broke.
- Not comparable to the First TRACTOR Evaluation Report (different set, platform,
  harness); public-vector score, contamination risk disclosed (see M4 protocol entry).

**In flight at handoff:** `harness bench score --suite targets/tractor --write` (old
sequential binary, re-verifies + re-validates every case, ~2 h). If `scores.json` is
absent, re-run it (now parallel):
`cargo run -q -p harness-cli -- bench score --suite targets/tractor --write --jobs 6`
(remove a stale `targets/tractor/.bench/LOCK` first if no run is active; the scorer
needs `targets/tractor/.scorer-vendor` — see targets/tractor/README.md).

**Next actions, in order:**
1. Record `scores.json`, fill the final numbers into the M4 write-up above (per split,
   organic vs synthetic, n's), commit; run `bench check` (expect exit 0) — the
   regression suite demonstrated.
2. Merge to `main`, push (solo-dev rule), update README status numbers.
3. Fix the stderr oracle hole (compare driver stderr C vs Rust in
   `differential-driver`); re-verify; `bench check` should then report
   `014_pow_subfunction` as a lost-verified REGRESSION — the suite working as intended;
   re-migrate it.
4. Carry-forwards: FFI boundary fuzzing (slice sizes / null pointers — the
   read_scalefactors class); UB-vector detection (run vectors on the C under ASan to
   auto-flag unmarked-UB vectors like decorrelate); confinement setup failures as
   harness errors; §16 escalation automation + `harness usage`; interface-line fencing;
   Linux sandbox; post-M4 user direction (TUI cockpit, feature-workflow view, C-vs-Rust
   perf baselines — see memory/roadmap and the TUI design brief summary in the chat
   record: thin CLI wrapper, ledger-derived, `--json` events first).

## 2026-09-23 — M4 complete: final scores (recorded) and the regression suite demonstrated

`targets/tractor/scores.json` recorded by `bench score --write --jobs 6` (re-verifies
and re-validates every case first); `bench check` against it → exit 0 ("no
regression"). Environment as recorded in the file: rustc 1.94.1, Apple clang 21.0.0,
macOS 26.5.2 aarch64, `sandbox-exec`, C baseline `cc -shared -fPIC -O0
-ffp-contract=off`. The final numbers equal the preliminary ones exactly.

**Headline: per-case strict pass over scorable cases** (scorable = cases minus
`unscorable` (every vector UB-marked, or none) minus `c-baseline-invalid` (the C
itself fails its vectors on this platform)). Vectors = non-UB vectors of scorable
cases (C-baseline pass+fail); passed = the Rust side's passes.

| Split / origin | Cases | Scorable | Strict pass | Verified | Blind spots | Vectors passed |
|---|---|---|---|---|---|---|
| public organic | 38 | 37 | 36 (97.3%) | 36 | 0 | 748/772 |
| public synthetic | 42 | 40 | 34 (85.0%) | 34 | 0 | 160/178 |
| **public** | **80** | **77** | **70 (90.9%)** | **70** | **0** | **908/950 (95.6%)** |
| hidden organic | 10 | 9 | 7 (77.8%) | 9 | 2 | 64/69 |
| hidden synthetic | 10 | 9 | 7 (77.8%) | 8 | 1 | 17/20 |
| **released-hidden** | **20** | **18** | **14 (77.8%)** | **17** | **3** | **81/89 (91.0%)** |

Every non-strict-pass case is one of: **blind spot** (verified, fails vectors) —
hidden `decorrelate` (unmarked C UB in the vector), `read_scalefactors` (FFI shim
segfaults on 3/6), synthetic `014_pow_subfunction` (stderr not compared — the oracle
hole); **unverified** (no verified unit; scores 0 vectors) — public `float2half`, `011`,
`012`, `015`, `017`, `018`, `043` (digraphs, no unit), hidden `027`; **unscorable** —
public `update_md5`, `008_long_run`, hidden `md5_transform`; **C-baseline-invalid** —
public `007_errno_pow`, hidden `016_switch_arith`. 0 stale-verified, 0
vector-pass/oracle-red, 0 infra-error.

**What the evidence supports, precisely:** on this platform, of the 87 units the oracle
verified in scorable cases, 84 pass every held-out non-UB vector and 3 do not (all
three diagnosed; one is an oracle defect, one a UB-in-vector measurement artifact, one
a genuine FFI-boundary blind spot). The hidden split is not a contamination-free
held-out measure (released Feb 2026, before the answering models' cutoff); the
public-vector score carries the same disclosed risk. Answering models were Claude
subagents (drivers Sonnet 5, translations Haiku 4.5, four units escalated to Sonnet 5)
behind the audited blind hand-off. NOT comparable to the First TRACTOR Evaluation
Report (150 B01 tests incl. executables, Linux containers, the official harness).

**Budget:** answering ≈ 22 K Sonnet-class + ≈ 9 K Haiku output tokens per verified unit
(approximate, from agent transcripts; per-request usage unmeasured — see §16 carry-
forward `harness usage`).

## 2026-09-23 — Post-M4: the stderr oracle hole, fixed and demonstrated end to end

**Defect.** `differential-driver` (and `whole-program:*`) compared stdout only.
`014_pow_subfunction` reports domain/range errors on stderr; its Rust dropped them and
verified. Two causes, both fixed: the oracle (`ef94105`) and the translate prompt, which
told every printing unit "Output to stderr is not compared" (`c075eee`).

**Oracle semantics (normative in docs/SCHEMAS.md "Observable output").** A clean run's
observable behavior is stdout AND stderr, everywhere a run is judged: the differential
checks, driver validation (determinism, -O0 vs -O2, mutation kills), and repair evidence
(stderr line diffs). Detail strings are unchanged when both stderrs are empty, so
recorded evidence of stdout-only units replays byte-identically. Records gain the
toolchain entry `observable: stdout+stderr` (provenance, as `cflags:` in M4).
Adversarial review (1 reviewer, 4 lenses) found one real measurement defect, fixed: each
confined run has its own fresh `TMPDIR`, so any stderr naming it would be a false diff
or false non-determinism — the run's temp-dir path now reads `$TMPDIR` in captured
output. Minor: validation details now label `on stderr` / `on stdout and stderr`.

**Prompt.** Only a unit whose C names `stderr` (whole-token scan of its closure) gets the
corrected sentence (write it with `eprint!`: unbuffered like C's stderr; the
capabilities gate allows `std::io::stdio`). Every other printing unit keeps the M4
sentence verbatim — a deliberate, recorded inaccuracy that keeps their recorded traces
replayable; a candidate that writes stderr anyway fails the oracle (a repair turn, never
a wrong verdict). Revisit at the next deliberate prompt revision (it will invalidate
every recorded request key — see "interface fencing" below).

**Executor gap found and fixed (`85e77bd`).** `--retry` was silently ignored for the
`external` provider on the premise that a trace-backed trajectory can only reproduce
itself — false as soon as the judge changes. 014's finished attempt stopped
reproducing and could never be re-sampled. Now `--retry` re-verifies the latest sample
and records `<base>.r<N>` only when it does not reproduce (identical requests reuse
their recorded answers); `bench check --replay` replays only the latest `external`
sample of a base. Regression tests fail without each fix.

**Demonstration.** Under the new oracle `bench check` (vs the M4 `scores.json`) exited
10: `PROBLEM: 014_pow_subfunction_lib: verified unit's oracle is RED`, nothing else
(stale-verified 0: every validated driver re-validated with stderr compared). `verify` demoted the
unit; re-migrated through the audited hand-off with Haiku 4.5 (2 batches, 0 breaches,
0 deviations): turn 1 red on stderr (`NaN` vs C's `nan`, shown as a stderr line diff),
turn 2 green; held-out score 7/7 strict pass (was 5/7, a blind spot). The M4 attempt
`a-4adfe6d56ab0` stays as evidence of the stdout-only verification.

**Re-baseline** (`bench score --write`, all cases re-verified under the new oracle):
released-hidden strict pass **15/18** (83.3%; was 14/18), verified 17, blind spots **2**
(decorrelate — unmarked C UB; read_scalefactors — FFI boundary), vectors 83/89; hidden
synthetic 8/9 (vectors 19/20; was 7/9, 17/20), hidden organic unchanged 7/9. Public unchanged:
70/77, 0 blind spots, 908/950. No other case changed class.

## 2026-09-23 — Carry-forward closed: confinement setup failures are harness errors

`Confinement::run` now returns `Result<Result<RunOutput, RunFailure>, Error>`: how the
RUN ended (crash, exit, timeout) stays a failed check (evidence); a confinement that
cannot be SET UP (temp dir, sandbox profile) is a harness `Error` — never text fed to a
model as repair evidence (§16.2: sandbox misconfiguration is a harness bug). Kept as
before, deliberately: a built binary that cannot be SPAWNED stays a run failure (the
M3 decision and its test). Regression test fails without the change.

## 2026-09-23 — Research spikes (§15) for the two remaining blind-spot classes

Both run in cheap subagents (read-only; held-out vectors not read for design).

**A. Unmarked-UB vectors (the `decorrelate` class).** The C writes `residuals_0[5]`
through a pointer decayed from a 5-element struct member; the -O0 baseline "passes" by
luck, correct Rust fails → a false blind spot. Findings: `-fsanitize=bounds` would NOT
catch it (decay erases the static bound — clang UBSan docs); ASan does (stack redzone).
Dlopen'ing an ASan dylib into the scorer's uninstrumented runner aborts ("interceptors
not installed"; rust-lang/rust#79934), and `DYLD_INSERT_LIBRARIES` would be purged by
the SIP-protected `/usr/bin/sandbox-exec`. **Experiment (this session, macOS 26.5
arm64, Apple clang 21):** a Rust host linked with `-C link-arg=<clang>/lib/darwin/
libclang_rt.asan_osx_dynamic.dylib` (+ rpath) dlopens an `-fsanitize=address,undefined`
dylib and reports the decayed-pointer write as `stack-buffer-overflow` (exit 134), also
under `sandbox-exec`; the uninstrumented dylib silently returns. **Direction:** a
sanitized scoring pass — the corpus's own runner built a second time with the ASan
runtime as a link dependency (no vendored-code change) + the C baseline built with the
oracle's `SANITIZER_FLAGS`; a non-`has_ub` vector that trips a sanitizer on the C side
is `unmarked-ub`: excluded like `has_ub`, counted and disclosed separately. Linux: same
build, no loader issue. Rejected: dlopen + `DYLD_INSERT_LIBRARIES` (SIP), trap-only
UBSan (misses this class), per-vector generated C mains (re-implements the scorer's
marshalling). Risk: signed-overflow/alignment reports in intentionally-UB synthetic
cases — report sanitizer kind; revisit if a runner cannot be relinked.

**B. FFI-boundary blind spots (the `read_scalefactors` class).** The verified Rust's
`ffi.rs` eagerly builds `slice::from_raw_parts(buf, len)` with `len` derived from a
bit-limit field, not an allocation size; the C walks the buffer lazily. The LLM driver
never drove consumption past the physical buffer. Options: coverage-guided fuzzing —
rejected today (Apple clang 21 ships no `libclang_rt.fuzzer_osx.a`; cargo-fuzz needs
nightly: rust-fuzz book); LLM-prompted boundary cases — a complement, no guarantee;
**harness-generated boundary battery** (tree-sitter-c finds pointer+length pairs in
signatures/struct fields; values 0, 1, N−1, N, N+1, null+len) mutating the validated
driver's inputs, run differentially — chosen direction. In-contract filter = the C side
is sanitizer-clean on that input (as RustAssure, arXiv:2510.07604, filters on C defined
behavior); any Rust crash on an in-contract input fails. Risks: indirect length
encodings (sentinels, cross-struct) missed; runtime bound. Revisit when a libFuzzer
runtime is an approved dependency and stable Rust gains instrumentation.

Both become written designs + adversarial design review before any code (M4 process).

## 2026-09-23 — Unmarked-UB vectors: the sanitized-C scoring pass (design A, implemented)

Design, reviews and the revision: docs/ORACLE-HARDENING.md §A (§A.R, §A.2, §A.3
authoritative); contract: docs/SCHEMAS.md "scores.json — unmarked-UB additions".

**Rule.** A vector the plain C passed but the verified Rust or scored candidate did not
is re-run against a SANITIZED C; if the C itself is proven memory-unsafe on it — an
allow-listed ASan report, or a `-fbounds-safety` trap — the vector is `unmarked-ub`:
excluded like `has_ub`, counted (`unmarked_ub`, `vectors_unmarked_ub`) and printed with
its paired Rust result. A vector the plain C fails is never excused (no laundering of
c-baseline-invalid cases); UBSan is deliberately not used (it fires on intentional
two's-complement idioms the Rust must reproduce).

**The finding that changed the design.** The ASan-only mechanism (spike + 3-lens review
all agreed) excused NOTHING end to end: cando's uninstrumented runner owns every
vector's state, so `residuals[5]` lands inside memory ASan never poisoned. Apple clang's
`-fbounds-safety` (bounds-carrying local pointers, no runtime) traps it under the
unmodified runner; unannotated pointer-arithmetic code does not compile with it, so the
pass falls back to ASan (read_scalefactors — correctly NOT excused: its failures are a
genuine Rust bug). Lesson recorded: a spike's premise about a third-party harness's
memory ownership must be verified by running it, not by reading the C alone.

**Mechanism.** The corpus's own runner is built a second time with the ASan runtime as
a link dependency (`--target <host>` + `target.<triple>.rustflags`, so build scripts and
proc-macros are untouched); no vendored-code change; no `DYLD_*` (SIP's sandbox-exec
would purge it). `ASAN_OPTIONS` harness-set. Reports are read from cando's report
(`output.stderr`), where cando captures its per-vector child's stderr.

**Reviews.** Design 3 lenses (all sound-with-fixes: R-A1..R-A12); code 2 lenses:
security clean; correctness — a lost excusal on an unverified case read as a Rust
regression (fixed, test), the bounds-safety fallback was silent (now recorded per case
as `sanitized_build` and printed); contract text amended to the real strings.

**Re-baseline** (`bench score --write`; the environment fingerprint gained
`sanitized-pass: asan+bounds-safety`, so the M4 baseline is deliberately incomparable):
released-hidden strict pass **15/17** (88.2%; scorable 18 → 17: decorrelate is now
`unscorable`, both its vectors excused as `bounds-safety-trap`), verified 16, blind
spots **1** (read_scalefactors), vectors 83/87. Public unchanged: 70/77, 0 blind spots,
908/950, 0 excused. The pass ran on exactly the two cases where it could change a class.

## 2026-09-23 — Session end (§17 handoff) — READ THIS FIRST (superseded; see the index)

**State.** All work on `main` (fast-forwarded from branch
`claude/rust-migration-harness-7d1c42`) and pushed at each milestone. M4 closed
(scores.json recorded; regression suite demonstrated twice: exit 0 on the M4 baseline,
exit 10 when the stderr fix exposed 014). Post-M4 oracle hardening done: stderr
compared (+ prompt fix for stderr-writing units), `--retry` for hand-off attempts,
confinement setup failures are harness errors, sanitized-C pass for unmarked-UB
vectors. Current scores: public 70/77 (0 blind spots), released-hidden 15/17 (1 blind
spot: read_scalefactors).

**Next actions, in order.**
1. **Design B** (FFI-boundary blind spots, read_scalefactors): the DRAFT in
   docs/ORACLE-HARDENING.md §B → adversarial design review (3–4 lenses) → implement →
   code review → re-migrate read_scalefactors under the new check → re-baseline.
2. **Decision needed from the user — prompt versioning.** Any change to prompt text
   changes every request key, so every recorded attempt stops replaying (§16.2 makes
   replay mandatory for harness development). Fencing `interface` lines (M4 review
   carry-forward) and a translator hint for B both need it. Proposal: versioned prompt
   templates — `attempt.json` records the template version; replay renders the
   version the attempt was recorded under; new attempts use the latest. Until decided,
   prompts stay byte-identical except via NEW stages or unit-conditional sections
   (the stderr precedent).
3. §16 escalation automation + `harness usage` (per-request tokens are `null` for
   hand-offs: usage must be recorded from the answering runtime or stay unknown).
4. Carry-forward (MINOR): the `crash-timeout` classifier matches substrings of check
   details that can quote child stderr; a structural fix changes recorded turn
   `result`s (replay-compared) — bundle with the prompt-versioning work.
5. After the above (user direction): TUI cockpit (CLI hardening first), feature-workflow
   view, C-vs-Rust performance baselines — each starts with its own spike.

**Environment notes.** Model calls go through the `external` hand-off answered by plain
Agent subagents (never Workflow agents), audited with targets/tractor/handoff-tools;
HANDOFF_ROOT must be outside the repo; HANDOFF_TRANSCRIPTS = the session's tasks dir.
The scorer needs the gitignored `targets/tractor/.scorer-vendor/` (copy-on-write clone
from another worktree with `cp -cR`, or re-vendor per targets/tractor/README.md); the
first sanitized scoring run builds a second scorer (~2 min).

## 2026-09-23 — PROPOSAL (awaiting user decision): prompt edits vs recorded-trace replay

**Problem.** `request_key` = 8 hex of blake3(serialized {model, system, user,
max_tokens}); replay RE-RENDERS each turn from current code and looks the recorded
response up by that key, then re-runs the oracle. One edited sentence therefore
orphans all 203 recorded attempts (328 requests); re-recording would cost ~2.8M output
tokens and produce DIFFERENT evidence. Blocked: fencing `[ABI CONTRACT]` lines
(security), a translator hint for design B, and a now-false sentence ("Output to stderr
is not compared") left in 72 recorded requests' prompts by the unit-conditional
workaround.

**Review** (workflow: 3 research sweeps, 44 sourced findings; 3 competing designs, each
adversarially refuted; synthesis). No design had a fatal flaw. Ranking:
1. **Evidence-first replay + prompt-conformance lock** (7/10) — replay loads each turn by
   the RECORDED key, checks the bytes hash to it, re-runs the CURRENT parser + oracle and
   requires the same results/candidate/outcome; a separate conformance report says
   whether today's renderer would send the same bytes (turn-1 rows enforced in
   `cargo test`/CI as a lockfile; repair rows in `bench check --replay`), naming drifted
   sections. Rules: only the latest prompt may ever SEND a request; a default re-run
   verifies existing evidence (`--new-trial` to start fresh); supersession is an
   explicit `expected-divergence` record, never implied by a newer attempt; scores are
   reported per prompt fingerprint. Stops proving (for drifted turns only): that HEAD
   would pose the same question. Borrowed from Inspect's re-scoring of stored outputs,
   mergewatch's prompt lockfile, inspect_evals task versioning, Restate divergence
   messages; skipped: semantic caches, body-blind cassettes (pydantic-ai#8023),
   hosted registries, new crates.
2. Sealed/pinned prompt versions (the original proposal, strengthened) (6/10) — sound
   and mature practice (Temporal/DBOS-style versioning) but keeps every old renderer
   (incl. evidence formatter) in the binary forever to re-prove bytes already
   committed; old versions can still send requests (reopens the injection hole the ABI
   fence closes unless forbidden); does not address oracle/rustc drift inside
   [EVIDENCE].

**Defect found and verified this session.** `bench check --replay` would fail today on
014's M4 attempt `a-4adfe6d56ab0`: the stderr prompt fix gave 014 a new first request
(a new base id), and `superseding_sample` only covers `.rN` samples of the same base.
Verified: replaying it errors ("recorded for a different translate prompt"); the new
attempt `a-bf33266e0112` replays GREEN. Both designs fix it with an explicit
supersession record. Not patched pending the decision.

## 2026-09-23 — DECIDED (user): evidence-first replay; the prompt edits it unblocked

The user approved the review's recommendation. Implemented per docs/REPLAY-DESIGN.md
(spec → 4-lens design review → implementation → 3-lens code review, 17 confirmed
findings fixed with regression tests, the rule-guarding ones mutation-checked).

**What replay proves now.** Each finished attempt bound to the current inputs is verified
from its RECORDED requests and replies (read-only; nothing is ever sent or filed):
integrity (keys, hashes, prompt digest, model, id re-derivation), then HEAD's parser and
judge re-judge the recorded replies — results, candidate and outcome must reproduce
(strict). A repair turn whose HEAD render differs ONLY in `[EVIDENCE]` is strict too (the
evidence-determinism net that found three M4 bugs; its tests are mutation-checked).
Conformance reports whether HEAD would pose the same requests. Lost, deliberately: for a
drifted turn, the proof that HEAD would have asked the same question.

**Deferred from the approved proposal, with reasons (design review):** default-run reuse
of existing evidence and `--new-trial` — unsafe as specified, since the fallback ignored
prompt inputs other than the C source (a newly confirmed hazard would have been silently
skipped); per-prompt score labels — after the first prompt edit every case reads
"drifted", which carries no information. A changed prompt is simply a new trial when a
stage is run explicitly.

**Also shipped:** typed `Error::Diverged`; `superseded.jsonl` (hand-written, strictly
checked: intact, a tightening unless flagged, green successor for a green record, never
the scored artifact; 014's M4 attempt is the first entry); the promoted attempt is the
one whose candidate IS the crate (fixes 014's two `promoted:true` records); prompt
fixtures for every prompt branch plus guard tests (a prompt edit is a reviewed diff);
driver-diff evidence path-scrubbed plus a guard that refuses to send a machine path.

**Prompt edits landed (each with its fixture diff):** every printing unit is told
stderr is compared (the unit-conditional workaround deleted); the `[ABI CONTRACT]` lines
are fenced as JSON literals in `<abi_NONCE>` blocks (M4 review carry-forward closed). The
u001 render-equality golden was retired as planned; its id/binding half is permanent.

**Gates** (see the entry below for the numbers): `bench check --replay` on the renderer
unchanged (commit A), then on the edited prompts (commit C).

**Gate results** (`bench check --replay`, full TRACTOR ledger, zero tokens):

| Run | Reproduce (strict) | Conformant / drifted | Expected divergence | Problems | `bench check` |
|---|---|---|---|---|---|
| before (old engine) | 198 | n/a | — | 1 (014's M4 attempt) | FAILED |
| commit A (engine, renderer unchanged) | 198 | 198 / 0 | 1 (014, superseded) | 0 | OK |
| commit C (stderr sentence + ABI fence) | 198 | 0 / 198 | 1 (014, superseded) | 0 | OK |

The last row is the point of the change: both prompt edits touched every prompt, and
every recorded attempt still re-judges to its record. Under the old engine the same
edits would have left zero replayable attempts.

## 2026-09-23 — Design B: research re-check, design, adversarial review; DECIDED (user): mechanical

**Baseline at session start (zero tokens):** tree clean and green (424 tests); `bench check
--replay --jobs 6` → `198 reproduce (0 conformant, 198 drifted), 1 expected divergence(s), 0
skipped, 0 problem(s)`, `bench check: OK`, exactly as the previous handoff predicted.

**Research re-check (§15, three subagents, verified end to end on this machine).** No published
C→Rust system measures what the source touches and holds the translation to it (RustAssure fills
100-element symbolic buffers; Syzygy records allocation bounds, not accesses; SACTOR/ENCRUST
adopt "length from a sibling field or a conservative fixed bound" — our blind spot, published as
the method; TRACTOR's official harness has no footprint oracle; &inator "does not determine the
sizes of arrays"). Toolchain facts: `-fsanitize-coverage=edge,trace-loads,trace-stores` traces
every scalar access with no runtime library (`edge` required, else it silently instruments
nothing); aggregate copies, `mem*`/`str*` (fortified to `__*_chk` even at -O0), RMW atomics and
>16-byte vectors are untraced; a `PROT_NONE` access raises SIGBUS on this platform with an exact
`si_addr`; mmap/mprotect/sigaction/sigaltstack all work under the run profile; stable rustc can
trace loads but misses `memcpy` and relies on LLVM-internal flags (not used); no Miri/ASan/libFuzzer
on stable. `__asan_locate_address` gives exact object extents for stack, heap and globals and
reports uninstrumented memory as unknown, also under `sandbox-exec`.

**Prototype (the premise, run before designing).** The validated `read_scalefactors` driver with
every unit argument allocated through a guard API: the harness measured the C's per-allocation
windows, re-ran with each allocation shrunk to its window — the C stayed byte-identical in both
layouts (window flush against the following page, then the preceding one), the VERIFIED Rust
faulted (`scfcod`, call 1: the C touches none of it), a fully lazy Rust passed. Per-call windows
(not whole-run) are required: the driver's own read-back of `bs->pos` masks the eager `&mut *bs`.
A unit with an untraced struct copy was learned and widened correctly (phase L converged in one
round).

**Design.** docs/ORACLE-HARDENING.md §B.0–B.13 (measured-footprint boundary check: sancov
measurement → guard-page enforcement, per call, two layouts, learn/confirm ground truth, a wrapper
generated from the plan's interface lines, a model-written boundary driver as a new stage).

**Adversarial design review** (workflow: 4 lenses → 46 findings → 20 blocker/serious ones each
handed to an independent verifier; the verdicts are in §B.R, authoritative). Two findings change
the shape of the work:
1. **Fail closed, or it is not an oracle (SEC-1/2, reproduced under the real sandbox profile).** A
   candidate can intercept the guard fault before it becomes a signal or replace the handler
   through an unlisted installer; the `capabilities` denylist is "a policy, not an enforcement
   boundary". The runtime must verify its own handler, the exception ports and a canary page after
   every call (§B.R-1).
2. **Mechanical, not model-written (S1, rebuilt independently by two lenses).** The check can run
   the already-validated, mutation-gated `driver.c` unmodified through the generated wrapper, with
   ASan locating each argument's object and per-call copy-in shadows giving exact per-call windows
   — zero tokens, no new stage, record, bench or replay surface, and it subsumes seven other
   findings. Cost: memory reached only through pointer fields stays unchecked (disclosed; a
   partial detector is specified). §B.R-2 recommends it; it reverses the written design's
   direction, so it is the user's call.
Other confirmed serious findings and their resolutions: measure at -O1 (widening was the norm at
-O0); C-side failures are red checks, never harness `Err`s (an `Err` would abort the whole suite);
`mem` and `signal` capability classes (no recorded verdict changes — all 189 recorded crates were
rebuilt to prove it); gates that can actually observe the byte-identity claims (step 0: re-record
`scores.json` at HEAD, which already drifts by six `pipeline.migrate_outcome` values from the R-5
rule); positive controls (the four `read_scalefactors` variants) and a stratified calibration set.
Refuted: binding attempts to the boundary driver, a tightness gate, an env-var table channel, an
overflow finding.

**Landed this session (committed, green): ** `harness_scan::parse_interface` (the plan's
interface lines → wrapper shape; hostile-line refusals; every corpus line parses except zopfli's
unnamed-parameter unit and the two `driver(...)` symbols the plan names differently); the
`capabilities` `mem` class with its regression test (a candidate declaring `mprotect` is red).
Kept in the worktree, uncommitted (the runtime is being reworked to §B.R-2's copy-in shadows and
§B.R-1's integrity checks; the confinement extras are dead code until the orchestrator uses them):
`crates/harness-oracle/src/boundary.rs` + `boundary/` (rh_in runtime v2, parsers, wrapper
renderer, 6 tests), `confine.rs` `Extras` (RUHARNESS_* env + strict read-back of one temp-dir
file, 1 test). Prototypes and every review experiment are under the session scratchpad.

**Next, in order (after the user's B.R-2 decision):** step-0 `bench score --write` gate; revise
§B's body to the decided mechanism; implement the runtime (integrity checks first, mutation-
checked), the wrapper + compiler classifier probe, verify integration (check last, red on C-side
failure, omitted when not configured), the four fixtures; adversarial code review; calibration
run over the stratified set (zero tokens under B.R-2); re-migrate `read_scalefactors` on the
unhinted prompt through the audited hand-off; supersede its old green attempt; re-baseline.

**DECIDED (user, 2026-09-23): "Mechanical now, model-written later if calibration shows it's
needed."** §B.R-2's mechanism is the always-on baseline; a model-written additive boundary driver
(the original §B.7/§B.8, kept in git history at 67a8cea) becomes a §B.13 revisit trigger: adopt
it only if calibration shows the nested-pointer-field gap (§B.R-11) matters in practice. §B's body
is being revised to the decided mechanism; step 0 of the gates (`bench score --write` at HEAD)
runs first.

**Runtime v3 validated before the Rust port (2026-09-23).** The mechanical runtime, run through
a scratch orchestrator implementing §B.4 on three real cases under a run-like sandbox profile:
`read_scalefactors` — verified Rust RED at `bs` in call 1 ("the C does not touch it in that
call"), scfcod-lazy RED at `bs`, fully lazy GREEN, the `bs->buf` over-read GREEN with the
driver-stack detector firing (the disclosed pointer-field limit, correctly surfaced);
`hex2bin` (pointer out-param, 31 string-literal pass-throughs) — C byte-identical in both
layouts, verified Rust GREEN; `006_static_alias` (pointer return, two symbols) — GREEN. Tamper
experiments: macOS maintains `ru_nsignals` (3 handled faults → 0→3), and a candidate that
installs its own handler, survives its over-read and restores the handler before returning is
GREEN under the after-call checks alone and `RH-TAMPER signal` with signal accounting — added
to §B.R-1 as check (1). The new `signal`-class names occur in none of the 191 recorded crates.

## 2026-09-23 — Design B implemented (mechanical, §B.R-2); gates green; calibration next

**What landed** (every workspace gate green: fmt, clippy `-D warnings`, 443 tests):
- `harness-oracle/src/boundary/`: the runtime (`ruharness_guard.c`, its header, the
  probe) — per-call copy-in shadows located by ASan in the measure build, tail/head
  layouts, learn mode, pointer relocation on exit, no address reuse, and the §B.R-1
  integrity checks (signal accounting, handler, exception ports, canary).
- `harness-oracle/src/boundary.rs`: the pure half — strict parsers of the run records,
  windows and learning, the window table, the generated call wrapper and the compiler
  classification probes (baseline / is-pointer / pointee-complete), the runtime digest.
- `harness-oracle/src/boundary_run.rs`: phases 0/M/L/C/R and the `boundary` check; every
  C-side outcome a failed check with the shared lead-in
  (`harness_core::verdict::BOUNDARY_C_SIDE_LEAD_IN`), never an `Err`.
- `verify`: the check runs last, only for `[unit.oracle] boundary = true`, only when every
  earlier check passed; the toolchain entry `boundary: sancov+guard-pages rt=<8 hex>`.
  `CAbiDifferential::boundary_only` is the calibration entry point; `harness bench
  boundary` loops a suite with it, writing nothing.
- `capabilities`: `mem` and `signal` classes; an opted-in unit's candidate never gets
  either; `ruharness_*`/`__sanitizer_cov_*` references are always red (tests).
- `harness-scan`: `parse_interface` exposes the declarator span, pointer returns and
  function-pointer parameters. `confine.rs`: `Extras` (harness-set `RUHARNESS_*` variables,
  strict read-back of one temp-dir file; test).
- The migrate judge: a C-side `boundary` failure is a harness error like a red
  `driver-shape`; a candidate-caused red gets `BOUNDARY_EXPLANATION` (class `oracle`) with
  its fixture `migrate-repair-boundary.txt` and the guard entry — a prompt edit confined to
  a new failure branch; no existing fixture changed.
- Tests: `harness-oracle/tests/boundary.rs` — a synthetic unit shaped like the blind spot
  (a struct read only on some path, a buffer read up to `n`, a pointer return the driver
  dereferences): no entry when not opted in (byte-identity), green for a faithful
  candidate (16 calls, 40 objects, 17 untouched, 16 partial, relocation proven by the
  dereferenced return), red for an object the C never touches and for a read past the
  window with the harness's wording, a candidate that alters fault delivery caught by
  `capabilities` first and by the runtime (`RH-TAMPER handler`) through the calibration
  entry point, the C-side lead-in when an interface line names a type the headers do not
  declare, and the gate (a red `symbol-set` → no `boundary` entry).
- Contracts: docs/SCHEMAS.md "The boundary check"; README.

**Verified through the CLI on the corpus before the tests were written:**
`read_scalefactors` red ("in call 1 of read_scalefactors, the Rust touched the object
passed as `bs` (1 x 16 bytes) the C does not touch it in that call"); `hex2bin` green (57
calls, 114 objects, 31 literals unshadowed); `collided` not applicable — its helper
symbols' types live only in `lib.c` (the driver redeclares them), which the harness cannot
know: the baseline probe reports it honestly. That probe exists because the first version
took ANY compile failure of the is-pointer probe as "pointer" and produced a nonsense
wrapper for a by-value struct.

**Next:** the calibration run (`bench boundary` over the suite, zero tokens) →
adversarial code review → fix pass → opt in `read_scalefactors`, re-migrate it on the
unhinted prompt through the audited hand-off, supersede its old green attempt, re-baseline.

## 2026-09-23 — Design B calibration (§B.R-10): `bench boundary` over the whole suite, zero tokens

**Totals (100 cases):** 30 green, 5 red, 54 not applicable, 11 skipped (not verified / no
unit), 0 harness errors. No green is vacuous (every green has at least one object the C
touches partially or fully). One green carries the pointer-field note (the C reads the
driver's stack through a pointer field: unchecked, disclosed).

**Every red diagnosed by hand — 5 of 5 are real under the rule, 0 false reds:**
- `read_scalefactors` (hidden organic): `bs` dereferenced at entry; the C never touches it
  in call 1. The known blind spot, caught.
- `dequantize_granule` (public organic): `let bs_ref = &mut *bs; … bs_ref.limit` at entry;
  the C never touches `bs` in call 2. Same class, verified green since M4.
- `002_echo` (hidden synthetic): the shim loops `for i in 0..argc` and reads `argv[0]`;
  the C loops from 1 and never touches `argv` when `argc == 1`.
- `wcscat` (public organic): the shim scans `src` to the NUL before knowing the room in
  `dst`; the C reads `src` only while `ptr < dst + numElem` and stops at 5 elements in call
  9 — the classic eager `strlen` over-read of a source that need not be terminated within
  the room.
- `hdr_compare` (public organic): the shim builds a 3-byte slice and the logic reads
  `h1[2]`; the C's `&&` chain short-circuits after `h1[1]` in call 3. **Stance recorded
  (B.R-10 asked for it):** the per-call footprint stands, with no "size fixed by contract"
  exception — that contract is exactly what nobody wrote down, `read_scalefactors` is the
  same shape, and the fix in `ffi.rs` is one lazy read. Practical severity is low
  (every real MP3 header is 4 bytes); the check reports it, the re-migration decides.

**Not applicable (54), classified:** 33 "no data-pointer parameter" (honest: nothing to
guard, mostly synthetic units); 15 "the generated call wrapper does not compile" — a
harness bug, one cause in 14 (a helper symbol defined in `lib.c` but declared in no header:
the wrapper must declare each symbol from its interface line, which is what the line is
for) and one more in `crc16` (a PARAMETER named `crc16` shadows the function inside the
wrapper: bind the real symbol at file scope before parameters come into scope); 4 "the
prototype of `X` does not compile against the unit's headers" (honest: types that live
only in `lib.c`, e.g. `collided`'s helpers — the driver redeclares them, the harness
cannot know); 2 "tracing inactive" — a harness bug: `045_strtok` and `029_strcspn` hand
their pointer straight to libc and make no load of their own, so their objects have no
coverage callback to reference; the probe is the canary, the per-object `nm` check is
wrong (replace it with a refusal of `no_sanitize`/`disable_sanitizer_instrumentation`
attributes and `#pragma clang attribute` in the unit's sources, M12's actual concern).

The three harness bugs go into the fix pass with the code review's findings, each with a
regression test; the calibration is re-run afterwards.

## 2026-09-23 — Design B code review (4 lenses, 20 verified findings) and the fix pass

**Review** (workflow: runtime C soundness, Rust orchestration, contracts/replay, tests &
measurement; every blocker/serious finding handed to an independent verifier). Verdicts:
all four lenses sound-with-fixes; 19 of 20 verified findings CONFIRMED serious, 1 refuted
to minor. Every lens independently rediscovered the three calibration bugs. What the review
found beyond them, all fixed with regression tests:
- **Runtime.** Relocation skipped every object whose shadow was not 8-aligned — all
  byte-element parameters — leaving pointers the C stored dangling (RT-2): now at every
  8-byte offset from the OBJECT start, via `memcpy`, and only where the call changed the
  bytes (which also removes the false relocation of untouched data, RT-8). A learn-mode
  fault in a reservation's gap re-faulted until the 120 s timeout writing an unparseable
  record (RT-3): terminal now, and a second fault on an already-opened object too. A
  process ending inside a unit call (a candidate calling `exit`) produced `RH-ERROR`, which
  phase R turned into a harness `Err` — aborting `bench score/check` for every case and
  leaving the old green on disk (RT-4/R2/C-1): now `RH-EXITED` and a `candidate run failed:
  …` red; no `TightEnd` maps to `Err` any more. A run making fewer calls than the table ended
  with a clean `end` (RT-9): now `RH-DIVERGED`. Gap sizing follows B.R-12 (≥ max(1 MiB,
  size)). RT-1 (re-verify the guard pages) was refuted to minor — the capabilities gate
  denies every page-reprotecting route before phase R — and implemented anyway as cheap
  defense in depth (`mach_vm_region` after each call: `RH-TAMPER protection`; the
  restore-before-return variant is the disclosed residual, like the exception-port one).
- **Wrapper.** Prototypes from the interface lines (14 corpus units), file-scope binding of
  the real symbol (`crc16`'s parameter named `crc16`), locals named by parameter index (R6),
  header paths with `"` or `\` refused (R8), the per-object `nm` rule replaced by a refusal
  of instrumentation-disabling source (`no_sanitize`, `#pragma clang attribute`, …).
- **Harness side.** `parse_tight` range-checks every call/object and accepts `exited`
  (R7); the stale detail names the earlier call's symbol and parameter, never a byte (C-6);
  compiler stderr is capped on a line/word boundary so no partial path escapes the
  scrubber (C-10); the migrate judge's `BOUNDARY_EXPLANATION` applies only to the fault and
  retained-pointer shapes (C-8); a C-side `boundary` failure is a harness error like a red
  `driver-shape`, with the regression test that would pass without it (C-4/TM-4); the `rt=`
  digest covers the coverage flags, the measurement policy and the wrapper as rendered for a
  fixed signature, pinned by a golden (C-9/TM-11); `bench boundary` reports VACUOUS (a green
  that guarded nothing, kept out of the tally), per-parameter figures with a "no power"
  flag, and names every widened object (R4/TM-6); a missing case dir is skipped (R9);
  `verify` and the calibration entry point share one input derivation (R11).
- **Tests (TM-1/2/3/7, TM-9, RT-5).** The synthetic unit now has a below-window read that
  only the head layout can catch, a retained pointer, a process exit inside the last call, a
  run with fewer calls, out-param pointer relocation (the driver dereferences what the C
  stored), a libc-only object (widened, named), a late red (`differential-driver`) proving
  the gate where it matters, and one candidate per fail-closed check — signal accounting
  (a handler installed, used and RESTORED before returning), a Mach exception port, an
  opened page. 13 integration tests; 8 boundary unit tests; 3 migrate tests.

**Calibration bugs closed** (wrapper prototypes, symbol shadowing, the tracing rule): the
re-run after the fix pass is recorded in the next entry.

## 2026-09-23 — Design B calibration, re-run after the fix pass (zero tokens)

**Totals (100 cases):** 37 green, 5 red, 10 vacuous, 37 not applicable, 11 skipped, 0 harness
errors. The 17 not-applicable outcomes that were harness bugs are gone: 7 became green and 10
VACUOUS — a passing check that guarded nothing because every object the unit receives is read
only through libc (`strtok`, `strchr`, `strcspn`, `printLine`-style units: their windows are
learned and widened to the whole object), reported as such and kept out of the green tally
(030_integer_underflow_char_min_multiply_lib, 045_strtok_lib, 009_stack_buffer_overflow_lib, 013_poor_quality_addition_lib, 014_dead_code_lib, 016_divide_by_zero_float_lib, 019_integer_overflow_char_max_multiply_lib, 025_struct_and_errno_and_static_lib, 028_strchr_lib, 029_strcspn_lib). The 37 remaining not-applicable are 33 units with no data-pointer parameter and 4 whose
interface types live only in `lib.c`. The 5 reds are the same five, each diagnosed real
(previous entry). 50 (symbol, parameter) pairs are flagged "no power" — the C never leaves
their object untouched or partly touched in any driver call, so the check can only catch an
over-run past the object's extent there; disclosed per case by `bench boundary`. This is the
calibration the design gates opt-in on: 0 false reds in 42 non-vacuous outcomes.

## 2026-09-23 — `read_scalefactors` re-migrated on the boundary-aware oracle (the blind spot closed)

Opted in (`[unit.oracle] boundary = true`) and re-run through the audited hand-off (plain
Sonnet 5 subagents, `targets/tractor/handoff-tools`, `HANDOFF_ROOT` outside the repo). HEAD's
translate prompt differs from the one the old attempt was recorded under, so the harness
opened a NEW trial `a-13c941dfff95` (R-1) rather than a `.rN` sample; the old green
`a-28d8ddc411f9` is superseded by an explicit `superseded.jsonl` tightening entry naming it.
Three rounds, 0 breaches, 0 deviations (17 tool calls, all inside the batch dirs):
1. **translate → red at `bs`** — the fresh Sonnet translation derived every slice length
   from `limit`/`bands` and dereferenced `bs` at entry (its own report says so), exactly the
   pattern of the M4 verified crate; every other check passed (driver output byte-identical).
2. **repair → red at `scfcod`** — `bs` made lazy (an accessor), `scfcod[i]` still read for
   every band; the check moved to the next object.
3. **repair → GREEN** — `scfcod` read only under `ba != 0`, as the C does: "Rust stays inside
   the C's footprint: 31 call(s), 124 guarded object(s) (6 untouched by the C, 86 partially
   touched, 0 widened) … tail and head layouts clean; note: in call 3 the C reads the driver's
   stack through a pointer field (unchecked)" — the disclosed limit, surfaced.
Promoted with `--promote` (re-verified from the recorded evidence, `prompt: conformant`,
nothing sent); `oracle-latest.json` green with `boundary: sancov+guard-pages rt=fe651697`.
The re-migration ran on the UNHINTED prompt (B.R-13): the repair explanation alone carried
the fix in two turns. Gates and the re-baseline follow in the next entry.

## 2026-09-24 — read_scalefactors re-baselined: the blind spot is closed (hidden 16/17, blind spots 0)

`bench check --suite targets/tractor --replay --jobs 6`: `198 reproduce (1 conformant, 197
drifted), 2 expected divergence(s), 0 skipped, 0 problem(s)` — the new `a-13c941dfff95` is the
one conformant attempt (recorded under HEAD's prompt), `a-28d8ddc411f9` is reported as an
expected divergence through its `superseded.jsonl` entry, no regression on unchanged cases.
`bench score --write`: hidden strict-pass 15/17 → **16/17 (94.1%)**, blind spots 1 → **0**,
non-UB vectors 83/87 → 86/87; public unchanged (70/77, 908/950). `read_scalefactors_lib`
moves from `blind-spot` (Rust segfaulted on 3/6 held-out vectors while verified green) to
`strict-pass` 6/6, `migrate_turns` 1 → 3. The M4 briefing's last known blind spot is gone;
nothing else in the suite moved.


## 2026-09-24 — TUI track: §15 research spike (four time-boxed spikes, Sonnet subagents, verified against crates.io/RustSec/repos and this workspace)

Scope per the kickoff: CLI hardening first (writer lock, `migrate --no-promote` + `harness promote`,
cancellation killing sandboxed process groups, `--json` events), then a thin read-mostly
`harness-tui` review cockpit driven from the ledger, with chat in Claude Code through a small
`harness-mcp`. Numbers below are measured (`cargo tree -e normal --prefix none | sort -u | wc -l`
in scratch projects; RustSec queried per crate, the query validated against a crate known to have
advisories). Workspace today: edition 2021, `rust-version = "1.85"`, toolchain 1.94.1, no tokio,
no crossterm/ratatui/diff/highlight crate; `tree-sitter 0.27` already in the graph.

**Spike 1 — TUI stack.** Options: ratatui 0.30.2 (2026-06-19, active; split into ratatui-core/
-widgets/-macros at 0.30) on crossterm 0.29.0 (crates.io 2025-04, repo commits 2026-09; the
crates.io release just hasn't been cut) — 61 unique crates for the base; termion (unix-only, no
event-stream parity), termwiz (wezterm's weight), cursive (stale since 2024-08), iocraft 0.9
(new, React-like, credible but immature), tui-realm (framework overhead). Helpers: similar 3.2
(+1 crate) over imara-diff/diffy; tree-sitter-highlight 0.27 (+9, fewer here since the core is
already resolved) over syntect 5.3 (+31 via onig/fancy-regex) and synoptic (stale); editor widgets
(tui-textarea stale, edtui +56) rejected — the cockpit is read-mostly and every write goes through
the CLI; tui-scrollview (+7) only if `Paragraph` scroll offsets prove insufficient. No advisories on
any candidate. Full recommended combo: 78 unique crates, `cargo audit` clean over 109. **Chosen
default:** ratatui 0.30 (`default-features = false`, `crossterm`) + crossterm 0.29 + similar +
tree-sitter-highlight, in a separate `harness-tui` crate so the `harness` CLI's own tree does not
grow. **MSRV:** ratatui 0.30 declares 1.88 and tree-sitter-highlight 0.27 declares 1.90; the
workspace's `rust-version = "1.85"` is bumped to 1.90 when `harness-tui` lands (ratatui 0.29 at
MSRV 1.74 is the fallback if 1.85 must hold). **Revisit when** ratatui ships another breaking
release, crossterm cuts a new release, or the cockpit grows in-place editing.

**Spike 2 — side-by-side review presentation.** Surveyed delta, difftastic, diffnav, gitui,
lazygit, tig, jj's `scm-diff-editor`, git-split-diffs, vim diff mode, Claude Code, aider, Codex CLI,
opencode/crush (accept/modify specifics UNVERIFIED), and GitHub/Gerrit/Phabricator/Reviewable as
interaction references. Findings that transfer: difftastic aligns by syntax node, i.e. "align by
function" is a known-good idea; unequal-height sides are padded with filler lines (vim, GitHub);
lazygit's `E` (edit this hunk in `$EDITOR`) is the precedent for a labelled hand edit; Codex keeps
"propose/apply" and "review" as separate modes; none of the terminal tools attach a note to an
accept/reject, and crush buries diffs in the chat stream — both are what the cockpit exists to fix.
**Chosen default:** a vertically stacked list of function PAIRS (C left, Rust right, filler-padded
to equal height) with a thin persistent rail of functions carrying per-function verdict dots; the
function boundary is the unit of navigation (`]f`/`[f`), no synced scrollbars; below a measured
column threshold (explicit override flag; difftastic's width auto-detection regressed three times)
collapse to unified-stacked C-then-Rust per pair. Keys: `j/k`, `]f/[f`, `a` accept (only when
green), `m` steer note, `e` labelled hand edit, `v` verdict detail. **Revisit when** the
function-to-symbol mapping stops being 1:1.

**Spike 3 — CLI hardening mechanisms.** (1) Writer lock: fd-lock 4.0.4 (flock, RAII, +3 crates:
rustix/bitflags/errno; released by the kernel on crash) over fs4 1.1 (same backend, non-RAII API —
the fallback), fslock/file-lock (fcntl record locks are process-scoped: closing any fd drops the
lock), and the existing hand-rolled `create_new` `BenchLock` (harness-oracle/src/bench.rs:612 —
no staleness detection, tells the user to delete it). Lock file `migration/.lock`; pid/host written
for diagnostics only. (2) Process groups: already done — exec.rs:355 `process_group(0)`, group kill
via `/bin/kill -KILL -- -<pgid>` (exec.rs:365), tested, and `sandbox-exec` execs in place so the
pgid survives. The MISSING piece is CLI-level SIGINT/SIGTERM handling: because children lead their
own groups, a terminal Ctrl-C reaches only the CLI (cargo-nextest has the same shape and
re-broadcasts). signal-hook 0.4.4 (+2) over ctrlc 3.5 (+5 on macOS via nix + the objc2/dispatch2
bridge, single handler) and tokio (not in the tree; harness-llm is synchronous). (3) `--json`
events: NDJSON on stdout, zero new deps (serde_json present), header line with the SCHEMAS.md
envelope, `k`-discriminated events, human logs on stderr — cargo's `reason` NDJSON and Claude Code's
`stream-json` as the models; `gh --json` is a snapshot shape, right for status queries only.
(4) Promotion today (harness-cli/src/main.rs:1090-1160) stages `.promote-<id>/`, two-rename swaps,
re-verifies IN PLACE and rolls back on non-green, with evidence-based crash recovery
(`recover_interrupted_promotion`); a standalone `harness promote <unit> <attempt>` relocates that
block unchanged. Gotcha: drivers have a second, simpler promotion path (gen_driver.rs) without crash
recovery. **Revisit when** fd-lock goes 2 years without a release, ledgers move to network storage
(flock/NFS), tokio enters the tree, or attempts get GC'd before promotion.

**Spike 4 — MCP server.** rmcp 3.4.1 (official SDK, 2026-09-23, MSRV 1.88) needs tokio and adds
56 crates for a stdio-only server (its RUSTSEC-2026-0189 is HTTP-transport only); rust-mcp-sdk 2.0
(active, unofficial) as fallback; mcpr/mcp_rust_sdk/mcp-server abandoned. **Chosen default:**
hand-rolled JSON-RPC 2.0 over stdio, zero new crates (~150–300 lines): protocol version 2025-06-18,
newline-delimited, nothing but protocol on stdout; `initialize`, `notifications/initialized`,
`tools/list`, `tools/call`, `ping`, `-32601` otherwise — all Claude Code requires (`claude mcp add`
/ project `.mcp.json`). **Revisit when** a second transport or OAuth is needed, or tokio enters the
workspace for another reason.

**Direction (no change):** the spikes confirm the brief; the only new decision is the MSRV bump.
Total new crates for the whole track: fd-lock, signal-hook (CLI, +5 unique); ratatui+crossterm,
similar, tree-sitter-highlight (harness-tui only). Sources: crates.io API and docs.rs pages for
every crate named; RustSec advisory-db (GitHub API + local clone HEAD 2026-09-14); ratatui v0.30
release notes; github.com repos of difftastic (issues #693/#1064), lazygit keybindings, gitui,
diffnav, git-split-diffs, crush; jj docs; neovim diff.txt; developers.openai.com Codex review docs;
code.claude.com docs (mcp, headless); modelcontextprotocol.io spec 2025-06-18 transports;
nexte.st signal-handling design; doc.rust-lang.org cargo external-tools; rust-lang/rust#93857.

## 2026-09-24 — CLI hardening: design and adversarial design review (15 confirmed, 0 refuted)

`docs/CLI-HARDENING.md` designs the milestone the review cockpit needs from the CLI: a writer
lock, `migrate --no-promote` + `harness promote`, cancellation that kills sandboxed process
groups, and a `--json` events mode. Four review lenses (concurrency, crash consistency &
signals, contract & consumers, dependencies & security), every finding attacked by an
independent verifier against the code: 15 confirmed, 0 refuted; §R of the design holds each
resolution. The ones that changed the design's direction:
- **fd-lock dropped** — std `File::try_lock` (Rust 1.89) is the same `flock(2)` call with zero
  crates; the workspace `rust-version` moves 1.85 → 1.89. `signal-hook` stands (std has no
  signal API). The spike had missed std's lock because it considered only `O_EXCL` as the
  std option — recorded here so the next spike checks std first.
- **A try-lock "holder" probe is a bug** (it takes the exclusive lock for microseconds and can
  fail a real writer with a dead pid in the message): readers only ever READ the holder line.
- **The promotion protocol was not crash-proof** even before this design: recovery was keyed on
  `.<crate>.prev`, which a FIRST promotion never creates and which is removed before the
  attempt's `promoted` flag is written. One marker now spans the protocol, the green tail is
  idempotent in a fixed order, and `recover_promotion` resolves every marker by evidence.
- **Cancellation must be a state the spawn choke point observes**, not just a group kill: a
  SIGKILLed child reaped by the 50 ms poll would be journaled as a `crash-timeout` turn and
  close the attempt red — evidence manufactured by Ctrl-C. `Error::Interrupted` is never a
  `ChildEnd`; `built_with_env` gains the outer/inner result shape `tool_outcome` has.
- **The harness must die BY the signal** (`emulate_default_handler`), not exit 130: measured on
  this machine, interactive bash 3.2 and zsh 5.9 continue a `for u in …` loop after a child
  that exits 130 and abort it after a child that dies by SIGINT.
- **`harness promote` binds the record to the current inputs** (`unit_source` + `driver`, the
  R-5 provenance rule) and re-establishes migrate's preconditions (plan staleness, R6 driver
  freshness); `[llm.migrate] promote_on_green = false` makes "Accept = explicit act" sticky
  across the several invocations one `external` attempt takes.
- **Events carry ledger values verbatim** (the Turn's closed `result` set, a `UnitReport` struct
  shared by the human line, the event, the cockpit and the MCP bridge) and machine `kind`s come
  from typed errors (`Locked`, `Stale`, `Awaiting { attempt }`, `Interrupted`), not prose
  matching; the lock's in-place write follows the symlink discipline of every other write.
Follow-ups (not this milestone): `verify` lacks the R6 gate; driver-attempt Accept; queueing on
contention; an async client for cooperative cancellation.

## 2026-09-24 — CLI hardening IMPLEMENTED (writer lock, `promote`, cancellation, `--json` events)

Built against the reviewed design (`docs/CLI-HARDENING.md`, now "IMPLEMENTED"), then a
4-lens adversarial code review (11 confirmed, 0 refuted; §R) and a fix pass with regression
tests. What landed:
- **Writer lock** — `harness_core::ledger::WriterLock` on `migration/.lock` via std
  `File::try_lock` (zero crates; MSRV 1.85 → 1.89): symlink/hard-link-proof open protocol,
  holder line written under the lock and truncated on clean release, readers only READ it,
  `Error::Locked` fail-fast with the holder named. Every writing command takes it; `bench
  score|check` lock every selected case up front and hold across both passes; `bench
  boundary|init` per case. `BenchLock` migrated to the same mechanism (no more "remove it
  yourself"). `state status` is two-phase and reports `write in flight` only for a LIVE holder
  (`kill -0`) — every signal death leaves a dead holder's line, and the review caught that it
  would have masked real contradictions.
- **Promotion** — `promote_attempt` with one marker for the whole protocol, an idempotent
  green tail (verdicts → status → `promoted` → `.prev` → marker last), `recover_promotion` by
  evidence (finish or roll back; a FIRST promotion is now covered), `migrate --no-promote`,
  `[llm.migrate] promote_on_green`, and `harness promote <UNIT> <ATTEMPT> [--replace]` with the
  full refusal list (clean id, record id/unit, migrate record, green, digest, binding to the
  current `unit_source`+`driver`, plan staleness, R6 driver freshness). A rolled-back
  promotion reports its checks but never a `verdict` line (nothing was stored).
- **Cancellation** — `exec.rs`: `CANCELLED` + a registry of live process groups; spawns happen
  under the registry lock; a child that ends after the cancellation is `Error::Interrupted`,
  never a `ChildEnd` (`built_with_env` gained the outer/inner result shape); the handler kills
  every live group, writes its courtesy output from a helper thread with a 250 ms budget (a
  stalled `--json` consumer or a closed stderr must not stop it), then dies BY the signal
  (`emulate_default_handler`). SIGHUP is registered only when the output is a terminal, so
  `nohup harness … &` keeps its inherited `SIG_IGN` — both pinned by e2e tests (stalled pipe;
  `sh -c 'trap "" HUP; exec harness …'`), and the cancellation e2e now watches a spinning C
  driver named `drv_c` die.
- **`--json` events** — `report.rs` (process-global mode, whole-line writes under a mutex),
  the `ruharness-events` v1 stream (header/result, message, facts/unit via
  `harness_core::status::UnitReport` shared by the human line and the event, turn-start/turn-end
  from a `harness_llm::progress` sink the trajectory reports to, attempt with the promotion
  reason, check/verdict — including migrate's final judged turn at `attempt-verdict.json` —,
  promote, awaiting with the exact resume command, error with typed kinds from
  `Error::{Locked, Stale, Awaiting, Interrupted}`). `run_triage` carries the typed `Awaiting`
  through its batch fold (the review caught it re-stringifying it).
- One new crate: `signal-hook` 0.4.4 (+`signal-hook-registry`, `errno`). Deviation from the
  design recorded: the progress sink is process-global (installed once under `--json`) rather
  than a `MigrateParams` field — 16 construction sites, same semantics.
Gates: fmt/clippy clean, `cargo test --workspace` green (465 tests incl. the three hardening
e2e tests), `bench check --suite targets/tractor --replay --jobs 6`: `198 reproduce (1
conformant, 197 drifted), 2 expected divergence(s), 0 problem(s)`, OK — no regression.
Follow-ups (from both reviews): `verify` lacks the R6 gate; driver-attempt Accept; queueing on
contention; an async client for cooperative cancellation. Next: the `harness-tui` design.

## 2026-09-24 — harness-tui: design and adversarial design review (20 confirmed, 0 refuted)

`docs/TUI-DESIGN.md` designs the review cockpit and the two CLI additions its acts need
(`migrate --steer --from`, `harness override`). Four review lenses (ledger & replay, read model
& pairing, process & acts, scope), every finding verified against the code: 20 confirmed, 0
refuted (9 verifiers hit a session limit and were resumed from the journal). What changed:
- **A steer attempt's evidence must come from committed evidence only.** The existing repair
  rendering appends a driver-output excerpt read from gitignored `migration/build/<unit>/`,
  which belongs to whatever ran last; a steer turn rendered from it would show the model
  someone else's output and give the attempt an id that depends on scratch. The steer turn
  renders from the seed's stored `attempt-verdict.json` without the excerpt — deterministic,
  because stored verdicts carry no machine paths (checked: 0 of 103 committed).
- **The first turn is a job property** (`FirstTurn::{Translate, Steer}`), the record carries
  `seeded_from` + `steer_note`, and every verification path loads the record first — the old
  engine hard-codes turn 1 as `translate` and renders HEAD's translate request.
- **`--from` is required**: the ledger defines no order over a unit's attempts (content ids, no
  timestamps), so "the latest attempt" does not exist.
- **A hand edit must never score as the pipeline's.** scores.json carries no provider, so a
  human attempt that satisfied R-5 would count as strict-pass; R-5 moves into harness-core as
  `attempts::provenance` with a `Human` outcome that `bench` reports as a PROBLEM. `override`
  judges exactly `logic.rs` + `ffi.rs` through the one migrate judge (a verbatim crate copy
  would bypass the harness-owned manifest and lint structure) and refuses a byte-identical
  edit (which would make provenance ambiguous).
- **No automatic spawn**: the resume watcher only marks "response present"; `R` asks and
  re-spawns the TUI's own argv (the event's `resume` string is a human hint without `--json`).
- **The cockpit's child runs in its own process group** (a terminal hangup would otherwise
  kill the harness by the default action — its SIGHUP handler is off under pipes — orphaning
  sandboxed groups; reproduced), the TUI has its own signal path, and it reloads only after
  reaping (on a signal the CLI emits `result` before dying with the lock line; `kill -0` reads
  a zombie as alive).
- **Pairing**: shims found in every source file (the M0 crate has an inline `mod ffi`), callees
  resolved through `use` imports and aliases; C spans sliced only when the file still matches
  the scan; tabs expanded at render (both corpora are tab-free, so a synthetic fixture pins it).
- **Shape**: `harness-tui` is a library (the read model, for harness-mcp) plus a binary behind
  the default `tui` feature; `default-members` keeps a plain root `cargo build` lean.

## 2026-09-24 — review acts implemented (steer, override, provenance in core); harness-tui read model; session split

**Step 1–2 of docs/TUI-DESIGN.md §8, implemented and tested:**
- harness-core: `attempts::{current_binding, unit_crate_digest, provenance}` — the ONE
  implementation of R-5 (`Provenance::{None, Pipeline, Ambiguous, Human}`; a steer attempt that
  reproduced its seed collapses into the seed); `AttemptRecord.{seeded_from, steer_note, note}`
  (additive, omitted when absent); `UnitReport.promotion_interrupted` (reported instead of a
  contradiction while a promotion marker waits for recovery and no live writer holds the lock).
- harness-llm: `FirstTurn::{Translate, Steer}` on the job; the steer turn rendered from the
  seed's committed candidate + stored verdict only (never the build-dir excerpt), with
  `[GUIDANCE]` after `[HISTORY]` on EVERY turn of a steer attempt (a stateless repair must not
  lose what the reviewer asked for — a small extension of the design, which only said "then
  ordinary repair turns"); verification builds the first turn from the RECORD; the
  evidence-only drift rule covers a steer first turn; `record_human_attempt` through the
  migrate stage's one judge. New prompt fixtures `migrate-steer-{red,green,repair}.txt`,
  reviewed; every translate/repair fixture unchanged.
- harness-cli: `migrate --steer --from` (required together; the refusal lists the seeds),
  shell-quoted `resume` + additive `awaiting.args`, `harness override` (exactly logic.rs +
  ffi.rs; shape, symlink, size and identical-source refusals), bench on the core provenance
  rule with a PROBLEM for a human-promoted crate and `skipped (human)` in `--replay`.
- Tests: core provenance outcomes; steer rendering (no excerpt, byte-identical across a
  build-dir rewrite, same id), seed refusals, conformant replay of a steer attempt from its
  record, human attempts red/green/check/harness-error; e2e `steer_override.rs` (a note with
  quotes, `&` and `$x` resumed through `sh -c "$resume"` finishes the SAME attempt; override
  refusals; human label; promote).

**Step 3 (harness-tui library) implemented:** `crates/harness-tui` with `model` (Snapshot,
UnitView with ordered attempts and `ProvenanceView`, facts freshness), `pairs` (facts-guarded C
spans; tree-sitter-rust shim/callee location in any file, through `use` aliases), `display`
(tab stops, control and bidi characters to `?`, char-boundary cut); tested on the committed
tractor and zopfli ledgers. The `tui` feature's dependencies are declared (ratatui 0.30 with
`crossterm_0_29`, similar, tree-sitter-highlight, tree-sitter-c, signal-hook) but the front end
is not written: the binary prints that and exits 2. Workspace `rust-version` 1.90;
`default-members` leaves harness-tui out of a plain root `cargo build`.

**Session split (user, 2026-09-24):** the terminal front end (§8 step 4) moves to a fresh
session; `docs/NEXT-SESSION.md` is its kickoff. The adversarial code review of step 1–2 ran at
the end of this session: 16 findings confirmed, 0 refuted, 9 distinct — the worst: a steer
seeded from a human attempt would launder a hand edit into `Pipeline` provenance, and a steered
crate is indistinguishable from unassisted pipeline output in scores.json. They are recorded,
OPEN, in docs/TUI-DESIGN.md §R2 (full text: docs/reviews/2026-09-24-steer-override-code-review.md);
the next session's first task is their fix pass.

**Privacy prompt (user report):** the oracle test `sandbox_denies_network_home_reads_and_stray_writes`
ran `/bin/ls $HOME` UNSANDBOXED as its control; `ls` stats every entry, so each `cargo test
--workspace` touched `~/Music` and network shares mounted in the home folder, and macOS asked
for Apple Music and network-volume access. The control now lists `~/.cargo` (else `~/.rustup`,
else `ls -d ~`), which proves the same sandbox denial without touching privacy-protected folders.


## 2026-09-24 — §R2 fix pass (steer/override/provenance), and its own review

The nine findings of the step 1–2 code review (docs/TUI-DESIGN.md §R2), each fixed with a
regression test that fails without it (27 rule-guarding mutations run, every one killed after
two tests were strengthened; one survivor showed a check that another check already made —
the duplicate was removed so each rule lives in one place). What changed:
- **Provenance is authorship, not provider kind.** `attempts::authorship` follows `seeded_from`
  through every record of the unit (bounded, so a hand-edited cycle cannot loop): an unseeded
  model attempt is pipeline output; a steer attempt whose chain reaches a `human` attempt IS
  that hand edit (one hop or several, red or green seed); any other steer attempt is `Steered`.
  **Decision (finding 2, the one design question):** a steered crate is a bench PROBLEM, like a
  hand edit — the note is free human text that can carry the fix, or the TRACTOR vectors the
  model must never see (M4-DESIGN §2), so scores.json holds unassisted pipeline output only. An
  unassisted model attempt with the same candidate still outranks both. Every other pipeline
  figure (`migrate_outcome`, the scored unverified candidate) counts unassisted attempts only.
- **Steer fields are integrity-bound.** New additive `seed_verdict` (blake3 of the seed's
  `attempt-verdict.json` bytes); `replay_divergences` — the one function every verification
  path passes through — requires the record's `(seeded_from, steer_note, seed_verdict)` to equal
  the job's first turn, and `recorded_pairs` requires the recorded turn 1 to be of kind `steer`
  and to pose the note as `[GUIDANCE]` before `[TASK]` with `[HISTORY]` naming the seed (and a
  non-steer record's to pose no `[GUIDANCE]`). Adding, removing or editing the fields, or the
  seed's verdict, is an integrity error, never drift or a divergence.
- **Human attempts.** An override killed mid-judge leaves an `in-progress` record under the
  edit's content-derived id: the same edit now reclaims it (`reset_unfinished`); a finished one
  stays refused; an unfinished MODEL record under a human id is refused as inconsistent. A
  deny-scan red prints its violations and keeps the two files in `attempts/<id>/edit/src/`, so
  every human attempt holds what its `response_hash` hashes.
- **Hyphen-leading notes.** Every `awaiting` hint (migrate, observe, gen-driver — the last one
  also lost its run flags before) attaches its values (`--steer='- keep it'`); clients pass
  `--steer=<note>`/`--note=<text>` as one argv element. Round-trip tests through `sh` and clap.
- bench's provenance, pipeline figures and replay skip are pure helpers with unit tests.

**The fix pass's own review** (three lenses, 8 findings, 7 confirmed, all low, 1 refuted):
doc comments stranded on the wrong functions, the scores.json contract docs and two design
sentences still describing the old rule, the §4 hand-edit `--note=` that the fix had dropped,
a pinned replay blaming the seed's verdict for an edited `seeded_from` (the recorded evidence
is now checked first, and the message names both possibilities), the observe/gen-driver hints,
and a reclaim test that passed without `reset_unfinished` — all fixed.

**Gates.** fmt, clippy `-D warnings`, `cargo test --workspace` green. `bench check --suite
targets/tractor --replay --jobs 6`: replay `198 reproduce (1 conformant, 197 drifted), 2
expected divergence(s), 0 skipped, 0 problem(s)` — identical to the baseline run at the start
of this session. One run under a load average of 33 (mutation runs, review agents and a pty
test in parallel) reported `011_static_dag_lib: driver no longer validates`; the same
`validate_driver` call is green 3/3 in isolation (4.9 s each) and on the quiet re-run below —
driver validation has timing-sensitive checks, so the gate is only meaningful on a quiet
machine.

## 2026-09-24 — harness-tui: the terminal front end (TUI-DESIGN §8 step 4)

Built against the reviewed design, then a four-lens adversarial code review (27 confirmed, 0
refuted — §R3), a fix pass, a verification of that fix pass (4 partial fixes, 18 new issues
confirmed — also in §R3) and a second fix pass. Every fix has a regression test; the
rule-guarding ones were mutation-checked (27 mutations across the two passes, all killed
after two tests were tightened).
- **Library, for every client** (no terminal crates, reused by harness-mcp): `events` (the
  typed `ruharness-events` reader; unknown `k` kept as `Other`, a non-JSON line as `NotJson`;
  lines bounded at 1 MiB) and `spawn` (the child in its own process group, stdin null, two
  reader threads, over only after BOTH pipes hit EOF AND it was reaped, `/bin/kill -INT` only
  while unreaped, the signal path's interrupt-and-wait). Event fixtures were recorded from the
  real CLI on a zopfli copy (migrate awaiting/green, promote rolled back, scan locked).
- **Front end** (`tui` feature): `highlight` (tree-sitter-highlight over both grammars' own
  queries; plain on failure), `app` (state; keys return commands; every act shows its exact
  argv and needs a plain `y` to a prompt drawn whole with no input pending; notes checked
  against the CLI's rules), `view` (grapheme-exact widths, only visible rows built, windowed
  rail, failures-first verdict strip, overlays scrolling by wrapped rows), `handedit`, `main`.
- **A hand edit is never lost** — the rule the two review rounds converged on: the temp dir
  goes only when the override recorded it (its `attempt` event), it changed nothing and left
  nothing, or on an explicit armed `D`; everything else keeps it, `E` offers it again, exits
  print where it is, TERM/HUP while the editor runs are forwarded to it and the cockpit dies
  only once it is gone.
- **What the tests found that reviews did not:** the pty end-to-end (`script`, keys, a
  spinning C driver, SIGHUP to the cockpit's group) failed on its first run —
  `Terminal::clear` asks the terminal for the cursor position, a terminal that never answers
  failed the hand edit after the editor exited, and the error path then deleted the edit.
  The resume now repaints through `resize`, and staging precedes any terminal call.
- **No new crates.** serde_json became a plain dependency of the library (already in the
  tree via harness-core). ratatui's crossterm has bracketed paste on by default.
- **Recorded, not done:** the editor's own crash (not a signal) while the cockpit is killed
  -9 is out of reach (nothing runs); a hand-edit override the user quits away from may still
  record the kept edit (said on exit).

## 2026-09-24 — harness-mcp: design and adversarial design review (20 confirmed, 1 refuted)

`docs/MCP-DESIGN.md` designs the stdio MCP server (hand-rolled JSON-RPC 2.0, MCP 2025-06-18,
zero new crates, reusing `harness_tui::{model, events, spawn}`). Three lenses (protocol,
trust, contract), every finding verified; §R holds the resolutions. The one that reshaped it
(high, found by all three lenses): an `external` hand-off answered by the chat agent — which
can read the repo, the held-out vectors and the conversation — would be recorded as blind,
unassisted pipeline output and scored, bypassing the audited blind protocol (M4-DESIGN §R R2).
So v1 poses **steer attempts only** (authorship `Steered`, a bench PROBLEM), retries only in
the record's own run shape (never an unseeded `external` one), promotes existing attempts,
and has no verify / fresh-migrate / hand-edit tools. The rest: provider list and targets are
server policy (`--provider`, `--target-root`), progress notifications against the client's
30-minute idle abort, a shutdown path that interrupts the child, one act in flight with `busy`
refusals, untrusted values wrapped in `structuredContent`, size caps. Not implemented yet —
the next session's task (docs/NEXT-SESSION.md).

## 2026-09-24 — Direction change (user): the cockpit becomes a user-friendly wrapper with chat inside

After trying the cockpit, the user set its direction (recorded in full in docs/TUI-DESIGN.md
§9; nothing built yet):
- **Audience:** people who do not navigate with vim-style keys — "if we wanted that, we could
  just stay in the CLI". The TUI is a discoverable wrapper: arrow keys and the mouse, `Enter`
  / `Esc` / `Tab`, menus and on-screen hints; vim keys at most optional aliases.
- **Navigation by file:** a file tree of the target as the main navigator.
- **Deterministic actions on `Enter`** (scan/parse, units, detectors, plan, verify, promote,
  status) run behind the scenes and report in plain language; the exact command stays one
  keypress away.
- **Chat inside the cockpit, like Copilot**, for model-driven work: "migrate this" is asked in
  chat, which kicks it off through harness-mcp and a project skill that knows the workflow.
- **This reverses** the §15 spike's "chat lives in Claude Code through harness-mcp, not in the
  TUI": the chat pane will embed an existing agent runtime headless (Claude Code's streaming
  mode first — the user's existing access, no API key; a spike must confirm its current
  flags, auth and permission prompts), with harness-mcp as its tools. Everything else holds:
  the ledger is the truth, every write is a spawned CLI command, nothing runs without the
  user's confirmation, provenance stays honest (a chat-requested migration is labelled and
  never scored as unassisted), no second agent runtime, no unvetted crates.
- **Order proposed:** (1) the wrapper UX design → review → build on today's engine;
  (2) harness-mcp, adding the requester label for chat-requested migrations (MCP-DESIGN §7);
  (3) the chat pane after its spike, plus the "migrate this" skill.

## 2026-09-24 — harness-mcp: the stdio MCP server (MCP-DESIGN, built, reviewed three times)

`crates/harness-mcp` (one binary; harness-core, harness-tui without its terminal front end,
serde_json, signal-hook — **zero new crates**, 51 packages in its tree, all already locked; a
default workspace member), built against the reviewed design; then a four-lens adversarial code
review (protocol & process, trust, contract, tests: 33 confirmed, 0 refuted — docs/MCP-DESIGN.md
§R2), a fix pass, a verification of that fix pass by three checkers (20 more confirmed: 3
partial fixes, 5 test gaps, 12 new — §R3), a second fix pass, a check of the second pass (8
more, 2 medium — §R4) and a third, short pass. Every rule-guarding fix of the three passes was
mutation-checked. The findings shrank each round (33 → 20 → 8), and none after the first
touched the central rule.
- **Protocol**: hand-rolled newline-delimited JSON-RPC 2.0, MCP 2025-06-18 always; 1 MiB lines
  read without buffering past the cap; batches `-32600`; unknown tool / bad arguments `-32602`
  from ONE schema definition that is both `inputSchema` and validator; loose `outputSchema`s (a
  client validates `structuredContent`, refusals included). One act in flight, `busy` refusals,
  reads answered meanwhile, `notifications/cancelled` → the act's process group interrupted and
  no response, progress only with a token (closed values only; a 30 s heartbeat), shutdown on
  EOF / stdout failure / SIGINT-TERM-HUP (dies by the signal) / a panic (non-blocking hook, exit).
- **Tools**: `harness_status`, `harness_unit` (+ `symbol`, every attempt id), `harness_steer`,
  `harness_answer` (new in the fix pass), `harness_retry` (steer attempts only; an `external` one
  names its model), `harness_promote`; `harness_status` pages its units with `after`.
- **Decision (the fix pass's one design change): `harness_answer`.** The review showed the
  design's file-based answering needed `traces/` writable, so a chat agent could answer a pending
  BLIND hand-off by file and the CLI would record it as unassisted pipeline output (TRUST-1,
  CONTRACT-1) — and a retry refusal even invited it. Now the server answers only the hand-offs
  its own acts posed (remembered per target and attempt: response file, argv, answering model),
  only when the caller names the attempt's model (a name check, stated as such), writing the
  response atomically (temp + hard link, never over one) with token counts 0 (a guessed count
  below the prompt size voids the turn). The recommended deny list closes all of `migration/**`
  to the runtime's file tools; pending blind hand-offs (migrate AND driver) are counted in the
  status head, flagged on their unit and refused by every tool; `harness_retry` refuses every
  unseeded attempt, of any provider (TRUST-7: a live retry would record fresh pipeline output
  the chat selected). A shell can still write any file — the remaining, stated edge; the README
  also says not to serve the benchmark's case trees to chat (one holds a pending blind hand-off).
- **Other decisions**: a JSON value is plain only in its closed set or the harness's exact
  attempt-id shape (unit ids, profile names, check names wrapped — TRUST-4), except the values
  `answer_with` hands back (a model name, an attempt id), plain in their shape (VC-2); a preflight
  before every read AND act of every file the read model reads or hashes (no symlinked ledger
  files — a TOML parse error quoted a linked `~/.env` line —, paths that stay inside the target,
  regular files — a FIFO facts path hung the server —, caps: records and verdicts 1 MiB,
  facts/plan/drivers/sources 64 MiB (a deliberate deviation from the reviewed 1 MiB: they grow
  with the project), crate trees 32 MiB, 256 MiB held, 4 GiB hashed per read); a 48 KiB result
  budget written outcome first (Claude Code passes 100 000 characters / 25k tokens of text to the
  model and ignores `structuredContent`), oversized items skipped, failed checks before passes,
  attempt ids last; read WORK bounded as well as bytes (≤ 50 000 facts files, units × facts ≤ 50
  million, plan bytes × units ≤ 4 GiB, 4 GiB hashed — checked after the facts pass too), with
  `Facts::include_closure` indexed in harness-core (linear, the same result) and `pairs` reading
  each C file once per call in harness-tui;
  `spawn::interrupt` signals the child's process GROUP (harness-tui's library, so the cockpit
  too), reader threads via `Builder` (never a panic under the slot lock); the note rule moved into
  `harness_core::attempts::note_problem` (harness-llm's `validate_note` delegates, byte-identical)
  so the server checks notes with the CLI's own function.
- **Relation to the direction change recorded in parallel this session** (the entry above):
  this session ran the kickoff it was given — harness-mcp before the wrapper UX. The server is
  the chat pane's future tool surface as built; its rule (what chat contributes is labelled
  Steered, never scored) is the direction's "provenance stays honest". Still to add for "migrate
  this" from chat: the requester label (MCP-DESIGN §7) — this server poses no fresh translation
  until a ledger label records who asked.
- **Revisit when**: a real target's read needs more than 4 GiB of hashing or blocks the loop
  noticeably → reads on a worker thread; a client sends no progress token for long acts → an
  async run-id shape (§7); a ledger label records the requester → a fresh-translate tool for
  live providers (§7).
- **What the tests found**: the e2e's first spinning-driver plan failed on the oracle's
  driver-shape gate (a driver may not call `access`), so the spin moved to zopfli's own `main`,
  which the whole-program check runs (`whole_c`/`whole_mixed`) outside u001's binding; the first
  e2e promote was refused because zopfli's u001 is already verified (`replace`); a shutdown test
  raced the fake's `trap` under parallel load (it now waits for the fake's first event). A failed
  mutation run left a fake spinner running — found by a checker, killed, and the in-process tests
  now kill their fakes' groups (and remove their temp dirs) on drop; a test the second pass
  added waited for "any progress" while a 100 ms heartbeat could come first, so under the
  replay's load its fake was interrupted before its `trap` existed — it now waits for the fake's
  own event.
- **Mutation checks**: first pass 38 reverts — 34 killed, the 4 survivors showed tests that
  could not see their rule (a colliding file name, a fake silent after SIGINT, spoils the loaders
  reject anyway), strengthened → 38/38. Second pass 18/18, third pass 7/7. Not mutation-covered
  (stated): the atomicity of the response write, `Builder`'s error path and the non-blocking
  panic hook (no way to induce them in a test), and the retry's answering model taken from the
  caller (equal to the record's by the check before it).
- **Gates**: fmt, clippy `-D warnings` (workspace, all targets), `cargo test --workspace` 611
  passed (harness-mcp: 61 unit, 4 protocol, 1 end to end). `bench check --suite targets/tractor
  --replay --jobs 6` at the start of the session and again on the final code: replay `198
  reproduce (1 conformant, 197 drifted), 2 expected divergence(s), 0 skipped, 0 problem(s)`,
  `bench check: OK — no regression` — identical.

## 2026-09-24 — Reconciliation of the parallel sessions (harness-tui front end ∥ harness-mcp)

Two sessions worked on 2026-09-24 in parallel: one built the cockpit's terminal front end and
recorded the user's direction change, the other built harness-mcp on top of it. Checked
afterwards, from `main` at 4c140b7:
- **Nothing lost.** `cargo test --workspace` 611 passed, 0 failed; the cockpit's pty tests
  (`a_hangup_cancels_the_running_harness_and_its_sandboxed_group`,
  `a_terminated_edit_is_never_lost`) pass.
- **The MCP session's changes to harness-tui** (`git diff a02e79d 4c140b7 -- crates/harness-tui`):
  `spawn::interrupt` now INTs the child's process GROUP (`/bin/kill -INT -- -<pgid>`), reader
  threads start through `Builder` (a failure kills and reaps the child instead of panicking),
  a non-blocking `try_interrupt` for panic hooks; `pairs` reads each C file once per call (same
  results: a stale or unreadable file is still "stale"). The cockpit's `x`, `Q` and its own
  signal path all go through `spawn::interrupt`, so they now reach the whole group — which
  TUI-DESIGN §4 already said. The group holds only the CLI: every process the oracle spawns
  leads its own group (`harness-oracle/src/exec.rs`, `process_group(0)`), so the CLI still
  cancels its sandboxed groups itself.
- **The cockpit opened once** in a 120×40 pty on the read_scalefactors case: split layout, the
  pair, the green verdict; `q` exits 0 and restores the terminal (paste off, cursor, alternate
  screen). Seen in passing, for the redesign: the bottom key-hint line is cut at the right edge.
- **Docs reconciled**: TUI-DESIGN status, §0, §1 (the library now holds `events` and `spawn`,
  and harness-mcp depends on it) and §9's order (harness-mcp is built; its requester label
  remains); README: the cockpit and harness-mcp sections now say how they work together today
  (a separate agent session, `g` to re-read after an act from chat, the writer lock between
  them) and where the cockpit is going; CLI-HARDENING's "next milestone". Stale code comments
  (the `Cancel` doc comment in app.rs, the `tui` feature comment in Cargo.toml) are left for the
  wrapper build.

## 2026-09-24 — Cockpit wrapper: §15 spike (approachable TUIs; mouse and trees in ratatui)

Time-boxed, three subagents (UX patterns from live sources; ratatui/crossterm mechanics from
the locked crates' sources; a map of today's engine), premises re-checked by hand. Findings
that shaped docs/COCKPIT-WRAPPER-DESIGN.md:
- **Arrow/Enter/Esc/`?`** is chess-tui's scheme (github.com/thomas-mauran/chess-tui); a
  persistent, focus-dependent hint bar is zellij's answer to "nothing to memorise"
  (github.com/zellij-org/zellij/discussions/1270); gitui keeps quit unambiguous (`Esc` closes
  a popup, `q` quits only without one — gitui-org/gitui#771).
- **The command behind an action**: lazygit's command log shows git commands as they run
  (toggle `@`), but not before — a long-open request asks for exactly that
  (jesseduffield/lazygit#2572). The cockpit shows the argv in the confirm dialog (before) and
  in the activity details (during/after).
- **Menus**: lazygit's `?` menu lists actions with keys (arrow + Enter) but shows no disabled
  state (lazygit.dev/keybindings). Decision: inapplicable items hidden, blocked items greyed
  with the reason.
- **Long operations**: lazygit's push/fetch spinner locks the UI with no cancel
  (jesseduffield/lazygit#3324) — the anti-pattern; the cockpit keeps browsing free and
  offers Cancel.
- **Mouse**: on by default in zellij (Shift for native selection) and btop; opt-in in k9s;
  "not a goal" in gitui. Users of lazygit asked for a way to turn it off (#602) → on by
  default, `--no-mouse`. Selection under capture: Option-drag (Terminal.app, iTerm2),
  Shift-drag elsewhere; tmux best effort.
- **crossterm 0.29 `EnableMouseCapture`** writes `?1000h ?1002h ?1003h ?1015h ?1006h`
  (verified in `crossterm-0.29.0/src/event.rs`): 1003 reports every mouse movement, which
  would flood the loop and keep the confirm prompt's "no input pending" arming from ever
  holding. Decision: our own `Command` writing `?1000h ?1006h` (press/release/wheel, SGR),
  crossterm's `DisableMouseCapture` (resets all five) on every exit path. crossterm reports
  no double-click (the app times it); `Rect::contains(Position)` and `ListState::offset()`
  suffice for hit testing (a sketch `cargo check`ed against the locked versions); bare `Esc`
  is returned without a fixed delay.
- **Tree widget**: ratatui has none. `tui-tree-widget` 0.24.1 (crates.io API: MIT, released
  2026-08-09, 860k recent downloads; deps ratatui-core/ratatui-widgets/unicode-width — all
  already locked, zero new crates; source read: `click_at`, `rendered_at`, identifiers unique
  among siblings, no `unsafe`) is vetted and viable, but not taken: a flattened row list
  (~200 lines) is how the cockpit already renders its lists, and the widget's 24 breaking
  releases would pace our ratatui upgrades. Revisit if the hand-rolled tree passes ~400 lines
  or needs drag/multi-select.
- **Engine map**: no per-file state or file → unit index exists (`Snapshot` aggregates
  freshness only); units own files (`unit.files`); the scanner's file rule is private to
  harness-scan (`collect_source_files`) — to be shared through harness-core; findings live in
  `observer/findings.jsonl` and the cockpit never reads them; `scan`, `plan`, `detect`,
  `verify` are deterministic writers under the lock (`plan`/`detect` refuse stale facts);
  `observe`, `migrate`, `gen-driver` call a model; there is no plan-approval command.
- **Seen when opening the cockpit** (reconciliation step): the bottom hint line is cut
  mid-entry at 120 columns; a target without `harness.toml` is refused with a raw io error.

## 2026-09-24 — Cockpit wrapper: design, adversarial design review (46 → 13 → 1), design only

`docs/COCKPIT-WRAPPER-DESIGN.md` designs TUI-DESIGN §9 "Suggested order" 1: a file tree of the
target as the one navigator, the View showing the selection, `Enter` for a menu of what fits the
node's state, armed confirmations worded for a person, an always-visible activity panel that
narrates in plain language (the command one key away), the mouse in a second build. Not built —
the user asked for the design only this session.

**Review.** Four lenses (usability for non-vim users, safety & provenance, engine reuse, scope),
then an independent verifier per lens: 46 findings, 43 confirmed, 3 partly, 0 refuted (13 high).
A checker of the revision found 13 more (3 high: Modify let the target's `harness.toml` pick a
paid provider; ⚠ on states nothing could clear, stranding zopfli's u001; "record the crate as it
is" hit dead ends and relabelled unknown authorship as human). Both rounds' resolutions are in
the design (§R, §R2); a second, scoped check confirmed all 13 against the code (e.g. u001 passes
the "known code" test through the verdict's `rust_crate`, the same comparison `promote` makes)
and found one wording slip, fixed.

**What the review changed** (decisions):
- **Two builds, each reviewed**: Build A (keyboard-complete navigator, starting with the bugs
  below), Build B (mouse). One layout down to 80 columns; Activity visible at every width.
- **Confirmation**: arming is a latch — drawn whole, 300 ms since the last input READ, nothing
  pending (today's `poll(0)` kept). Keys before arming are dropped with visible feedback. Focus
  starts on the safe button; after arming a letter, or a move plus `Enter`, confirms — so a held
  `Enter` (auto-repeat arrives as Press) can never run an act. Quit and cancel are armed dialogs.
- **Provenance**: Re-check (`verify`) only on code the harness knows — a recorded attempt's
  candidate, or what the oracle last judged (the verdict's `rust_crate`) — else `⚠ changed outside
  the harness` (restore, or `harness override`). Verified code with no attributable attempt is
  `✓? origin not recorded`, not counted as migrated. MCP-DESIGN cut `verify` from chat for the
  same reason (an unlabelled edit).
- **Providers**: a cockpit `--provider` list (default `external`) as in harness-mcp; Modify
  passes it; Retry only for listed providers; never Retry an unseeded `external` attempt (a blind
  hand-off) or a half-seeded record.
- **Engine**: `Selection` replaces the rail cursor; `files::build(&Snapshot, &Walk)` pure, with
  two additive model fields (`stale_paths`, `crate_digest`); a language-neutral
  `walk::confined` in harness-core returning errors/skips/truncation as data (the scanner stays
  fail-fast, skips FIFOs, facts proven byte-identical); `status::live_holder` public (busy at
  project level only); harness-mcp's read preflight moves into the harness-tui library and the
  cockpit runs it before every load, on a worker thread; a stateful narrator matched to the real
  events; a non-blocking terminal guard.
- **Cut or deferred**: the idle watcher (with the chat pane), a findings view, find, right-click,
  duration promises, a guided "record an outside edit" flow; §10 reserves the chat's screen space
  and decides nothing else (the chat spike's questions).

**Bugs found in the SHIPPED cockpit** (Build A step 0, each with a failing test first): Retry of
an unseeded `external` attempt poses a blind hand-off whose hand-written answer would score as
pipeline output (SAFE-3); Modify and Retry let the target's config/record choose the provider
(CHK-1, SAFE-12); the cockpit's reads are unbounded — a facts path to `/dev/zero` hangs it
(SAFE-6); a signal right after the editor races `resume`, leaving a raw terminal and an
unannounced kept edit (SAFE-10); `Q` and the quit prompt act unarmed (SAFE-11).

**Found outside the cockpit, decided separately** (suggested as their own tasks): the crate
content hash covers only `Cargo.toml`, `Cargo.lock`, `src/**` while Cargo also builds a crate-root
`build.rs` (SAFE-5 — an integrity gap in provenance and verdict freshness); harness-detect's own
walk follows symlinks out of `source_dir` and has no cycle guard, while claiming to be the
scanner's (SCOPE-4). Also decided separately: `verify`'s R6 gate.

**Revisit when**: the hand-rolled tree passes ~400 lines or needs drag → `tui-tree-widget`
(vetted, zero new transitive crates); the chat pane lands → the idle watcher (off the UI thread,
every file the snapshot reads) and how chat's acts reach the activity panel.

## 2026-09-25 — Cockpit wrapper, Build A: built, reviewed, fix pass verified twice

docs/COCKPIT-WRAPPER-DESIGN.md Build A is built: the keyboard-complete navigator. Commits on
`main`: 50a3213 (step 0: the shipped cockpit's bugs), c39c9b6 (steps 1–4), c089575 (the code
review's fix pass), 2d6a662 (the fix pass verified, second fix pass), and this handoff (the
second pass checked, third fix pass).

**Baseline before the work** (quiet machine, zero tokens, 32 min): `bench check --replay
--jobs 6` → 198 reproduce (1 conformant, 197 drifted), 2 expected divergences, 0 problems;
no regression. Tests 611 → 695.

**What was built** (the design's order):
- Step 0, each fix after a failing test: `Q` is `q` and the quit prompt is armed (SAFE-11); the
  terminal guard `harness_tui::termguard` (enables under a mutex, nothing once dying; the
  signal path restores, waits ≤ 200 ms, restores again; the panic hook never takes the mutex)
  and the kept edit named before `resume` (SAFE-10, CHK-5); `--provider` (default `external`),
  Modify passes the first, Retry refuses blind, half-seeded and unlisted (SAFE-3, SAFE-12,
  CHK-1, CHK-13); harness-mcp's read preflight moved to `harness_tui::preflight` (harness-mcp
  re-exports it) and the cockpit reads on a loader thread (`harness_tui::load`), the
  preflight first (SAFE-6, CHK-10).
- Step 1: `dialog` (the arming latch with an injected clock: drawn whole, 300 ms quiet from
  the last input AND the first full draw, nothing pending; focus on the safe button; a
  letter, or a move plus Enter, once armed); `menu` (items per node and state; greyed with
  reasons; model items under a separator; accelerators are the menu's shortcuts; one argv
  builder, `App::act_argv`, gains scan/plan/detect/verify).
- Step 2: `harness_core::walk::confined` (errors, skips, truncation as data); the scanner uses
  it — facts byte-identical on zopfli, read_scalefactors and a copy with inside links (a
  committed test compares with the committed facts), and a FIFO named `a.c` is now skipped and
  reported instead of hanging `harness scan`; `status::live_holder` public; the two model
  fields; `files` (the state rules, pure).
- Step 3: `tree` (Selection keyed by path/id, expansion, back stack); `app` rebuilt around the
  selection; `view` (Files, the View per selection, two activity rows with `narrate`, notices,
  a mode-aware hint bar, help with the legend, empty states, the hit record for Build B);
  goldens; `signals.rs` rewritten with a small VT interpreter (ratatui redraws only changed
  cells: a byte-stream search cannot see "ready"); a keyboard end-to-end (Enter → Scan → ready
  → → Enter → Done, facts rewritten) and a TERM right after the editor (restores last, cooked
  mode checked with `stty -a`, the edit named).
- Step 4: README's cockpit section, TUI-DESIGN §1/§3/§4, MCP-DESIGN §4.

**Review** (docs/COCKPIT-WRAPPER-DESIGN.md §R3, §R4): four lenses → 51 findings, 49 distinct,
two verifiers: 33 confirmed, 13 partly, 3 real-but-as-designed, 0 refuted. Fix pass; then
three checkers of the fix pass (two re-checked each resolution, one hunted regressions: 12
new, 1 medium found by all three — a dialog drawn once too small lost its words for good);
second fix pass; a scoped check of it (14 of 19 rows complete; 7 findings, 3 medium: the
crate's menu hashed a crate outside the preflight, so a FIFO froze the cockpit; Accept skipped
its check when the last read saw no crate; the terminal's drop was an unbounded write at exit);
third fix pass (§R5). Every fix has a regression test; the final run kills all 68 mutations
(the design's named rules and every fix of the three passes). Real end-to-end runs through a
pty (first run: Scan → Refresh the plan; a Re-check) found one wart (the CLI's own "run
`harness scan`" note repeated under the Next step), fixed.

**Decisions taken in the review, changing the reviewed design** (recorded in §R3/§R4):
- **Accept from a unit, crate or file opens the attempt first** (ENG-5; the design's §4.2 put
  a direct Accept there, but the unit's View shows the unit crate — TUI-DESIGN §R STATE-2,
  "Accept never promotes unseen code"). Accept also confirms on the crate as it is now:
  unknown code is never replaced; a hand edit of unknown code waits too.
- **No blank chat strip** from 150 columns (USE-15; §1/§10 reserved it, drawn empty): the View
  takes the width until the chat exists. Revisit with the chat pane.
- **Modify pins `--model=`** to the target's migrate model as last read: the model a dialog
  names is the one that runs (the provider stays the cockpit's list).
- Focus never wraps in a dialog; `Open` on every node; `E` works from anywhere; the confirm
  preflight only where confirm reads (Re-check, Accept, Retry, Resume); a Re-check with
  nothing shown opens no dialog; a new cause "its verdict is missing" (not "changed outside").
- The read model binds nothing, instead of failing, when a source or driver was deleted
  (NotFound only): the cockpit can show the file missing; harness-mcp now reports such a
  target instead of refusing it.

**Found in passing, not the cockpit's**: `ledger::tests::a_reader_never_makes_a_writer_fail`
fails when another test in the same binary forks (a fork holds a duplicate of the lock fd,
so `flock` stays held a moment); the new walk test was changed to use a socket instead of
`mkfifo`. Other tests in harness-core must not spawn processes, or that test should retry.

**Next** (unchanged order): Build B (the mouse: modes through the guard with a pty restore test
first; gestures; review) — the hit record exists and is tested. Then the chat pane (spike
first) with harness-mcp's requester label and a "migrate this" skill; the feature-workflow
view; C-vs-Rust performance baselines; the briefing's M5. Still separate tasks: the crate
content hash skipping files outside `src/` (SAFE-5 of the design review); harness-detect's
walk following symlinks out of `source_dir` (now easy: `walk::confined`); `verify`'s R6 gate.
Carry-forwards as before (§16 escalation + `harness usage`; `crash-timeout`; a Linux sandbox;
the two deferred replay items; driver-attempt Accept; queueing on lock contention; an async
client for cooperative cancellation; per-function verdict dots; bounded reads in harness-core;
harness-mcp's revisit triggers).

**Revisit when**: the chat pane lands → reserve its side then; a real target makes the
confirm-time preflight slow on the UI thread → move the confirm to the loader; the hand-rolled
tree passes ~400 lines → `tui-tree-widget` (vetted, zero new crates).

## 2026-09-27 — Cockpit wrapper, Build B (the mouse): built, reviewed, three fix passes

docs/COCKPIT-WRAPPER-DESIGN.md Build B is built: the mouse. Commits on `main`: 156b033
(step 1: the mouse modes through the terminal guard), 9e54cf2 (step 2: the gestures),
3fc3bec + ae4d904 (the review's fix pass), 2a05443 (§R6), 0500157 + 7fe0440 (the fix pass
checked, second fix pass, §R7), e7b9e78 + 554363a (the second pass checked, third fix
pass, §R8) and this handoff.

**Baseline**: 695 tests green before the work; the CLI and the scanner are untouched (no
bench check needed — only the workspace `Cargo.toml` gained a dev profile line for
crossterm). Tests 695 → 731.

**What was built** (the design's order):
- Step 1, starting with its pty restore test: `termguard::EnableMouse` (our own crossterm
  `Command`: `?1003l ?1002l ?1015l` then `?1000h ?1006h` — button tracking with SGR
  coordinates, never every movement); enabled under the guard (the loop's first pass, and
  `resume` after the editor; never once dying); crossterm's `DisableMouseCapture` on every
  way out (`restore_terminal`: quit, error, the panic hook, the signal path; `suspend`
  before the editor; the signal path also before it waits for the command). `--no-mouse`.
  pty tests: on from the start, off in every test editor (a mark the editors print), on again
  after `resume`, off LAST after a HUP, a TERM right after or during the editor, a USR1, a
  plain quit; `--no-mouse` never on.
- Step 2: gestures from the hit record through `App::on_event` (the loop's step: every
  input restarts a dialog's quiet time) and `App::on_mouse`. Click selects and focuses; ▸
  folds; a double click (rows, links; 400 ms, the first press timed with how long it may
  have waited in the queue — `QueueClock`) is `Enter`; the wheel scrolls the open menu,
  dialog or overlay, else the pane under the pointer (the tree and a list keep their
  selection); hint-bar keys and the activity row's buttons press their key (the activity
  row only in the panes); keys, buttons and menu items act on the release on the same spot,
  in the same screen and dialog; a drag of two cells says how to select text; Help's
  "Mouse on/off" (`m`).

**Review** (§R6): four lenses → 48 findings, two verifiers: 0 refuted (a few "partly" or
"as designed"). One high: the activity row's `[Cancel x]` was pressed as the key `x` under
an ARMED quit dialog — a click outside a dialog stopped the command and quit. A medium:
the second press of a slow double click on a menu item found the dialog it had opened
armed (300 ms quiet < 400 ms window < the OS double-click time) and pressed the button
drawn under it — "Find hazards" → Run; the verifiers found "Cancel the running command" →
`[Stop it x]` at every size. A real pty drive before the review found the triple click
(E2E-1). Fix pass; then three checkers of it (two re-checked the §R6 rows, one hunted
regressions): one medium found by all three — a press held while a KEY opened a dialog
was released onto it — and ~15 lows; second fix pass (§R7); a scoped check of it (no high or medium: one low-medium regression — "Stop it and quit" left the
mouse's reports of its 1.5 s wait to the shell — and lows); third fix pass (§R8), not
checked again (lows, each mutation-checked).
Mutation list: 75 mutations of the Build B rules ("the mouse is off on every exit path",
"a click never runs an unarmed dialog") and of every fix of the three passes — all killed.
The mutation runner lives in the session scratchpad only (a string replacement per mutant,
the guarding test, restore); it is not committed.

**Decisions taken in the review, changing §7** (recorded in §R6/§R7, which govern):
- A dialog button answers a press AND release on it, never within `CLICK_SETTLE` = 1 s of
  the dialog opening (allowing for queue delay), and — all but the safe one — only once a
  frame showed it armed. The keyboard's rule is unchanged (Build A's latch).
- A click on Quit is asked first even with nothing running (`Kind::QuitIdle`); the key `q`
  still quits at once when idle.
- Swallows: a press or release that opens or closes something swallows presses anywhere for
  the 400 ms window (from the gesture, never extended); a double click and ▸ swallow their
  own region. Repeated clicks on a key that opens nothing all count.
- A click on ▸/▾ folds (§7 had no fold gesture; functions were keyboard-only).
- Below 80 columns the details leave the activity rows and the hint bar (§1 said "the
  whole screen"), so a click can close them.
- Apple's Terminal has no key that lets a drag through (its docs name only ⌘R, "Allow
  Mouse Reporting"); the words say Shift (most terminals), Option (iTerm2), ⌘R in
  Terminal, or `m` in Help.
- `[profile.dev.package.crossterm] overflow-checks = false`: crossterm 0.29 computes a
  report's coordinate as `n - 1`; a zero coordinate panicked debug builds.

**Accepted / later**: hits are the last frame's (a reload that shifts rows within the
user's reaction time can put another row under the pointer — selection and menus only);
the overlays' border prompts, the notice row and the checks' rows are not clickable; keys on
an armed dialog need no armed frame (Build A); TSTP is not handled (raw mode makes Ctrl-Z a
key); `bounded`'s inline fallback can wait on the stdout lock when no thread can start AND
the main thread is stuck in a stalled write.

**Process notes**: the check of the fix pass again found a medium all checkers agreed on —
keep the scoped re-check after every pass. Mutation checks surfaced equivalent mutants
where a fix doubled a guard (e.g. the mouse turned off both in `suspend` and in its drain):
mutate both copies together. A test on a synthetic clock can pass for the wrong reason (a
key clears notices older than its `now`) — drive such checks with `Instant::now()`.

**Next** (unchanged order): the chat pane (spike first; it takes the right side from 150
columns — reserve it then) with harness-mcp's requester label and a "migrate this" skill;
the feature-workflow view; C-vs-Rust performance baselines; the briefing's M5 (external
detector plugin + `EXTENDING.md`). Still separate tasks: the crate content hash skipping
files outside `src/` (SAFE-5 of the design review); harness-detect's walk following symlinks
out of `source_dir` (one line: `walk::confined`); `verify`'s R6 gate; the harness-core
ledger test that a fork in the same test binary can fail. Carry-forwards as before (§16
escalation + `harness usage`; `crash-timeout`; a Linux sandbox; the two deferred replay
items; driver-attempt Accept; queueing on lock contention; an async client for cooperative
cancellation; per-function verdict dots; bounded reads in harness-core; harness-mcp's
revisit triggers).

**Revisit when**: the chat pane lands → clickable chat, and whether the notice row and the
border prompts should answer clicks; a user reports the 1 s settle as slow → measure the
OS double-click interval instead of a constant; a terminal without SGR reports shows up →
the X10 parser's coordinate limits (223) and `--no-mouse`.

## 2026-09-27 — Chat pane: §15 spike (an embedded agent runtime; chat in ratatui)

Time-boxed: three Sonnet subagents (Claude Code's headless mode from its docs, the Python
Agent SDK's source and the installed binary; other runtimes and ACP; chat rendering in
ratatui TUIs and the candidate crates), and the premise run end to end by the main session
(a Python driver over pipes, Claude Code 2.1.274 on haiku, harness-mcp from `target/debug`
attached to a zopfli copy, ~$0.30).

**Verified by running it** (the driver's logs are the evidence):
- `claude -p --input-format stream-json --output-format stream-json --verbose` stays up for
  many turns, one JSON line per user message, until stdin EOF. Each turn opens with
  `system/init` (the MCP servers and their status, the tools, the model, `apiKeySource`) and
  ends with `result` (`success` / `error_during_execution`, `terminal_reason`,
  `total_cost_usd` — cumulative for the process —, `permission_denials`). Lines seen up to
  ~24 KB. No API key: the binary's own subscription login (`apiKeySource: none` under the
  desktop host). `CLAUDECODE=1` (a cockpit started in a Claude Code terminal) changes nothing.
- **Permission prompts reach the parent before the tool runs.** Without a handler, every tool
  use not pre-allowed is denied. `--permission-prompt-tool stdio` sends `control_request`
  `can_use_tool` (tool name, full input, `tool_use_id`) on stdout; the parent writes
  `control_response` `allow` (+ `updatedInput`) or `deny` + message on stdin. **Held open for
  150 s, it was answered normally** (no timeout). A deny whose message said "the cockpit ran
  this after the user confirmed it; result: GREEN …" was read by the model as that outcome.
- `control_request` `interrupt` ends the turn (`aborted_streaming`, or `aborted_tools` with a
  `control_cancel_request` for a pending permission) and the process takes the next message.
  A user message written mid-turn is folded into that turn. SIGINT to the group: the pending
  permission cancelled, exit in ~1 s, harness-mcp gone with it. stdin EOF with a permission
  pending: the request fails, the model may retry (fails too), the turn ends, exit 0 — EOF
  alone lets a turn finish.
- `--session-id <uuid>` then `--resume <uuid>` in a new process continues the conversation;
  transcripts go to the runtime's `~/.claude/projects/<cwd slug>/` (outside the repo — §12.1:
  they may hold the target's code); `--no-session-persistence` writes none.
- Isolation: `--tools "Read,Grep,Glob" --restricted --setting-sources "" --strict-mcp-config
  --mcp-config <json>` leaves exactly those three (confined to the working dirs) plus the
  harness tools — no Bash/Edit/Write/Web, no deferred-tool search, no auto memory. The user's
  own skills stay listed (usable only through the `Skill` tool); `--disable-slash-commands`
  removes every skill. A harness-shipped skill loads with `--plugin-dir <dir>`
  (`ruharness:migrate-this`) and was invoked and followed on "Please migrate the katajainen
  unit."
- **With every tool call auto-allowed, the model "migrated" a verified unit by calling
  `harness_promote`, then again with `replace: true`, on its own initiative** (scratch copy).
  Every chat act must be the person's armed confirmation, never the model's call.

**From the sources** (docs agent; code.claude.com/docs/en/{headless,cli-reference,sessions,mcp,
env-vars,legal-and-compliance}.md, agent-sdk/typescript.md; github.com/anthropics/
claude-agent-sdk-python `types.py`, `_internal/query.py`):
- The `stdio` value is **SDK-internal**: the Python SDK passes it for a `can_use_tool`
  callback; the public docs name only the MCP-tool form. The protocol can change in any
  release.
- `--bare` (recommended for scripted runs) never reads OAuth or the keychain: it needs an
  API key, so it is out. SIGTERM kills the process with no result and answers no pending
  prompt; SIGINT ends only the turn. `result` subtypes also include `error_max_budget_usd`
  and `error_max_structured_output_retries`; failed `--mcp-config` entries are reported in
  `init.mcp_server_errors`. MCP `notifications/progress` do not reach the stream (only the
  runtime's own `tool_progress` heartbeat). MCP output above 25k tokens is saved to a file.
- **Policy** (legal-and-compliance.md, "Usage policy"): running the UNMODIFIED Claude Code
  binary, each user signed in through its own flow with their own subscription or key, is
  permitted, including inside other products (commercial terms apply to products);
  developers may not offer claude.ai login in their own apps, nor collect, store or
  intermediate credentials, nor pay for or resell usage for their users. The cockpit spawns
  the user's installed `claude` and never touches a credential.

**Other runtimes** (github.com/agentclientprotocol; openai.com/index/unlocking-the-codex-harness;
geminicli.com/docs/cli/acp-mode; cursor.com/docs/cli/acp): the Agent Client Protocol (v1;
a v2 schema in progress) has the same shape — prompt, streamed updates,
`session/request_permission`, cancel, MCP servers passed in `session/new`. Gemini CLI and
Cursor's CLI speak it natively; Claude Code only through `@agentclientprotocol/claude-agent-acp`
(Node ≥ 22, wraps the Agent SDK, renamed twice in a year); Codex through its own app-server
JSON-RPC (server-initiated approvals) or an adapter. The Rust `agent-client-protocol` 2.2
crate is async (futures).

**Rendering** (codex-rs/tui, the closest reference — Rust and ratatui): history cells, one
mutable while streaming; markdown hand-rendered from pulldown-cmark; finished history
written into the terminal's own scrollback; the approval as a list overlay whose Esc
cancels; the composer hand-rolled; bracketed paste plus a burst heuristic; the model's
control characters filtered before any escape of its own. Crates checked on crates.io and
RustSec (none with advisories): `ratatui-textarea` 0.9.2 (the ratatui org's fork; the
original `tui-textarea` is stalled before ratatui 0.30), `tui-markdown` 0.3.10
(pulldown-cmark, itertools, tracing; optional syntect), `pulldown-cmark` 0.13.4, `textwrap`
0.16.4, `tui-scrollview` 0.6.8.

**Chosen defaults** (for the design to specify and its review to attack):
1. **Claude Code headless, spoken directly** by a small sync module in harness-tui: the child
   in its own process group, stdin a pipe (user messages, control responses), stdout NDJSON
   read by a thread with a line bound, stderr drained — the pattern of `spawn`, zero new
   crates. The adapter turns the stream into a narrow internal event set (text, tool call,
   permission request, turn end, error), so an ACP adapter can be added later without the
   pane knowing.
2. **The cockpit is the only executor and the only approver.** The chat runs with
   `--tools "Read,Grep,Glob" --restricted --setting-sources "" --strict-mcp-config` and
   harness-mcp attached in a new `--cockpit` mode with no harness binary at all (corrected
   by the design review, SAFE-9/ENG-19: omitting `--harness` is NOT read-only — harness-mcp
   then finds `harness` on PATH or next to itself; the spike's runs passed `--harness`). Every tool call arrives as `can_use_tool`: the reads are
   allowed; a harness act is mapped onto the cockpit's OWN act (its argv builder and §4.3
   gates) and shown in the same armed dialog, as the chat's request; the permission stays
   open while the dialog and the command run, and is answered `deny` with the outcome — the
   cockpit ran it. The activity panel, one command at a time, Cancel, the signal path and the
   hand-edit rules apply unchanged.
3. **Zero new crates for the pane**: plain text (no markdown), wrapped by display width with
   the view's filter; an in-app transcript that follows new output unless scrolled up (the
   cockpit owns the alternate screen — native scrollback does not fit); a hand-rolled input
   box like the note input.

**Rejected**: ACP via claude-agent-acp (Node and an adapter with churn, an async crate, for
no capability Claude Code lacks); an Agent SDK (a Python or Node runtime inside a Rust
tool); the raw Messages API (no API key here, and an agent loop of our own — briefing §7);
`--bare` (no subscription login); the documented MCP-tool prompt form (the prompt would land
in harness-mcp, a grandchild with no channel to the cockpit); letting harness-mcp run the
acts (a second executor: no events in the panel, the one-at-a-time rule broken, a signal
path three processes deep, the argv shown not provably the argv run); `tui-markdown`,
`ratatui-textarea`, `tui-scrollview` (weight for what the cockpit already does).

**Open for the design** (found by the spike): who writes the response when the chat answers
an `external` hand-off (today harness-mcp writes only hand-offs it posed; the cockpit never
writes the ledger); the requester label — attempt ids are content-derived (unit, source,
driver, provider kind, model, request), so a chat-requested fresh attempt would share its id
and directory with a blind one of the same inputs unless the requester is part of the id;
the model named in a chat act's `--model` must be the model that answers (the chat's, from
`init`), not the target's migrate model; session persistence (off by default: transcripts
would leave the repo); where the skill lives (a `--plugin-dir` plugin, which also exposes the
user's own skills through `Skill`, or the same text as `--append-system-prompt-file`).

**Found in passing** (its own task): a `claude-code` provider for harness-llm — `claude -p`
with no tools, no settings, an empty working dir and the system prompt replaced — would give
blind translations through the user's subscription without an API key or a hand-off. Needs
its own spike: what still leaks into the context (CLAUDE.md, memory, skills), token counts,
and the policy above.

**Revisit when**: a Claude Code release changes the stdio control protocol (the adapter's
recorded-stream tests and a live smoke test catch it) → the documented MCP-tool form with a
channel to the cockpit; a runtime cannot hold a permission open → harness-mcp in a
request-only mode, the outcome sent later as a message; Claude Code speaks ACP natively, or a
second runtime is wanted → an ACP adapter; `--bare` accepts the subscription login → use it;
the transcript needs markdown → pulldown-cmark (vetted above).

## 2026-09-27 — Chat pane: the design (three reviews) and Build C (the requester label)

docs/CHAT-PANE-DESIGN.md is written, reviewed three times, and its Build C — the requester
label, the harness side of chat — is built, reviewed, and fixed in three passes, each checked
or mutation-checked. Commits: 3aa8270 (the design), e14ecca (revised after its review),
150fca2 (the second revision), fa2697e (Build C), 8e16be1 (its fix pass), 0ef2f73 + 100dcc4
(fix pass 2), ddfe3ba (fix pass 3) and this handoff. Build D (the pane itself) is next.

**The design** (§0–§11): the chat asks only for model work — Migrate, Modify, Retry and a new
Continue (an answer to a hand-off) — each shown in the cockpit's own armed dialog with its
argv, run by the cockpit (the only executor), its permission held and answered `deny` with the
outcome; Scan, Plan, Re-check and Accept stay the person's. Claude Code headless, spoken
directly (the §15 spike); harness-mcp attached in a `--cockpit` mode with no harness binary;
`Read`/`Grep`/`Glob` only; the brief by `--append-system-prompt`; three columns from 156,
the chat only while focused below that. Reviews: four lenses → 87 findings, 0 refuted (§R);
the check of the revision → 71 (§R2); a scoped check of the second revision → 18, no high
(§R3). The shared-traces hole — a chat hand-off and a blind one of the same inputs keyed by the
request alone — was found by every reviewer and by the main session: chat attempts get their
own `traces/chat/` and a label in the id.

**Build C, as built** (§4):
- `AttemptRecord.requester: Option<String>`, the closed set {"chat"}; written
  `schema_version` 2 only when labelled (unlabelled records byte-identical, v1); ids mix
  `\0requester:chat` in, so a chat attempt never shares a blind one's id; its hand-offs live
  in the unit's `traces/chat/`. `blind()` = unseeded + `external` + no label.
  `Authorship::Chat`, `Provenance::Chat` (buckets pipeline, steered, chat, human); the bench
  reports a chat-provenance crate as a PROBLEM and replays chat attempts, tagged `(chat)`.
- CLI: `migrate --requester=chat`; `--answer=FILE|- --answer-key=KEY` (stdin framed by
  `--answer-bytes=N`) files an answer as the response to one pending request — refused up
  front (`answer-refused`) unless the attempt the run resumes waits on it; `answer-unused` when the run never asked for it (after its own
  events). The `awaiting` event gains `request_key`; its args and resume drop the answer flags.
- harness-mcp: labelled steer and retry; `harness_answer` answers through the CLI (the text on
  its stdin — harness-mcp writes no file at all); a new `harness_request` read pages a
  labelled attempt's pending request.
- The cockpit: "asked in chat" beside steered; Retry keeps a record's label, and a chat
  `external` record's retry is the chat's.

**Bench**: `bench check --replay` on fa2697e: no regression, identical totals (hidden
16/17, public 70/77 strict-pass), 198 replays reproduce, 0 problems (29:52); again on fix pass
2 (100dcc4), which changed how every recorded response is read: identical (28:32). Fix pass 3
touched no replay path.

**Review of Build C** (§R4): three reviewers (robustness, engine & contracts, provenance &
safety) → 38 findings, many found twice or three times. Two high: the cockpit's Retry dropped
the label — a chat record retried as a blind base or an unlabelled steer (all three found it);
harness-mcp adopted an existing answer dir on a shared `/tmp` and the CLI followed symlinks.
Mediums: every up-front `--answer` refusal typed `answer-unused` (its test passed for the
wrong reason); `answer-unused` swallowing a finished run's events; `check_answer` validating
another attempt than the run resumes; the sweep deleting live dirs; predictable temp names
followed through committed symlinks (the same pattern was in `write_atomic` since M1); the
hand-off dropped before its answer was spent; quadratic paging. Fix pass 8e16be1.

**Check of the fix pass** (§R5): three checkers — every §R4 row fixed or partial, no high,
one low-medium: the key binding keyed on "a record with no turn", which a resume produces
until its first turn is re-judged, so an interrupted one refused its real repair. The safety
checker found the reason to drop answer files altogether: the oracle's build sandbox may
write all of the temp dirs, so a hostile build step could rewrite an answer file between
harness-mcp's write and the CLI's read. Fix pass 2 (0ef2f73): **answers travel on the CLI's
stdin** (`Running::spawn_with_input`, which the cockpit will use too) — the answer dir, the
sweep and six findings about them are gone; the key is bound by the run's own first request;
`ledger::read_regular` (non-blocking open, the handle checked, bounded) for every trace and
answer file read; a hard-link fallback; the rest of §R5. A scoped check of fix pass 2 (§R6):
no high, no medium; three lows — the hard-link fallback could leave a torn response, a stdin
answer cut short (harness-mcp killed mid-write) would be filed as a prefix, the cockpit read a
symlinked response the CLI refuses — and four nits. Fix pass 3: rename-into-place, stdin framed
by `--answer-bytes`, the cockpit through `read_regular`, `libc`'s open flags (already in the
graph via signal-hook, errno and getrandom; the Rust project's own crate, no advisories — no new
code compiled), a terminal on stdin refused; not checked again (lows, each mutation-checked).

**Mutation checks**: 24 mutations of Build C's named rules (the label on Retry, the answer's
target and binding, the model and kind checks, `blind`, the store's closed set, the
`traces/chat/` routing, the answer flags stripped, the hand-off lifecycle, paging, the sweep),
13 of fix pass 2's and 7 of fix pass 3's — 44, all killed. The runner lives in the session
scratchpad only.

**Tests**: 731 → 752, clippy clean.

**Decisions taken in the reviews** (the design's §R4/§R5 govern):
- An answer goes on the CLI's stdin, never in a file — harness-mcp's and the cockpit's —
  framed by `--answer-bytes`. `--answer=FILE` stays for a person.
- `--answer`'s key is bound to the attempt only while the attempt's first request is
  unanswered; after it, any pending request of the model passes the up-front check and the
  run files only the key it asks for (`answer-unused` otherwise).
- The ledger lock and promotion recovery come before `--answer`'s checks, as for every
  migrate; nothing else is written before a refusal, and no directory is created.
- The cockpit refuses to retry a chat-labelled `external` attempt: the chat answers its turns.

**Accepted / later**: `harness_request` re-reads up to 16 MiB per call (linear now); the
hard-link fallback is untested (no such filesystem here); the `(chat)` bench fixture, a chat
`.r2` replay from `traces/chat/` and `request_key` in observe/gen-driver events are untested;
the flaky harness-oracle process-group test under load (spawned as its own task).

**Process notes**: the check of the fix pass found a low-medium again, as in Builds A and B —
keep the scoped re-check after every pass. A reviewer's residual ("only an unsandboxed
process could race this") must be checked against the sandbox profile: the build profile's
temp-dir allowance made it reachable. Tests that fork (`mkfifo`) belong outside harness-core's
lib test binary, where a fork can hold the lock tests' lock.

**Next**: Build D, the pane (docs/CHAT-PANE-DESIGN.md §10): harness-mcp `--cockpit` and new
recordings with the exact argv; the `chat` module (runtime child, stream, end routine; a
shell-script fake `claude` replaying recordings; pty tests); `app` (focus, input, requests,
mapping, outcomes, the hand-off table, the continuation permission, the typing guard, the
chat-dialog rules); `view` (layout, tab strip, transcript, Help), the brief, README; the live
test by hand from a plain terminal and from inside Claude Code. Then review, fix, verify,
mutation checks, DECISIONS, push. The chat's stale-dir sweep inherits §R5's rule (own 0700
dirs; "gone" only from `kill -0` under `LC_ALL=C`). Still separate: the crate hash skipping
files outside `src/`; harness-detect's walk following symlinks; `verify`'s R6 gate; the
harness-core lock test a fork can fail; the build sandbox's temp-dir allowance (a per-build
temp dir, as the run profile has).

**Revisit when**: Claude Code changes its stdio control protocol (§15 spike); a filesystem
without hard links shows up (test the fallback there); `harness_request` is slow on a large
unit (cache pages per file identity).

## 2026-09-28 — Chat pane, Build D (the pane): built, live-tested, reviewed, four fix passes (three checked)

The chat pane is built: the cockpit runs Claude Code headless as a child, speaks its stream-JSON
protocol, and maps every tool call of the chat onto the cockpit's own acts. docs/CHAT-PANE-DESIGN.md
§10's five steps, each committed when green: c765883 (harness-mcp `--cockpit`; the fence and
`valid_model` into harness-tui's library), 7a38247 (recordings of Claude Code 2.1.274 with the
exact argv; the brief), a78ed2e (the `chat` module), 3a91742 + 77e843b + b7c0c7b (app, view,
main; their tests; the pty tests), 7c3e192 (the live test from both environments; README);
the fix pass c1e6362 (§R7), tests 8eff10f + d67b441 + 4e37f89 (the mutation run's survivors),
fix pass 2 3ef8b5c (§R8), fix pass 3 57eaa11 + 87d3563 (§R9), fix pass 4 45ff177 (§R10), and
this handoff.

**As built** (the design's §1–§9 hold; where the build decided):
- harness-mcp `--cockpit`: no harness binary found or run at all (`--harness`, `--provider`,
  `--target-root`, `--allow-unsandboxed` refused); the reads without a target parameter; the
  act tools ask-only (`harness_migrate`, `harness_steer`, `harness_retry`, `harness_answer`),
  answered by the cockpit's `deny` with the outcome; the banner says it runs no act.
- `chat::runtime`: binaries resolved absolute; §1.1's environment (inside a Claude Code
  session an allowlist plus the person's sign-in, the endpoint only with a credential; outside,
  all but the session's variables; `TERM=dumb`); its own process group; a 0700 directory
  (a `/tmp` fallback when the socket path would pass 103 bytes); the stale-dir sweep off the
  loop (own 0700 dirs, not links; "gone" only from `kill -0` under `LC_ALL=C`); a registry
  shared with the signal path and the panic hook; lines bounded at 2 MiB (a longer one is
  reported, never truncated); the end: stdin closed, TERM at 2 s, KILL at 3 s, reaped only
  after the group's KILL; the leader looked at every 2 s (a zombie ends the chat, its pipes read
  for 500 ms more).
- `chat` (stream, transcript, input): init checked on every init (permission mode, the one
  server, the tools); a result ends a Stop; Stop markers counted per Stop; echoes matched by
  the cockpit's uuids; a message the cockpit did not send withdraws the permissions; the quiet
  and start-up watchdogs; a transcript bounded at 2 MiB with a wrap cache.
- `app/asks.rs`: requests queue and settle a second before a key answers them; Review opens
  the cockpit's own armed dialog with the argv rebuilt fresh and the gates re-checked at
  confirm; the chat-dialog rules (no letters, bursts and Tab dropped); outcomes sent after the
  first read at or after the reap, queued, per generation; the chat hand-off table; Continue
  with the answer on the CLI's stdin (`--answer=- --answer-bytes --answer-key`), shown whole
  behind a gutter only the cockpit writes; the continuation permission (granted by an act's
  `awaiting` only under the same epoch, generation, model and held request; never under
  `--allow-unsandboxed`; ended by a Stop, a withdrawal, a foreign message, New chat, the end,
  a hold, a decline, a Cancel); the typing guard.
- `view/chat_pane.rs`: three columns from 156 columns (the chat ≤ 64, the View ≥ 80), below
  that the chat in the right column only while focused, a tab strip on every single pane;
  the bottom block by priority; Help's chat section says why the chat is unavailable.

**Live**: the whole round works with the real `claude` on haiku — Migrate asked in chat,
confirmed, `awaiting`, `harness_request`, `harness_answer`, Continue under the permission,
GREEN — from inside Claude Code and from a plain environment; the unknown-model,
failed-server and New-chat-then-TERM tests pass in both, again after fix passes 3 and 4 (GREEN
in both). After fix pass 2 the plain round ended RED (haiku's translation, 5 of 8 checks) with
the whole chat flow working — the test had waited for GREEN; it now takes either verdict.
Found by the live runs, not the review: the model once wrote its answer into the chat (the brief now says it goes only to
`harness_answer`); a message typed mid-turn is queued as the next turn, not folded
(`fold.jsonl`); the pty tests must read a rendered screen (ratatui skips cells already showing
the letter — the one unexplained quit failure).

**Review** (§R7): three lenses — safety & provenance, process & protocol, usability — 45
findings, two verifiers, none refuted. One high: the continuation permission granted by an
act's `awaiting` after a Stop, a withdrawal or a foreign message had ended permissions while
the act ran (the epoch). Mediums: an answer line cut at 4 KiB on screen while the CLI got
every byte; the details over the chat passing letters to the panes; a dialog's hint clicks
reaching the chat beneath; requests refused rather than queued while a command ran; the quiet
notice after every long act; a Stop outliving an aborted result. Fix pass c1e6362.

**Checks of the fix pass** (§R8): a row-by-row check with 64 mutations (every fix present,
every high and medium killed; ~20 rows without a killing test) and a regression hunt (no path
to a chat act without an armed dialog or a live permission; the answer could forge the `↩`
split mark; Cancel dead under the details; a late Stop marker taken for a foreign message; the
epoch voiding an unrelated grant, and not voided by the grant act's own Cancel). Fix pass 2
3ef8b5c answered each, with a test. Its scoped check (§R9): every fix present and killed, three
partial — the Stop-marker bookkeeping keyed on `queued_turn_count`, which 2.1.274 reports as 0
with a turn queued (so the fix was inert on the real runtime, its test built on a shape the
runtime never sends); a Cancel after the grant act's `awaiting` kept the permission; the cause
words from a field never cleared. Fix pass 3 57eaa11: a turn is queued while a message of the
cockpit's is not yet echoed; each permission records the request that gave it; causes per
attempt. Its scoped check (§R10): every row in place and killed; one low it made reachable
— a message cancelled between its start and its echo stayed "not yet echoed" all generation,
so the markers' idle reset stayed off and a marker-shaped message the cockpit did not send could
be swallowed later — plus test gaps. Fix pass 4 45ff177: a message also leaves on its terminal
lifecycle (the runtime's `command_uuid` is the cockpit's uuid); the markers matched exactly;
the gaps tested. Lows and tests, each mutation-checked; not checked again (as Build C's pass 3).

**Mutation checks**: 87 of Build D's named rules and the fix pass (after strengthening ten
tests the first run passed, and one invalid mutant fixed), 38 of fix pass 2, 14 of fix pass 3,
9 of fix pass 4 — 148, all killed. (Until fix pass 3's run the runner took a syntax error
for a failing test; it now counts "could not compile" without a test result as invalid — no
earlier log was one.)

**Tests**: 752 → 843 (+4 live, ignored unless `RUHARNESS_LIVE_CHAT=1`), clippy clean. No new
crate. The bench is untouched (neither the CLI nor the scanner changed).

**Decisions taken in the build and the reviews**:
- The answer a Continue files is shown whole in its dialog: every line hard-wrapped with its
  indentation, behind a numbered gutter only the cockpit writes — never cut, never re-flowed.
- The permission epoch is bumped by generation-wide causes and by the person's Cancel of a
  grant act; one attempt's hold or decline does not void another's grant.
- Requests queue while a command runs; Review and confirm keep one command at a time.
- A turn is queued while a message of the cockpit's is neither echoed nor at its terminal
  lifecycle — never from `queued_turn_count` alone (2.1.274 says 0 with a turn queued). A Stop
  sent as its turn ended stops the turn queued behind it; "stopped" is said only for a turn
  that ended aborted, brought the marker, or ended in error while stopping.
- Burst: keys within 5 ms, and the key after two reads in a row with input pending (100 ms).
- In the chat, a quit is always asked.

**Accepted / later**: untested by design — SAF-9's two `dying` checks in main.rs (a signal
inside a waiting Continue's quiet second), a timed-out `kill_now` kept (PRO-9), a KILL that
cannot be sent (PRO-10: `/bin/kill` cannot be made to fail here; no `libc::killpg`, the crate
forbids unsafe code); `ps` runs on the loop every 2 s while a chat lives (~1.6 ms); the
protocol verified with Claude Code 2.1.274 only (`TESTED_VERSION`; a newer one is said, not
refused); the §11 list stands.

**Process notes**: the check of every fix pass found something again (Build D: a forged split
mark and a dead Cancel the first fix pass made reachable) — keep it. The mutation run finds
tests that pass for the wrong reason (a test whose fixture already made the rule true, a check
of absence racing a writer thread, a guard doubled by the fix): run it before the check of the
fix pass, not after. Live runs with the real model find protocol facts the recordings miss —
and a fix of protocol handling must be tested on the recorded shape: fix pass 2's Stop rule
was inert on the real runtime, its test built on a `queued_turn_count` it never sends. A
subagent's report of a probe that flips against the parent's rule is the strongest evidence a
check gives: ask for it.

**Next**: the feature-workflow view (docs/NEXT-SESSION.md), then the C-vs-Rust performance
baselines, then the briefing's M5. Still separate: confine the oracle build sandbox's temp
dirs; deflake the oracle's process-group timeout test; the crate hash skipping files outside
`src/`; harness-detect's walk following symlinks; `verify`'s R6 gate; the harness-core ledger
test a fork can fail.

**Revisit when**: Claude Code changes its stream-JSON control protocol or its init shape
(re-record with `tests/fixtures/chat/record.py`; the recordings name the version); a peer
inbox for Claude Code sessions becomes discoverable (the foreign-message rule); another
runtime (ACP) is wanted.

## 2026-09-29 — Feature-workflow view: §15 spike (what "a feature" is here); DECIDED (user): scenarios + verify

Three time-boxed Sonnet subagents (the landscape, an inventory of this workspace, the premise
run end to end on `targets/zopfli` and `targets/tractor`), then the probe idea prototyped by
the main session on a copy of zopfli.

**The premise failed as stated.** "A feature = an entry point plus the call paths under it" does
not separate behaviours on the real targets:
- zopfli: after two graph repairs (23 calls to `static inline` functions in `symbols.h` are
  unresolved — the scanner resolves statics only within the calling file; 4 functions reached
  only as function-pointer values have no edge), `main` reaches 110 of 111 functions and all 11
  units. The five README API functions are not roots (the CLI calls them). gzip, zlib and
  deflate differ by 2 functions of ~100 (Jaccard 0.96–0.98). CLI options set values inside
  `main`; the dispatch happens deep in `ZopfliCompress`. Static reachability cannot split them
  without dataflow.
- TRACTOR: 99 of 100 cases are one unit, 95 have one root; the only descriptive scenario names
  sit in `heldout/`, which never enters a target or a prompt. Not a useful target for this view.
- **The oracle gap the spike exposed:** zopfli's whole-program check runs `zopfli -c <sample>`
  only — the gzip path. No program-level check ever runs the zlib or deflate code, so a unit on
  those paths is judged at program level by a run that never calls it.

**What does separate them:** running each behaviour. Per-scenario coverage (clang source-based
coverage, `xcrun llvm-profdata`/`llvm-cov`) gives `--zlib` = gzip − {ZopfliGzipCompress, CRC} +
{ZopfliZlibCompress, adler32}, `--deflate` = gzip − {…}, `-v` + PrintBlockSplitPoints, `--i1`
− the four RandomizeStatFreqs functions. The main session then prototyped the harness-owned
alternative: a copy of the sources with `__probe(N);` inserted right after each scanned
function's opening brace (same line — `__LINE__` unchanged), a harness-owned C runtime that
writes each id once to a file in the run's temp dir, `-include` for its declaration, only `cc`.
Identical results to llvm-cov, exact facts ids (statics, header inlines as
`src/zopfli/symbols.h::…`), the program's output byte-identical to the uninstrumented build.
Chosen: the probe — no new tools on the allowlist (llvm-cov is not on PATH on macOS; `xcrun` is
a general launcher), gcc and clang alike, ids that are the scanner's own, data written at first
hit (a crash keeps it), and the oracle already has a confined run that reads back one file
from its temp dir (design B's `Extras::collect`).

**Landscape** (sources in the spike report; checked, not recalled): feature location splits
into static, dynamic (software reconnaissance, Wilde & Scully 1995; scenario traces with
concept analysis, Eisenbarth et al. 2003), textual and hybrid; dynamic results depend on
scenario design and are confounded by input (a fixed input per scenario); "omnipresent" code
is usually filtered by fan-in, which for a migration hides exactly the shared code a swap can
break — annotate it (touched by k of N features), never drop it. C→Rust work (TRACTOR's vectors:
argv/stdin/env → stdout/stderr/exit; CRUST-Bench; Syzygy; RustPrint's LLM rubric) has no
code-mapped feature: behaviour is always a test vector. Names come from usage text, README,
test names — or a person; an LLM may later propose, never override, a person's label.

**Decided (user, 2026-09-29), of three scopes offered — scenarios + verify / scenarios, view
only / static only:** a person names features in a ledger file, each defined by scenarios
(a run of the program: flags plus an input); the harness observes each scenario's footprint
on a probed copy of the original C (functions → files → units); each scenario also becomes a
whole-program C-vs-mixed check in `verify`, so a unit's verdict says which of the person's
behaviours still match; the cockpit shows a Features group and, on each unit, the features
that run through it. The design is docs/FEATURES-DESIGN.md.

**Rejected:** static reachability as the map (above); program slicing (needs dataflow the
facts lack); textual/IR location (terse C names, fuzzy); an LLM rubric as the map
(non-deterministic, a proxy); pure reconnaissance (keeps only feature-unique code); llvm-cov
(new allowlisted tools, clang-only, per-TU names needing a mapping rule); `-finstrument-
functions` (addresses: statics of the same name in two files are ambiguous without a link map).

**Found in passing, separate tasks:** the scanner leaves calls to a header's `static inline`
functions unresolved when the caller is in another file, and records no edge for a function
passed as a value (known gap, SCHEMAS.md); `043_iso646_and_digraphs_lib` scans to zero symbols
(digraphs).

**Revisit when:** a target is a library with no `main` (features then need a scenario program
of their own); a behaviour's output is a file, not a stream; stdin input is needed; two
features share their scenarios' footprints entirely (then only line-level evidence separates
them).

## 2026-09-29 — Feature-workflow view: built, reviewed, four fix passes (paused before the last check)

**What exists.** A person's features in `migration/features/features.toml` — features, each one
or more scenarios (fixed arguments, at most one of three in-memory samples as input). Every
Re-check and every judged migration turn runs each scenario on the all-C program and on the
program with the unit's Rust swapped in (C, mixed, C): a check `feature:<f>/<s>` passes iff the
exit status and both streams match byte for byte (streams rewritten one-to-one: `$$`,
`$TMPDIR`, `$PROGDIR`); a C side that is not usable is a recorded skip with a closed reason,
never evidence. `harness features map` builds a probed scratch copy (a one-byte-guarded note
after each function's `{`, a harness-owned runtime) and records which functions each scenario
runs in the committed `map.json`. The cockpit has a Features group (eleven states, per-unit
results, the Edit flow through a private draft and a confirmed `features save` with the text on
stdin), markers on verdicts and lines on units and functions; harness-mcp reports a closed
`features` coverage field. Nothing about features blocks work: an invalid file, unusable
scenarios or a unit outside the program each record a marker and a skip. zopfli is the
dogfood: 7 features, 8 scenarios, mapped in ~9 s (gzip/zlib/deflate/`-v`/`--i1` separate as the
spike found); u001 verifies green with 8 feature checks.

**How it was checked.** Design: four revisions (190 findings, §R–§R4). Build: eight steps, each
green. Code review from four lenses (trust, oracle, probe and map, cockpit and docs): 35
findings, each verified by an independent agent — 33 confirmed (two high: a kept features
draft deleted on an unchanged editor return; `source_dir = "."` read as "outside the program"
everywhere), 2 refuted as design-accepted. Four fix passes, each checked by independent agents;
each check found real issues in the pass before it — the pattern worth keeping:
- pass 1's include check could never fire (the scanner never records an include that leaves
  `source_dir`); the C-binary guard noted the bytes after the whole-program check's candidate
  runs (an in-crate test then showed the false green a self-copying candidate had without the
  sandbox, whole-program check included — pre-existing);
- pass 2's probe rule unwatched 31 ordinary functions in a 294-file corpus (sqlite,
  oniguruma, tree-sitter), and its hand-read `#include` lines refused includes under `#if 0`;
- pass 3's dependency comparison (`cc -MM`, the program's build against its copy's) turned off
  silently under a folder with a space (make's `\ ` escape).
87 mutants of the §12 named rules and every fix: 86 killed, 1 equivalent. 952 tests.

**Decided along the way (the design text holds each):** byte counts in details as a person
reads them (the dogfood found 206 for zopfli's 205 — the `$$` escape); `SOURCE_DATE_EPOCH=0`
for every tool child (two compiles of the same C print the same `__DATE__` — this also removes
a flaky false failure in the whole-program check); the program digest covers the facts' closure
plus every header on the include path, or is `facts-stale` exactly where a scan would change
the facts; a scenario's cwd is `run/` inside its temp dir; human CLI lines show control
characters as `?`.

**Open when paused (the "Open" list of the features track's progress file, removed 2026-10-18; git keeps it):** two low items the check of pass 3
found (a top-level `.c` linked out of `source_dir`; a FIFO named `x.c`), a check of pass 4,
`bench check --replay` (the CLI changed), the live chat tests (the `claude` sign-in had
expired; every failure was that, said in words by the chat).

**Next**: finish the open items, then the C-vs-Rust performance baselines, then the briefing's
M5. Still separate: the ledger test that fails under load
(`a_reader_never_makes_a_writer_fail`); a whole-program check without the sandbox is only as
strong as the C binary guard (C reads elsewhere are not covered — SCHEMAS.md).

**Revisit when:** a target is a library (features then need a scenario program); a behaviour's
output is a file, not a stream; stdin input is wanted; the scanner learns macro-made
definitions (the map could watch them).

## 2026-09-30 — C-vs-Rust performance baselines: §15 spike

Three time-boxed Sonnet subagents (measurement on this machine; the migration and CI
landscape; where timing hooks into the harness), then the premise run by the main session on
`targets/zopfli` (u001-katajainen, the all-C and mixed programs `verify` builds). Notes:
scratchpad `spike-perf/{measurement,landscape,codebase,premise}.md`.

**The premise holds, with two corrections.** On a 200 KB input, 1 warm-up and 5 interleaved
runs each, under load from other agents: the all-C program 3.94e9 instructions (range 0.022%),
1.007e9 cycles (1.7%), 0.26 s wall (3.8%); the mixed one **+3.24% instructions, +0.79% cycles,
+3.8% wall**, the same 12.39 MB peak footprint. Corrections: (1) **the oracle's samples are
useless for timing** — `sample_text.txt` compresses 30 KB to 205 bytes in ~1 ms, where fixed
costs dominate (+85% instructions, cycles range 46%); workloads must be the person's and big
enough (≥ ~50 ms or ~1e8 instructions a run); (2) **instructions and cycles disagree** (the
Rust katajainen executes 3% more instructions at a better IPC) — instructions are the stable
signal, cycles the time-like one; report both, never judge on instructions alone.

**Measurement (verified on this M3, macOS 26.5.2, no root).** `proc_pid_rusage(pid,
RUSAGE_INFO_V4)` works for a child, under `sandbox-exec` (it execs in place, same pid), but
only before the child is reaped: `waitid(P_PID, WEXITED|WNOWAIT)`, then the rusage, then
`wait4` (user/sys time, maxrss). `libc` (already a dependency) exposes all of it; every call is
`unsafe`, so it needs an isolated FFI module — the second `unsafe` exception, to be justified in
the design. Traps: `ri_user_time` is in mach ticks, not ns; `ri_phys_footprint` is 0 after exit
(use `ri_lifetime_max_phys_footprint`, byte-identical across 30 runs); `ru_maxrss` is bytes on
macOS and KiB on Linux. Stability over 30 runs of a 0.3 s loop: instructions CV 0.004%,
cycles 0.05%, wall 0.53% (a 6 ms run: 0.076%, 1.1%, 4.1%); A vs A+0.5% work was detected at
n=6. `/usr/bin/time -l` prints the same counters, but the run sandbox forbids exec of anything
but the program. Linux: `perf_event_open` user-space instructions at `perf_event_paranoid` 2;
GitHub-hosted runners expose no PMU; valgrind `Ir` is the deterministic fallback.

**Landscape** (checked, with sources in the notes): TRACTOR's benchmark ranks correctness >
safety > performance > idiomaticity and measures runtime with `perf stat` and memory with
massif, randomized order with warm-up; most LLM translators measure no runtime; Syzygy's Zopfli
(our dogfood) ran up to 3.67× slower optimized (`Vec` allocation, bounds checks in
`ZopfliUpdateHash`), and 9–14× under default (debug) settings; c2rust-derived rav1d is within
6% after work (dynamic dispatch, locks, zeroing, bounds checks). Regression practice:
rustc-perf and the LLVM tracker judge instructions against per-benchmark noise; benchstat
reports medians with a 95% interval and prints `~` when not significant; interleaving A/B runs
cuts variance (layout and environment bias). Cross-language LTO needs matching LLVM majors and
does not work with Apple clang — out of scope.

**Chosen defaults (for the design):** a `harness perf` step of its own, never inside `verify`
(verdicts are content-bound and replay-compared; `migrate` and `bench check` run `verify`); the
two programs `verify` already builds (`whole_c`, `whole_mixed`) on workloads the person names
(args + an input file inside the target), plus the unit's differential driver (`drv_c` vs
`drv_rs`) as a per-unit row flagged when too short; instructions, cycles, wall, CPU time and
peak footprint per run; 1 warm-up + n interleaved runs a side (default 5); medians, ranges,
the ratio, and words from a non-inferiority rule ("slower by X%" only when the ranges are
apart and the gap exceeds the noise floor; else "within noise" or "inconclusive — add runs");
statistics in `std`; results with a machine and toolchain fingerprint; the cockpit shows a line
per unit. Tier 0 throughout.

**Rejected:** wall time alone (50–100× noisier); kperf/kpc (private, root); `xctrace` (a 16 MB
sampled trace for a 10 ms run); valgrind on macOS arm64 (an experimental fork); hyperfine,
criterion, divan as dependencies (an external binary without a decision rule; in-process
harnesses); Gungraun (in-process Rust benches, Linux-only); a history server or dashboard;
gating migrations or CI on perf; comparing across machines; cross-language LTO.

**Revisit when:** TRACTOR's round reports publish metrics and thresholds; Apple ships a public
per-thread counter API or `libc` gains `rusage_info_v6` (P/E-core split); instruction and cycle
deltas disagree in sign on real units (then cycles become the headline); a CI target has no
PMU (add a valgrind lane); multithreaded targets arrive.

## 2026-09-30 — Features map: PROPOSAL for review — let the compiler decide which functions the probe can watch

**Why now.** Seven fix passes of the features track, each checked by independent agents, and
every check found new ways the probe's syntax rules go wrong: pass 4's check 4 problems, pass
5's 2 medium, pass 6's 3 medium, pass 7's (b31f6ef, 45 confirmed by two verifiers each —
scratchpad `check7/findings.md`) one silent wrong map, three regressions of pass 7's own
split exception, and a precision cost the rules cannot avoid (a function whose head starts
with a macro word is never watched: about half of sqlite, much of Cython). The rules guess, from
a tree-sitter parse of unpreprocessed C, whether a statement at a body's start compiles; macros
make that undecidable, so each rule trades one wrong guess for another. Briefing §17: when an
implementation keeps hitting what the spec cannot answer, stop and hold a design session.

**Proposal (for the person's review).** The compiler is the oracle, as everywhere else in the
harness:
1. Watch every function the facts record, except where a note cannot even be placed (no real
   `{`, a directive between the declarator and the body, a definition under a parse error, a
   `naked` head) — the "hard" rules stay; the guessing rules (pragma macros, bare names,
   splits, lone macros, leading edges) go.
2. Before the probed build, compile each probed file with `-fsyntax-only` and the copy's own
   flags. If it fails where the original compiles: read each error's `file:line`, unwatch the
   watched function whose body holds that line (its note is on the body's first line; a
   misplaced pragma's error sits a line or two below), record the compiler's first message as
   the reason, re-probe that file and try again — bounded (at most the file's watched functions,
   and 8 rounds); an error that no watched function holds puts the file back unprobed, every
   function in it unwatched with that reason. A probe miss then costs one function, named
   with the compiler's words — never the whole map.
3. Refuse, by name, a probed file the copy reads as data rather than as code (listed by `-M`,
   never entered by `-H`: `#embed`, `.incbin`) — the one silent wrong map the check found.
4. Costs: one `-fsyntax-only` compile per probed file (sqlite3.c ~1 s), more only for files
   that fail. The probe unit tests of the guessing rules become map-level tests of the retry.

**DECIDED (user, 2026-09-30): redesign.** Build it as every track: premise run, design, an
adversarial design review from 3–4 lenses with findings verified, revision and its check,
steps, code review, fix passes each checked, mutation checks. The rest of the check's findings (wording, flaky-test causes, the
runner's poll ramp, doc gaps) are independent of this choice.

## 2026-09-30 — Features map, compiler-guided probe: the design, reviewed and checked twice; built from revision 3

**Premise** (scratchpad `proto/`): a prototype with the guessing rules off and a compile-and-retry
driver built every adversarial repro file (24/24, 25/25; today's rules 17/24, 18/25) in ≤ 2
rounds, and on real code cut unwatched functions from 3 044 to 6 (corpus) and 1 162 to 129
(extensions) — sqlite3.c ~1 500 → 0 — with no note rejected. A shared-memory runtime checked
under the sandbox (scratchpad `spike-mmap/`).

**Review**: the draft (777cd27) — 4 angles, 37 findings, each reproduced by two verifiers
(a skipped-branch note read "not run", a note in a stringized macro argument, backend and link
errors missed by syntax-only checks, the runner's 8 KiB error excerpt, `#line` and same-line
placement, gcc). Revision 1 (a14c807) checked: 4 fully resolved, 33 in part, 20 new. Revision 2
(f345a49, the same-program text comparison) checked: 17 of 57 fully, 40 in part, 14 new (two
high: a pre-zeroed notes file reading "nothing ran", and the comparison refusing every program).
Every finding, all rounds, confirmed by two independent verifiers; none refuted.

**Decided (process):** revision 3 (docs/FEATURES-PROBE-REDESIGN.md) takes every concrete change
those checks asked for and is built without a further design round. The mechanisms settled in
three rounds; what the last check found were details of the mechanisms (line-marker forms,
linker message forms, byte limits) that the build's tests, its code review and the checks of its
fix passes find better than another reading — each design round also added mechanisms that drew
new edge cases. The build still follows the process: steps each committed green, an adversarial
code review verified against the code, every fix pass checked, mutation checks of the named
rules, the premise re-run through `harness features map` itself (§8).

**Revisit when:** the build's premise re-run (§8) disagrees with §2's table — stop and hold a
design session before building further.

## 2026-09-30 — Compiler-guided probe: built (steps a–f), paused for its code review

Built from docs/FEATURES-PROBE-REDESIGN.md rev 3: 9a8ed37, f18e161, 2955dfc, b943926 (978 tests).
Checked while building: every adversarial repro and matrix shape of the last three checks maps;
200 rejected notes (over 8 KiB of errors) read in ≤ 2 rounds; byte placement on shared lines,
`#line`, errors through include chains; `#embed`/`__has_embed`/`__has_include`/stringized notes;
the runtime's merge across images and its attach byte; zopfli re-mapped with the same functions
per scenario and none unwatched. Found while building: the one-byte note shows no inlining window
on clang 21 (the C99-inline link case could not be provoked); the map loader would have refused
the new "setup did not run" reason (fixed, tested). Open: the §8 premise re-run and the code
review (both running at the pause), fix passes, mutation checks — then tracked in the features
track's progress file (removed 2026-10-18; git keeps it).

## 2026-10-01 — Compiler-guided probe: code review closed after seven fix passes; performance design closed

**The review.** The probe's code review was re-run at 665495b: five reviewers looking from
different angles (the runner and sandbox, what the person sees, the copy check, and two hunting
for untested rules), 72 findings, each reproduced by two independent verifiers. Seven fix passes
followed. Each was checked by a fresh review of its own changes, every finding reproduced twice
before it counted, and each pass had a mutation check (every new rule switched off in turn; a
test had to fail). Findings per check: 26, 26, 21, 13, 4, 4.

**What was wrong, in plain words, and is fixed** (design §10–§10.6 has the detail):
- The map could say a function ran when it did not, or "not run" when it did, where two
  functions are written so the parser reads them as one (a macro that supplies a whole body,
  written straight before another definition), where a function body's `#if` branches each open
  a brace, and where a hidden `#if` variant was "explained" by a same-named function that the
  compiler actually built under another name.
- The link step could refuse a program that can be mapped, search past its compile bounds, or
  unprobe files that never mattered.
- The copy check's tokenizer missed rare spellings (Unicode spaces, `#line` after comments,
  unclosed quotes); the object reader missed rare ELF layouts.
- Scratch folders could be left behind on a signal; older map files were refused instead of
  read; Linux-only test paths were untested.

**Checked on real code after every pass:** the 101 benchmark targets' facts byte-identical,
sqlite3.c unchanged (4 621 functions, 457 unwatched inside its two misread bodies), the premise
re-run identical (79 of 79). At the close: 194 789 real definitions read identically before and
after the last two passes; the full test suite 1 077 tests, all passing (two chat-pane timing
tests failed once under load and passed alone); `bench check --replay`: 198
reproduce (1 conformant, 197 drifted), 2 expected divergences, 0 problems — no regression.

**Decided (process): the review stops after fix pass 7.** The last two checks found only rarer
spellings of one situation — a body-supplying macro written straight before another definition,
read without a preprocessor — with no instance in about 195 000 real definitions. Chasing
spellings has no end; design §6 names the class and what it costs (the first function can read
as run when the second ran, or the second is lost from the facts and an `#if` twin of it can read
"not run"), to revisit with a preprocessing frontend (libclang). Fix pass 7 got
a check that its fixes hold and regress nothing, not another open search. That check found
one of its rules (ranking an empty-parentheses head by where its line starts) broke shapes read
right before, so it was reverted and its target shape named in §6 too.

**Decided (process): the performance design is closed** after revision 5's check found no
mechanism that fails (no high finding); its 30 build notes (docs/PERF-DESIGN.md §10) answer the
rest and become the build's tests. It is built next in §5's order with the full process.

**Revisit when:** a real program shows the two-heads class (then: a preprocessing frontend), or
the premise re-run disagrees with §2's table.

## 2026-10-03 — C-vs-Rust performance baselines: built, reviewed, fixed; merged to main

**Built** from docs/PERF-DESIGN.md revision 5 in seven steps, each committed green (b, c, a, d,
e, f1–f4, g): the statistics and words (harness-core `perf`), the launcher and trampoline
(perfrun, perfgo; a private per-user cache; the perf sandbox profile), the measurement
(harness-oracle `perf`), `harness perf init|save|run|show`, the cockpit's Speed group, View and
acts, the behaves-differently fact and Compare the outputs, harness-mcp's Speed fact, and the docs
(SCHEMAS, the tutorial's Speed part, the testing guide's Part 11). Real result on zopfli:
u001-katajainen about as fast as the C (within 2 %).

**Reviewed** at d8d6d11 by six reviewers (statistics and words; files and currency; launcher
and sandbox; the measurement; CLI, cockpit and MCP; tests against the design): 84 findings, 82
confirmed by two verifiers each, 2 split (one wording no person can reach), 0 refuted. **Fix
pass 1** handled all 82, in six worktrees, one area each, every fix with a test; merged with one
docs conflict. **The scoped fix check** re-verified the 9 high findings on the merged code, two
skeptical verifiers each: all hold, each guarded by a test that fails when the fix is undone, no
regression. **Fix pass 2** so far: verify's own sandbox profiles closed (below). Then: every test
of the five perf crates green (about 950), clippy clean, `bench check --replay` 198 reproduce, 2
expected divergences, 0 problems, no regression.

**What was wrong, in plain words, and is fixed:** the launcher kept a core busy while the
program ran (it skewed the load it then reported as "busy"); a run under only one leg of the
floor was called short, so common workloads could never read "about as fast"; a missing input
after a too-short row stopped the whole run with an error; `perf show` ran the project's
compilers outside the sandbox; the hand-edit advice told the person to measure again when perf
would have measured the unchanged crate; the perf sandbox let a program have macOS start another
program for it (LaunchServices, Apple events, launchd jobs), which would outlive the run;
several rounding and wording edge cases (an interval printed backwards, a close call inside
±2 %, a program kept off the fast cores told "too few runs"); and many tests the design lists did
not exist.

**Decided: the same system-start rule now ends verify's own profiles** (tool, run, scenario) —
the perf review found they shared the gap; a pre-existing hole in the part of the harness
already in use, closed first in fix pass 2 (goldens updated, a live test under the run profile).

**Decided: perf runs on macOS only for now.** `perf run` refuses by name elsewhere ("perf runs
on macOS only for now — the Linux launcher is not built yet"). Reason: no Linux machine to build
or test the launcher's Linux half on (perf_event_open, epoll, PR_SET_PDEATHSIG), and CI's Linux
job has been red since 2026-09-17. The design's Linux mechanisms (§3.3) are written and marked
unchecked; building them is its own item when a Linux machine is available.

**Decided: stored rows read out of date after this close** — `PERF_RECIPE` is `perf-recipe-2`
and `PERF_LAUNCHER` `perf-launcher-2` (design note 31) — because rows measured by the spinning
launcher, or judged short by either leg, must not read current. Measuring again brings a row
back.

**Deferred to the week of 2026-10-07** (that week's plan file, removed 2026-10-18 with every step done; git keeps it): the full re-check of the other
73 findings, fix pass 2's remaining small items, the mutation checks, and the liblzg run of the
testing guide's Part 11 (not run here: liblzg is not on this machine). The person chose to stop
at 75 % of the weekly limit and merge once the security fix and the high findings were checked.

**Recorded, not decided:** the project map — real project layouts, several programs, a
deterministic walk with link closures, a model binning only the ambiguous part, the harness
checking its answer, and an interactive picture of the map (docs/PROJECT-MAP-ROADMAP.md, removed 2026-10-18 — its Part 2 lives in docs/PROJECT-MAP-DESIGN.md §8 —
-INVESTIGATION.md, -DESIGN.md draft 0). To design next, weighed against M5.

## 2026-10-07 — Project map: the spike on real downloads, and the person's answers to its open questions

**Spike** (docs/PROJECT-MAP-INVESTIGATION.md "The spike on real downloads"): the link-closure script
rewritten and run on lz4 (48 files, 33 entry points) and liblzg (8 files, 3 tools), both downloaded
with the person's OK into `~/code/ruharness-test-downloads/` (test data only, nothing installed).
The closures were exact and cheap (lz4 in 2.2 s; liblzg's `lzg` closure is the testing guide's
hand-picked file list). What the design underrated: **the build's flags decide the program** (lz4's
tool gains a file and pthreads with `-DLZ4IO_MULTITHREAD`), the project's own build systems
disagree (Makefile and Meson thread, CMake does not), and **a flag cannot be checked by linking**
(both configurations link). Also: a `main` that is a driver for many fuzzers, and duplicates
between programs that never meet in one closure (harmless).

**Decided (the person, 2026-10-07)** — recorded in docs/PROJECT-MAP-DESIGN.md §7:
- without a `compile_commands.json`, **the person states the build and its flags**; a model may
  suggest them from the build files, the person confirms — the baseline is one named configuration;
- `harness map` **always stops and shows**; the person accepts which tools become targets;
- a mapped tool's target and ledger live **inside the project** (`<project>/migration/…`);
- a **library with no tool stays a target** on its own (the benchmark's shape);
- the per-file compiles run by default (2.2 s for lz4: decided on the evidence).
Still open (§7 5–7): the picture, model advice, an improvements mode — last, as agreed 2026-10-03.

**Revisit when:** a project's flags differ per file in a way one stated configuration cannot
express (then: several configurations from `compile_commands.json`).

## 2026-10-07 — Speed work, fix pass 2: the twelve leftovers fixed; the liblzg walkthrough run

**Fix pass 2** (the week's plan, §2, items 2–13; item 1 was done 2026-10-03): five agents, one
area each, in their own worktrees (workflow `wf_c913c6d1-af7`), every fix with a test each agent
showed fails when the fix is undone; merged as five merge commits (7abd11d … c92f6ec), full
workspace 1 251 tests green, fmt and clippy clean. In plain words: `perf show` without facts no
longer says "the C changed" on every row (it says once that the C is not checked); with nothing
stored it runs no compiler or computer check; `--as-it-stands-only` refuses before building
anything when fewer than two units are measurable; the results reader caps every list a row holds
(a forged file's long list is refused by name); `perf run` never reads through or deletes a linked
`migration/perf/units` folder (refused by name, before anything is built); perf run and perf show
read the compilers with one function; tests now pin the stored short flag, the second-run case and
the two-unit run's row counts; the launcher tests can no longer pick another worktree's processes
when two test runs share the machine; SCHEMAS and PERF-DESIGN wording fixed.

**Decided: harness-tui may depend on harness-oracle**, optionally and only for the `tui` feature
(the terminal front end), to ask `perf_launcher_cached()` — whether perf's launcher is built — so
the Measure dialogs' estimate counts the 25 s launcher build when it is not. No outside crate is
added (the cockpit's tree gains harness-oracle and harness-scan, both workspace crates); the read
model harness-mcp reuses stays harness-core only. The question is asked on its own thread, waited
for at most 0.25 s. Rejected: a new `harness` subcommand for it (CLI surface is a stable contract).

**The liblzg walkthrough** (plan step 4): Parts 0–10 of docs/TESTING-GUIDE.md run end to end on a
real download, both translations through the cockpit's chat on the person's subscription (Opus,
GREEN on the first turn each, $0.38 and $0.22), the cockpit driven headless with
devtools/cockpit-drive. Every step behaved as written; the guide now prints the real values
(808 bytes, the header and checksum bytes, the 13 findings, the mutation line) and five small
corrections. Part 11 (speed) is half done: it needs a quiet machine.

**Checked** (workflow `wf_6812de33-51b`, 17 Opus agents, report docs/reviews/2026-10-07-perf-fix2-check.md):
every area's fixes hold; the checkers found 0 high, 6 medium and 22 low problems, left for the next
session to triage (the main one: without facts, `perf show` and the cockpit judge a program-as-it-
stands row in opposite wrong ways). **Mutation checks** of the plan's rule list and fix pass 2's own
rules: 253 mutants — 185 killed, 52 survived and each got the test that kills it (merged), 14
equivalent (reasons recorded), 2 open (recorded). The weakest guards were currency's reasons and the
cockpit's change advice: several reasons had no test at all.

**Not done here:** `bench check --replay` was not run for this merge (fix pass 2 touched perf, the
cockpit's estimate and tests only — nothing verify, migrate or bench read); run it at the next merge.

## 2026-10-07 — Speed work, fix passes 3 and 4: the check round's findings fixed, checked, fixed again

**Fix pass 3** (docs/reviews/2026-10-07-perf-fix3-plan.md: the triage of fix pass 2's check round —
28 findings kept in five areas, 7 dropped with reasons; five Opus fixers in their own worktrees,
merged at ec78455, 1 275 tests green). In plain words: without facts, `perf show`, the cockpit and
harness-mcp no longer judge a program-as-it-stands row in opposite wrong ways — all three say the C
and the units it holds are not checked; the early `--as-it-stands-only` refusal names the units left
out and why; `perf show` stops at the first compiler that fails and no longer hides every row behind
one bad unit file; the cockpit's Measure dialog answers with certainty only for the `harness` beside
its own binary, gives a three-way launcher answer (current / will build / cannot use, with perf's own
refusal words) and never blocks the UI thread (the open mutation survivor closed); `perf run` refuses
a plan of more than 999 units by name before anything is built; the results reader reads the version
without building the whole file (peak 57 → 12 MB on a forged 4 MiB file), caps each rows list at 16
and checks a last try's units like the row's own; the "3.7× as slow" low end a float hair past 2 %
reads 1.03×, not 1.0× (the other open survivor); the launcher tests use bounded waits and a decoy with
a living parent; looping test children are killed when a test ends either way (eight week-old loops
had been found running).

**Its check** (docs/reviews/2026-10-07-perf-fix3-check.md: ten Opus checkers — holds + mutation
checks and a regression hunter per area, a docs checker, a whole-pass hunter; 86 mutants — 63 killed,
17 given a test by the checkers, 4 equivalent, 2 by design): every area holds; 0 high, 10 medium,
~25 low findings, triaged into **fix pass 4** (four areas, merged at c2fcf02, 1 301 tests green):
one selection with the plan cap first so `--as-it-stands-only` on a huge plan gets the size refusal
(it had printed a 39 KB "needs two" line), the left-out list capped at 10 then "and N more", the
post-build refusal in the early one's words; `perf show` reads what it can past a junk `program.json`
or a broken units folder and names orphan files without reading them; harness-mcp says
`program_checked: false` and `current: null` for rows nobody judged, names unreadable results files
(`unreadable`, ≤ 20) and the plan refusal (`note`); the cockpit shows unit rows without facts and
greys Measure for a plan over 999 units in perf's words; the cache answer refuses a `.lock` that is a
link as the run does; test loops bound themselves to their parent (`kill -0 $PPID`); a results-file
error kind ("results file: <path>: …", no longer "invalid plan: …"); the version is read only from an
object. The checkers' own killing tests (17) were adopted.

**Fix pass 4's check** (docs/reviews/2026-10-07-perf-fix4-check.md: three Opus checkers; 48 mutants —
35 killed, 7 given a test, 1 a finding, 4 by design, 1 equivalent): every item holds, 0 high, 3
narrow mediums, 21 low → **fix pass 5** (two fixers, the docs by the main session): `perf show` judges
currency without the plan cap (it had called a 1 000-unit plan's held units "not checked" while the
cockpit judged them); the capped list reads "; and N more left out"; the full run's progress line and
the post-build list follow the refusal's rule and plan order; a results file must be a JSON object;
harness-mcp lists the units with rows without facts (each with its rows, since `harness_unit` needs
the facts), names orphan results files (`orphans`, ≤ 20) and gives unreadable reasons without the
path; the cache answer gives the run's own error for a `.lock` that is a folder. **Decided: no check
round after fix pass 5** beyond the full gates — the pass is small and every item adopted a checker's
test or added one that fails without the fix; the next review of this area is the next track's.
**Decided: an unreadable facts file stays a whole-target refusal in the cockpit and harness-mcp**
(a corrupt ledger is worth stopping on); `perf show` alone treats it as missing, and the docs say so.

**`bench check --replay`** after all three passes: 198 reproduce (1 conformant, 197 drifted), 2
expected divergences, 0 problems — OK, no regression (27 min 44 s).

**Decided: harness-mcp copies the 999-unit words rather than calling the oracle** (its read model
stays harness-core only, and the cockpit's gate must not select units on the UI thread): the cockpit's
and harness-mcp's tests pin the same string as `check_plan_size`'s; a reword must change both.
**Decided: the own-build rule stays by location** — a build-identity check would need new CLI
surface; after reinstalling harness-cli alone the dialog's launcher line can be wrong, said in
PERF-DESIGN §3.11 and README (reinstall harness-tui with harness-cli). `perf_launcher_cached()` of the
2026-10-07 entry above is now `perf_launcher_cache()` with the three-way answer.

**Recorded, not fixed:** a bounded-depth pid rule (launchd neither parent nor grandparent) passes the
decoy test — no fixed decoy catches every such rule; the early `--as-it-stands-only` check runs
before the units-folder check (both refusals genuine); the cockpit refuses a target whose ledger unit
folder is unreadable where the CLI shows rows (pre-existing); `stale_launchers_go_but_never_one_in_use`
failed once at load ~100 (a flake to watch); without facts a unit row's `replaces` check is skipped.

## 2026-10-08 — Project map: design revision 1, and the person's decisions

**Revision 1** of docs/PROJECT-MAP-DESIGN.md (the four-lens review verified finding by finding, the
triage at the end of docs/reviews/2026-10-07-project-map-design-review.md, §9 of the design maps
every change). In plain words: one named build configuration per tool, stated by the person (or
proposed by a model and confirmed), with one closed flag grammar for every source of flags; entry
kinds `main` / `fuzz` / `driver`; duplicates held as pending alternatives, the closure recomputed
after a choice, a choice both of whose sides link left to the person; the link check described for
what it proves and does not; angle-bracket includes resolved; symbols read by `objsyms`, not `nm`;
the project root stays the target root with the ledger at `migration/` (first tool) or
`migration/tools/<id>/`; a shipped `migration/` refused until adopted; cargo and rustup run from
outside the project with the toolchain pinned; closed reasons instead of raw compiler lines; the
caps with one behaviour; the picture's security rules fixed before its design.

**Decided (the person, 2026-10-08): the seven proposals of §8 as recommended**, under one rule —
**simplicity means usability**: easy and intuitive, starting at the command line, and runnable from
the cockpit too. The cockpit therefore gets the same three acts (Map the project, Ask, Accept a tool)
as dialogs over the `harness project` commands in the build's step (e); only the project view is a
design of its own. The design is the session's to own.

**Next:** the revision's check (five Opus checkers), revision 2 if it finds more than wording, then
the build in §5's order — the map is chosen over the briefing's M5 for now (it is what stops a real
download at the door); M5 after the map's first accepted tool.

**Revision 2** (2026-10-08, after the check of revision 1 — five Opus readers: four lenses against the
code and the spike, one for the document whole; docs/reviews/2026-10-08-project-map-rev1-check.md
with the triage at its end). What it settles: every mapped tool under `migration/tools/<id>/`
(revision 1's "first tool at `migration/`" nested later tools inside the first's ledger); the
adoption of a ledger made elsewhere recorded **per computer, outside the project** and checked by
every command that opens a ledger (a record inside the project could be shipped); one
`config.toml` with several named configurations and the run name at `accept`;
`compile_commands.json` a proposal until named; the `-f` flag list named and `-fuse-ld` forbidden;
every cargo/rustc child run from the harness's work folder with the toolchain pinned and a
unit crate's files checked before cargo; the include rule fixed (whole path parts, the system's
search folders recorded, the system wins over a project header unless the configuration says so);
`objsyms` extended (kinds, weakness, commons) and verify's own `nm` uses moved to it; linking settles
duplicates in `map`, a model is asked only what linking leaves open, and a kind is a label the
harness guesses; multi-source compiles go per file on perf's path; staleness keeps today's rule and
`root_hash` is a notice. **Decided: a project with its own `migration/` folder is refused in
place** (move, rename or map a copy) rather than a second ledger location. The re-check of the
changed sections runs next; then the build in §5's order.

**Revision 2.1** (2026-10-08, after the re-check of revision 2 — three Opus readers,
docs/reviews/2026-10-08-project-map-rev2-check.md): two rules of revision 2 would have broken what
exists — the unit-crate file check refused zopfli's hand-written M0 crate and the harness's own
`target/` folder (now: the rule is what makes cargo run code — no `build.rs`, no `.cargo/`, a manifest
with no build, links, dependency, patch or target keys, and `build = false` in the harness's own
manifest), and the per-computer adoption rule refused the benchmark suite in every fresh worktree
and made the test suite write the person's real trust file (now: the file's path is injectable,
each record carries a token also written in the ledger, the benchmark suite is adopted as one root,
and adoption deletes only the harness's build folders). Also fixed in place: the walk's four
additions named and scheduled; the map profile's real reads and the dependency list's blind spot
(inline assembly); a file neither parsed nor compiled marks every closure with an outside symbol
incomplete; the header a compile actually used is recorded and an unsettled ambiguous include stops
`accept`; a need already met in the closure is met, not a collision; definer sets numbered once per
project, nested sets counted; `ask` builds nothing and `ask --build` is always allowed; the reply
and response files' lifecycles written honestly; the duplicate question carries bounded source
slices; `compile_commands.json`'s two-argument forms; verify's staticlib checks keep `nm` until
`objsyms` reads archives; `RUSTUP_TOOLCHAIN` takes the harness's own value with auto-install off.
**Decided: the compile's disk use stays unbounded for now** (a resource limit needs the launcher
pattern; the first item to add before the map runs on untrusted downloads at scale), said in §6.
A final reader checks 2.1; then the build in §5's order: (a), (c), (b), (d), (e), (f), (g).

## 2026-10-08 — Project map, step (a) built: the walk, adoption, objsyms, the sandbox and work folder, the first `project map`

**Built** from docs/PROJECT-MAP-DESIGN.md revision 2.2, §5 step (a), by five Opus builders in their
own worktrees, merged at b8e19bb (1 378 tests green; `bench check --replay --adopt` 198 reproduce,
2 expected divergences, 0 problems, no regression). In plain words: the walk prunes dot-folders by
name and the ledger by canonical path, never follows links (a file reached under two paths is one
file with aliases), records every issue instead of dropping it, and counts skipped folders; `--json`
escapes every character the display filter hides (serde never did). A ledger made elsewhere is
adopted once per computer before anything reads it: the file `$RUHARNESS_ADOPTED` or
`~/Library/Application Support/ruharness/adopted.toml` pairs each root with a token also kept in the
ledger; every command that opens a ledger checks it (the CLI with `--adopt`, the cockpit with a
question, harness-mcp refusing and never adopting; `bench` adopts a suite as one root); adopting
deletes only the harness's build folders; RuHarness's fixtures carry committed tokens and the tests
use a temporary adoption file. `objsyms` reads external symbols with kinds, weakness and commons.
Every compiler, cargo and rustc child starts in the harness's work folder with the toolchain pinned
and auto-install off, a `PATH` of absolute entries outside the project, and a unit crate's files
checked before cargo runs (a build script or a manifest that makes cargo run code refuses the unit);
the map has its own sandbox profile. `harness project map --target DIR` maps one folder: per-file
facts, include folders by whole path parts with the ambiguous-include fact and the header actually
used, a sandboxed compile with the dependency list, the closed compile reasons, the caps — and writes
nothing yet.

**Decided: `build = false` is not added to the harness's crate manifest** — it would move every
recorded attempt's candidate digest and break replay; the file check before cargo already refuses a
build script. Revisit with a re-record or a replay tolerance. **Decided: the walk's additions apply
to every caller** (the cockpit's tree and the features mirror stop descending folder links), since
one walk is the rule; the committed facts, findings and digests stayed byte-identical.

**Not yet (step b):** set-aside counts per folder, the project's-own-`migration/` sentence as its
own refusal, the 30-minute budget and the 200 000-name cap, the configuration's flags in the compile.

## 2026-10-08 — The map's step (c), parts 1 to 3, built and merged

**What was built** (main at 68649d2; fmt, clippy and the whole workspace green). Part 1: the ledger
folder beside the root with mapped tools under `migration/tools/<id>/`; `harness.toml` read version
first, with the file-list form (`files = [{path, include_dirs}]`, `configuration = {name, from,
flags}`, optional `map` and `picks`) and the flag grammar checked at load; `--tool <id>` on every
command with the lookup order (a root file, else the only tool, else "pick one"); `sync-runtime` one
block per tool. Part 2: the oracle builds a file-list target — `Base` carries the configuration's
flags and a per-file include table and every compile asks it for a file's arguments (the judge's
flags, the configuration's, then that file's folders); builds with several C sources compile each
file to an object with its own folders and link once, on perf's path; the driver's folders are the
unit file's own, its listed ones, then the folders of every header in the unit's include closure;
verify's driver-shape check reads the object with `objsyms` and refuses a name that is not an
identifier (`nm` stays for the Rust staticlib checks); the features mirror and the boundary check are
confined to the listed files and their reached headers, inside the root and never under the ledger.
Part 3: the scanner reads a file list through both include forms to closure, records walk errors,
too-large and non-UTF-8 files as notes instead of stopping, and prunes the ledger for both forms (a
`source_dir = "."` no longer scans the ledger's own `driver.c`); harness-detect dropped its own walk
for the confined one; the program digest hashes a v2 record (files, folders, configuration, link
arguments, run name) while v1 stays byte for byte; staleness keeps the rule "stale only where a scan
would record otherwise"; what a prompt may read is confined the same way.

**Decided.** A v2 unit verdict's `inputs` does not record the configuration's flags: a flag change
reaches the verdict through the v2 program digest, so folder-form `inputs` stay untouched. The
scanner's return value changed (`scan_reporting` gives `ScanNotes`), which no committed file
records. Every folder-form target stayed byte-identical: the 101 committed facts, zopfli's findings,
digests and verdict `inputs`. `bench check --suite targets/tractor --replay --jobs 6 --adopt` on 68649d2: 198
reproduce (1 conformant, 197 drifted), 2 expected divergences, 0 problems, no regression.

**Part 4, merged** (fmt, clippy, 1 424 tests green): every command opens a file-list target
(`load_folder` and `TargetSection::folder` gone; `is_program_file` is the one rule for "the
program's own files": directly in `source_dir`, or listed); the cockpit's tree walks the whole
project confined with the ledger pruned and greys files that are neither listed nor reached as
"not part of this tool"; its snapshot carries the form (`target: TargetSection`) instead of a
`source_dir` string; every dialog names the target's own ledger; harness-mcp reads a tool through
the read model unchanged; end-to-end tests over a liblzg-shaped tool (scan, plan, detect, features
init, state status, sync-runtime) and a `verify` green through the CLI with the configuration's
flag reaching the build. **Step (c) is complete.** The planner needed no change: `source_hash`
already hashes the include closure the facts record.

## 2026-10-08 — The map's step (b) built; the review of steps (a) and (c) and its fix passes

**Step (b)** (three builders, merged): the configuration file `migration/map/config.toml` and
`--configuration`, `compile_commands.json` read as a proposal (POSIX word splitting, the
two-argument options, paths against `directory`, flags-differ facts), the caps (200 000 names, a
30-minute budget) and the set-aside counts per folder; programs, closures with pending
alternatives recomputed after a choice, the linker's weak/common rules, collisions, incomplete
closures with their reasons, shared files, between-program duplicates, libraries, ids and indexes;
the link checks of §3.5 (choices linked with the closure recomputed, nested sets, held programs);
the map file `migration/map/project-map.json` written only in full with `root_hash` and
`inputs_hash`, the screen, the project lock `migration/map/.lock` (taken by `map` and by
`sync-runtime` for the shared `AGENTS.md`), the first map's `migration/.gitignore`, and the
"project changed" notice in `state status` and the cockpit's read model.

**The review of (a)+(c)** (four Opus checkers at high: the oracle, the readers, security,
usability and the tests; docs/reviews/2026-10-08-map-steps-a-c-review.md) found two real gaps
that the design's words had hidden: every compile honoured the configuration's include flags
while no reader did (so the scan recorded one header, the compile read another, and the digest
never moved), and the scanner and the staleness check read includes differently (an X-macro
project stayed stale forever). The triage decided nine points (listed in the design's §9) and
three fix passes built them: A the readers (the shared resolver, one reader, staleness both ways,
unreadable files as facts, the loader's refusals), B the oracle (the runtimes without the
configuration, the configuration entry in file-list verdicts, mutants' `-iquote`, absolute
symbols seen by the driver-shape check, object and name-byte caps, the unit-crate check's gaps,
the mirror through `read_regular`, `/private/var/tmp` denied), C the person's side (a fresh token
on every `--adopt` with the two committed tokens untracked, a results-free `migration/` made
here, "an agent never adopts", hints with `--tool`, the tool's id on screen, one "no target here"
sentence, the `⊖` mark, the tests the reverts showed uncovered).

**Decided.** `-iquote` folders apply to quoted includes only (the triage's wording was loose; the
compiler decides). The boundary wrapper's template moved to version 4 and the pinned runtime
digest with it, so new verdicts' `boundary` toolchain entry differs from older ones; `status` does
not compare that entry, so nothing reads stale. The facts an ambiguous include lands on are in the
program digest but in no unit's include closure (recorded, not fixed: the configuration settles
such includes, and `accept` refuses while one is unsettled). The tokens are no longer committed:
once per checkout (adoption is by canonical path) the person runs `harness state status --target targets/zopfli --adopt` and
`harness bench status --suite targets/tractor --adopt`. Dot-folders are no longer scanned in the
folder form (none of the 101 committed roots has one).

**Gates.** fmt, clippy, the whole workspace green after each merge (one test fixed at the merge of
fix pass C: the cut-short-walk test now reads the facts from the map file, where the design puts
them). `bench check --suite targets/tractor --replay --jobs 6 --adopt` on c8d5f58 (all four
merged): 198 reproduce (1 conformant, 197 drifted), 2 expected divergences, 0 problems, no
regression — the boundary wrapper's new template and the fresh-token adoption changed nothing the
replay scores.

## 2026-10-08 — The check round over step (b) and the fix passes; fix passes D, E and F

**The check round** (four Opus checkers at high; docs/reviews/2026-10-08-map-step-b-and-fix-check.md)
closed the review of (a)+(c): every experiment re-run passed, the byte-identity claims held, all
sixteen reverts were caught. Step (b) worked on zopfli, the benchmark, liblzg and lz4, but its
link check compiled with the configuration's flags only (so a program whose `compile_commands.json`
carried a needed `-D` read "did not link" with nothing missing), its time budget covered only the
compile loop, nothing bounded memory or the map file's size, a failed compile could leak file
existence outside the root into the map, and a `config.toml` shipped by the download counted as the
person's statement. The triage decided thirteen points (in the bundle) and three fix passes built
them.

**Fix pass D, the map:** the link check compiles each file exactly as the map did (its own flags,
`-idirafter` for `system_headers`), refuses objects over 64 MiB and frees each after its last link;
a name the 64-probe budget leaves undecided is "not checked"; a need met only weakly pulls in its
strong definer (recorded `strong_over_weak`); `system_headers` joins the configuration digest (left
out when empty, so no digest moved); one deadline through hashing, parsing, the evidence reader,
every compile, link and probe (`limits_hit: budget`); a file over 8 MiB is hashed over its size and
first 8 MiB; names over 4 KiB are odd names, 64 MiB of name bytes is a limit, parser facts are kept
only for `.c` files that did not compile, `compile_commands.json` is read into typed entries (50 000
entries, 64 flags and 16 KiB per entry), a map over 64 MiB is a limit; a failed compile reads its
`-MD` list and drops `at` and `header` when they name anything outside the root; a shipped
`config.toml` is proposed (its hash recorded at first sight in the adoption file) until `--adopt` or
the person's edit states it; the closing line names what exists; the `under` label, text-included
`.c` files, `not_in_compile_commands`, the no-C refusal before the lock, bookkeeping flags dropped,
numeric index order, a driver's needs in each fuzzer's link, the between-programs list from
closures only; `-Wl,-ignore_auto_link` on Apple; ids cut to 64 minus the suffix. The session added
the one table for path flags (the map's own lacked `-idirafter`).

**Fix pass E, the person's side:** adoption records its time and a verdict older than it is marked
"made elsewhere" in `state status`, harness-mcp's status and the cockpit until `verify` runs it here
(a verdict carries no time of its own, so its file's modification time stands in — the weakness is
named in the code); the adoption line says each half only when true; one helper
(`runtime_view::command_line`) spells every hint with `--tool` when a tool is open and `--target`
when the process was started elsewhere; harness-mcp's adoption sentence carries the tool;
`features::invalid()` takes the ledger path so verify and promote name the tool's file; the first
command that makes a ledger writes `migration/.gitignore`; the tree keeps a selected outside file's
name and shows unlisted headers neutrally before a scan; the dialog names the tools' build folders;
`cockpit-drive` passes `RUHARNESS_ADOPTED` through; fourteen sentences made one plain sentence with
a next step; SCHEMAS' adoption paragraphs rewritten; "once per checkout".

**Fix pass F, the residuals:** each unit's hashed closure is the resolver's (`sources::unit_closure`,
used by `compute_inputs`, the planner's `source_hash` and status), so a header an ambiguous include
lands on stales the verdict; `-idirafter` in the grammar and the resolver (after the system);
`#import`, `#include_next`, `%:include`, a lone `\r` and a splice followed by blanks are read; a
folder named by both `-I` and `-isystem` is searched at the `-isystem` position; the include
reader's `<` rule keeps a running line start (a 1 MiB line in well under a second); the scanner's
and detect's tree walks use their own stack; the mirror's per-file cap is 64 MiB; a manifest with
`[project]` is refused; a dot-folder header the rule reaches is readable by a prompt; the
`configuration` entry hashes resolved forms and only the unit's own files; one skip note for scan
and detect. Benchmark case 043 (`%:include "driver.h"`) gained one include edge in its committed
facts; no plan or verdict changed.

**Gates.** fmt, clippy, the whole workspace green (one pty timing test in the cockpit's chat
end-to-end failed under the bench replay's load and passes alone). `bench check --suite
targets/tractor --replay --jobs 6 --adopt` on 6dd80d6: 198 reproduce (1 conformant, 197 drifted),
2 expected divergences, 0 problems, no regression.

**Left for later** (named in docs/NEXT-SESSION.md): the link check compiles its own objects
instead of reusing the map's; status builds a resolver per unit without caching reads; attempts,
driver validation, perf, bench, promote, gen-driver and `read_sources` still hash the facts'
closure (the safe direction); about seventy recursive walks remain in harness-scan's lint,
interface and mutate modules; the map profile's read allow-list (§8).

## 2026-10-08 — The map's steps (d) and (e) built; the check round over them

**Built and merged** (0682103): `harness project ask` — the model step through the `external`
hand-off like every other model call, `--build` proposing a configuration from the build files
into `config.proposed.toml`, the held duplicate sets and named programs as questions with strict
reply contracts, the reply file bound to the map's digests, traces under `migration/map/traces/`,
replay fixtures committed so CI needs no model; `harness project accept` — re-maps and compares
the digests, applies the person's picks, links again, writes the tool's `harness.toml` in the
file-list form with the configuration's own copy (`system_headers` as `-idirafter`), the guessed
link arguments, the run name, the map stamp and the picks; a library accepted without a link; an
accepted id kept across maps; a later map reporting what changed per tool; the cockpit's project
mode with the three dialogs (Map the project, Ask, Accept a program) over the same commands.

**The proof the design asked for:** zopfli mapped on a copy without its root `harness.toml`,
`config.toml` stating `flags = []`, accepted as `t-zopfli_bin --run-name zopfli` (the id keeps the
`_` of `zopfli_bin.c`): `scan --tool` writes `facts.jsonl` byte-identical to the committed one,
every unit's `source_hash` equals the committed plan's, and u001 verifies green. Three checkers
re-verified it.

**The check round** (docs/reviews/2026-10-08-map-steps-d-e-check.md): correctness, security and a
newcomer's cold start by the docs alone, which reached a verified unit on liblzg and on zopfli.
Nothing high. The findings that mattered: `accept` took a set's "settled by linking" choice from
the map file; re-accepting dropped sections the person had added; the map's closing line sent a
newcomer to `accept` before the build was stated and nothing showed `config.toml`'s shape;
`verify` printed an unrun check as a pass; the hand-off envelope was written down only in the
testing guide; `ask` called an untried choice "did not link". Fourteen decisions in the triage;
fix passes G (the map, ask and accept) and H (the person's side and step (f)'s docs) build them.

**Gates on 0682103.** fmt, clippy, 1 624 tests green; `bench check --suite targets/tractor
--replay --jobs 6 --adopt`: 198 reproduce, 2 expected divergences, 0 problems, no regression.

## 2026-10-08 — Fix passes G and H, the cockpit's narrator, the docs of step (f): the map is complete

**Fix pass G, the map, ask and accept.** `accept` takes nothing from the map file: it maps the
project again, recomputes programs, closures, duplicate sets and libraries with their link checks,
refuses when the file disagrees, and counts a set settled only when linking again finds exactly
one choice that links. Accepting again keeps every key and section the person added (the closing
line names what was kept). A program's written file carries a commented `[oracle.whole_program]`
example and the screen says the check is off until it is filled in. While the configuration is a
guess, the map's closing line shows `config.toml`'s lines and does not name `accept`. `ask` says
"the map did not link these choices (too many to try)" for a set over the limit, tells a guessed
map with nothing held to use `--build`, and names a driver as such. The cockpit's acts follow the
open question (Ask runs `--build` under a guess; Accept says a stated configuration is needed
before any picker; the picker skips an unreached set and shows the reply's advice labelled as the
model's, none preselected); the pre-terminal project mode now also opens when tools exist,
leading with "Open <id> — <program path>". Library ids follow their files. The map file records,
per accepted tool, what changed and the sentence to say; `state status`, the cockpit and
harness-mcp read that record. Slices sent to a model are capped in bytes with a one-pass search;
kept reply items are re-validated; repeated JSON keys and mark-only names are refused; the
"fixed field order" sentence left the design. `config.toml` refusals come all at once with the
relative path, the joined-`-I` hint and "warning or tuning flags: drop them". `migration/tools`
must be a real folder before any lock.

**Fix pass H, the person's side and step (f).** `verify` and `promote` print an unconfigured
whole-program check as "[SKIP] whole-program — not run: …" while the recorded verdict is byte for
byte what it was (zopfli's and two bench cases' verdicts proved identical). The hand-off envelope
is stated once in SCHEMAS and named on every awaiting line; a response that is not the envelope
is refused by name; the awaiting lines say to pass `--model` before answering, since the model's
name is part of the request key. `harness project --help` gives the order; scan and plan print
their next step; gen-driver says what it is doing; `state status` names the only tool it read;
harness-mcp's status note carries the notice. README gained "Start from your own C project",
the tutorial "Mapping a whole C project", the testing guide Part 12 "liblzg by map" (every
command run on a real copy, the real lines pasted), SCHEMAS a `config.toml` section. The cockpit's
narrator counts an unrun check as "not run" (fixtures and goldens re-rendered). A docs pass
re-ran Part 12 on the merged binary so every quoted screen matches.

**Gates on 91ec836 and after.** fmt, clippy, 1 646 tests green; `bench check --suite
targets/tractor --replay --jobs 6 --adopt`: 198 reproduce, 2 expected divergences, 0 problems,
no regression.

**Where the map stands.** Steps (a) to (f) of docs/PROJECT-MAP-DESIGN.md §5 are built, reviewed
in three rounds and fixed; a newcomer reached a verified unit on liblzg and on zopfli from a cold
start by the docs alone, and the zopfli tool accepted from the map is byte-identical to the
hand-written target. Step (g) is a process step: after the first accepted tool, record its
features before its first unit moves. Open, in words, in docs/NEXT-SESSION.md: four wording
items, the ask prompt's "in this order", `accept` link-checking every program again, the map
profile's read allow-list, and the leftovers from the earlier passes.

## 2026-10-08 — The wording pass, and how close the program is to a beta

**The wording pass** (c3a85d2, late on 2026-10-08, fast-forwarded to main) closed the four wording
items the docs reconciliation had found and four small leftovers the builders had named, each
with the tests and docs that pin the words. Eight sentences now say what is true and what to do
next: `config.toml`'s refusal names `-c`, `-o`, `-MD` and `-MF` as flags the harness adds itself,
to remove, not as flags it never passes; `ask` says "that choice linked when the map was made", so
it agrees with "nothing was built or linked" on the next line; an accepted tool's what-changed line
names the tool once and gives the record's own words, without saying "changed since it was
accepted" twice; an answer file that is JSON but not the envelope says what it holds (a JSON array,
an object without a "text" field), and serde's words stay only for a file that is not JSON or an
envelope with a field missing; `migration/.gitignore`'s first line no longer says `project map`
wrote it; the workloads blocker on the command line points at the cockpit's Edit button, and the
cockpit keeps its own words; a mapped tool's perf log is named by the tool's own build path; and
`--adopt` on a folder whose `config.toml` came with the project says it states that file as yours,
not "nothing to adopt". The small items still open after it are listed in docs/NEXT-SESSION.md.

**How close to a usable beta?** The person asked this on 2026-10-08. The session's answer: the code
is about two-thirds of one. The reasons: every step of the map is built, reviewed in three rounds
and fixed, and the zopfli tool accepted from the map is byte-identical to the hand-written target;
but the only evidence that a newcomer can use the program is one cold-start walk by an agent
(liblzg and zopfli, by the docs alone), not a person's own run. By the person's own rule (prove
before planning), the next step is proof, not more building: the person's own cold-start run
decides what comes next.

## 2026-10-09 — The testing guide rewritten for a non-technical reader

The person asked whether the testing guide is so easy a non-technical person can understand it,
written like designing experiments: clear steps, easy to follow, understandable. Two reviewers read
it line by line as such a person and found it accurate but written for someone who already knew
what a compiler, a build and a commit are, with three things that stopped a newcomer cold (no step
to get RuHarness; the first check failing on the adoption question added the day before; expected
errors never called normal where they appear). The decisions: one shape for every part (the
question; before you start; one thing per step with Run or Do, You should see, What it means, If
you do not see that; the answer; a checkpoint; a reset recipe; for the curious), three words up
front and every other word explained where first used, every expected error announced before it
appears, times and paths labelled as the author's, Part 12 as three experiments with a picture in
words first, the troubleshooting table grouped by where you are, "the feature map" and "the
project map" never both "the map". Three writers rewrote it in parallel running every command on
fresh copies (two real fixes fell out: Plan B's end-marker check failed on a trailing newline, and
the adoption step), a pass repointed the references, a reader who had never seen the old guide
followed the new one and reached the end of Part 3 and of 12A with every screen matching, and a
fix pass closed their 21 findings. `devtools/guide/gates.py` keeps the structure honest. The
guide is longer (7 049 lines) by design: every step now says what you should see and what to do
if not.

## 2026-10-09 — The README and the tutorial rewritten for a non-technical reader

The person asked for the same review as the guide's. Two reviewers found the README written for a
developer reviewing the design (fifteen unexplained terms in its first twelve lines; Quick start
failing on the trust step; an own-project outline that could not be followed; a stale benchmark
row) and the tutorial a reference for someone who already knew what a program and a compiler
are (the ground never explained; the hand-off described as answerable by anyone; a third of it
walks that belong in the guide; Mermaid diagrams that only draw on GitHub). Decided: the README is
the front door and owns Quick start; the tutorial owns the ideas, once each, in the guide's order,
and never asks the reader to run anything; the guide owns every walk; the same words everywhere
("judge (the files call it the oracle)", `◐` beside a unit means tried with none accepted, "the
feature map" and "the project map", a tool is an accepted program that then plays the target's
part). Two writers rewrote them running every command on fresh copies; a reader who had never
seen them went README → tutorial → Part 0 → Quick start → the own-project steps with every screen
matching; a fix pass closed their 26 findings (two untrue claims about GREEN among them: the
memory checkers run the C side and the test program, not the Rust; on the command line `harness
migrate` promotes a GREEN result by itself). The `accept` command's closing line and the written
file's header now say to read the file with `cat`; `git diff` shows nothing for a new file.

## 2026-10-15 — The documentation reshaped for a person in a hurry

The person read the rewritten testing guide and judged it right for passing to an agent and too
much for a human: verbose, jargon, steps referring back everywhere; as a user they want to get up
and running and tinker as quickly as possible, then read deeper pages per feature, with the long
guide kept for reference and for an agent helping a stuck user. Decided and built: one page,
docs/FIRST-HOUR.md (at most 150 lines, one sentence per box, the one thing to look for, no
cross-references until its last three lines: tools, the built-in example, map liblzg, migrate one
unit by hand, plant a bug and watch the judge catch it); seven topic pages under docs/topics/ (each
under 100 lines); the README cut to its first screen and four doors; the guide and tutorial
unchanged as the reference. Every box was run on fresh copies; a reader in a hurry followed the
page with every box matching, and their stumbles (an editor step, the folder after a break, two
long answer lines) were fixed with `sed`, a `cd` at the start of every later box, and the lines
split. The lesson, kept in memory: write the fast path first; never make the reference the first
thing a person meets. This replaces 2026-10-09's rule that the README owns Quick start: the README
is now four doors, and docs/FIRST-HOUR.md owns the first run.

**A product idea from the reader's stumble, not built:** a `harness answer <unit> <file>` command
that wraps a plain file into the hand-off's answer envelope, so FIRST-HOUR's two four-line answer
boxes become one short line each. To decide with the person.

## 2026-10-18 — The documentation cleaned up: three kinds of document, three files removed

The person asked for a review of every document: what is stale, what can go, what can be
consolidated, what needs updating. Two surveys and the plan are in
docs/reviews/2026-10-18-docs-cleanup-plan.md. Decided: every document is one of three kinds, said
in a new docs/README.md — current (what the program is today), history (written before the thing
was built, kept for the reasoning, with a dated status line at its top saying when it was built and
where the truth lives), or a record (the review bundles, never edited). Design documents keep
their names and places because the code's comments cite them about 500 times and the help screens
name them. Removed, after their only unique content was carried over: docs/NEXT-WEEK-PLAN.md (the
week of 2026-10-07, every step done, its log the 2026-10-03 entry here), docs/FEATURES-PROGRESS.md
(its "known gaps" paragraph now ends FEATURES-DESIGN §R5), docs/PROJECT-MAP-ROADMAP.md (its Part 2,
the fuller C–Rust boundary, now ends PROJECT-MAP-DESIGN §8). Updated: CLAUDE.md points at
NEXT-SESSION's kickoff and docs/README.md and names its own effort switch points; AGENT-BRIEFING
lost a pasted kickoff, names `facts.jsonl` and `plan.toml`, gives the milestones a status, marks
what was never built, and gains §18 on how sessions work; NEXT-SESSION is one kickoff (83 lines)
with its only-here facts saved in this file (the wording pass, the beta answer, the `harness
answer` idea); this file gained an index of its entries; SCHEMAS, README's reference half, the
tutorial, the tractor and devtools READMEs and every design got the corrections the surveys listed
(PERF-DESIGN's Linux text marked as a plan; the chat and cockpit designs marked built; MCP-DESIGN's
`--tool` and adoption refusal; SCHEMAS' heading the code's refusal cites, and the harness-added
flags' own sentence). Two code comments in projectmap/accept.rs still name SCHEMAS' old heading
"The file-list form"; a note under the renamed heading keeps them findable (a one-line code change
for the next wording pass).

## 2026-10-18 — The cockpit made easy for a newcomer: four passes

The person asked for a critical usability review of the cockpit so that anyone can use it. The
session drove it headless and wrote eight findings (docs/reviews/2026-10-18-cockpit-usability-
critique.md): no screen said what to do next; the program's words instead of a person's; Features
and Speed below the fold; "Open" first in every menu; a unit's View led with raw C; the help was a
manual; the project mode was a different program (a numbered text menu); empty states said
nothing. Four Opus passes, in sequence because they share the view code:

1. **Words and next steps.** One vocabulary matching the documents (the judge, "no Rust yet",
   "find risky patterns in the C", one state word per row, "Speed — not set up", counts in words);
   a Next step line on every View from one set of rules (`crates/harness-tui/src/next.rs`); the
   recommended action first in every menu with its one-line reason; a two-page help whose first
   page is six keys and three marks; honest empty states. Decided on the way: a unit that calls
   other units is told it stays C in this version instead of being recommended for migration; the
   Next step may name "Migrate — ask in chat", since that only types a request the person still
   sends and confirms (COCKPIT-WRAPPER-DESIGN updated).
2. **Layout.** Units, Features and Speed above the source folder, which starts folded; all three
   headings on screen at 30 rows; a unit's View leads with its state, its Next step, its functions
   and files in words, and folds its code under a heading.
3. **The Project view.** An untouched project opens into the same cockpit as everything else: the
   programs and libraries as rows with their state in words, the configuration's state, a Next
   step, the acts (Map, Write the build configuration, Ask, Accept with its picker, Open tool) as
   menus and dialogs; the numbered text menu and its "Type a number" prompt are gone.
4. **The newcomer's snags.** A reader who had read only docs/topics/cockpit.md reached every goal
   in under eight minutes; their seventeen findings were fixed: the cockpit writes the build
   configuration itself (an editor act like the workloads file; the example text and its check are
   one shared function with the command line), a run that failed never says "done" and the adoption
   refusal opens the cockpit's own question, the code-fold hint tells the truth, the Next step
   names a freshly accepted tool first, one state per unit header with the verdict's words under
   it, program rows say what the map knows and the model's label when asked.

Every screen string is pinned by a test and 22 goldens; docs/topics/cockpit.md, the tutorial, the
guide's Parts 4, 9 and 12 and the designs follow the screens. fmt, clippy and the workspace green
after each pass.

## 2026-10-19 — The cockpit's colours: roles, four themes, a settings file

The person found the cockpit's text hard to read: it blended into the terminal. The cause: the
screens used the terminal's sixteen named colours (yellow in 41 places) and dim text, so
readability was whatever the theme gave. Decided, with the person's amendment that the default
should respect the terminal's own configuration and let people adjust: colour means a state only
(good, bad, needs attention), always beside a mark or word; one accent colour per screen, for the
Next step label and the recommended menu item; headings bold, everything else plain; muted text
still readable, never dim, never dark grey on dark; nothing blinks. Ten named roles in one place;
four themes: terminal (the default: the terminal's own colours by role), dark and light (designed
values, each role's contrast tested against its background, 4.5:1 for text and 3:1 for marks), mono
(no colour; `NO_COLOR` selects it); chosen by `--theme`, then `RUHARNESS_THEME`, then the settings
file `cockpit.toml` (per-role overrides, bad values refused by name), then `NO_COLOR`, then
terminal. A test walks every golden screen for the rules. The `toml` crate joined harness-tui (it
was already in the workspace). Code views lost their syntax colours: keywords bold, comments muted.

## 2026-10-19 — Sections, status and notices get their own hues; a hand-off pause is "waiting"

The person's screenshot of a green-on-black terminal showed nearly all text green: with the
terminal theme, plain text is the terminal's foreground. Decided, on the person's thought that the
parts of a screen need telling apart: four more roles, each with its own hue in every theme —
section (pane titles and headings), notice (informational lines), status (the Ready/Last line),
label (secondary text) — so a screen reads as headings, states, the next step, notices and plain
text, in five hues rather than one; the rules became tests (a section colour starts its line, a
notice is a whole line, a label never carries a mark). The light theme's accent is colour 23: 31
measured under the 4.5:1 floor. And the pass that made failures honest had mislabelled a hand-off
pause as "failed"; a pause now says "waiting for your answer: <file>" with the way forward, in the
attention colour. Next, agreed with the person: model work in the cockpit goes through the chat on
their Claude subscription, with a sign-in walk-through when Claude Code is not installed or not
signed in, so the cockpit never sends a person to a file path when what they needed was a sign-in.

## 2026-10-19 — Model work in the cockpit goes through the chat, with a sign-in walk-through

The person chose "Ask a model" on the Project view and got the command-line hand-off: a command
that stops and waits for an answer file nobody writes. They asked whether a model that is not
connecting should not walk the user through signing in. Decided and built (one pass):

- **Model work in the cockpit goes through the chat.** The Project view's "Ask a model for
  advice" and "Ask for a proposal" became "Ask for advice — ask in chat" and "Ask for a proposal
  — ask in chat" (with "Ask in chat…"), under the model separator: like "Migrate — ask in chat",
  each types its question into the chat ("Which file should t-benchmark keep for choice d1, and
  why?", "Propose the build configuration for this project from its Makefiles") and the person
  sends it. No act dialog: nothing runs until the chat answers, and its answer is advice. The
  chat now has its pane on the Project view too; its harness-mcp is started there with no tool
  (the "project form": the map tools answer, the ledger reads refuse "no tool is open").
  `harness project ask --provider external` stays as it was for the command line.
- **Two harness-mcp tools** (cockpit mode; MCP-DESIGN §R7): `harness_map_questions` returns what
  `project ask` would send (system and user text, fenced, paged; the held choices, or the build
  files while the configuration is a guess) and `harness_map_answer {model, text, batch?}`
  records the reply through `project ask`'s own validators and writers, under the project lock:
  refused whole with the validator's sentence, else merged into project-map.reply.json (or the
  proposal into config.proposed.toml) as the chat model's, provider `chat`. The cockpit lets the
  answer through without asking (advice only; the person still picks in Accept), but only under
  the chat's own model name, and reads the reply again when it lands. Rejected: making the answer
  an act the person confirms (a second confirmation for advice the picker already shows as the
  model's); writing the reply in the cockpit itself (two implementations of the validators).
- **The connection check** (CHAT-PANE-DESIGN §1.6): before the chat starts, `claude` found and
  `claude --version` answering; the sign-in cannot be known without starting, so the stream is
  watched for `authentication_failed` / "Not logged in · Please run /login", and a chat that
  stops by itself (or is refused at `init`) counts too. One dialog, "Claude Code is not
  installed" / "Claude Code is not signed in" / "Claude Code stopped", the four steps (open a new
  Terminal window, type claude and press Return, follow the sign-in, come back and choose Check
  again), what was seen, `[ Cancel  Esc ] [ Check again  y ]`. Check again looks for `claude`
  again and resends the last message in a new chat. While a problem stands, the chat's items are
  greyed with it, "Check the chat's connection…" is offered, and the Next step never recommends a
  chat item.
- **Dependencies:** harness-mcp now depends on harness-llm (`projectask`) and harness-oracle (the
  map's flag path check, the build-file rule) — workspace crates, no crates.io addition. It
  brings ureq/rustls into harness-mcp's build tree (their code is never called from it); the
  alternative, copying the validators, would let the chat's answers and the CLI's drift apart.
  Revisit if harness-mcp's binary size or build time matters: feature-gate harness-llm's live
  adapters.
- The recorded chat fixtures' `init` lines gained the two tool names (the cockpit requires the
  exact set once connected); the live chat tests should be run once by the person
  (`RUHARNESS_LIVE_CHAT=1 …`, briefing §18) to confirm the real Claude Code lists them.

## 2026-10-19 — An old harness-mcp beside a newer cockpit is said as a rebuild, not a sign-in

**Seen.** The person ran `cargo run -p harness-tui` on a fresh pull: that builds the cockpit alone,
so the `harness-mcp` next to it was the morning's build, without the two map tools. The chat ended
with "the harness tools are incomplete (mcp__harness__harness_map_questions is missing)", and the
cockpit opened the **Claude Code stopped** dialog: four sign-in steps for a problem that had nothing
to do with signing in. Five Check agains later, the same.

**Decided.** A missing cockpit tool is its own case, `The chat's harness tools are out of date`:
the dialog says harness-mcp is older than the cockpit, and its step 2 is the one line to paste —
`cd <that checkout> && cargo build -p harness-mcp` when harness-mcp was found under a `target/`
folder (`--release` kept), else `cargo install --locked --path crates/harness-mcp`. The chat pane's
line says the same, with the path and the tool. Check again re-finds the binaries and resends, as
before. The init check now returns the problem itself, so the four other refusals stay "stopped" and
this one does not. README's cockpit section tells the uninstalled run to build the three programs
together; the cockpit topic names the dialog.

**Not done.** The cockpit does not compare build times to warn before the chat starts: a cockpit
rebuilt with no change to harness-mcp would be a false alarm. The tool check at start is the honest
detector, and it now says what to do.

## 2026-10-19 — A conversation in the chat asks before a move, and a new chat ends it

**Seen.** The person accepted three programs, then chose Open tool: greyed, "the chat holds a
conversation about this tool — start a new chat first". New chat did not help: the cockpit took
"holds a conversation" from the transcript's cells, and the transcript keeps every chat's lines on
the screen by design, so once one message had ever been sent the refusal never lifted. A loop with
no way out, found in the person's first real run.

**Decided.** Two changes. A conversation is this chat's: the process is live, or a message was
sent to it (`spoke`, cleared by New chat); what an earlier chat left on the screen is not one. And
a conversation is not a refusal for the move between the Project view and a tool: Open tool and
Back to the project view ask — "Open tool t-lzg?": a chat follows one screen, so this conversation
ends and a new one starts for the tool; **[ Stay  Esc ] [ Go on, with a new chat  y ]** — and `y`
moves with the chat new. A command running, a kept hand edit or draft, or a waiting hand-off still
grey the move, as they lose work; a conversation loses only words the chat would not see anyway.

**Why asked rather than silent.** The person may be mid-question; ending the chat under them
without a word would be the quiet surprise the cockpit avoids everywhere else. One dialog, one key.

## 2026-10-19 — The Project view, revision 2: one list, one card, one line

**Built** (docs/COCKPIT-WRAPPER-DESIGN.md §9.3, after the person's first real run on liblzg found the
§9.1 view working but unreadable):

- **One list.** The left pane (36 columns, 30 under 120) is the only list: a heading with the counts
  of the states present (`Programs (3) · 1 accepted · 2 need a decision`), one row per program with
  its state word at the right (`needs a decision`, `links`, `accepted`, …), no path line, no
  "Accepted tools" group (an accepted program's row is its tool's row; Enter on it leads with Open
  tool), a not-compiled `main` file as one row, Libraries only when there are any.
- **One card.** The right pane is the Next step, then a card for the selection: its id and state, its
  file and what the map guesses it is, the model's label, each decision with its files numbered
  1, 2, the advised one marked `← the model advises this one`, the model's why, and `Enter: …`. An
  accepted tool's card says where its build configuration is; a failed program shows the map's
  first error and what the state means. The opening sentence, the Configuration line, the repeated
  lists and the glosses are gone; the glosses and the two sentences on mapping moved to the help
  (`?`, "What the states mean").
- **One line.** `Next: <verb phrase> — <key>`, under 80 characters; the rules unchanged.
- **The why.** The map's reply gains an optional `why` (at most 300 characters, one line, newlines
  folded), checked by `project ask`'s validator (and so by harness-mcp's `harness_map_answer`),
  kept in the reply file, named in the prompt's system part and the chat's brief, shown on the card
  and at the end of `project ask`'s advice line. The recorded `project ask` test responses were
  regenerated (the prompt changed, so did their request keys).
- **Picker, focus, chat width.** Accept's picker asks `Keep which file for the functions both
  define?`, the files numbered, the advised one marked, the why above. The focused pane's frame is
  in the section colour, bold, in every theme. The chat's column, with the focus, takes half of what
  the left pane leaves (at least its usual 64, the View keeping 80).

**Decided where §9.3 left it open:**
- A configuration that came with the project (proposed) now recommends Write the build configuration
  instead of Map the project again: its words already said to write it, and the menu's first item
  must be what the line names. The only change to a rule's action.
- The guess's line with the chat on reads `Write the build configuration — Enter, or Ask for a
  proposal in the chat` (§9.3's "it is the first item, or …" passes 80 characters).
- `harness project accept` never reads the reply, so the "advice line on the command line" that
  shows the why is `project ask`'s.
- A program that did not compile or link: the card's Enter line says what Enter does there —
  `Write (Edit) the build configuration, then Map the project again` — rather than §9.3's "Map the
  project again", which would map with the same flags; once the configuration is newer than the
  map, the Next step is Map the project again, as §9.3 says.
- A `main` file that did not compile has no id, so its row stays unselectable; when its path does
  not fit beside "did not compile" the row shows its file name.
- The card holds no links: Enter in the right pane opens the selection's menu, as on its row.
- The help's state glosses avoid "stated" ("the flags its build configuration does not give yet");
  Accept's greyed reason now says "Accept waits for your build configuration".
- The chat's typed question ("Which file should t-x keep for choice d1, and why?") is the chat's
  (CHAT-PANE-DESIGN §3.6) and was left as it is; it is the one place `d1` still shows.
- The chat-width rule applies on every screen, not only the Project view (the layout is shared).

**Fix pass after the newcomer check** (an Opus checker walked the build on liblzg at 200×55,
120×40 and 100×30, the same day). Changed:
- Accept could be decided wrong with two Enters: the picker's highlight now starts on the advised
  file (nothing is picked until Enter), and the Accept dialog says each choice in words before its
  command ("Keeps src/lib/decode.c for the functions both files define (the model advised this
  file)", or which file it advised instead). The dialog names the program and its build
  configuration's path; no `<id>`, no "ledger".
- The help on the Project view opens on its own page (a tool's page said ✓ means "in Rust"): its
  keys, "What the states mean" (each mark and state word, one line each) and what mapping does;
  every key, the mouse and the chat after `↓`.
- The card: how advice comes from where the person is (after the build configuration while it is
  a guess; Ask for advice with the chat on; `harness project ask` with it off); no `Enter:` line
  when the Next step says the same; no in-pane `Last:` line; what the map guesses said with its
  evidence ("looks like a tool (it is not in a test, example or benchmark folder)", "looks like a
  library (nothing in it has a main)", "a fuzzer (it defines LLVMFuzzerTestOneInput, no main)"),
  and only the path once accepted; at most 100 columns wide, the advised mark right after its file.
- The rows start at the pane's edge and cut the id, never the state; the heading keeps its counts
  only when it fits on one line (with liblzg's three programs it is `Programs (3)` alone).
- The selected row is reversed whichever pane has the focus, and bold while the left pane has it.
- The tool just accepted is the Next step only until the selection moves or a tool is opened.
- A menu's "↳ recommended:" line gives the reason ("it needs a decision", "it links", "it is
  accepted", "the configuration is a guess"), carried by the Next step's own rule (a `reason` beside
  its words; the rules themselves unchanged).
- `c for its words` became `c for details`; the tool screen's `Next step:` became `Next:`; a screen
  opened by Open tool or Back to the project view starts with no `Last:` of the other screen's.

Decided: the help page lists each mark once with its meaning rather than a marks block and a
glosses block (both would not fit a 30-row terminal); the unfocused selection is the theme's
`selected` role without bold, the focused one adds bold (the frame's colour already says which
pane has the focus); Step 12.23's quoted card has no `Enter: Map the project` line, because the
card now leaves out what the Next step already says; the tool's "looks like a tool" rests on what
the map really checks (the first folder is not a test, example or benchmark one), not on a
`tools/` folder.


## 2026-10-20 — The guided path: the journey on every screen, the test program in the cockpit, dialogs that stand out, panes that fit

**Built** (docs/COCKPIT-WRAPPER-DESIGN.md §9.4, after the person's first unit: a planned unit's Next
step sent them to Migrate, the migrate was refused because the unit had no test program, the
refusal spoke of `[unit.oracle] kind`, and the missing step was only on the command line):

- **The stage words and the driver state.** The read model's `UnitView` carries `driver: None |
  Validated | Stale`, read from the plan's `[unit.oracle]` (kind, driver, rust_crate) and
  `driver-validation.json`. `planned` and `tried` are gone: a pending unit reads `◇ no test
  program`, `◇ test program ready`, `◐ Rust tried` or `✓? Rust green — accept it`; a done one `✓
  done` (with "(steered)", "(asked in chat)", "(by hand)"). Help, guide, tutorial and the cockpit
  topic follow.
- **The journey line** (`crates/harness-tui/src/journey.rs`): under the View's title on every
  screen, the eight stages with `✓` (good), `○` (the line's one accent) and plain later stages; a
  unit's own last three, the tool's counts of units past each, the Project view's three then "then:
  scan, plan, and each piece"; folded to "Step N of 8: <stage>" under 100 columns or where it does
  not fit.
- **The test program in the cockpit.** `Act::GenDriver`, "Make the test program — ask in chat", is
  wired as Migrate is: harness-mcp's cockpit mode lists `harness_gen_driver {unit}` (so the
  cockpit's tool list changed: harness-mcp must be rebuilt beside it, which the "out of date"
  dialog already says); the dialog "Make <unit>'s test program?" says what the chat writes, what the
  judge does and what is written; the argv is `gen-driver <unit> … --requester=chat`; a hand-off's
  Continue re-runs gen-driver with `--answer=-`; the outcome line says "<unit>'s test program is
  ready — next, its Rust" or which checks failed. `harness gen-driver` gained `--requester`,
  `--answer`, `--answer-key`, `--answer-bytes`; driver attempts can now carry the chat label (their
  id mixes it in, as migrate's; their hand-offs in `driver-traces/chat/`), which the trajectory had
  refused before. Migrate is greyed on a unit with none, the Next step there is "Make the test
  program — Enter, then ask in chat", `harness_unit` and `harness_status` report `driver`, and the
  chat's brief asks for the test program first.
- **The refusal in words.** migrate on a unit with no test program: "<unit> has no test program
  yet: make one first (`harness gen-driver <unit> --tool …`, or Make the test program in the
  cockpit)"; the other shapes say what is missing the same way. The guide's known quirk about "a
  later milestone" is gone.
- **Dialogs that stand out.** Roles `backdrop` (every cell behind a dialog, a menu or the help) and
  `panel` (the box's background); the box's frame and title in the section colour, its command in
  the label colour, the safe button reversed, the armed one in the accent reversed. Style goldens
  gained a dialog per theme, and print backgrounds.
- **Panes that fit.** The Files / Project pane as wide as its longest row, within 30 and a third of
  the screen while the View keeps 80; `files_width` in cockpit.toml; names cut in the middle, the
  project row keeping the tool's name; the chat column without the focus the larger of 64 and a
  third of what is left. Goldens at 100, 120, 200 and 280 columns.

**Decided where §9.4 left it open or could not be followed as written:**
- A generated driver whose validation no longer holds is a fourth word, `◇ test program out of
  date`, not "no test program" (which would be untrue); Make the test program on it passes
  `--promote`, which gen-driver needs to replace a generated driver.
- A driver written by hand (no validation record, no driver attempts) counts as ready, because
  migrate takes it.
- The tool's Next step with several units waiting migrates the first one whose test program is
  ready; when none is, it opens the first unit for its test program (the menu on the tool's row has
  no Make the test program item, so the Next step names Open unit).
- **The panel's contrast forced palette changes.** Words in a dialog are read on the panel, and at
  254 the light theme's label (242), good (28), bad (160), attention (130) and disabled (243) were
  under 4.5:1, as was the dark theme's disabled (245) on 235. They became 241, 22, 124, 94, 240
  and 246; the §9.2 table's values for those roles are superseded. The contrast test covers every
  role drawn on a panel.
- The backdrop is the terminal's "bright black" and mono's dim, which the colour rules forbade
  everywhere; the rules now allow exactly those, on the backdrop's cells. The key bar is not
  backdropped: it names the box's own keys.
- At 100 to 109 columns the 30-column floor wins over the View's 80 (the View has 70); under 100
  the floor is 24. At 100 columns a unit row still drops its state word when even a cut name would
  not leave room for it (the selected row keeps it): the pane cannot be wider there without
  squeezing the View further.
- The counts column already sat in the state column's place on group rows; nothing changed there.
- The chat's own words for an act are kept ("Make the test program for u-x" is typed into the
  chat, as "Migrate u-x" is).

**Also fixed on the way.** The stage words made `files.rs` (built without the tui feature for
harness-mcp) call the tui-only `next` module; harness-mcp's own build broke until the step that
followed moved `acceptable` into `files.rs`.

**Not done here; the person's to run once:** the live chat tests (the brief and the tool list
changed); a real Make the test program through the chat on liblzg.

**Fix pass after the newcomer check** (an Opus checker walked the build on liblzg, the whole
journey, at four sizes and in four themes, the same day). Changed:
- **The chat off is a way, not a wall.** With `--no-chat`, the Next line and the greyed model
  items name the command-line step spelled for the tool (`Make the test program — run harness
  gen-driver u-version --tool t-lzg (the chat is off)`; `harness migrate u-version --no-promote
  --tool t-lzg`, so the Accept stays the person's); the Project card's no-advice line spells
  `harness project ask` with its target.
- **Pieces that call others stay C, said so.** `· stays C (calls u-checksum)`: out of the tool's
  counts and the journey, Make the test program and Migrate greyed "it calls u-checksum, so in this
  version it stays C", and migrate's refusal says that instead of "make one first". The guide's
  Step 7.1 quotes it.
- **A waiting try is a state.** `⚑ waiting for your answer` when a try is in progress; its Next
  names the answer file (a command-line run) or Resume (the cockpit's), never a new try; the tool's
  Next opens it first.
- **The project's Next and the tool's card.** A tool with Rust waiting for Accept (or an answer)
  comes first, then a program that links, then one that needs a decision; an accepted tool's card
  says its progress, read cheaply from its plan and try records (`4 pieces · 1 done · 2 stay C`),
  and the card's `Enter:` line shows whenever the program's own next differs. Its menu leads with
  Open tool, then `Accept again…`.
- **The journey.** Its `○` sits on the stage the Next line's act belongs to (a test walks every
  row of two targets); `Accept program` and `Accept Rust`; no counts before a plan (`Scan ○` or
  `Plan ○` alone); `Map again ○` with Configure kept done after a new build configuration.
- **Words.** The tool's Next is one line (`2 of the 4 can move to Rust now — Migrate u-checksum:
  Enter`); the plan notice and the Refresh dialog name `git diff` only in a git checkout; Scan,
  Refresh the plan and Accept dialogs in plain words, Accept's button `Accept`; `1 not set up
  (whole program)`; `Its Rust: from try a-49ed · the judge says green, up to date`; `green, but
  the C changed since — re-check`; tries' rows `in use`, `of older C`; `Try a-49ed · waiting for
  your answer`; the build configuration dialog's include folders and defines; the legend; a
  verified unit no try is known to have made is plain `✓ done` (the card says "origin not
  recorded"). migrate's refusal drops `invalid plan:` and repeats the person's `--model`. No
  in-pane `Last:` line on the tool's screen; `done` lower case.
- **Narrow panes.** `◈ test program ready` has its own mark; a unit row drops its word's padding
  first, then uses a short word (`no test`, `ready`, `tried`, `waiting`, `accept?`, `done`,
  `stays C`), then cuts the name, never under six letters; the help names `files_width`.
- **Dialogs.** Dark backdrop 243 and panel 237; only the focused button reversed; light label 238
  (the dialog's command line, apart from the 242 backdrop); menus widen to their longest reason
  (the screen less 4) and wrap the rest onto indented lines.
- **Docs.** FIRST-HOUR §3 says the cockpit runs the same steps and that the command line accepts
  green Rust itself; the cockpit topic's states, marks, journey, chat-off way, sample
  `files_width = 40`, the backdrop fix for Solarized Dark; TUTORIAL's legend; drivers.md quotes
  the refusal as it prints; a guide section 12D, "The journey in the cockpit" (Steps 12.29–12.35,
  seen with cockpit.py), and Part 12's checkpoint.

Decided:
- The mark of a piece that stays C is `·` (the header's mark: neither moves); its short word
  `stays C`. The ready mark is `◈`; the waiting mark `⚑` (the attention colour).
- A Re-check names stage 8, `Accept Rust ○` (a verdict made here is what Accept means), not
  Rust: the Rust exists, it is its check that is due.
- The backdrop is not "text" for the contrast test any more (3:1, like a frame): it is not read
  while the box is open, and 243 is 3.7:1 on #1e1e1e. At the 237 panel the dark theme's bad (203)
  and disabled (246) were under 4.5:1 and became 210 and 249.
- The tool's counts leave out pieces that stay C; its total is "the N" of `M of the N can move`
  (blocked ones left out).
- The chat-off Migrate command carries `--no-promote`, so the person's Accept stays in the
  cockpit, matching the guide's 12D.
- At 100 columns the 30-column floor still wins over the View's 80; with the six-letter rule and
  the short words, rows keep a state word there (the 100-column golden shows it).
- `harness migrate`'s stage refusals now leave as the CLI's plain error (`kind: harness`
  under `--json`), not `invalid-plan`; the plan's real structural errors keep `invalid plan:`.

## 2026-10-20 — The chat can read a test program's hand-off; the terminal theme's sections are bright blue

**Seen.** The person's first live Make the test program: the cockpit ran gen-driver as asked in
chat, the run paused on its first request, and the chat's read of that request was refused —
"request … is not the one this attempt waits on" — twice, with the chat then inventing a way out.
The check behind the refusal recomputes the attempt's id from the key to prove the key is the
attempt's first request, and it only knew the migrate derivation; a driver attempt's id (`d-…`) is
derived its own way, so for every test-program hand-off the check failed. The build's tests used a
fake Claude Code and no live driver hand-off, which is how it got through.

**Decided.** `first_request_of` branches on the attempt's kind and uses the driver derivation for
`d-…` records (one place; the answered check goes through it too), with a test for both kinds.
Nothing else in the path was wrong: the cockpit's answer re-runs the hand-off's own argv with
`--answer=-`, which is gen-driver's for a driver attempt.

**Also.** The terminal theme drew sections, pane titles, dialog frames and the menu's separator in
the terminal's plain blue, which is navy on a black terminal (the person: "that blue is hard to
read"). It is the terminal's bright blue now; the designed themes are unchanged.

## 2026-10-20 — Explain anything: the hint line, the explanation card, dialogs in one breath, the chat as a conversation

**Built** (docs/COCKPIT-WRAPPER-DESIGN.md §9.5, after the person asked for "tooltips … on what
something means — like how that new file for checksum was created, why a duplicate is created"):

- **explain.rs**: one function per row kind — the tool's screen (the project, folders, files in
  each state, functions, the units group, a unit in each state, its Rust, its tries, Features, a
  feature, Speed) and the Project view (Map, a program in each state, a tool, the row back) —
  writes both the hint sentence and the card from the same facts. A unit's Rust says where it
  lives (`migration/…/units/<unit>/<crate>/`), which try wrote it, that Accept copied it there
  from the try's own folder, and why the C stays: the judge builds both and compares, the C files
  are never changed, and the Rust is linked in the C's place only in the judge's, the features'
  and Speed's own builds. Tests walk every row of zopfli, the tractor case, a file-list tool and
  the Project view: a sentence under 160 characters, a card of 3 to 8 lines, none of the banned
  names.
- **The hint line**: the first screen's how-to until the first move; then, with nothing running
  and no `Last:`, the selected row's sentence in the longest form that fits; under a run or a
  `Last:` it takes the row below, after any notice; in a menu, a focused greyed item's reason.
- **The card**: `i` in the tree or the View, and **What is this?** (accelerator `i`) last in every
  Enter menu; drawn like a dialog without buttons; Esc or `i` closes. In a dialog `i` opens the
  act's card; closing it goes back to the dialog with a fresh latch (it must arm again). The key
  bar (`i what is this?`, in a dialog `i what it does`) and the help name `i`.
- **Dialogs in one breath**: at most three lines before `Command:` (what happens; `Writes: …`;
  the chat's line or a model call's cost). The full words are the act's card. A test walks every
  `Act`, asked by the person and by the chat, sandboxed or not.
- **Menus stay narrow**: a greyed item shows its label only; the widening and wrapping go.
- **The chat**: consecutive reads fold into one line; an act is `asks: …` plus one running line
  updated in place through its turns until its outcome; the brief asks for one line before acting
  and answers of at most four short lines.

**Decided where §9.5 left it open or could not be followed as written:**
- The `Last:` line keeps row 1 as before; the hint then takes row 2 (the notice row) when it is
  free, so the sentence is never gone for good after the first command. Row 1 shows the hint only
  where it said `Ready.`.
- A hint has shorter forms (the longest that fits the line is shown); a narrow line no longer cuts
  a sentence in its middle.
- The card's last line is `Next: Enter, then <the menu's recommended item>` for the selected row,
  else the Next step's own words.
- "A check row under a unit": the tree has no check rows (checks are in the View and the `v`
  overlay), so there is no card for one.
- Running without the sandbox is always said in the dialog itself, taking the third line; it is
  never only on the card.
- Project Accept's decisions in words are joined into one line, so its dialog stays three lines;
  "It takes:" moved to its card. Map and Ask keep their three lines (what, takes, writes).
- The act's card is the dialog's lines first, then every line of the full words they leave out.
- The features lines of Re-check and of the model acts (§8.4 of the features design) are now on
  the card, not the dialog.
- In a menu `i` is What is this?'s accelerator; the key bar keeps `c details` before `i` so a
  running command's details are never the entry dropped.
- The help's first page grew to seven keys (`i` added); its test now allows 13 lines.
- The chat act's continuation line reads `running — continued with the chat's answer to turn N, as
  you agreed` (the old separate "continued, as you agreed" line), so the live chat test can still
  see the continuation; that test now waits for the new words.
- The project dialogs say "decision", not "held choice".

**Two more, from the person's screenshots the same day:**
- **A pause is not a failure in the details either.** A run that paused for an answer ended its
  details with `error (awaiting): …` in red and `failed (exit 1): awaiting response: …` while the
  status line said `Paused: the chat answers turn 1`. The `awaiting` error event is now a plain
  line (`awaiting: …`), and the details end in one line in the notice colour: `paused: waiting
  for the chat's answer to turn 1 (the reply goes to <response file>)` for a chat's run, `paused:
  waiting for your answer: <file> — write the reply there, then …` for the person's own (the
  how-to kept). The command's own lines above it are unchanged.
- **A unit's crate row only once its Rust exists.** `crate  no Rust yet` under every unit, a
  piece that stays C included, read as a promise never kept. The row (and its selection) exists
  only when the unit's crate folder does.

**And two more, from the person's screenshots of a tool whose movable pieces are all done:**
- **The Project view with every program a tool** said `nothing here — every program is a tool;
  open one`, its rows only `accepted`. The Next now names the tool with the most to do — not
  scanned yet, then pieces to move, then features not written — as `Open tool t-lzg — Enter on
  its row (not scanned yet)`; only when every tool is that far: `Every program is as far as this
  version goes — write features and workloads for what matters` (over the 80 characters of §9.3:
  the person's words, kept whole). Each accepted tool's row says its progress where the state word
  is (`not scanned yet`, `2/4 in Rust`, `done`), read from its plan as its card already did; the
  features file's presence is read the same cheap way.
- **The tool's Next with every movable piece done** was two lines of prose. It is one line in the
  `verb — key` form: `Write your features — Enter on the Features row`, then `Name a workload for
  Speed — Enter on the Speed row`, then `Done as far as this version goes — 2 pieces stay C`
  (`— every piece is in Rust` when none stays C). Why the others stay C moved to the Units row's
  hint and card ("… 7 call other pieces, so in this version they stay C").

**Not done here; the person's to run once:** the live chat tests (the brief and the chat's lines
changed).
## 2026-10-20 — A model proposes the features and the workloads

**Seen.** At the end of t-benchmark's journey with no features yet, the person asked the chat for
an example features file; it could only decline (it writes no files, and its brief held neither
file's syntax). The person: a model should be able to write the feature and workload test, and
for someone who does not know what one is, that is how they learn.

**Decided** (COCKPIT-WRAPPER-DESIGN §9.6, built as written except where said). The model
proposes, the person writes, as with the build configuration's proposal:
- harness-mcp gains `harness_features_propose {model, text}` and `harness_workloads_propose
  {model, text}`, cockpit mode only (crates/harness-mcp/src/propose.rs). Each checks the text
  with the person's file's own loader (what `features save` / `perf save` run) and refuses it
  with the loader's words; refuses a link on the way, text over the file's 64 KiB cap (header
  included), the Project view (no tool open) and a ledger made elsewhere; then writes only
  `features.proposed.toml` / `workloads.proposed.toml` beside the person's file, atomically,
  under a header naming it as the chat's proposal, the model and the date.
- **The kept-draft refusal is the cockpit's, not the tool's.** The cockpit holds a kept draft in
  its own memory (a private temp folder it names on quit), which harness-mcp, another process,
  cannot see. So the cockpit's permission check refuses a proposal while a draft of that file is
  kept ("a … draft of the person's is kept — they save or discard it first"), the app telling the
  chat before each pump; it also passes a proposal only under the chat's own model, as the map
  answer.
- The Features row gains **Propose features — ask in chat**, the Speed row **Propose a workload —
  ask in chat**, under the model separator: the question typed into the chat as the Project
  view's items do; greyed while the chat cannot be used, while its input holds a draft, while a
  draft of the person's is kept, or before a scan. With no file and the chat usable, the row's
  Next step recommends it before Write; with a proposal waiting and no file, the Next step is
  "Read the chat's proposal — Enter, then Write your features file".
- **Write your features (workloads) file** with no file opens the proposal as the draft (the
  dialog: "The chat's proposal, 4 scenarios in 3 features, opens in nano: read it, change what
  you like, save"); with a file, **Edit from the chat's proposal…** opens it against the file's
  digest. The proposal is read with the starter's safety (regular file, cap, UTF-8). One change
  to §7.2's flow: a proposal left as it is in the editor is offered for saving, not dropped as
  "No change" (the person read it and kept it). After a successful save the proposal file is
  removed, only while it is still the text the draft started from.
- The brief gains a section at its end: what a feature and a workload are, how to read the
  program first, both files' syntax as rules with an example each, a one-line why above each
  scenario, and one sentence per scenario in the reply.

**Not built: `harness_program`.** The design allowed a read of the tool's main file only if the
existing reads did not serve it. They do: `harness_unit` on the unit whose symbols hold `main`,
with `symbol = main`, returns `main`'s C (up to 400 lines and 12 KiB), and its pairs name real
files in the project a workload's input can be. What it does not show is a static helper in the
same file that is not a plan symbol; a live run will say whether that matters.

**Open.** Rebuild harness-mcp beside the cockpit (its tool list changed: the out-of-date dialog
says so otherwise). The brief changed: the live chat tests once, and a live proposal on
t-benchmark or liblzg to see the chat's scenarios and sentences.

## 2026-10-20 — A readable default: the theme chosen from the terminal's background, title bands, fewer blue things

**Context.** The person, on a green-on-black terminal profile: "the blue is hard to read … default
to a different theme out of the box, easier to read, with contrasting text, and makes the logical
separation of each area". The terminal theme hands the colours to the terminal's sixteen, and ANSI
blue is the one with poor contrast on black on most profiles. The designed dark and light palettes
were contrast-checked for exactly this, but the cockpit did not know which the page needed. Built
from docs/COCKPIT-WRAPPER-DESIGN.md §9.7.

**Decided and built.**
- With no `--theme`, `RUHARNESS_THEME`, cockpit.toml theme or `NO_COLOR`, the cockpit asks the
  terminal for its background (`ESC ] 11 ; ? BEL`) before the first frame and reads the answer for
  150 ms: relative luminance under 0.5 is `dark`, else `light`. No answer: `COLORFGBG`'s
  background, else `terminal` as before. Help's first page names the theme and why.
- How the tty is read with a timeout, with no crate added and the crate's `forbid(unsafe_code)`
  kept: `/dev/tty` is opened a second time with the non-blocking flag (`OpenOptionsExt::
  custom_flags`, the flag's value per platform since `libc` is not a direct dependency), raw mode
  is on for the exchange, and a short loop reads until the reply ends or the time is up, sleeping
  2 ms between empty reads. The flag belongs to that one opening, so the descriptor crossterm reads
  keys from stays blocking; no reader thread is left behind (a blocked thread would steal the first
  key); a reply begun in time is read to its end (100 ms more at most) and dropped, and whatever
  else is waiting is read away, so none of it becomes keys. Rejected: a thread doing a blocking
  read (it outlives the timeout and eats a key), crossterm's event reader (it would parse the
  reply as keys), and adding `libc` or `nix` for `poll`.
- In the dark and light themes each pane's top border row is a title band (the panel colour, the
  title bold in the section colour; the focused pane's band the section colour with the title
  reversed); the tab strip and the chat's buttons sit on it as chips on the panel colour; one
  blank column, taken from the View, separates the panes. Terminal and mono keep their frames.
- The section colour now appears only on pane titles, the tree's group headings, the View's
  `Checks`, the help's headings and the menu's model line; the colour-rules test holds that list
  and fails on any other use. The View's other headings are bold; the folded journey line is
  plain with the stage name bold; `Features (none yet)` and `Speed — not set up` are rows.
- Also in this pass, from the person's screenshot ("I am not seeing any draft files? Just
  suggestions, not actual code?"): the Features view, and the Speed view for workloads, shows the
  chat's proposal under its Next line — its counts and file, one line per scenario with the
  chat's one-line why from the file (else its arguments), and what Enter opens — read with the
  opening's safety (a regular file, the cap, UTF-8); one that does not pass the rules says so with
  the loader's words and "ask the chat to propose again". The row's hint line says "The chat
  proposed 3 features; Write your features file opens them as your draft." The proposal is a file
  in the person's project: `git status` there lists it as untracked, which the cockpit topic now
  says.

**Different from the design.** The help's headings (`Keys`, `States`, …) and the menu's
`── Uses a model ──` keep the section colour: the design leaves the dialog and the menu unchanged
and the help is one of those boxes. The project's own row in the tree is bold (it carries a state
mark), not in the section colour.

**Open.** A terminal that answers later than 150 ms (over a slow ssh link) and had sent nothing
by then would have its reply read as keys; the design's 150 ms stands until a live case says
otherwise. The person sees the new default on their own terminal: if dark is still not readable
there, `--theme terminal` gives back the earlier look.
## 2026-10-21 — A project file as a scenario's input; the chat's fix

Built from docs/FEATURES-DESIGN.md §14, after the person's first features proposed by the chat:
on t-unlzg every decode scenario could only feed text or random bytes (no sample is LZG data), and
on t-benchmark four of eight scenarios printed timings and could never be checks.

- **A file from the project as the input.** `input` accepts, besides `sample:text|rand|empty`, a
  relative path in the project, under the workloads file's rule as written (relative, no control
  character, no part starting with `.` or `-`, not under `migration/`) plus a plain basename
  (`^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$`, refused at the loader with "name the file so its name is
  plain"). A value starting with `sample:` is a sample or refused, as before. Where the path leads
  is checked when it is read — the workloads' own confined read (`read_input_capped`, the cap a
  parameter now: 8 MiB here, 64 MiB for a workload), canonically inside the project, outside the
  ledger and any `.git`, a regular file, never through a link.
- **Read once.** The snapshot reads each file once (`Features::read_inputs`, called by
  `FeatureSnapshot::load`): the digest and every run of `verify` and `features map` take those
  bytes. The digest covers the input's basename and bytes, not its path (as a workload's); a file
  that cannot be used is hashed as absent, never as empty bytes. Samples hash as before (the
  pinned digests did not move).
- **The run.** The bytes are written into the run's own `run/` folder under the basename, with the
  samples' fixed modification time; `{input}` is the basename. Done differently from §14.1's
  words: the design says the copy sits in the build folder beside `sample_text.txt` and the sandbox
  profile names it. The scenario runs as built never did that — a scenario's sample is written
  from memory straight into the run's temp folder, which the profile already lets it read, and
  `sample_text.txt` in the build folder belongs to the whole-program check. The file input
  follows the scenarios' way: no build-folder copy, nothing new in the profile, and the project
  itself stays out of a sandboxed run's reach.
- **A file the run cannot use is the scenario's problem.** A new skip reason, `input-unusable`
  ("its input file cannot be used"), marked as the `c-side-*` reasons are (the scenario cannot be
  a check as written); every other scenario still runs. The map records such a scenario as
  `end = "not run"`, `noted = "unavailable"`, `reason = "input-unusable: <token>"` — no new field,
  so the cockpit's existing rule (an end that is not `exit N` cannot run) marks it `⚑`; the reader
  accepts that record only exactly as written. The cockpit also marks it from today's read, before
  any map, with the sentence: "its input tests/small.lzg is not here — put the file back or change
  the scenario" (and the link, outside, folder, 8 MiB, migration/ and permission sentences).
  `harness features map` prints the same sentence on that scenario's line ("mapped png/zoidberg
  (1 of 2) — not run, 0 functions — its input go/zopflipng/testdata/gone.png is not here — …"),
  seen on a scratch copy of zopfli, where the same scenario on zopfli's own test PNG ran (99
  functions).
- **The brief.** The proposing section gains the stability rule (never a scenario whose output
  carries timings, dates, random values, process ids or paths unless an option silences them; a
  benchmark gets its usage and wrong-input scenarios and a pointer to a workload), the real-input
  rule (name a small file the unit's pairs show, or write the name it would need and tell the
  person to put it there), and how to answer a fix: read the file first, change only what the
  question names, propose the whole file.
- **The chat's fix.** On a feature whose state is "a scenario cannot run" (any §6.1 reason but
  `not-in-program`), **Fix the features file — ask in chat** under the model separator, greyed as
  Propose is, recommended by the Next step when the chat can be used, before Edit the features
  file. It types one line per scenario: "Scenario decode/small cannot be a check: its input file
  cannot be used. Change or remove it, and propose the corrected features file". For
  `input-unusable` the question says "its input file cannot be used", never the path: the path is
  the target's text and the question reaches a model; the chat reads the file itself. **How the
  cockpit knows a proposal is a fix:** a proposal that exists while the person's own file exists,
  on a row where something still cannot run. The Next step then reads "Read the chat's fix — Enter,
  then Edit from the chat's proposal", and the feature's menu lists **Edit from the chat's
  proposal…** too. On the Speed row, **Fix the workloads file — ask in chat** for a workload whose
  input cannot be used today, or whose C-alone row perf marked `input-unusable` or a C failure.
- **Read tools for both files.** `harness_features_file` (as designed) and, beyond §14,
  `harness_workloads_file`: without it the workloads fix would ask the chat to correct a file it
  cannot see, and its proposal would drop the person's other workloads. Both are cockpit-mode
  only, read-only, the file's text unparsed (a file that does not validate is what a fix is for),
  read as a regular file under its own 64 KiB cap; the cockpit's permission check passes them as
  reads. COCKPIT_TOOLS and the recorded chat fixtures list them.

**Open.** Rebuild harness-mcp beside the cockpit (its tool list changed). The brief changed: the
live chat tests once, and a live fix on t-benchmark (the timing scenarios) and t-unlzg (a real
LZG file in the project).

## 2026-10-21 — Beyond the leaves: the leaf cap was an assumption, not a rule

**The spike.** An Opus agent took liblzg through the harness by hand and tried to move u-encode,
which calls u-checksum. The walls, in order: the migrate gate ("calls u-checksum, so in this
version it stays C" — one condition on the plan's `depends_on`, gone once a test program exists);
the test program's build linking only the unit's own C (an undefined `_LZG_CalcChecksum`); the
source rule check refusing any `extern` block; the differential link failing the same way on both
sides and surfacing as a harness error with no verdict; the boundary driver likewise. None of the
judge's checks objected to a Rust that calls C: symbol-set reads defined symbols only, and
capabilities has no class for project functions. With the callee's code added to each link (spike
edits, reverted), u-encode went green on every check, both with checksum.c and with u-checksum's
Rust on the Rust side; two Rust staticlibs linked into the C program in either order (both
`panic = "abort"`, as the template makes them), the program matched the C on 24 runs, and `perf
run` built "the program as it stands — u-checksum, u-encode" and found nothing different. One
combined crate over both unit crates worked too (the unit crates must stay `rlib` beside
`staticlib`, and each dependency must be named in code), 381 KB with LTO against 1.42 MB. Side
finding: symbol-set rejects LLVM's promoted constants (`anon.….llvm.…`), which any large piece can
produce. A changed callee left the caller's verdict "fresh": verdicts hash only the unit's own
files.

**Decided.** docs/BEYOND-LEAVES-DESIGN.md: a piece moves when the plan knows every piece it
calls; the callees are linked as the program stands (their Rust once accepted, else their C) by one
function every build uses; a failed link is a red check; the `extern` block is allowed for the
dependencies' symbols only, and the prompt names them; capabilities gains an import rule; the
verdict and the driver record hash the callees, so accepting a callee's Rust makes its callers out
of date; the mixed program links every accepted piece's Rust; the piece holding `main` stays C
until the end-state design. Two passes, the judge then the cockpit, then a live walk.

**Why not the combined crate now.** Two staticlibs link and run; the combined crate is an
optimisation and the shape of the end state, not a requirement. It waits with `main`.

## 2026-10-21 — Beyond the leaves, pass A: the judge

**Built** (docs/BEYOND-LEAVES-DESIGN.md §1–§4, SCHEMAS "Beyond the leaves"). `harness_core::deps`
says which pieces a unit calls (its `depends_on`, transitively, in execution order) and how each
is linked; `harness_oracle::deps` builds them. Driver validation, both sides of the differential,
the sanitizer build and every boundary link take them; the whole program (whole-program check and
features) links every accepted piece's staticlib. A failed link is `differential-driver` red ("the
C side does not link: …") or `rust-build` red. The verdict and the driver record carry
`dependencies`; `state status` reads a mismatch as `STALE: dependencies`, the cockpit's read
model as "out of date (a piece it calls changed)". migrate refuses only the piece holding `main`
("holds main — stays C in this version"); a unit with dependencies gets the prompt section
"[FUNCTIONS OF OTHER PIECES YOU MAY CALL]" and may declare its callees in an `extern "C"` block;
capabilities refuses an import of a program function outside its dependencies; symbol-set ignores
hidden `anon.….llvm.…` constants. Live: on a copy of the spike's liblzg, with no spike edits,
`verify u-encode` went green against u-checksum's Rust (recorded `rust`), and u-version moved as
FIRST-HOUR says, its whole program linking three staticlibs.

**Decided where the design left room.** (1) A Rust callee's digest is its crate's source digest,
not the staticlib's bytes: verdicts must be the same on every machine and `state status` never
builds. (2) Driver validation links the callees' *original C*, not the program as it stands: its
contract is "the driver against the original C", it runs no cargo, and a callee's accepted Rust
then leaves the caller's test program valid (otherwise every Accept would force the callers' test
programs to be made again by a model). Its record still lists the callees, so a callee's C edit
makes it stale. (3) "Accepted" is the plan status verified or merged with the crate present — the
same rule for the callees and for the whole program; a crate that does not build is linked as its
C and recorded `c` (`state status` then reads that verdict as stale until the crate builds). (4)
The piece holding `main` is the unit whose plan symbols name `main`. (5) The prompt lists the
callee functions the unit's C calls (resolved call refs), with the facts' signatures; the extern
allow-list is every symbol of every dependency. (6) Two staticlibs are grouped on Linux in every
link, not only perf's (unchecked: no Linux machine). (7) A promoted constant is ignored when `nm -m`
shows it hidden on macOS; on ELF the shape alone decides. (8) The two refused links end the run: a
program that does not link has nothing left to compare.

**Not done here (pass B).** The cockpit's stays-C words, its order and cards, the guide's Part 7
and the TUTORIAL; the combined crate and the `main` holder stay the end-state design.

## 2026-10-21 — Beyond the leaves, proven on a fresh copy; four gaps for pass B

**The walk** (an Opus agent, command line only, a fresh liblzg copy, the spike's hand answers): map,
configure, accept t-lzg, scan, plan, then u-checksum, u-encode and u-version in the plan's order,
each a test program and a Rust that went green on the first turn; u-lzg refused with "holds main —
stays C in this version"; `perf run` built "the program as it stands — u-checksum, u-encode,
u-version" and found it behaving the same as the C on a 19 MB input (about 32 % more
instructions, the same memory); two feature scenarios ran green on the program with three Rust
pieces. u-encode's request held the new "[FUNCTIONS OF OTHER PIECES YOU MAY CALL]" section with
`_LZG_CalcChecksum`'s prototype; its verdict recorded `dependencies: [u-checksum, rust, …]`; its
test-program record named u-checksum as `c` (validation links the original C by decision).
Changing u-checksum's accepted Rust made u-encode `STALE: dependencies`; re-checking it went green
against the changed Rust. Judge runs: 2–9 s; a test program's validation about 30 s.

**Four gaps, for pass B.** (1) A caller can be re-checked green against a callee whose own verdict
is stale or red; nothing says so — the caller's status and card should say "a piece it calls is
out of date itself". (2) The features' `program` digest covers the C files only: a change in an
accepted piece's Rust leaves another piece's `features=current` although the features ran on the
program with that Rust — the digest should fold in the linked pieces' Rust. (3) `state status`
says nothing for the piece holding `main` (only `migrate` does) and never says how much of the
program is Rust — one line: "the program as it stands: 3 of 4 pieces in Rust (u-lzg holds main)".
(4) The command line's word for a dependency change is `STALE: dependencies << CONTRADICTION …`;
the cockpit's "out of date (a piece it calls changed)" should be the command line's too.

**Not a gap.** Changing checksum.c once u-checksum's Rust is accepted does not make u-encode out
of date: the program runs the Rust, not that C. By design ("as the program stands"); the docs say
it in those words.
## 2026-10-21 — The cockpit after the whole-journey check: eighteen snags

A newcomer check walked the cockpit through the whole journey on liblzg and listed eighteen
snags: two that block a newcomer, twelve that slow one down, four cosmetic. All fixed in
crates/harness-tui (and one plural in harness-cli's `features map` line), in four commits, then
walked once on a liblzg copy (map, configure, accept, open, scan and plan in the cockpit;
u-version's test program and Rust on the command line with `--no-promote`), at 120x40 and
100x30, which found five more small things (fixed in a fifth commit).

**What blocked.**
- **The plan's summary held the hint's row.** `plan changed N units — …` stayed on the notice
  row until the next command, hiding every hint sentence and greyed reason through the stages
  done on the command line. It now yields at the first key or mouse move (as `Last:` lets the
  hint have row two), so `g`, `c` and `Esc` clear it too, and a move back to the Project view
  drops it.
- **"Which features run it: not known" right after a map.** A scenario whose input is missing
  made the map incomplete, so no piece said anything. The feature model now knows when only
  scenarios that cannot run keep a current map from being complete; a piece then says what the
  others ran and ends "fix the scenario that cannot run (Features)". It still never claims that
  no feature runs it (that scenario might).

**What slowed.**
- A feature's Next names the scenario's own reason (its input file, from today's read or the
  map's record), not "differs between runs".
- **One count about moving.** The pieces that can move are the denominator in every sentence:
  the tool row's count (`✓1/2`), the View's title, the Next step, the hints, the journey
  ("1 of the 2 that can move is in Rust"; "all 2 …"; "none of the 2 … yet"). The Project card
  keeps its full breakdown ("4 pieces · 1 done · 2 stay C"). A verified piece with no recorded
  origin counts as done once, never again as "1 more verified". A plan run counts only its
  change lines (its "next, …" line made a plan of 4 say 5).
- A piece with a green try waiting says "Its Rust: not accepted yet — try a-… is green".
- A waiting try's row, word and card say the piece's waiting sentence (its answer file, the
  command to run again), never "It has not finished" or "in 0 turns".
- **A test program waiting for its answer is a waiting piece**: `⚑ waiting for your answer`,
  the `driver-traces/` answer file, `gen-driver` to run again, at the test program's stage.
- The tool's journey stays on its earliest unfinished stage; the tool's Next for a features
  re-check reads "open u-… (under Units), then Re-check" (now "under Pieces").
- **Open tool keeps the session's settings.** It carried the palette and the layout; it now
  carries the theme's why (the help's line was wrong on the tool's screen) and `files_width`
  (60 on the Project view was 53 on the tool's). Audited `App::new_from`'s other fields: also
  carried now the chat's column, the first move made (the first screen's how-to), and the
  editor leftovers and old drafts named on quit. Not carried, on purpose: kept hand edits,
  drafts and hand-offs (the move is refused while any is kept), Modify's notes (per try of the
  tool left), the mouse and layout (already carried).
- **The Project view's order** (decided): work waiting in a tool, then a tool with a piece ready
  to start (not scanned yet, or pieces to move), then a program that links, then one that needs
  a decision, then a tool whose features are not written. COCKPIT-WRAPPER-DESIGN §9.3 and
  SCHEMAS say so.
- **Dialogs in one breath.** Write the build configuration: three lines and the editor's own
  command (`nano <draft>`, not the `sh -c` wrapper that runs it), the rest its `i` card. The
  adoption question, at the start and in the cockpit, is three plain lines (no "ledger", no
  "verdict"); its card holds what adopting does in full and the folder's claim; at the start,
  which is a question on the terminal before the screen, `i` and Enter prints that card. The
  first scan and the first plan say no "again"; the first plan's item and dialog are "Make the
  plan" (afterwards "Refresh the plan"), its Next "Make the plan — Enter on the tool row",
  whether a plan was made read from the plan file.
- **One Next line.** The `i` card's last line is the pane's Next line, computed once
  (`App::pane_next`). A feature needing a re-check says it once, in its Next ("open u-… below,
  then Re-check"); its state heading stays (decided: every View shows its state on line one).
- **Greyed reasons are never cut**: what row one cannot hold goes on in row two. While the
  chat cannot be used no reason or card names a chat item (Migrate's reason names `harness
  gen-driver`, Accept's drops "(or Ask for a proposal — ask in chat)", the card's advice line
  names `harness project ask`); the chat pane's unavailable line ends "— choose Check the
  chat's connection".
- **Piece and try** (decided, item 14): every sentence, heading, menu item and card the cockpit
  shows says piece and try (`Pieces (4)`, `Open piece`, `Tries: 1`, `try a-49ed of u-version`,
  `Compare with the accepted try`); the help's States section says once "a piece is a unit in
  the commands and files; a try is an attempt". Unchanged: ids, commands and their
  placeholders (`<unit>`), file names and paths, the records' keys, the harness's own refusals
  quoted as they are (perf's "a plan of at most 999 units", the adoption claim "(N units, M
  verified)"), and the chat's brief (the chat's words are the model's; changing the brief
  means the person's live chat tests again — left for them to decide).

**Cosmetic.** No `· id` line on a feature's View; no "verdict" in the Map dialog, the Accept
card, the features save words or the outside-the-program line; "every check passed"; "test
program shape"; the Rust row says "Rust"; a command's own records come after its plain lines in
the details. Grammar: "what the program's own files link", a folder of one file, "(1 needs a
look)", "not scanned yet" before any scan, "(make the plan first)" after the scan, "the Rust a
model or you wrote", a feature not yet mapped never "reaches 0 pieces". Cuts: the panes' key
bar gives up re-read, details, back and pane (in that order) before `i what is this?`; a
feature row keeps its state word at every width, a short word first ("can't run", "holds",
"all C"), its name cut before it. Menus: Fold only on rows with rows under them; a piece has ▸
only when its Rust or its tries are there (→ on one with nothing under it goes to its code);
Map the project's card (and Ask's and the saves') says what the dialog does not; the program's
Accept button says Accept.

**Docs.** The cockpit topic (piece and try, the hint line after a plan, the theme and width on
every screen, the first help page's seven keys, Make the plan), the guide's Steps 12.25–12.30
and 12.33 and Part 9's help page, the features topic (a mapped project's
`migration/tools/<id>/features/features.toml`), TUTORIAL (the old migrate refusal's row, the
three-lines sentence, the menu items: Make the test program, Propose features / a workload, Fix
the features file), §9.3's order, SCHEMAS's order. The guide's gate is green.

**Tests.** harness-tui and harness-mcp: 589 before, 598 after (nine new: the plan's summary
yielding, a map incomplete only by an unrunnable scenario, a test program waiting, a try
waiting, the tool's journey, the scenario's own reason, a greyed reason never cut, the key bar
and Fold, a feature row's word); the open-tool round trip now checks the theme's why and the
pane width. Goldens regenerated and read at each commit.

**Open.** The other builder's judge work (harness-core, harness-oracle, harness-llm) may add a
stale cause in files.rs and model.rs; the changes there are additive (a `driver_waiting`
function and one more condition). Whether the chat should say piece and try is the person's
call (the brief and the live chat tests).

## 2026-10-21 — Beyond the leaves, pass B: the cockpit, the command line and the docs

**Built** (docs/BEYOND-LEAVES-DESIGN.md §5–§6, and the four gaps the live proof found).
- **The cockpit.** `stays C` is now only the piece holding `main`: its row says `· holds main`
  (short form `stays C`), its View and card "It holds main — stays C in this version: its test
  program would have to replace main", its two model items greyed with "it holds main — stays C
  in this version". Every other piece has the journey's stage words, counts among the pieces
  that can move ("1 of the 4 that can move"; the tool's card "4 pieces · 1 done · 1 holds main"),
  and its Make the test program and Migrate items are no longer greyed. The tool's Next names the
  first piece in the plan's execution order that can move (on liblzg's folder target, after
  `u-checksum` that is `u-decode`). A caller's card: "It calls u-checksum: its test program and
  its Rust are checked with u-checksum as the program stands — its Rust once accepted, else its
  C". A verdict out of date only for its callees names which ("a piece it calls changed:
  u-checksum"), from a new report field `changed_callees`.
- **Gap 1.** A callee linked as its accepted Rust whose own verdict is not fresh and green is
  named on the caller's state line, hint and card: "a piece it calls is out of date itself
  (u-checksum)", with "Re-check u-checksum: …" on the card. Not repeated when the caller's own
  cause already names that callee.
- **Gap 2.** A verdict's features `program` digest folds in every OTHER accepted piece's crate
  digest, in execution order, computed once the crates are built (so a fresh Cargo.lock is in
  it, as `state status` reads it); with none, it is the C digest unchanged, so old verdicts keep
  their bytes. Coverage and the cockpit's feature model compare it per piece. The features map
  and perf keep the C digest.
- **Gap 3.** `state status` names the main holder after its status (`[pending] holds main —
  stays C in this version`) and ends with "the program as it stands: 3 of 4 pieces in Rust
  (u-lzg holds main)" (pieces not blocked; in Rust = accepted, crate present). The report gains
  `holds_main`.
- **Gap 4.** The line says `verdict=green (out of date: a piece it calls changed)` and carries no
  `<< CONTRADICTION` when that is the only reason; among others, `(STALE: rust-crate, a piece it
  calls changed)`. Same code path as the general marker, so only that case changed; the report's
  `contradiction` field is untouched (the cockpit already ordered the specific cause first).
- **Docs.** The guide's Part 7, "A piece that calls another piece", rewritten from the live
  proof; TUTORIAL "The order pieces move in"; the judge, drivers and cockpit topics; FIRST-HOUR
  §3's last line; SCHEMAS (the status words, the two report fields, the program line, the
  program digest).

**Decided.**
1. **Part 7 runs on a side branch** (`practice-lzg-encode`) and ends by switching back. Moving
   `u-encode` on the main practice branch would change the quoted screens of Parts 8 to 11 (the
   features' counts, Part 9's tour, Part 10's status, Part 11's perf rows). The side branch keeps
   them true and still lets the reader see the program grow to 3 of 5 pieces in Rust. Part 7
   stays on `targets/lzg` (five pieces), as before; it translates on the command line (Plan B's
   steps) so the reader can read the new prompt section.
2. **Accepting a new piece also puts the other pieces' features behind**, not only a changed
   accepted Rust: the program the features ran on no longer is the program. It follows from
   "the program as it stands"; on liblzg, verifying the pieces once all are accepted leaves every
   `features=current` (the walk copy shows it).
3. **The piece holding main's short word is `stays C`**: "holds main" beside six letters of a
   name does not fit a narrow pane, and the row would lose its word.
4. **The CLI program line is human output only**; no new `--json` event (the report's two new
   fields are in the `unit` event).

**Found while running the guide's screens and fixed:** the View's judge line said
"(dependencies)"; a caller named the same callee twice (changed, and out of date itself); the
hint's shortest form dropped which callee changed; the tool's card said "1 stay C".

**Seen** (cockpit.py, 120x40, `--theme dark`, on a copy of the live proof's project, adopted and
re-checked): the tool's screen `all 3 that can move are in Rust`, `✓3/3`, `· u-lzg holds main`,
`Next: Done as far as this version goes — 1 piece stays C`; u-encode's card with its "It calls
u-checksum …" line; `state status` ending "the program as it stands: 3 of 4 pieces in Rust (u-lzg
holds main)". On the guide's folder target: u-encode out of date after u-checksum's Rust changed
(`needs attention: its verdict is out of date (a piece it calls changed: u-checksum)`), and after
its re-check `✓ u-encode done · a piece it calls is out of date itself (u-checksum)`.

**Tests.** 1 812 before (one failing on the scratch copy only: perf's show test, from where it ran),
1 820 after, all green: eight new (the main holder and the callers' states, a callee out of date
itself, the caller's card and hint, the execution order of the Next, the status words, the
program line, the program digest's fold, the two-piece fixture through the judge with a feature).
Goldens regenerated and read. The guide's gate: ALL GATES PASS 0.

**Open.** The end-state design: the piece holding `main`, and one combined crate per program.

## 2026-10-27 — The lz4 run's first wall: a planted bug nothing could notice

**Seen.** The person's scale run on lz4 (docs/SCALE-RUN-LZ4.md), the first piece, `u-lorem`: the
chat's test program killed 17 of 20 planted bugs, but the only two planted in `LOREM_genBuffer`
changed a constant `1` into `2`, and that function passes those constants on as yes-or-no flags
— any nonzero value means yes. No test program could notice them; the per-function rule (a
function with two or more counted mutants and no kill fails the check) blamed the test program;
the chat stopped after two repairs, rightly, and said the harness needed a change. Three turns,
seven minutes, $3.37 of plan usage for a failure that was the judge's.

**Decided.** The scanner's `literal` operator (`n` → `n+1`) gains a sibling, `literal-zero`
(`n` → `0` for every nonzero integer literal, prefix and suffix kept), so a flag passed as `1`
has a mutant that flips it. The per-function rule stands: it is right once the mutants are fair.
Site counts rise (the judge's fixture: 22 → 27 sites, 24 sampled as before); the guide's quoted
mutation line will show other numbers (its text says numbers may differ; `PASS` is what matters).

**Also seen on the same run.** `timefn.c` defines `TIME_getTime` five times under `#if` blocks,
one per platform; the scanner, which does not preprocess, lists five functions and the try view
pairs each with the same Rust. The judge is not fooled (it reads the compiled object). Fixed the
same day: several definitions of one name in one file can only sit in exclusive `#if` branches
(C forbids two in one translation unit), so the scan keeps one symbol — the first definition's
record — with the calls of every branch; a static of the same name in another file stays its
own symbol. The facts of a project with such a file change (fewer symbols); the plan's function
counts and the try view follow.

## 2026-10-30 — The lz4 run's second day: a sign-in the chat could not see, and a retry the cockpit must pass

**Seen, sign-in.** After the two fixes of 2026-10-27 landed, the chat failed every turn in half
a second: "OAuth session expired and could not be refreshed". The person had signed in to
Claude Code in a terminal several times, successfully. The keychain entry the chat's Claude
Code reads was empty (its refresh token expired the day before; its tokens blanked by the
failed refreshes) and `claude auth status` said not signed in. The person's sign-ins happened
in the terminal inside the Claude desktop app, where Claude Code borrows the app's own sign-in
and never writes the keychain; the cockpit strips that plumbing from the chat on purpose, so
the chat's Claude Code saw only the keychain. The dialog's steps were right in substance and
wrong in one word: "a new Terminal window".

**Decided.** The walk-through says a plain Terminal window, not the one inside the Claude app;
`claude auth login`, then `claude auth status` to confirm `loggedIn: true` before Check again.
The cockpit keeps stripping the app's plumbing (docs/CHAT-PANE-DESIGN.md §1.1): a chat that
silently rode the desktop app's sign-in would stop working the moment the cockpit runs
anywhere else.

**Seen, the retry.** With the sign-in back, Make the test program on `u-lorem` was refused by
the harness: the old try (three turns, blocked on the mutation check) is evidence, the run
re-verifies it first, and under the new `literal-zero` mutant its recorded replies now judge
green at turn 1 — "does not reproduce from its traces — pass --retry". The chat tried the
retry and was refused too (the chat's retry is for steered Rust tries only). Nothing in the
cockpit could pass the flag; the chat told the person to use the terminal, which the guided
workflow forbids (the person cannot answer a hand-off from a terminal).

**Decided.** The chat's Make the test program carries `--retry` whenever the piece has a
finished try at its test program. The flag's meaning (docs/REPLAY-DESIGN.md §4–5) makes this
safe: a try that still reproduces is returned as it is, zero tokens; one that no longer
reproduces is superseded (`superseded.jsonl`, reason `judge-changed`) and a new sample
recorded. This will recur: every change to the judge turns earlier red tries into tries that
no longer reproduce, and the cockpit must take the way out itself.

**The walls list, for the kickoff.** (1) `util.c` shows "not part of this tool" while `util.h`
is the piece `u-util`: lz4 defines real functions in the header; the row is true and reads
as a skip — look at what `util.c` holds and say it in words. (2) The scanner's one-symbol
rule keeps the first `#if` branch's definition, which for `timefn.c` is the Windows one, not
the branch this Mac compiles: the honest record is the compiler's view (preprocess with the
build's flags), the verdict should name the platform it checked, and the Rust should keep
every branch — a design of its own (the person asked on 2026-10-30; it does not block the
run). (3) A failed try at a test program is invisible once the chat moves on: the tree lists
Rust tries under a piece, not test-program tries, and the card's "Tries" counts Rust tries
only; the person had no `i` card to read. (4) The chat ran on `fable-5-1` for the retry turn
(the person's pick in the chat's header, or the model line's default): the chat's model is the
person's choice, but the kickoff should say what the cockpit defaults to.

## 2026-10-30 — Functions written in headers: a header is never a piece, its helpers move with the files that include it

**Seen.** The lz4 run's fourth wall, the same day: `programs/util.h` writes fourteen helpers in
full, each marked `UTIL_STATIC` (a macro for `static inline`). The scanner reads the macro's
name, not its meaning, so the helpers counted as public; the plan cut a piece, `u-util`, from the
header alone; the chat wrote a test program for it and the judge refused: nothing to link it
against, a header compiles into nothing on its own. Three files include it (`lz4io.c`,
`bench.c`, `lz4cli.c`), and each has its own private copy of every helper it uses. zopfli's
`symbols.h` has the same shape; its helper calls had been recorded as unresolved names since
the first scan, and nobody noticed because zopfli's deflate piece was never migrated.

**Decided.** docs/HEADER-FUNCTIONS-DESIGN.md. The scanner learns `#define NAME static…` (a
line reader, object-like macros only) and marks a function static when its head starts with
such a name; a call resolves to the file's own static, then to the nearest included file's
static, then to a public name. The planner never seeds a piece from a header. The migrate
prompt gains `[HELPERS WRITTEN IN HEADERS]`, only for a unit whose C reaches such helpers
(`Facts::header_helpers`, transitive), with the rule: translate the ones you use as private
Rust functions, export nothing, declare nothing extern. The judge is unchanged: its export
baseline is the compiled C object, which never held the helpers. The piece card names the
helpers. The committed zopfli facts change (refs only).

**Rejected.** Making the header a piece of its own with a synthetic `.c` to test it: the helpers
are not one function but one copy per includer, under each includer's macros and includes;
testing a copy nobody links proves nothing about the copies that matter. Giving each includer
the header in its `files`: a file belongs to one piece. Expanding the preprocessor's view
instead of reading the macro by hand: right, and the per-platform design's job (DECISIONS
2026-10-30, first entry, wall 2), not this one's.

**Revisit when.** A header with a non-static function written in it appears (§7 of the design:
refuse the map in a sentence); when the per-platform design brings the preprocessor's view,
the macro reader goes.

## 2026-10-30 — The lz4 run's fifth wall: the runtime's own words taken for a stranger's

**Seen.** `u-lz4` is seventy functions; its test program is long. The chat's reply writing it
hit Claude Code's output-token limit (32 000 per reply by default). The runtime handles that
itself: it adds a `user` message of its own — "Output token limit hit. Resume directly — no
apology, no recap …" — and the model goes on from the cut, up to three times. The cockpit saw a
user message it had not sent and did what CHAT-PANE-DESIGN §1.1 says of one: showed it as "a
message the cockpit did not send", withdrew the turn's permission to continue, offered New
chat. The chat went on writing, but every act after it would have asked the person again, and
the words on screen read as an intrusion.

**Found.** The line carries `isSynthetic: true` (recorded live with a Haiku call under
`CLAUDE_CODE_MAX_OUTPUT_TOKENS=64`: three such lines, then the turn failed with "API Error:
Claude's response exceeded the 64 output token maximum"). The runtime's program (2.1.304) holds
every such sentence as a fixed string: the output-limit ones (four variants), "no visible
output", "the tool call was malformed". The cockpit never read the flag.

**Decided.** The stream reader keeps `isSynthetic`; `runtime_nudge` knows the fixed sentences;
a synthetic line with one of them is said in the cockpit's voice ("Claude Code says: the reply
hit the output limit; the chat goes on from where it was cut") and ends nothing. The flag
alone is not trusted: the same words without it, or the flag with other words, stay a message
the cockpit did not send — the inbox rule holds, since nothing says what a peer's message
carries. The turn that fails after three cuts says so in words and names the two ways out
(smaller pieces, a higher limit). The chat's environment sets
`CLAUDE_CODE_MAX_OUTPUT_TOKENS=128000` unless the person set it (the runtime clamps it to what
the model allows), so a long test program fits in one reply more often; the name joins the
inside-a-session allowlist so the person's own value passes.

**Rejected.** Trusting `isSynthetic` for any text: a cheap flag on an inbox message would then
end the cockpit's one defence. Dropping the foreign-message rule for the chat's acts: the
threat it answers (§1.1) has not changed. Telling the brief to write every file in parts: the
model does that when it must, and the ceiling makes it rare.

**Revisit when.** Claude Code changes the sentences (the test holds the recorded one;
`runtime_nudge` names the version); when a runtime version marks its own messages in a way the
cockpit can check without the words.

## 2026-11-07 — The run log: the cockpit's one write into the ledger, a Log view, the chat's heartbeat

**Seen.** On 2026-10-30 the person watched the chat think for ten minutes with `(0 s)` on the
status row and a Details panel reading `error: awaiting response` / `result: exit 1` for a
pause that was normal, and asked for *another interface where a user can intentionally get a
running log of tasks and processes*, more verbose than Details, for debugging. Nothing reached a
file: a run's lines lived in memory under the one current command and were gone when the next
ran; the chat's transcript died with the chat.

**Decided** (docs/RUN-LOG-DESIGN.md, reviewed by an Opus checker before the build, its nine
findings in §R; built the same day, §B). Three things:

- **A log file**, `<target>/migration/build/cockpit.log`: one JSON line per event, escaped like
  the CLI's events stream (`json_safe`, moved to harness-core so both use it), a header per
  cockpit session with the pid. Every dialog answered (the title and the button), every command
  started with its command line and who allowed it (the person, or the chat's continuation
  permission), each line it printed with the line as printed, its exit with the duration; every
  line the chat pane showed, through the transcript as the one funnel (a read's call with its
  tool input and separately its result — the folded line is the screen's), what the cockpit told
  the model after a run, a permission granted or ended with its reason, Claude Code's stderr, the
  reply's start and end; the notice row's text when it changes. Never: tool results, the model's
  own text, the chat's environment (the sign-in words are scrubbed of a URL's credentials). A
  writer thread owns the file; the screen never waits on a disk; a failed write is said once.
  **This is the one exception to "the cockpit never writes the ledger"** (COCKPIT-WRAPPER-DESIGN
  §0): a diary in the gitignored scratch folder, append-only, never read back by the cockpit or
  by any harness command, so nothing in it can steer anything. It is never written through a
  link (`O_NOFOLLOW`, owner-only, hard links refused, the same rule as `.lock`). Adopting a ledger
  deletes `migration/build/`: the file is closed before and opened again after with a new header
  (the adoption dialog's own row is logged after it, so it survives). A target with no ledger yet
  holds its events until the first map makes the folder. The adoption check takes a `build/`
  holding the log alone as bookkeeping, not as results made elsewhere (the cockpit's own
  re-read refused a fresh project otherwise).
- **A Log view** on `L` (`Ctrl-L` in the chat), over the whole panes area, the status rows
  underneath: the session's events, the time, the piece and the words per row, following the
  newest until the person scrolls up; `r` shows the raw lines; it keeps its own keys and passes
  through only cancel and quit; a request of the chat's that arrives while it is open is one line
  in the notice row, "Esc to see". The footer names the file to copy when reporting a problem.
- **A heartbeat.** The chat records when the current reply began (`reply_started`: the send, or
  the moment an outcome is handed back — not `turn_started`, which counts the dialog's wait and
  the command's run) and when Claude Code was last heard from (`last_out`). The chat's title says
  `thinking 4 min 12 s`; while the last command paused for the chat, the status row says `Chat
  thinking 4 min 12 s · heard 3 s ago — answering turn 1 for u-lz4`, then `Chat quiet 40 s — its
  reply ended; the command has not been asked again` when the reply ended and nothing was asked,
  or `Chat ended — turn 1 waits; Ctrl-N for a new chat`. Details begins a paused run with `This
  pause is normal: …`.

**Rejected.** Logging the model's replies (the chat pane has them while the chat lives, the
traces have their substance; a `reply` kind behind an opt-in if wanted). A `harness log`
command, size rotation, earlier sessions in the view (`tail` reads the file; §10 keeps them).
Local time through `localtime_r`: every crate forbids unsafe code, so the view asks `date +%z`
once for the zone's offset and says "times in UTC" when it cannot.

**Revisit when.** A busy evening's file grows past tens of megabytes (the size rule in §10); the
person wants one piece's rows alone (the `p` filter, §10); another client wants the file read
back (a separate, read-only parser).

## 2026-11-07 — The lz4 run's sixth wall: the SDK's own settings file taken for a read outside the project

**Seen.** The workspace's tests after the run log's build: the thirteen `project accept` tests
failed alike — `the map has no program or library t-main (its ids are l-main)` — and a map of a
three-file project by hand found `programs: 0`, each file its own library, every file "read
files outside the project, so its symbol names are withheld". The same at HEAD and at the
commit before the header-helpers change: the machine, not the code. Xcode's SDK was updated on
2026-11-05 (clang 21, macOS 27.2 SDK), after the person's last map.

**Found.** The map learns what a compile read from the compiler's own dependency list
(`-MD -MF`) and counts as the toolchain's only what lies under its `#include <...>` search
folders (`MacOSX.sdk/usr/include`, the toolchain's `lib/clang/21/include`, …). clang 21 adds
`MacOSX.sdk/SDKSettings.json` to every list — a file under the SDK root, outside every search
folder. The rule did what it says: anything else is a read outside the project, and a file
that read outside has its symbol names withheld (a readable file's bytes can become a name).
With every name withheld no file defines `main`, so no program; no file needs another, so one
library per file.

**Decided.** The SDK (`*.sdk`) and toolchain (`*.xctoolchain`) roots the search folders sit in
are the toolchain's too (`toolchain_roots` in `projectmap.rs`, a unit test; the thirteen tests
pass again). A Linux layout (`/usr/include`) adds no root: `/usr` would cover too much, and the
rule's reason — a project's `-include /etc/hosts` must still withhold — stands.
SCALE-RUN-LZ4 §5 tells the person what the old build's symptom looks like after an update.

**Rejected.** Ignoring non-header dependencies by name (`.json`): the next toolchain may read a
`.yaml`. Trusting any path outside the project that the compiler itself chose to read: the
list is the compiler's, but the flags are the project's (`-include` reaches anywhere).

**Revisit when.** A toolchain whose own files live outside both an `.sdk` and an
`.xctoolchain` root (a Linux cross SDK) hits the same wall: the rule would then take the
compiler's resource dir (`cc -print-resource-dir`) and sysroot as roots.


## 2026-11-08 — The lz4 run's seventh wall: a refreshed plan kept its old signatures, and a macro static in one `#if` branch emptied a piece

**Seen.** The person asked the chat for u-lz4hc's test program (2026-11-07 evening). The chat
read the request and refused, rightly: the contract listed 46 functions to call, and 12 of them
cannot be reached from another file — 11 are `LZ4_FORCE_INLINE` helpers (`static inline`) and
one, `LZ4HC_hexOut`, exists only when `LZ4_DEBUG >= 2`. The facts were right (the scanner's
static-macro rule of 2026-10-30 marks the helpers internal), but the plan dated from 16:01 that
day, before the fix landed at 18:30, and the plan is what the contract is built from. After a
Refresh of the plan the next evening, the symbol lists were right and the signature lists were
not: `reconcile` rewrote `files`, `symbols`, `depends_on` and `source_hash` of an existing unit
and left `interface` as first written (the comment on the field said so) — u-lz4 showed 49
symbols and 70 signatures, u-lz4hc 35 and 46. The same refresh blocked u-xxhash, "files no
longer present in facts": the static-macro reader had taken `XXH_PUBLIC_API` for static because
its definitions under `#if XXH_INLINE_ALL` say `static inline`, and the scan does not know which
branch a build takes — every function of `xxhash.c` had gone internal in the November 7 scan.
And a unit the planner blocks stays blocked for good: pass 1 never touches `status`.

**Decided.** Three mechanical fixes, each with a test. (1) `reconcile` rewrites `interface`
together with `symbols`: the two lists describe the same functions, and the contract shows
`interface` as "the unit's external functions". (2) A specifier macro counts as `static` only
when every object-like definition of that name in the scanned files starts with `static`
(`UTIL_STATIC`: four definitions, all static; `LZ4_FORCE_INLINE`: five, all static;
`XXH_PUBLIC_API`: four static and one empty — not static). docs/HEADER-FUNCTIONS-DESIGN.md §2
says so. (3) A `status = "blocked"` that carries the planner's own comment is lifted to
`pending` when the planner computes the unit again; a block a person wrote stays. Proved on a
scratch copy of the person's lz4 project with the fixed build: scan, then plan — u-lz4 49
symbols and 49 signatures, u-lz4hc 35 and 35, `xxhash.c` 18 public functions and u-xxhash
"pending again (its files are back in the facts)".

**Rejected.** Taking a piece's callable functions from the compiled object's exports instead of
the facts: `xxhash.c` exports `LZ4_XXH32` for the source's `XXH32` (the `XXH_NAMESPACE`
rename), so the intersection would be empty and the piece empty again. The object stays the
judge's baseline, not the planner's source.

**Left open.** `LZ4HC_hexOut` is still in u-lz4hc's list: it is public in the source and
defined only under a debug `#if`, which the scan does not evaluate. The contract says "call
every symbol" and the judge's `symbols-called` check requires every one, so the chat will refuse
u-lz4hc again, or a program that skips it will fail. It is the per-platform `#if` wall of
2026-10-30 in another shape; the fix wants a decision (preprocess with the map's compile
flags, or let the judge require only the symbols the compiled unit defines when most of them
match by name) and is the kickoff's first design item. Also seen in passing: the scanner reads
`XXH_PUBLIC_API XXH_errorcode XXH32_update(...)` as a function named `XXH_errorcode` — two
identifiers before the name — so `XXH32_update` and `XXH64_update` are missing from u-xxhash
and a phantom `XXH_errorcode` is in it. That piece's turn is later in the run.

**Revisit when.** u-xxhash's test program is asked for (the two `_update` functions and the
phantom), or a project defines a specifier macro static in one file and not in another (the
rule is project-wide, one set of names).

## 2026-11-11 — The lz4 run's first full piece, and two cockpit finds: a stale hand-off with no way out, and a wheel burst drawn one notch per frame

**Seen.** After the seventh wall's fixes, the person scanned, refreshed the plan (u-xxhash
pending again, one piece changed) and ran u-lz4: its test program was accepted, the migration
went green on the second turn (a missing `as usize`, repaired), and the piece waits for Accept.
It is the lz4 library itself, 49 functions, the run's first full-size piece. Two things stood in
the way, both the cockpit's.

**A stale hand-off with no way out.** u-lz4 read "waiting for your answer" because of a try from
October 30 (one request, never answered), posed under the old contract. A waiting piece offers no
Make the test program, and its Next step says to answer the old file. The person removed the
piece's ledger folder by hand this time. The rule it breaks is the person's own: a refusal must
offer the way out. Decided: a "Drop the waiting try" action, and the waiting state read from the
try's record rather than from "newest request without a response" (a stray request must not hold
a piece waiting for ever). Designed and built next (docs/NEXT-SESSION.md, item 5).

**The wheel.** A mouse wheel on macOS sends a burst of notches at once. The main loop read one
event, drew the whole screen, then read the next, so the screen kept scrolling long after the
wheel stopped and clicks waited behind the burst. Decided: the loop applies every event already
waiting before the next frame, through one small function with a fake-able input source. It stops
at the first event that yields a command (nothing is read past a quit), when the queue is empty,
or at 200 events a frame so a flood never starves drawing. The burst bookkeeping (`input_pending`
before each event, the queue clock's lateness) is unchanged. Rejected: coalescing scroll notches
into one larger scroll — the person's expectation is the terminal's, one row-step per notch, and
draining alone makes the burst cheap. Built by an Opus subagent from a brief; reviewed and gated
here (the first task under the 2026-11-11 division of labour).

**Also seen.** The cockpit's chat ran on Fable, Claude Code's own default. The rule puts
handed-off work on Opus: start the cockpit with `--chat-model opus`.

**Revisit when** a burst of keys (a paste outside bracketed paste, a held key) shows the cap
too low or too high, or when the drop action lands and the hand-removal note above is history.

## 2026-11-19 — A function the build does not compile is left out of its piece: the compiler has the last word when it clearly agrees with the scan

**Seen.** The item left open on 2026-11-08. The scanner reads C as text, without the
preprocessor, so a function inside a switched-off `#if` is a public function to it. u-lz4hc
listed 35 functions; the compiled `lz4hc.c` defines 34. The 35th, `LZ4HC_hexOut`, exists only
when `LZ4_DEBUG >= 2`. The plan put it in the driver's contract and the judge requires every
planned symbol to be called, so the piece's test program could never be made. Compared on the
person's project: u-lz4 49 planned and 49 built, the same names; u-lz4hc 35 and 34, the one
difference `LZ4HC_hexOut`; u-xxhash 18 and 19, every name different (`XXH32` in the source,
`LZ4_XXH32` in the object: a build flag renames them).

**Decided (the person, on the two options laid out).** Keep the scanner; let the build have the
last word, at the plan step. The project map already records what each compiled file defines.
For a unit whose files the map all compiled:
- the build defines nothing the plan does not know, and the plan lists names the build lacks:
  those names leave `symbols` and `interface` and are kept in a new plan field, `not_built`;
- the build defines names the plan does not know: the names differ between source and build, so
  nothing is left out and those names are kept in `build_only`;
- everything matches, or the build defines none of the unit's functions: nothing changes.
The rule needs no threshold: a rename always shows as names the plan does not know, a
switched-off `#if` never does. Each case has a change line on Refresh the plan (and one when a
left-out function comes back), the model's contract names the left-out functions ("do not
define, export or call them") only for a piece that has some, and the cockpit's piece card says
it in words. A plan with neither field is byte-identical to before.

**Guard.** A map older than a file could drop a function added since: a file whose size on disk
differs from the map's is treated as not in the map, and its unit is planned from the scan alone.
An unreadable map prints one warning and plans from the scan; no map is silent (folder targets).

**Rejected, for now.** Preprocessing the scan with the map's compile flags. It is the thorough
answer (it would also fix the `XXH_PUBLIC_API XXH_errorcode` misreading and show renames), but it
rebuilds the scanner's foundation: system headers flood in, lines must be mapped back, the facts
become tied to one configuration. The cross-check stays useful if that day comes.

**Proven.** On a copy of the lz4 project: u-lz4hc 34 symbols with `LZ4HC_hexOut` left out;
u-xxhash flagged with 19 build names and nothing left out; u-lz4 untouched; and one nobody had
hit yet: u-lz4io's `BufPool_releaseBuffer`, inside `#if LZ4IO_MULTITHREAD` in a single-threaded
build. Built by Opus subagents from two briefs (the rule; the card line), reviewed and gated here.

**Left open.** u-xxhash: the rename itself (the driver must call `LZ4_XXH32`, the Rust must
export it) and the misread `XXH_errorcode`. `build_only` now holds the build's names, which is
what that work needs. The size guard looks at the unit's own files, not at headers they include.

**Revisit when** a piece's build differs from its source by both a rename and a switched-off
`#if` (today that flags and leaves nothing out), or when a third wall of this family makes
preprocessing worth its cost.


## 2026-11-21 — The piece card comes in titled groups

**Seen.** The person, reading u-lz4hc's card during the lz4 run: 34 function names joined in one
wrapped paragraph, then five unrelated facts stacked under it with no gaps. Their words: spacing
and grouping, "maybe changing colors to indicate groupings", would make it easier to read.

**Decided.** The card (`unit_summary`) is the lead as before, then groups, each under a heading
with one blank line above and its rows indented two:
- *This piece*: how many exported functions in which files; what the build left out or names
  differently; how many helpers it carries from a header.
- *Where it stands*: its Rust and the judge's word, the features that run it, its speed, its
  tries in one line.
- *Checks*: as before, only with a verdict.
- *Functions (n)*: the names in aligned columns read down, each with its lines of C in the
  label colour. Last, so a long list never pushes a fact off the screen.
- *Helpers (n)*: one group per header, the names in the same columns.

**Colour.** The four new headings take the section colour, as `Checks` and the pane titles do
(the allow-list and COCKPIT-WRAPPER-DESIGN §9.7 name them). Body text is not tinted by group:
colour on words still means a state (2026-10-19), and the grouping is carried by the headings,
the gaps and the indent, so it reads the same in the mono theme.

**Left open.** The file card and the function card keep their old shape until the person has
seen this one. A very large piece (u-lz4, 49 functions) puts the folded `C source` row below
the first screen; Enter in the View still opens it.

**Built** by an Opus subagent from one brief, reviewed and gated here (the cockpit's tests, the
lints, the guide gate; the whole workspace not rerun, the change is in the view alone).

## 2026-11-25 — The outer loop turned on for lz4, and a ninth wall on the way

**Why now.** Anthropic's account of moving its Messages API to Rust (docs/NEXT-SESSION.md, "From
Anthropic's Messages API port"): tests passed at 98% while a quarter of real requests matched.
lz4 had three pieces accepted on a model-written test program each, the whole-program check off
and no features. The person: "let's do it".

**Done, on scratch copies of the person's project (theirs untouched).**
- `[oracle.whole_program] args = ["-c"]` in the tool's harness.toml: u-lz4, u-lorem and u-timefn
  stay green with the real program run on the three samples. No wall.
- A features file for the lz4 program, docs/lz4-features.toml: 15 scenarios in 8 features
  (compress a sample, the project's NEWS and random bytes; levels 9 and 12; `--fast`; block and
  header options; the legacy format; decompress the project's skippable sample and two lz4 files
  made from NEWS by the C program, one in small linked blocks; a file that is not lz4; a missing
  file; the version). All pass on all three pieces. `-h` was dropped at the limit of 16.
- The person's steps were rehearsed whole on a fresh copy: 12 to 19 seconds a step.

**The ninth wall.** `features map` stopped: "lib/lz4.c: `LZ4_wildCopy8` is not in the facts —
the facts are stale; scan again". The facts were not stale. Since 2026-10-30 the scan makes a
function file-private by a project-wide rule (a specifier macro defined as `static`: lz4's
`LZ4_FORCE_INLINE`); the features probe parses one file and read the same function as public,
so its id matched nothing. Fixed in `probe_source`: a definition the facts know only under its
file-qualified id takes that id. The facts are the authority; the rule stays in one place. Three
tests. Nobody had run the features on lz4 before, which is the post's point about what tests
do not reach.

**What the feature map says, and it is the finding.** The 15 scenarios run 9 of u-lz4's 49
exported functions, 6 of u-lz4hc's 34, 18 of u-lz4frame's 33, and none of u-lorem's 2 (only the
benchmark uses it, and a benchmark prints timings, so it cannot be a check). The command-line
program uses a small part of the library; the rest is there for other programs. So for most of
u-lz4 the piece's own test program is still the only evidence. The way to more is the project's
own library tests (`tests/fuzzer.c`, `tests/frametest.c`, the fuzz drivers under `ossfuzz/`) run
against the Rust: the next idea on the list, and a design of its own (they are programs of
their own, with their own `main`).

**Left open.**
- No cockpit action turns the whole-program check on; it is two lines in a file. A guided step
  ("Turn on the whole-program check", asking for the flags) belongs on the journey.
- A verify prints nothing until it ends. Twice a verify on a copy took ten minutes instead of
  fifteen seconds while a long `cargo test -p harness-oracle` ran beside it; with nothing beside
  it, never. Probably a lock two harness runs share. Not traced.
- The sample text compresses 30 000 bytes to 236: it is too regular to test a compressor.
  The project's own NEWS file stands in here; a less regular built-in sample would serve every
  project.

**Built** by an Opus subagent from one brief (the probe fix), reviewed and gated here: the
scanner's and the oracle's tests, the lints. The whole workspace was not rerun.

## 2026-11-27 — One Re-check for every piece the program has left behind

**Seen.** On lz4, the day the outer loop went on: the person accepted u-lz4hc and all eight
features went back to "needs a re-check". Each of the three older pieces was last checked on
the program with three Rust pieces; it now had four, so each was `features=behind(program)`.
The only way out was to open each piece and Re-check it: three trips after that accept, eight
after the last.

**Decided.** The rule stays: a verdict covers the program it ran on, and the ledger keeps that
per piece. What changes is the work. `harness verify --behind` re-checks, in plan order, every
piece whose Rust is in use and whose coverage is behind for a reason a re-check can clear, each
exactly as `harness verify <unit>` would, and stops at the first that does not end green. The
cockpit runs it from one item on the tool's row and the Features row ("Re-check the 3 pieces
not yet checked on the program as it stands"), which the Next step points to. One rule
(`status::needs_features_recheck`) serves the command and the cockpit.

**A refinement the builder made, kept.** A piece behind only because a scenario was skipped on
it is not picked: the next verify would skip it again, and the cockpit would ask for a re-check
for ever.

**Rejected.** Letting one feature run count for every accepted piece (the scenarios run the same
whole program whichever piece is being verified, so the re-checks repeat work). It would move
coverage from the piece's verdict to a record of the program, a change to the ledger's shape for
a saving of about fifteen seconds a piece. Revisit when a program has tens of pieces.

**Proven.** On a copy of the person's lz4 project at 5 of 10 pieces: four pieces behind,
re-checked in 69 seconds, all green, every `features=` current after, and a second run says
there is nothing to do. Built by an Opus subagent from one brief; reviewed and gated here (the
core's, the cockpit's and the new command-line test; the lints; the guide gate).

**Left open.** The Accept itself could offer the re-check when it ends. Nothing tests that the
stopped ending draws in the attention colour, or a verify that errors (not reds) mid-way.

## 2026-11-27 — A build that puts a prefix in front of a piece's functions is followed, not just flagged

**Seen.** On the lz4 run a person asked a model for u-lz4frame's Rust, which calls xxhash. lz4
builds `lib/xxhash.c` with `-DXXH_NAMESPACE=LZ4_`: a macro in `xxhash.h` makes the source's
`XXH32` the object's `LZ4_XXH32`. The plan step had flagged that since 2026-11-19
(`build_only`) and done nothing more, so the contract offered `XXH32`. Turn 1 declared it and
the link failed (`Undefined symbols: _XXH32`); turn 2 declared `LZ4_XXH32` and the harness
refused it as no function of a piece the unit calls. The model stopped, correctly: about
fifteen minutes and ten dollars, and every piece still to move calls xxhash. A second fault fed
it: the scanner read `XXH_PUBLIC_API XXH_errorcode XXH32_update (…)` as a function named
`XXH_errorcode`, and the same for `XXH64_update` (one name, so one record). With a typedef'd
return type after a macro and a space before the parenthesis, tree-sitter takes the return
type for the declarator and puts the real name in a parse error just before the parameters;
without the space, or with a keyword return type (`unsigned int XXH32 (…)`), it reads right.

**Decided** (the design the person's session laid out; this records how it was built).
- The scanner: a function declarator whose only thing between its name and its parameters is a
  parse error holding one identifier is named by that identifier. A scan now gives u-xxhash 19
  functions, `XXH32_update` and `XXH64_update` among them, and no `XXH_errorcode`.
- The plan step: when the build defines names the plan does not know, and exactly one prefix
  explains the build (each source name built as itself or as prefix + itself, that built name
  never another of the unit's source names, at least one renamed, every unknown name prefix +
  a renamed source name), the rename is certain and goes to a new plan field, `link_names`
  (source name to built name, the renamed ones only, written only when non-empty). The change
  line: `unit u-xxhash: this build puts LZ4_ in front of its 19 function names (XXH32 is built
  as LZ4_XXH32) — recorded`. Otherwise the 2026-11-19 behaviour stays.
- The plan's `symbols` stay the source's: the code beside the Rust, the planted bugs, the
  feature map and the prototypes are keyed to the facts and work unchanged. `Unit::link_name`
  and `Unit::link_symbols` answer what a function is called at the link, and every site where a
  name meets the linker or a compiled object, or is what a model writes its `extern` and
  `#[no_mangle]` names from, asks them: `symbol-set`; `driver-shape`'s object rule and
  `symbols-called` (in verify and in driver validation); the import rule (which now knows a
  renamed function under both names); the callees a caller may declare
  (`harness_core::deps::symbols`); the callee prototypes in the caller's prompt; the unit's own
  `[ABI CONTRACT]`. A section that holds a renamed function gains one line, `In this build
  these functions are named differently from the source; use the built names: XXH32 is
  LZ4_XXH32, …`; every other prompt is byte for byte as before. The piece card says `Built under
  other names: LZ4_ in front of each (XXH32 is LZ4_XXH32)`.
- This direction was chosen so that a missed link-facing site fails loudly (a red check), where
  making `symbols` the built names would let a facts-keyed site miss silently. One site did
  miss silently and is fixed: the import rule knew the program's functions only by their source
  names, so a piece that does not depend on xxhash could have imported `LZ4_XXH32` unnoticed.
- The test program: it includes the unit's header and is compiled with the configuration's
  flags (lz4's carry `-DXXH_NAMESPACE=LZ4_`), so `XXH32` and `LZ4_XXH32` both compile to a call
  of `LZ4_XXH32` (checked on the real header). Its contract names the built names; its source
  lint guards both spellings.

**Guard.** A unit with unexplained `build_only` names, or one that calls such a unit, is refused
by `harness migrate` and `harness gen-driver` before anything is written or asked: `error:
u-lz4frame calls u-xxhash, whose build gives its functions names the harness cannot follow
yet (19 names the source does not have), so no question is posed`. harness-llm refuses the
same for every other caller. `link_names` entries must be C names on both sides, or the plan
does not load (the names reach prompts outside the fenced blocks).

**Rejected, for now.** Asking the preprocessor what each name becomes (`cc -E` on a probe with
the build's flags): it would follow any macro rename, not only a prefix, at the cost of a
compile step at plan time. Revisit when a rename that is not a plain prefix appears. A suffix
was not built either: nothing has shown one.

**Proven.** On a copy of the person's lz4 project (theirs untouched): after `scan` and `plan`
the one change line above, u-xxhash with 19 symbols, its `link_names` and no `build_only`, the
five accepted pieces untouched; `verify --behind` and the other two verifies all green, every
`features=current`. u-lz4frame's Rust question, posed without a model, offers `LZ4_XXH32`,
`LZ4_XXH32_reset`, `LZ4_XXH32_update` and `LZ4_XXH32_digest` with the both-names line;
u-xxhash's test-program question names the 19 built names. Both unanswered tries were removed.
The blocked try's candidate on disk is turn 1's: it declared `XXH32`, `XXH32_digest` and
`XXH32_reset`, which the harness would now refuse before building (not names the link has);
turn 2's reply declared `LZ4_XXH32`, `LZ4_XXH32_digest` and `LZ4_XXH32_reset`, all of which it
now allows. With the old plan put back, both commands refuse as above and
write nothing. In tests, the whole judge on the two-piece fixture with a header rename: the
test program validates, a Rust exporting the source's name is a red `symbol-set`, one
exporting the built name is green through the whole program, a caller declaring the built name
is green, and an import of the built name from outside the dependencies fails `capabilities`.

**Left open.** A piece whose build both renames and leaves a function out under an `#if` is
still flagged, not followed. The boundary check (opt-in, none of lz4's pieces) renames
functions at the C source level with `-D` flags, which a header that renames by macro would
collide with: a compile error, so loud. The TRACTOR benchmark's per-symbol cases match plan
`symbols` by the source's name, which is what their C calls.

## 2026-11-28 — A waiting try can be dropped: set aside, never deleted

**Seen.** The eighth wall (2026-11-11): u-lz4 read "waiting for your answer" because of an
October try posed under an old contract that nobody would ever answer, and the cockpit had no
way out; the person removed the try by hand. Task 1 of the guards (2026-11-27) then greyed Scan
and Refresh the plan while any question is open, which made a dead question block more. Two
weaknesses sat under it: the answer file the cockpit named was "the newest request without a
response" under the piece's traces, so a stray request named the wrong file; and a verified
piece with a new try waiting did not count as a question open.

**Decided.**
- `harness drop-try <unit> [--attempt <id>]` (harness-core `waiting::drop_try`, a thin CLI
  under the writer lock) acts on the piece's tries in progress, both stages. **Drop means set
  aside, not delete**: the record folder moves whole to `units/<id>/dropped/<id>/` (`-2`, `-3`
  for a second drop of the same id) and the request it waited on to `…/unanswered/`. Why: the
  turns and the money already spent on them are evidence a person may want to read, and a move
  can be undone by hand, a delete cannot. The answered request/response pairs stay in the traces
  folder, the record/replay store: a fresh `migrate` of the same question is the same try (its
  id comes from the question), replays them at no cost and poses the waited-on question again
  (tested); a changed question is a new try. An `attempts/` or `driver-attempts/` folder left
  empty is removed, because the latter's existence marks a generated driver. The command
  refuses nothing else; the cockpit decides when to offer it.
- "Waiting" and the answer file come from the try's record: the first request by its tie to the
  record's id (exact); a repair's request, which the record does not name (the record is
  written after a turn, the next request after it), as the newest unanswered request in the
  try's own traces folder that is not older than the record and no other try's first. A request
  with no try in progress behind it is nobody's. The attempt schema is unchanged: a field naming
  the next key would have needed every writer and the replay's byte-identity reconsidered, for a
  case the time rule covers on one machine.
- A piece has a question open whenever a try of it is in progress, whatever its state.
- The cockpit's **Drop the waiting try** (the piece's menu, the try's row) runs the command after
  a confirm with Keep it first, naming the try, its stage, how long ago it asked, its turns and
  the tokens spent when recorded (the record holds no money). Greyed while the chat answers the
  piece, by the one guard. The refusals of task 1 now end "…, or drop the waiting try". Not in
  the chat's tools: dropping is the person's decision.

**Rejected.** Deleting the try (loses the record of what was spent); removing the answered
traces too (a new try would pay again for the same answers); offering the drop as the Next step
(answering stays the recommended way; dropping is a choice the person makes).

**Left open.** A repair's request is found by time: a ledger copied to another machine can lose
the order, and the piece then still waits (and can be dropped) but names no answer file. A
verified piece with a new try waiting says "in Rust and checked" as its Next step.

**Revisit when** a run shows a repair's answer file misnamed, or the attempt schema changes for
another reason (then record the next request's key in it).

## 2026-11-28 — A piece that reads and writes files: Rust's own files, C's own streams

**Seen.** The twelfth wall of the lz4 run: u-lz4io, the program's file layer (28 functions),
was answered blocked for $2.27. The model's rules (the frozen system prompt's PROHIBITED list)
ban `std::fs`, `std::process`, `std::net`, `std::env` and any foreign block outside the pieces
a unit calls, for every unit; the reply screen (`emission::deny_scan_allowing`) rejects the same
words before a build. The judge is not that strict and never was: `capabilities` lets a
candidate use a class its C uses (`unit_classes`, from the facts' calls). So the harness
disagreed with itself, the model obeyed the stricter voice, and the person paid for a refusal
the facts could have given free. Read the same day: the test program's rules forbid it files
too, which is why u-lz4io's caught only 11 of 18 deliberate breaks; and the feature checks
compare exit code, stdout and stderr, not the files a run leaves behind.

**Tried before deciding** (a scratch crate linked under a C `main`, this Mac, Rust 1.94):
a byte written with Rust's `std::io::stdout` between two C `printf`s to a redirected stdout was
**lost** (`AC` for `ABC`): nothing flushes Rust's buffer when a C `main` returns. A byte read
with Rust's `std::io::stdin` after a C `getchar` saw the end of input while C's buffer still
held the rest. The same two through C's own `fwrite`/`fread` on C's streams were right
(`ABC`, `xyz`). C's `exit` called from Rust flushed C's buffers and gave the code. A file
written, read and removed with `std::fs` worked, and `strerror` of the error number gave C's
exact words. Functions of the helper module that were not called were not imported.

**Decided.**
- **One list.** What a piece may use is computed in one place from its C (the classes of
  `capabilities`, moved to harness-core) and read by all three: the prompt, the reply screen
  and the judge. For a piece granted nothing, every byte of its prompt, its crate and its
  verdict stays what it was.
- **Files the piece opens itself: Rust's own.** A piece whose C opens files (the `fs` class)
  may use `std::fs`, `std::io` on those files and `std::os::unix` where the C sets modes,
  owners or times. Nothing of such a file is shared with the C around it, so Rust's checked,
  portable file layer is both the safer Rust and faithful. The grant comes as a section of the
  unit's own prompt that states the exception, as `[STDOUT]` does; the system prompt stays
  frozen.
- **What the C around it shares: C's own, through a harness-owned module.** Standard output,
  standard input, ending the program, the processor clock and the system's error words go
  through `src/sys.rs`, written once by the harness, the same text in every piece that has it:
  safe functions (`stdout_write`, `stdin_read`, `stdin_byte`, `stdout_flush`, `exit_program`,
  `cpu_clock`, `error_text`) over C's own library, callable from `logic.rs`. The unsafe is
  ours, reviewed once and tested once, instead of a new table of wrappers in every reply.
  stderr stays `eprint!` (unbuffered on both sides). In version 1 the module comes with the
  file grant and with nothing else.
- **Refused before any question.** A piece whose C uses a class the rules cannot grant
  (starting other programs, the network, the environment, loading code, raw system calls) is
  refused by `migrate`, by the cockpit's menu and by the chat's ask, in one plain line with
  the way out ("stays in C for now … nothing else is affected"), at no cost.
- **Said on the card.** A file piece's card says it may read and write files because its C
  does, and that its test program cannot open files, so the features are its real check.

**Rejected.** Declaring in `ffi.rs` the very calls the C makes (`fopen`, `stat`, …): exact, but
C written in Rust's syntax: `struct stat`, `errno` and the stream names differ by platform and
there is no `libc` crate here, and every access would go through unchecked wrappers, the
pattern already seen in u-lz4hc and u-lz4frame. Rust's own `std::io` for the standard streams:
loses output and misreads input, as tried. Lifting the ban for every piece: a pure function has
no business opening a file, and could read the answers it is judged against.

**Left open.** (1) The facts do not see through macros: a piece whose only file call hides in a
macro is granted nothing (the compiled object's imports would be the true list; the map
already runs `nm`). (2) The helper module for a piece that reads stdin or exits without opening
files, and C's `malloc`/`free` for a piece that shares memory ownership with C (u-lz4frame
worked around it with Rust's system allocator). (3) A file piece's test program stays thin:
its own empty folder per run, and feature checks that compare the files a run leaves behind,
are the next steps, with the limit of 16 scenarios. (4) A stream handed across the piece's
boundary (`FILE*` in an exported signature) is not handled. (5) Linux: the module names
C's streams per platform and was tried on macOS only.

**Revisit when** u-lz4io's first real try shows what the model does with the grant, or a
second project brings a piece of another class.

**As built (2026-11-28, Task A).** Two choices the entry did not settle, and one change it did
not ask for. A file piece's prompt has `[FILES]` instead of `[STDOUT]` (the stderr rule moved
into it), and its reply screen no longer allows the `[STDOUT]` block of C stdio functions: the
screen allows what the prompt offers, no more. A reply's own `src/sys.rs` block, which the
parser drops in silence, is found in the reply's text and refused in words. And the judge now
reads std's platform layer (`std::sys::net`, `::fs`, `::process`, `::env`) as those classes:
building the network test showed that `TcpStream::connect("…")` written in a piece imports only
`std::sys::net`, which `capabilities` let through for every piece, granted or not. Reviewed and
proven the same day on a copy of the lz4 project with the merged build: all seven accepted
pieces re-judged green under the tightened check (`capabilities` and the 15 scenarios each),
and u-lz4io's question posed without a model carries `[FILES]` and no `[STDOUT]`. The names of
std's platform layer are std's own and may move between Rust versions (1.94 here): a new
toolchain is a reason to run the network test again.

## 2026-11-29 — A feature check compares the files a run leaves, and a helper that lacks something means blocked

**Seen.** u-lz4io, the first piece that writes files, came back green and the person accepted
it (try a-7ce6, one repair turn, $7.85). Read afterwards: all 15 scenarios print to stdout
(`-c`), so no check had ever compared a file the piece wrote; its test program may not open
files at all. The built C program and mixed program, copied out and run by hand through 49
file-writing cases, agreed on 48. The one difference: `lz4 -d --sparse -c f.lz4 > out`. The C
seeks on stdout and writes the file; the Rust ended with error 72 and an empty file, because
`sys.rs` had no seek and the model wrote one that always fails (what C does on a pipe) instead
of answering blocked. On a pipe both sides fail alike, so a check that only pipes stdout could
never see it.

**Decided.**
1. A scenario run's own folder is looked at before the run and after it (`left.rs`): each
   entry's path, kind, permission bits, size, content digest, link target and modification
   time, never following a link, never opening anything but a regular file, at most 64
   entries and 256 MiB. The two C runs must agree on all of it but times, or the scenario is
   the usual "C side unstable" skip. The mixed run must then match the first C run on all of
   it, and on each time the two C runs agreed on: a time the program sets itself (lz4 copies
   the input's, which the harness fixes) is stable and compared; "now" is not.
2. Details stay the harness's words and numbers: a file is named by its place in the list,
   never by its name. A pass that touched nothing reads byte for byte as before, so recorded
   verdicts keep their words; one that left files ends "; N files identical".
3. A scenario may say `stdout = "file"`: the program's stdout is then a regular file outside
   its folder, read back as its stdout. The key enters the features digest only when present,
   so every existing file keeps its digest and no verdict went stale; no `schema_version`
   bump for the same reason (an older harness refuses the key as unknown, which is the right
   failure).
4. 32 scenarios in all (was 16); 8 per feature and 16 features stay.
5. `sys.rs` gains `stdout_seek` (C's `fseeko` on C's own stream, returning C's error number),
   and a file piece's instructions now say: when the C does something to stdout or stdin the
   module has no function for, answer blocked and name the call; never write a stand-in that
   always fails or does nothing.
6. The harness owns `sys.rs`, so nothing is refused for holding an older harness-written
   copy: a new try and a hand edit get the current text; an accepted crate is re-judged as it
   is; a replay of a recorded attempt is judged on the attempt's own copy only when its
   digest is in the list of texts the harness wrote before (`PAST_SYS_RS_DIGESTS`), so only
   harness-written text is ever built. **Upkeep: when `SYS_RS` changes, the outgoing text's
   digest joins that list.**

**Rejected.** Opt-in file comparison per scenario (a person would have to know to ask; the
gap just found was exactly a thing nobody asked for). File names in details (they come from
the arguments, which a detail never carries). Comparing every modification time (two honest
runs differ) or none (lz4 copying the input's time is behaviour). Comparing disk blocks of a
sparse file (the file system's doing; contents are what a person reads).

**Left open.** stdin, the environment, more than one input, and several commands in one
scenario (compress then decompress) still cannot be written; no cap on what a run may write
while it runs, only on what is read back; file contents get no `$TMPDIR` rewriting, so a
program that writes a path or a time into its files becomes an unstable skip; a file piece's
test program still cannot open files; Linux never built (`__errno_location`, `fseeko`).

**As built and proven (2026-11-29).** Two Opus agents, reviewed here; formatting, lints, the
six crates' suites (core 273, model layer 274, judge 520, command line 139, chat server 92,
cockpit 562) and the guide gate pass on the merged code. On a copy of the person's lz4 project
with 13 new scenarios (28 in all: eight that write a file, three `--list`, sparse forced to a
file and to a pipe), under the sandbox: u-lz4io red on exactly `sparse/output-to-a-file`
("exit 0 vs exit 72"), its other 27 green; the other seven accepted pieces green on all 28;
the 15 old scenarios' details unchanged. The old `sys.rs` text is byte for byte the one in
the person's accepted crate, and the new text only adds to it.

## 2026-11-29 — A piece no test program can check stays C, read from the record

**Seen.** The eleventh wall of the lz4 run: u-bench, the benchmark. Asked for its test
program, the model answered blocked: its seven setters only store values that
`BMK_benchFiles` reads, and all that function prints is speeds measured by the clock, so no
test program can be the same on every run and still tell a broken copy from a good one. The
harness then behaved as if nothing had been said: the row read "no test program", the tool's
Next line read "8 of the 9 that can move are in Rust — open u-bench", the piece's Next line
offered the same question again, and `migrate` said "make one first". The person was sent
round in a circle, and the count promised a ninth piece that will not come.

**Decided (the person, 2026-11-29: "it stays C and the cockpit says so").** Such a piece is
treated like the piece holding `main`: it stays C in this version, is not counted among the
pieces that can move, and is never the next thing to do.
- **Read from what is recorded, nothing new written.** The rule
  (`harness_core::status::no_test_possible`): the piece is pending, does not hold `main`, has
  no test program today, has no test-program try waiting for an answer, and its newest
  test-program try ended blocked on today's C (the try's `unit_source` is the plan's
  `source_hash`). When the C changes, or a test program appears (written by hand, or made by
  a later try), it is an ordinary piece again with no further step. No status, no field, no
  schema version: a person never has to undo it.
- **Said the same everywhere.** Row `· stays C (no test found)`; the piece's Next line
  "nothing to do here — it stays in C; nothing else is affected"; its card with the model's
  own reason (the words inside the recorded blocked answer, on one line, cut at 1 200
  characters); `state status` ("stays C — asked for its test program, the model answered that
  none can check it") and its program line ("8 of 9 pieces in Rust (u-lz4cli holds main;
  u-bench has no test program that can check it)"); `migrate`, the hand edit and the chat's
  ask refused in one line with the way out; the chat's read of the piece carries the
  sentence, so the chat tells the person instead of asking again.
- **The way out stays open.** Making the test program is never refused on such a piece. The
  same question to the same model gets its recorded answer back at no cost; another model, a
  changed question or changed C is asked anew.

**Rejected.** A status the person sets by hand ("leave it in C"): one more thing to record,
to undo and to explain, for what the ledger already says. Moving such a piece on the
whole-program checks alone, with the timing columns of its output masked: the judge would
then accept a piece none of whose own behaviour it compared; a benchmark's numbers are what
it is for. Counting it as blocked with u-util: that word means the plan could not place the
piece, which is another thing.

**Left open.** "Newest" is the try whose record was written last (the file's time; records
carry no clock), so a project copied without its file times can read the wrong try as
newest when a piece has several. The reason on the card is the model's own wording, with
its words for our things ("driver", "mutants"). The cockpit side is proven by its tests
only, not seen on the person's screen yet. A model's "none can check it" is a judgement,
not a proof: the card says who said it.

**As built and proven (2026-11-29).** One Opus agent, reviewed here; the reason on the card
added in review. On a copy of the person's lz4 project: `state status` and the `migrate`
refusal read as above, and the reason read back is the model's 834 characters about
`BMK_benchFiles`.

## 2026-11-29 — A test program runs in an empty folder of its own, and a file piece's may use files

**Seen.** A test program could not touch a file, and each of its runs started in the project
folder (kept from harm by the sandbox on macOS, by nothing where there is none). For a piece
that is a file layer this left the piece's own check thin: u-lz4io's test program could only
hand its file functions names that do not exist, and caught 11 of 18 planted bugs, the
weakest of the run. The feature checks cover the real program since the morning's decision,
but one scenario has one input, so the functions that take several files were run on error
paths alone.

**Decided.**
1. **Every run of a test program, of any piece, starts in an empty folder of its own**
   (`run/` inside the run's own temporary folder, as a scenario's), and what it left there is
   looked at when it ends. For a piece that opens no files nothing it prints can change; it
   no longer starts in the project.
2. **A file piece's test program may use files there.** The request gets a `[DRIVER FILES]`
   section directly after the contract, only for a piece with the file grant, as `[FILES]`
   does for its Rust: the frozen system prompt keeps its rule, the section lifts it and says
   how: C's stdio file functions, plain names with no `/`, every input made by the test
   program from fixed bytes, print what the piece returned and what it left, never a time,
   at most 64 files and 256 MiB left behind, do not hand the piece an input on which it
   ends the program. The shape check allows those functions (`fopen fclose fread fseek ftell
   rewind fgetc getc fgets feof ferror clearerr remove rename`) for such a piece and for no
   other. No `stat`, no folders, no new header: times and platform structures stay out.
3. **What a run leaves is compared, times aside,** wherever its output is: the three
   determinism runs, `-O0` against `-O2`, each mutant against the original (a planted bug
   that changes only a written file is now caught), and the judge's C run against its Rust
   run ("…; 21 files identical"; the detail is unchanged when nothing was left).
4. **Nothing already accepted goes out of date.** A file piece's new validation records
   `observable: stdout+stderr+files`; freshness does not read it, an older test program
   stays valid, a verdict's own list is unchanged for every piece. The card says which kind
   a file piece has. Every other piece's request, record and verdict detail is byte for byte
   what it was.

**Rejected.** Letting a test program work in the project folder or a folder shared between
runs: one run could read what another wrote, or the answers. Forcing existing test programs
of file pieces out of date: an accepted piece would lose its mark for a check that was true
when made. `stat`, `mkdir`, `chmod` for test programs: file times and platform structures,
the very things the Rust side was kept away from; copied permissions and folders stay with
the features. Rewriting the frozen contract: every piece's request, and every recorded
try's replay, would change.

**Left open.** (1) The cockpit offers no way to make a test program again for a piece that
has one: a person with an older file test program can only use `harness gen-driver <piece>
--promote`; the guided path is to design. (2) What the model that wrote u-lz4io's said of
the rules, not fixed because they are the frozen contract's and would change every piece's
request: nothing says a test program may call only the piece's own functions and the listed
C functions (it called lz4frame's and lost a turn); two functions that take a structure
private to the piece's C can be reached on error paths only, against "cover the working
paths"; functions no header declares need prototypes the contract neither allows nor
forbids. (3) A replay of a file piece's test-program try recorded before today runs today's
judge on it, in a folder where a missing file is missing for another reason: it may read
"does not reproduce". (4) The judge comparing files between a C side and a Rust side has
unit tests and the one real run below, no end-to-end test of its own. (5) A test program
could write outside `run/` into the run's temporary folder by `..`: told not to, not
stopped. (6) Linux: never built.

**As built and proven (2026-11-29).** Two Opus agents (the judge; the request), reviewed
here; the limits and the exit rule added to the section after the first real answer.
Formatting, lints, all suites and the guide gate pass on the merged code. On a copy of the
person's lz4 project, under the sandbox: all eight accepted pieces re-judged green, every
check detail equal to the person's own. Then u-lz4io's test program asked for again through
the hand-off, answered by Opus from the request alone: green on the third reply (first: it
called lz4frame's functions, refused by the shape check; second: it left more than 64
files). The new test program: 1 171 lines for 215, 74 537 bytes of output for 4 609, 17 of
18 planted bugs caught for 11, real round trips through compress, decompress, the legacy
format, both several-file compressors, the several-file decompressor and `--list`. The
accepted Rust of u-lz4io, judged against it: green, "74537 bytes identical (stderr: 3591
bytes identical); 21 files identical".

## 2026-11-30 — Speed on lz4: a slower piece is the person's decision, shown with its numbers

**Seen (2026-11-29 and 30, the person's lz4 project, Apple M3, rustc 1.94.1).** The first
Speed run on lz4, two workloads the chat proposed on a 41 MB text file the person made
(`-12` and `-9`; lz4's fast level cannot be timed: 14 MB in 0.02 s, and an input is capped
at 64 MiB). The program as it stood: 35 % slower at level 12 and 63 % at level 9. All of it
was one piece, u-lz4hc (35 % and 62 %); the other seven read "about as fast", two of them
"can't tell: ±2.2 %". The cause, read in the Rust by hand: the piece keeps the C's pointer
arithmetic as addresses over up to four memory regions and checks every read, and the
hash-chain search does several such reads per candidate. Two steer notes, each written by
hand from the measurement and each answered green on the first turn with all 36 checks:
after the first (a fast path for the main region) 15 % and 32 %; after the second (the
search works on the main region's slice directly, one range check per candidate) 10 %
(9.3–11 %) and 19 % (17–20 %). Memory equal to the C's throughout; no `unsafe` in the
piece's logic. Cost of the two rounds: about $8.3 of plan usage, 12 minutes of model time.
What the screens got wrong on the way: a row said "about as fast" with no number (the
person: "isn't helpful here"); a re-measure showed old and new rows with nothing to tell
them apart; busy lines showed a command's name; the chat told the person to measure a try
before accepting it, which the product cannot do; a full run started while a test suite
was running left the C's own row at 3.68 s for 2.32 s.

**Decided (the person, 2026-11-29).** A finding of this kind is a trade-off, not a defect:
the harness shows it with its numbers and the choices, and the person decides ("for
performant systems … a no-go"; with more margin "they may prefer the memory safety over all
else"). No hand-written note and no separate session should be needed to act on it. Built
so far toward that: every row shows its own numbers (both CPU times, the small difference
inside "about as fast"); the Next line says how far a measurement is; during a re-measure
the rows not yet reached read "earlier", the row being timed says so, and a replaced row
says what it was ("· was slower 32 %") when the workload, the C and the computer are the
same; busy lines and the "another command is changing this project" refusal say what is
happening in the screen's words.

**Not built yet (to design, in this order).** (1) A speed budget set once per program, and
on a piece over it the three choices as acts: make it faster (the measurement handed to
the model by the harness, the judge guarding, measured again after the accept), accept the
slowdown (recorded, raised again only if it gets worse), or give up safety in that piece
(allow `unsafe` in its hot path, or leave it in C). (2) Measuring a try before accepting
it. (3) Saying when a workload does not run a piece at all (the feature map's probed build
could tell). (4) A way to time a fast program under the input cap.

**As built and proven.** The row words, the re-measure marks and the busy words: one Opus
agent each, reviewed here; formatting, lints, all suites and the guide gate pass (577
cockpit tests). Seen on the person's screen: the numbers of both rounds, "being accepted",
"measuring". The "earlier" and "was" marks are proven by tests only.

**Added the same day: a time measured on a busy computer says so.** Seen: the C's own row
is the one bare time on the Speed view, and it read 3.68 s for 2.32 s after a run started
while a test suite was running; every comparison row was sound, because each times its own
C alternately with the Rust. Built (one Opus agent, reviewed here; 282 + 530 + 140 + 93 +
579 tests, lints and the guide gate pass): the C's row carries "measured on a busy
computer" when a typical run did more than 5 % of its work off the fast cores (on a
computer with one kind of core: when the load less the program's own was at least the
cores), with the load and the share in its full words, on `perf show`, the run's lines,
the cockpit's row and Next line and the chat's read; "Measure the C again" (`harness perf
run --c-only`, about two minutes, no other row touched); every Measure dialog and `perf
run` warn, without refusing, when the load is at or past all the cores. Proven on the
person's stored rows (the 3.68 s row is marked, the other is not) and live on a copy (a
C-only run at load 7 to 11 marked itself: 19 % of the work on the slower cores).
**Its limit, seen in the same data:** the other workload's C row reads 1.23 s where quiet
measurements of the same C give 0.96 s, with 98 % of the work on the fast cores and the
same cycles: the processor's clock ran slower, and nothing marks that. A bare CPU time is
soft by nature; the cycles are not. To consider: the C's row shows the quietest of all
current measurements of that C on that workload (each comparison row holds 15), with the
range. Also seen: for minutes after a build, a system process that checks new programs
(`syspolicyd`) keeps a core busy, so "quiet" comes later than the build's end.

## 2026-11-30 — The speed budget: one number per program, three readings, a piece accepted as it is

**Seen.** After lz4's Speed run the harness showed a slower piece and told the person to
write a note about speed to the model; the session wrote it twice by hand. The person's
rule: the harness shows the trade-off and its choices, the person decides, and no
hand-written note or separate session is needed. Designed in docs/SPEED-BUDGET-DESIGN.md
(three drafts in a day: the draft, two proofs on copies of lz4, one critical check by an
Opus checker against the code, and what was built).

**Decided (the person, 2026-11-30: "go with those").** (1) One optional budget for the
whole program, how much slower than the C the Rust may be, 2 % at the least. (2) Accepting
is recorded per piece with the figures of the day; the piece is raised again only if its
Rust changes or it measures surely worse. (3) `unsafe` in a piece's logic is not offered;
"put it back in C" comes with its own design. (4) Each round of Make it faster is the
person's act; the harness never loops by itself.

**The rules as built.** The program as it stands is what the budget judges, on each
workload (one piece in Rust: its row is the program's). Three readings from the interval,
by the rule Speed uses to say "slower" with the budget as the line: over when the low end
is past it, within when the high end is at or under it, otherwise not sure; a row out of
date or with no estimate is "not judged" and never reads as within. The pieces' own rows
name who costs it. A piece over the budget on its own is still raised where the program's
row is not judged (added in the build: a stale row would hide it). With no budget, a piece
surely slower and not accepted is raised; "probably slower" no longer raises anything.
The record is `perf/budget.toml`, written by the harness; it is no row's input.

**Rejected.** Accepting by raising the one number (the first draft): accepting 60 % on one
workload would let every other piece and workload get that slow unseen. Two readings
(over, else within): a noisy row would read "within". A budget per workload or per piece:
more to set than "how much margin do I have". Link-time optimisation as a fourth choice:
tried on lz4, no gain. `unsafe` for speed: the brief's rule, and the judge's structure
check enforces it. A profiler in the note: both proofs worked without one.

**The proofs (copies of the person's lz4, their project untouched).** A note produced
from the stored rows alone (the workloads' arguments, the answer and interval, both
sides' instructions and cycles, a fixed paragraph), answered by Opus from the request
alone: from the Rust two hand notes had shaped, 10 % and 19 % became 5.4 % and 12 %; from
the piece's first Rust, at ordinary effort with a neutral brief, 35 % and 64 % became 14 %
and 36 % (the first hand note: 15 % and 32 %). Both green on the first answer, 36 of 36
checks, no `unsafe`.

**Left open.** Make it faster is not built (step 2: the note, a flag that finds the try
in use, the chat's speed mode, five Next lines the check found missing, what a red speed
try says, an answer-size check for large pieces). The earlier figure is not stored in the
row (step 3: "was" everywhere, "no clear gain"). "Put it back in C" has no design yet; it
reverses the 2026-11-29 rejection of a hand-set "stays C", for a reason that did not apply
then. Unproven: a workload whose arguments do not name the work; a piece whose cost sits
in the pieces it calls. The accepted date is UTC. Nothing of the cockpit side has been
seen on a live screen.

**As built and proven.** Two Opus agents (the rules, commands and chat's read; the
cockpit), reviewed here; one dialog sentence corrected here. Formatting, lints and all
suites pass on the merged code (299 + 530 + 142 + 94 + 589 tests), and the guide gate.
On a copy with current rows: over (10 %), within (50 %), not sure (14 % against 13–15 %;
37 % against 36.75–37.33 %, the ends shown finer so none sits on the budget), accept,
"over … by pieces you accepted", undo, and the file removed when empty.

**Added 2026-12-01: Make it faster, as built (step 2).** `harness migrate <piece>
--steer-speed` finds the try in use by itself (the finished try, bound to today's inputs,
whose candidate is the crate in use), writes the note from the stored rows (one function,
always under the 2 000-byte limit, the person's arguments cut and made safe, an earlier
failed speed try named so the question is a new one), marks the try's record (`note_by`),
and resumes a waiting one with its stored note. With a direct model connection it refuses
before any call when the two Rust files could not fit the answer limit, naming the number
to set; the same now holds for a hand-written `--steer`. The chat's steer tool has a speed
mode that takes no note. The cockpit: "Make it faster — ask in chat" on a piece that is
surely slower, in place of the old "Modify the try with a note about speed"; each greyed
reason from the core's own refusals; the Next lines the check found missing (accept the
faster try, re-check the pieces that call it, measure this piece again, measure the
program again); a red or blocked faster try reads "the faster version did not keep the
behaviour — the Rust in use is unchanged" and raises no alarm; an earlier Rust of a piece
offers "Go back to a-…" with what it costs. Three Opus agents over the two steps' halves,
reviewed here; formatting, lints, all suites and the guide gate pass on the merged code.
**Proven on a copy of lz4, through the built command:** from the piece's first Rust, two
rounds by the harness's notes alone took u-lz4hc from 35 % and 64 % slower to 14 % and
36 %, then to 4.9 % and 17 % (the two hand-written rounds: 15 % and 32 %, then 10 % and
19 %), each green on the first answer. **Not proven:** the answer coming from the
cockpit's own chat with a harness-written note; anything of these screens on a live
terminal. **Left:** two greyed reasons still name a command where no act exists (a try
judged against an older test program; the chat switched off); the tool row does not show
the two "measure again" lines; the earlier figure is not stored (step 3).

## 2026-12-02 — An idle cockpit draws nothing: a frame only when something changed

**Seen.** A person's cockpit, idle for hours on a 219 × 72 terminal with the tree unfolded and a
chat transcript open, used 30 to 39 % of a core. A two-second profile split the main thread
between waiting for input and drawing (`view::draw`: the tree rows' widths, the pane width over
every row, the layout, the View, the chat). The loop in `main.rs` drew a whole frame on every
pass and then waited at most 60 ms: about 16 frames a second with nothing changing. It matters
beyond the battery: the cockpit is open while it times the person's programs.

**Decided.** A frame is drawn only when it could differ from the last one
(docs/COCKPIT-WRAPPER-DESIGN.md §9.8, as built (c)). The loop reports changes to a small
`Pacer` (`crates/harness-tui/src/frames.rs`): the first frame, any input read, a finished load
handed to the screen, the chat's output or state change (`Chat::take_stirred`), a child's
message or end, a command carried out, the chat's waiting Continue taken, a frame that rebuilt
the tree's rows. The rest is a `Face` read each pass and compared with the last frame's: the
notice, a read under way, a running command's spinner step, the chat's and the heartbeat's
seconds, the `Last:` line's window, the Log view's rows and live clock, an open dialog's state
and buttons, a chat request's settle. Every pumping step still runs every pass; the dialog's
arming is untouched. The input wait is 250 ms when nothing at all is under way, 60 ms
otherwise. The tree pane's widest row is kept on the app for frames due only to a clock.

**Rejected.** Guessing from outside which state changed (comparing large parts of the app each
pass): as costly as drawing, and a missed field shows a stale screen. A redraw every two seconds
as a safety net: it costs on every idle cockpit and hides a missed report rather than finding
it. A cache of the widest row invalidated at every place a row's words can change: those words
read the snapshot, the files, the features, the speed, the project, the hand-offs and the chat,
changed in many places and by tests directly; keyed on "nothing but a clock moved" it is safe
by construction. Keeping the running command's spinner at ten steps a second (the agent's
first build, so the frame would look as before): the cockpit is open while it times the
person's programs, so it now steps once a second with the seconds counter, one frame a second
while a command runs (16 before).

**As built and proven.** Unit tests of the decision on a real app and the real view: idle draws
nothing over a thousand passes and an hour of clock; a reported change, a key, a read starting
and ending each draw one frame; a notice draws when it comes and when it expires; a running
command draws once a second and never more; a dialog draws when it opens, when
it arms ("ready") and when a click would answer, nothing between; the Log view draws its new
rows and its clock once a second; the cached pane width equals the measured one on the two
fixtures the view tests use, as opened, unfolded, folded and reloaded, and on clock-only frames.
All existing tests pass unchanged (no golden changed). On a live screen (cockpit-drive, a copy
of lz4-map, tool t-lz4cli, tree unfolded, Speed selected, 219 × 72, `--no-chat`, debug builds):
before, 4.18 s of processor time in 20 s (21 %); after, 0.00 s in 20 s, 0.01 s in 10 s with a
dialog open; a key showed at once, a dialog armed by itself and showed "· or click", Esc closed
it. **Not proven:** the person's own screen with a long chat transcript (`--no-chat` here); a
live chat's pumping.

## 2026-12-03 — The PHP trial stopped after three steps: yes for a small library, no PHP product now

**Decided (the person, 2026-12-03: "go with your recommendation, stop and write up the PHP
trial").** The one-week trial of 2026-12-02 ends after three of its steps. No PHP support
is built into the harness and none is planned. The verdict, for a reader who was not
there, is one page: docs/PHP-TRIAL-VERDICT.md. The measurements stay beside the code that
made them: devtools/php-trial/RESULTS.md (the crossing's cost and hashids) and
devtools/php-trial/PARSEDOWN-READING.md (the reading of Parsedown).

**What the trial answered.** Its question was whether a small PHP library that only
computes can move to Rust piece by piece behind the same names, be judged our way, and
come out faster.
- *A small library: yes.* All of hashids (one 308-line class) runs in Rust behind
  `Hashids\Hashids`, called through PHP's built-in FFI at about 43 ns a call. The library's
  own 89 tests pass on it unchanged; a test program of 2,078 calls that prints every value
  with its type, every exception and every notice is the same byte for byte on both sides;
  329,278 random calls are the same; of 220 bugs planted in the PHP our test program caught
  210 and the library's tests 192, the ten left being nine that change nothing and one
  unreachable line. It is 4.6 to 26 times faster and slower nowhere.
- *A larger one: not piece by piece.* Parsedown's stages are interleaved and pass nested
  arrays, so every piece smaller than the whole conversion costs more to cross than it
  saves; and its output depends on the pattern engine's limits (8,190 characters of
  emphasis, 3,072 nested brackets), its Unicode tables and its handling of malformed text.
  Honest size four to six days, with three left.

**Why stop rather than go on.** hashids had already answered the question for a small
library, and the reading answered the product questions a build of Parsedown would have
answered, without the build: a piece is a class or a whole entry point; the original file
stays behind a short check, and what goes back to it is counted; exactness with patterns
is exactness with one engine, limits included, so it is a decision for the person. The
gain is where the work is in PHP code itself (hashids' time was arithmetic on strings of
digits), and small where PHP's speed is already C underneath. The memory safety the idea
started from is not there to gain: PHP code is memory-safe, and PHP's own memory bugs are
in its C, which the C path already addresses.

**Rejected.** Parsedown as one piece with hand-written matchers (four to six days, one
more download, for a result the reading mostly predicts). A half-day gate on
voku/portable-ascii (its commonest input returns in about the time one crossing takes; it
stays the cheapest next check if the question comes back). Building any PHP support into
the harness now (a second product, guessed at four to six weeks, while the C product has
one larger program behind it and has never been built on Linux).

**Kept from the trial for the C product, as ideas only.** A planted bug that changes
nothing needs a person's sign-off, with the reason kept. Calls sent back to the original
are a number worth showing (the "fallback rate" already noted from rust-anything). The
trial's Rust is the first of ours built and run on Linux, though only that small crate.

**Revisit when** someone brings a PHP code base whose slow part is computation written in
PHP; or a Rust-written PHP extension is to be tried in place of FFI (the `ext-php-rs`
crate: vet it and ask first); or the half-day check above is wanted.

## 2026-12-08 — "Run the plan" brought forward: one confirmation covers a whole run's expected steps

**Decided (the person, 2026-12-08, on their second piece of cmark: "remember how we talked
about making it so we could automatically migrate all files instead of one by one?" and "it
becomes a lot of button clicks for a user at some point, and they honestly may just give
up"):** the first step of "Do it All" is built now, ahead of more pieces by hand. The design
is docs/RUN-THE-PLAN-DESIGN.md.

**What changes in the rules.** Until now nothing ran without its own armed confirmation, and
a chat try was never accepted by itself. A run changes both, inside limits:
- One dialog, answered once, covers the run: for each pending piece in the plan's order, its
  test program, its Rust, and (when the person chose it there) accepting its green try.
- The loop is the cockpit's. The model never decides the order or what is confirmed. The run
  confirms by itself only an ask that is exactly the step expected for the current piece,
  from the run's own chat; any other ask stays on screen for the person and stops the run.
- The same things that end the chat's continuation permission end the run: Stop, a new chat,
  a withdrawal, a message that is not the run's. Esc stops it after the current step.
- A run does only what a person could do by hand in the cockpit, through the same gates. It
  never edits the C program, the harness or the person's files, and makes no new try with a
  note (a note is a model's judgement); repairs are the harness's own further turns.
- A piece that does not go green is left red and the run goes on; two in a row stop it.

**Why now.** The second program's first piece took the person about six key presses and two
confirmations for 38 lines of C; cmark has 19 pieces. The agreed condition ("build it once one
target has gone through by hand without a wall") is not met in its letter (cmark's second
piece found a wall the same day: a variable the file shares with the rest of the program),
so the run is built while that wall is fixed, and cmark's remaining pieces are its first
real run.

**Not decided here:** the review page with a risk list and rounds of questions, the run
record to share, and waves in parallel (the later steps of "Do it All").

**Revisit when** the first real run has finished: what it cost, where it stopped, and whether
accepting by itself was the right default.

## 2026-12-08 — A try is made for a plan too: the judge records the shared variables it expected; and the run's own Accept as built

**Decided (the session, while building; the person has not seen either on screen yet).**

**1. A green check says which shared variables it looked at.** Seen on a copy of the person's
cmark project: `u-buffer` had a green try made before the plan listed the variable the file
shares with the rest of the program. After planning again the cockpit still said "Rust green —
accept it"; Accept ran the judge again, went red and undid itself. A dead end on a piece that
looked finished, and "Run the plan" passed over the piece.
- A verdict that judged Rust now records the exported variables its "same exports" check
  expected (`inputs.variables`; left out when there are none, so every existing verdict and
  every verdict of a piece with no variables stays byte for byte the same).
- A verdict whose recorded list differs from the plan's today is out of date (`exports`, a new
  reason beside source, Rust, test program, configuration and called pieces). A verdict that
  judged no Rust never is: a piece's validated test program stays valid when the plan gains a
  variable.
- In the cockpit a try whose own stored check was made under another list counts as made for
  an older plan: it is not offered for Accept or for "change with a note", and its row says
  `of an older plan`. The piece goes back to asking for its Rust, so a plan run takes it.
- Why record it rather than guess from dates or from the check's wording: the record is the
  only thing that stays true when files are copied or a check's sentence changes.
- Not covered, knowingly: a changed list of functions over unchanged C. Only a change to the
  harness's own scanner can cause it; writing the function list into every verdict would
  change every verdict's bytes for a case not yet seen.
- `harness promote` and `bench` keep the old binding: promote judges again anyway, so nothing
  wrong can be accepted; the fix is about what the screen offers.

**2. The run's own Accept (task 2 of Run the plan), built before the first real run.** The
agreed order was each task after reading what a real run showed. The person had not started a
run, and their complaint is the key presses per piece, which only this task removes; so it
was built at once, and the first real run now proves both tasks. Tasks 3 and 4 wait for it.
- The run accepts only the try it made itself for the piece in hand, with the person's own
  Accept command through the same gates; never over Rust already accepted, never a try that
  existed before its message. A piece with an older green try is left to the person, and the
  dialog counts such pieces.
- The result is read from the records after the command ended, not from its exit code.
- **Cancel stays the dialog's first button**, against the design page's order: in every dialog
  the first button is the safe one and holds the focus, so a held or typed-ahead Enter never
  starts anything. "Run and accept green pieces" (`y`) is the first of the two run buttons;
  the other is "Run, I accept" (`l`). The labels are short because the three must fit one row:
  the design's longer ones were cut off at the dialog's edge, seen only when the dialog was
  drawn at a real screen size (no test had drawn it; one does now).
- **Esc before an Accept began starts no Accept.** The builder had treated the Accept as part
  of the piece's step. A person who presses Esc asked the run to stop; accepting changes the
  program, so the run starts nothing more and the green try waits for them. An Accept already
  running finishes first (stopping it halfway would be worse).
- At its end a run that accepted something does the one Re-check the cockpit already offers
  for pieces not yet checked on the program as it then stands, and says its result.

**Revisit when** the first real run has finished: whether a real Accept leaves what the run
reads, what the judge's extra run per piece costs in time, and whether `y` is the right
default.

## 2026-12-09 — A plan run goes on past one piece's trouble; a piece's test links what the piece needs

**What happened.** The person's first real "Run the plan" (cmark, 17 pieces, the chat on Fable)
moved three pieces to accepted Rust with no key press in 7 min 21 s for $5.81, then spent
8 min 46 s and $5.42 on `u-node`, made nothing, and stopped the whole run with "an error:
failed (exit 10)". `node.c` reads `DEFAULT_MEM_ALLOCATOR`, which `cmark.c` defines; the plan
knew calls only, the test linked `node.c` alone, and no test program could ever link. The
person: "we need to think about how we don't stop things from continuing to run, failing
gracefully if needed", and to read rust-anything again (done on the web only; nothing of it
was run).

**1. A run ends only for the person, for a run that cannot go on, or for three pieces in a
row.** Everything else is one piece's trouble: the piece is *not moved*, with one sentence of
reason read from the project or the act's own message (never a bare exit code), and the run
goes on. The run declines an ask it does not do instead of stopping for it.
- "Not moved" replaces "left red" everywhere; "set aside" stays the plan's own word for a
  piece the person takes out.
- Three in a row, not two: two unrelated hard pieces side by side are ordinary, three
  usually mean the setup is wrong (the chat, the compiler, the plan).
- Rejected: stop at the first trouble and let the person restart (what was built first). It
  makes a 17-piece run a morning of restarts; the person said so in one sentence.
- rust-anything has no unattended loop to copy (one function per `go`, any failure ends
  it). Taken from it: every piece that cannot move gets one stated reason, and the end of a
  run says what needs the person.

**2. A new chat for every piece; an hour per piece.** Whatever state a piece left the chat
in, the next starts clean, and a silent chat, a chat that died, or a piece past its hour is
that piece's trouble. One recovery mechanism instead of one per way a chat can go wrong.
- An hour, not thirty minutes as first written: a 1,600-line file with three repairs can
  honestly take forty. The limit catches a runaway; it is not a pace.
- The cost, accepted: each chat reads its briefing again. In return the last piece costs
  what the first did, and no piece inherits another's conversation.
- The run now keeps time and usage per piece and says them where the piece's outcome is
  said. (Three small pieces cost $5.81; nobody could have known before the run.)

**3. A piece's test links everything the piece needs, and nothing merges.** The plan gains
`needs` (other pieces that define a name the piece's compiled files need and that
`depends_on` does not bring) and `uses_variables`, both from the project map, which holds
the linker's own truth per file. Every build of the judge links `depends_on` and `needs`,
followed through; what the Rust may call stays the `depends_on` closure.
- Rejected: count a variable as a dependency. `node.c`, `blocks.c` and `cmark.c` would be
  one cycle, so one piece of 3,000 lines.
- Rejected: rust-anything's way, every test against the whole program without `main`. Then
  any accepted piece makes every other verdict out of date; "out of date when something it
  links changed" must stay narrow and cheap.
- With no project map nothing is known and nothing changes. A plan made before today gains
  lines and loses none.

**4. The harness asks no model for what cannot pass.** Before a test program is asked for,
the judge links the piece with an empty `main`, as its test will be linked. If that fails,
the command says what is missing and no model is asked. Eight minutes and $5.42 for a wall
the linker shows in a second.

**5. A piece's Rust may name what its C names (decided after reading cmark's new plan; not
built yet).** Three cmark pieces call the scanner's functions through header macros, which
the scan does not see; they now arrive through `needs`, so the tests link, but the Rust
would be refused for the calls its own C makes. The plan will name them: `uses_functions`
beside `uses_variables`, and the Rust may name exactly the functions of the pieces it calls,
its `uses_functions`, and its `uses_variables`.
- Rejected: make such a need a dependency. It can close a cycle, a cycle merges, a merge
  renames pieces, and a re-plan would orphan a person's accepted work. Nothing a re-plan
  learns from the map may rename a piece.
- Rejected: let the Rust call whatever its build links (`u-node` links most of cmark for
  one variable).

**As built** (all on main; each design page has its note): the run's steps (a) and (b)
(docs/RUN-THE-PLAN-DESIGN.md, "Going on"), the check and the two lists
(docs/BEYOND-LEAVES-DESIGN.md, "what a piece needs"). On a copy of the person's cmark, after
a new Plan, `u-node`'s empty test program links and its test program is asked for.

**Revisit when** a real run has used the new rules: whether three in a row is the right
breaker, what a new chat per piece costs against one long chat, whether an hour is ever
reached, and whether any program closes a cycle through `needs` that the link cannot take.

## 2026-12-09 — What the second real run showed: the chat's own summary, a mutation check unfair to tables, and "needs attention" on pieces just accepted

**What happened.** The person's second "Run the plan" on cmark, with that morning's build:
37 minutes, $19.96. `u-node`, `u-iterator` and `u-html` accepted with no key press;
`u-scanners` not moved and the run went on, as designed; `u-utf8` green; then the whole run
stopped with "a message the cockpit did not send reached the chat". Five things were read
from the diary and the files, and each got a decision.

**1. The runtime's own summary is the runtime's, not a stranger's.** When its context is
full, Claude Code compacts the conversation and writes itself a `user` message that begins
with two fixed sentences ("This session is being continued from a previous conversation
that ran out of context. …"), with a `compact_boundary` line of its own beside it. The
cockpit now knows both: one pane line, the chat's permissions kept, the turn goes on.
- Recognised by the exact opening and by not being an echo of the cockpit's own message,
  whatever flags the line carries: no recording of a real compaction exists, so the code is
  right for either order of the two lines. A foreign message's diary line now keeps its
  flags, so the next unknown one can be read afterwards.
- What it does not open: the chat can still do nothing the cockpit's gates refuse. A
  summary can carry words from the C it read; the run confirms only the two acts of the
  piece in hand, as before.
- Not known: how well a chat that compacted in the middle of an answer still answers. The
  larger cmark pieces will show; a piece it fails is not moved, which is the graceful end.

**2. A piece the run made green is accepted whatever becomes of its chat afterwards; a
foreign message costs one piece, not the run.** `u-utf8` had passed all eight checks when
the run stopped; the chat's closing words are not part of the result. An error at the end of
the reply, a chat that died or went silent, the piece's hour, a foreign message: after green
the run stops that chat and accepts as it would have. Before green the piece is not moved.
- This revises decision 1 of the entry above, where a foreign message ended the run. With a
  chat per piece its reach is one piece, and three in a row still end the run, which is
  what catches something in the machine writing into every chat.

**3. The mutation check changes a table entry by flipping every bit, not by adding one.**
`scanners.c` is re2c output: each scanner keeps its character classes as a bitmap in the
function and reads it as `yybm[c] & 64`. `128` → `129` changes a bit nothing reads, so the
changed copy behaves as the original and no test program can tell them apart: ten of the
eleven survivors were such entries, and the model's answer that no test program could pass
was correct. An entry of an initializer list, in a function or at file scope, is now one
`table-element` mutant with every bit of its value flipped (within 8, 16, 32 or 64 bits).
- Proved on a scratch copy with the very test program the chat wrote in the person's run:
  22 of 23 killed (it was 10 of 21), accepted.
- Why not leave table entries out of the sample: a mistyped table entry is exactly what a
  translation gets wrong. The check should ask "does the test reach this entry", and a flip
  asks that of every reader of the entry, mask or value.
- Why not lower the threshold for generated code: the judge would then pass weaker test
  programs everywhere to excuse its own unfair question in one place.
- Cost: units with tables draw other mutants than before. `bench check --replay`, run the
  same afternoon: all 100 cases score as recorded and no recorded try changed because of
  the flip. It did show that the bench's records are behind twice over, from before that
  day: the compiler and macOS were updated since September's scores, and one September try
  (case 017, a test program refused three times) is accepted by the judge as it has been
  since 2026-10-27, when it began planting a zero as well as n+1. Both are bookkeeping to
  redo on a quiet machine (the kickoff has the steps).

**4. A "no test program can check it" answer binds only under the rules it was given
under.** The answer about `u-scanners` came after the check had refused two test programs:
it was about the check of that day. A test-program try now records `driver_rules` (2 since
decision 3), and an answer given after refusals binds only while the rules are the same. An
answer that was the model's first (lz4's `u-bench`: nothing had been refused) is about the
piece and keeps binding.
- Rejected: forget every such answer whenever the judge changes. It would reopen `u-bench`
  on a finished project for no reason.
- The weak point, known: someone must raise the number when a rule changes. A comment at
  the mutation operators asks for it; nothing enforces it.

**5. An accepted piece whose check is only behind the program reads `✓ done · re-check
due`, not `⚠ needs attention`.** Since the link rule a piece's check is built with the
pieces it calls and the pieces its C needs, so every Accept leaves others behind; a run
cures it with one Re-check at its end (true only since the next day: until faaaf5f that
Re-check picked pieces by the features rule alone and took nothing in a project without a
features file; the third real run showed it, and "behind" is now one rule that knows both
reasons). The warning sign on pieces the run had just accepted
read as a failure (the person sent the screenshot). They count as in Rust, as the command
line's own summary always counted them; the cause reads "a piece it is checked with
changed", because `u-node` does not call `u-html`. Any other cause keeps the warning.

**6. The report of a run is the cockpit's own record, beside its diary.** The design had "a
small `harness` command writes it". The run's facts (the reasons, the time, the usage)
exist only in the cockpit; a command taking them as arguments would be one nobody types and
a second writer of the same thing. `migration/build/plan-run.json` holds the last run,
written whole at each piece's outcome; the card "The last plan run" opens by itself when a
run ends on its own, never over the person's keys; a record with no end means the cockpit
ended while the run was on, and the report says so.

## 2026-12-10 — What the third real run showed: one Re-check for everything behind, the model's own words on a piece not moved, a stream a piece is handed, tables the harness should carry

**What happened.** The person's third "Run the plan" on cmark, the chat on Fable, with the
build of the evening before (so none of this day's fixes): 2 hours 23 minutes, $81.77, ten
pieces. Eight accepted with no key press (`u-scanners`, `u-inlines-references`, `u-cmark`,
`u-render`, `u-commonmark`, `u-latex`, `u-man`, `u-xml`: 3 to 23 minutes and $2.38 to
$13.41 each); two not moved (`u-houdini_html_u`, `u-blocks`) and the run went on both
times; the first real run to end by itself. Claude Code compacted its conversation twice
(on `u-inlines-references`, seconds before its green, and on `u-blocks`) and the run went
on both times: the fix of the day before, seen on the real thing. cmark stands at 15 of
the 18 pieces that can move, with `u-utf8` green and waiting for the person's Accept.
Both failures were traced to the harness, not to the chat. Each fault got a decision.

**1. "Behind" is one rule, with or without features, and a run on offer comes before any
Re-check.** Before the run the cockpit asked "Re-check u-node with the judge?" and then the
same for `u-iterator`: two dialogs between the person and the run they came for. And the
Re-check a run makes at its end did nothing in a project without features, though the
entry of the day before said it would.
- A piece is behind when its features need a re-check, or when it is accepted, its verdict
  is green, and that verdict is out of date only because a piece it is checked with changed
  (`status::needs_recheck`). The command line's `verify --behind`, the cockpit's menu item
  and Next step, and a run's end all read that one rule.
- With a run on offer, the tool row's Next step is the run; the run re-checks what is
  behind when it ends. Why: an accepted piece whose partner changed is a fact about the
  program, not about features; and the person should be asked once.
- Proved on a scratch copy of the finished project: four pieces re-checked by one command
  in 28 seconds, all green, no features file. Not yet seen on the person's own project.
- Left: when the person chose to accept by hand, the Re-check is in the menu only while a
  run is on offer.

**2. A piece not moved keeps the chat's last words.** `u-houdini_html_u` read "the chat
ended its reply before answering", and nothing on record said what the chat had been
saying when it ended. The cause had to be dug out of Claude Code's own files: the answer
is one large table, the chat reached its output limit and copied the table wrongly.
- The diary now gets the chat's last words on a piece (up to 600 characters) before its
  "was not moved" line, and the two reasons where the chat itself chose to stop carry a
  short quote (up to 120). Why: the report has to teach the cause without anyone opening
  another program's files.
- Left: a chat that writes more than 2 MiB on one piece can lose them.

**3. A piece the model says it cannot translate is not moved for the model's reason, never
for an exit code.** `u-blocks` read "its Rust was not made (the command ended with exit
10)". The record held the real reason all along: the model had answered, in the form the
rules give it, that the piece reads a `FILE *` with `fread` and the rules allowed it no
way to. It was right, and it pointed at a gap in the harness.
- The reason now reads "the model answered that it cannot translate it — it said: “…”";
  the diary keeps the model's reason whole; the piece's card has the line "The model's
  reason: …". A recorded outcome (red, blocked, cut short, wrong form) wins over a bare
  exit code, which remains only when nothing better is known.
- Why: a refusal must offer the way out, and here the way out was in the model's own words.

**4. A piece may read from a C stream it is handed, and gets nothing more than that.** The
gap of decision 3. A unit whose C calls `fread`, `fgetc`, `getc`, `fgets`, `ungetc`,
`feof`, `ferror` or `clearerr` may declare those eight in `ffi.rs`; its request alone
gets a `[STREAMS]` section; every other request is byte for byte what it was.
- Why C's own functions and not Rust's: the stream belongs to the caller and its position
  and buffer live inside the C library. Rust's own file reading cannot read it, and the
  caller must find the stream exactly where the C would have left it.
- What does not come with it: opening a file, standard input. The Rust can reach no more
  of the outside than the C piece does. None of the eight is in a capability class of the
  judge, so the screen on the model's reply is the gate, and a test fails if one is ever
  added to a class.

**5. The test program of such a piece must make a stream, in memory.** Found while reading
the diff of decision 4: the test program the run had accepted for `u-blocks` calls
`cmark_parse_file(stdout, …)`, with a comment that its own output is the only stream it
holds. The reading loop was never run by the judge, and the mutation step (13 of 20
killed, enough) did not notice.
- For a unit that reads a handed stream and has no file grant, the test program may call
  `fmemopen`, `fclose`, `ftell` and the eight reading functions, and it must call
  `fmemopen`: a test program that feeds nothing checks nothing. Its request gets a
  `[DRIVER STREAMS]` section; a validation made before, for those units only, reads out
  of date; `DRIVER_RULES` goes to 3.
- Why memory and not a file: nothing for the sandbox to open, and the file grant is not
  widened for a piece that opens no file. A unit with the file grant changes in nothing:
  it can already write a file and open it.
- Known limit: a stream of no bytes cannot be made this way on this system.
- Built the same day (an Opus builder; 4d51d48 and 578c57e). The rule and the list of
  eight live once, in harness-core, and both the translate request and the test-program
  side read them; the record of a validation made this way ends with the entry `driver
  streams: made in memory`, and one made before reads out of date for those units alone
  (`state status` marks it: "made before test programs could make streams"). Found and
  fixed with it: a piece with earlier Rust tries and a test program out of date was told
  to migrate again, which the chat refuses; its Next step is now the test program.
- Because the judge's own run uses the same shape check, an ACCEPTED piece that reads a
  handed stream and whose test program never made one is refused at its next re-check and
  is no longer counted as done. That is the honest result: such a piece went green
  without its reading ever being run. On the person's cmark no accepted piece is in that
  state (`u-blocks`, not yet moved, is the only piece marked).
- The refusal sentence is written with a colon, not a dash: what a check says is handed
  to the model in plain ASCII, and a dash would be dropped.
- Left: on Linux, a strict C99 build hides `fmemopen`; nothing here was run on Linux.

**6. Data that can be copied mechanically is carried by the harness, not written by the
model: proved, to be designed.** `u-houdini_html_u` is a table of some two thousand
entries with a few lines of logic. Asked to write it out, a model spends its whole answer
copying and can miscopy. On a scratch copy: the arrays of plain integer literals were
turned into Rust `static` arrays by a script, left out of the request with one paragraph
saying they are provided, and the model wrote the logic only. The request fell from 182
KB to 34 KB, the answer was 5 234 bytes, and the judge said green on the first translation
in 7 seconds, all eight checks.
- Decided: build it, after a design at high effort (the points to settle are in the
  kickoff). Not covered by it: `u-utf8`, whose bulk is a generated `switch`, code and not
  a table.
- Why prove first: the person's rule. One afternoon's spike showed the saving and that the
  judge needs no change to accept such a piece.

**7. While a piece is re-checked, the pieces checked with it stay calm.** The person
re-checked `u-node` by hand after the run; for the nine seconds it took, its three
partners read "⚠ needs attention" (their screenshot). A piece due a re-check was calm only
while its partners were due one too; a partner in the middle of its own re-check was
neither. A partner a harness command is at work on now counts as calm.

**8. An answer is turned down as "not complete" only when the file really was escaped, or
a comment really stands in for code.** Found by the first answer of the proof of decision
5: refused before the judge ran, because the test program of a Markdown parser holds
`&amp;` in its test inputs. Counted on the person's cmark: 11 of its 66 recorded model
turns were refused on form, all 11 by this one rule, and all 11 were false alarms (ten for
`&amp;`, `&lt;`, `&gt;` as the program's own text in files with 95 to 495 such characters
of their own; three for the words: "what the block parser needs from the rest of the
program", `show("chain unchanged", …)`). Eight of them were in the third run, each a file
of about a thousand lines written twice. The benchmark's one recorded refusal of this kind
was a false alarm as well ("R/G/B pass through unchanged").
- An entity now counts only in a file that has no `<`, `>` or `&` of its own left once
  the escapes are set aside: that is what an HTML escaper leaves, and no real source file
  looks like it otherwise. The four phrases count only in a comment line that also holds
  an ellipsis. `// ...` alone is refused as before.
- Why it is safe to be this narrow: the rule never decided whether Rust is right; it only
  gave an early, cheap reason. A file with code really left out fails its build, its
  exports check or the judge, at the same cost of one turn. A false alarm cost a turn
  every time and had nothing to find.
- The frozen system prompts still tell the model that these words and entities anywhere
  make the reply invalid. They are left as they are: changing them changes every
  question's key, and with it every recorded answer. The model avoiding the words does no
  harm; when it does not, the answer is now judged.
- Bookkeeping this leaves for a quiet machine: the benchmark case `colourblind_lib`
  recorded a refusal that would now pass, so its replay will differ from its record.

**9. A lint attribute before an allowed item of the foreign block is read past.** The
first Rust answer of the same proof was refused for `#[allow(non_upper_case_globals)]`
written on the declaration of `cmark_strbuf__initbuf`, a variable the refusal's own
sentence named as allowed; accepted pieces had happened to write the attribute on the
block. The screen now reads past `#[allow(…)]` holding lint names only. Every other
attribute keeps its item refused, `#[link_name]` above all: it would bind an allowed
name to any symbol of the C library, and tests hold that line.

**The proof of decisions 4, 5, 8 and 9, on a scratch copy of the person's cmark, answered
through the Opus hand-off.** `u-blocks`, the largest piece (1 375 lines of C): its new
test program green on the second turn (1 574 lines, 17 streams made in memory into
`cmark_parse_file`, mutation 13 of 20, 138 127 bytes of output); its Rust GREEN ON THE
FIRST TRANSLATION (1 840 + 261 lines; all eight checks: the test program's 138 127 bytes
identical, the whole program identical on its three samples, sanitizers clean; the
judge's run 16 seconds). The morning's real run had spent 31 minutes and $16.48 on this
piece and not moved it. Three of the four answers in the proof were first turned down by
a harness rule that had nothing to find, which is how decisions 8 and 9 were found.

**Where cmark's model turns went, and a question it raises.** Of the 66 model turns stored
in the person's project, 35 were green and 21 were answers a harness rule turned down
before or instead of the judge: 11 by decision 8's rule, 2 by a rule fixed the day
before, 2 on `u-blocks`'s Rust (decisions 4 and 9), and 6 test programs refused for
calling functions of other pieces (`cmark_node_new`, `cmark_strbuf_init`, …) to build
their inputs. Not decided: whether a test program may call the functions of the pieces
its piece is already linked with. Both builds under comparison hold the same other
pieces, so a difference in output would still come from the piece under test. It is a
change to a rule of the judge, to be designed at high effort.

**What a run costs, and the order from here (proposed, not yet agreed).** $81.77 for ten
pieces took the Fable week from 26 % to 33 %. Open with the person: whether the "Run the
plan?" dialog names the model, offers a cheaper one and says the likely cost. The person
asked how this becomes usable by others; the order proposed is in the kickoff: finish
cmark; the price before a run; a third program started cold with every wall counted (the
number of harness fixes a new program needs is the measure, and it has to reach zero);
what the person is handed (the whole program checked on real inputs, the count of what
the compiler cannot check, a folder that builds with `cargo build`); other people
(install, a check-up, Linux, a stranger); Rust that reads like Rust throughout.

**Not seen on a real run yet:** the pause at the usage limit; the report card on the
person's screen; the one Re-check on their own project.

## 2026-12-11 — Tables carried by the harness: the design

**Context.** Decision 6 of 2026-12-10 proved the idea on a scratch copy and left the design
open. The design was made on 2026-12-11 from a map of the code as it is (where the request's
C is assembled, which files of a piece's crate the harness owns, what binds a try to its
files) and handed to an Opus builder the same day. This entry is the design; an as-built
note follows it once the build is in and proved on `u-houdini_html_u`.

**1. Exact or nothing.** A table is carried only when the conversion is provably exact;
everything else stays in the request as it is today. A table is a file-scope `static const`
array, one dimension, of a fixed-width integer type, whose initializer is nothing but
integer literals (a leading minus allowed), all of which fit the Rust type, with the
declared size equal to the count. Refused, each on purpose: a file that does not parse
cleanly; a definition inside a preprocessor conditional or a function; `long`, `unsigned
long` and `size_t` (their width depends on the platform); `char` with a value above 127
(its sign depends on the platform); designators, nested braces, names, casts; two tables
of the piece whose names differ only by case; a `#define` anywhere in the piece's files of
the table's name, of `static`, of `const` or of a word of its type.
- Why not strings and arrays of structs now: the case in hand is integers, and each
  further kind needs its own proof of exactness. The person's rule: prove, then widen.
- Why not a non-`static` table: its name is a symbol other pieces link to, and the Rust
  then has to export it; a different change.

**2. 512 values or more.** Counted on what is at hand: the test programs' largest integer
table has 259 values, the person's lz4 128, cmark has many of exactly 256 (one entry per
byte value) and four above a thousand (the two entity tables and the two case-folding
tables). A table of up to 256 entries is a few lines a model copies well, and the request
stays whole; above that the copying becomes the answer. 512 keeps every recorded answer,
fixture and id in the repository as it is, and takes the four that matter.

**3. Where they live: a third file of the harness's own, `src/tables.rs`.** Like `lib.rs`
(and `sys.rs` of a file piece) it is written by the harness whenever the crate is, and a
try stays exactly `logic.rs` and `ffi.rs`. `lib.rs` gains one line, `mod tables;`, only for
a piece that has tables. The names are the C names in upper case, `pub(crate) static`, used
as `crate::tables::NAME`. The file begins with its format number and allows unused items,
so an older Rust of the piece that carries its own copy still builds beside it.
- Why not appended to the model's file, as the spike did: the try's own files would then
  hold text no model wrote, and a hand edit would open 125 KB of numbers.
- No new field in a try's record: the candidate's digest already covers every file under
  `src/`, so a try is bound to the tables it was judged with.

**4. What the model is shown.** In `[C SOURCE]` the values are replaced by
`/* N values not shown */`; a `[TABLES]` section, present only for such a piece, names each
table's Rust path, type and count, its C declaration and its first six values, and says
they are provided and not to be written. The hash that binds a try to its C stays over the
real bytes. The test-program request hides the values the same way.
- Why the test program is not shown them either: the Rust table can no longer differ from
  the C's, so a test need not catch a wrong entry; it has to exercise the logic. For the
  same reason the mutation step no longer plants a bug inside a carried table.
- Watch: if a test program made without the values turns out weak on a real piece, show
  them in that request again (one line).

**5. A hand edit.** `tables.rs` must be what the harness writes; `lib.rs` may be either
form, because a piece accepted before this change (cmark's `u-utf8`, whose case-folding
tables are large) has the old `lib.rs` and no `tables.rs`, and must stay editable. Nothing
rewrites an accepted crate: such a piece keeps passing its re-checks as it is.

**6. Known and left.** A "Make faster" or "Modify" of a Rust that carries its own copy of
the tables shows that copy in the request and gets it written out again; a table inside a
function, or one behind `#if`, is not carried; an `.inc` file is not searched for places to
plant a bug at all (true before this change too: only the piece's `.c` files are); if the
table file's format ever changes, a replay of a try recorded under format 1 needs the old
writer kept (the first line of the file says which).

**7. A try an earlier chat left gets a key to press (built and on main the same day).**
The person's screen showed `u-houdini_html_u` "waiting for your answer" with a Next step
naming `…/traces/chat/<key>.response.json` and "run the same migrate command again". Nobody
at the cockpit has that answer to write. For a try a chat asked for that no chat is
answering now, the Next step reads "Drop the try an earlier chat left unfinished, then ask
again — press Space", and Space opens the Drop dialog. A try the command line left keeps
its file and its command, which is how the hand-off is answered here.
- Left for a builder: the row and the title still say "waiting for your answer" of such a
  try; and one step would do where there are now two, since the chat's same ask resumes a
  try it asked for. A run does not take such a piece; whether it should, with a guard
  against paying twice for a piece no model can answer, is open.

**As built and proved (2026-12-11, a857865d).** Built by an Opus helper from the design
above, reviewed line by line, all checks passing here (scan 110, llm 299, oracle 567, cli
154, mcp 96, cockpit 749 tests). No existing request fixture, pinned digest or recorded id
changed. The rule is `harness-scan/src/tables.rs`; harness-llm now depends on harness-scan
(no new outside crate).
- *The proof, on a scratch copy of the person's cmark through the Opus hand-off:* the old
  unanswered try set aside; the new request for `u-houdini_html_u` is 40 KB where it was
  182 KB, with both tables named in `[TABLES]` and their values hidden; the answer is
  4,571 bytes (3.8 KB of logic); the judge said green on the first translation, all eight
  checks (119,682 bytes of test-program output identical, the whole program identical on
  its three samples, the memory checkers clean). The crate holds `tables.rs` (150 KB) and
  the `lib.rs` that declares it. An independent reading of the C file and of `tables.rs`
  found both tables identical, 2,125 and 20,220 values. Against 25 minutes, $13.71 and no
  result on the person's third run.
- *Where the build corrected the design:* the design said the bug-planting step could look
  for tables in the piece's `.c` files alone, because a narrower list could only carry
  fewer tables. That was wrong: the checks for a `#define` or a second table of the same
  name look across files, so leaving files out can carry more. The step now reads the same
  files the request shows.
- *Added by the build, each on the safe side:* a `typedef` in the piece's files of a word
  of the table's type refuses it (a header's own `typedef unsigned char uint8_t;` too); a
  C name of underscores only is refused; the cockpit's card says "Tables: 2 copied from
  the C by the harness (22,345 values)" under "Where it stands".
- *Known and left, beyond point 6:* a table in a header with an include guard sits inside
  `#ifndef` and is not carried (likely the first thing another program will want; the
  whole-file guard is a case that can be recognised exactly); a size written as a macro
  name (`table[TABLE_SIZE]`) is not carried; a `-D` on the compiler's command line is
  never seen by the rule; a hand edit refuses a `tables.rs` that is not today's text, so
  the day the format changes that check must also accept the old writer's text.

**Seen on the person's own project on 2026-12-11:** the one Re-check for everything behind
(10 pieces, green, 59 seconds); cmark at 16 of 18.

## 2026-12-13 — The whole program on many real inputs: `harness inputs check`

**Context.** The person asked where the tool falls short. One answer was measured the same
hour: a script outside the product ran cmark's all-C program and its program with all 18
movable pieces in Rust on the project's own 708 test examples and five whole files, in
five output formats and five option sets: 17,825 runs, all byte for byte identical. The
product itself checked three generated samples. On the person's own project the same day,
`u-houdini_html_u` went green in their chat on the first translation with the tables
carried by the harness (55 seconds, $1.03, against 25 minutes, $13.71 and nothing).

**Decision.** The product gets the check as a command of its own, `harness inputs check`
(built by an Opus helper, b8b8f370, reviewed, all checks passing). It builds the all-C
program and the program as it stands and runs both on up to 2,000 inputs in every way the
program is set up to run: the whole-program flags, and each features scenario that takes
an input. The inputs need no setup: the three built-in samples, then the files under the
tool's `inputs/` folder, then every file of the project up to 1 MiB. Each run goes through
the scenario runner, so everything printed and written is compared, in the sandbox. A run
the C program cannot finish, or on which the C disagrees with itself, is a skip and never
a difference. For the first difference the piece is named, by linking each Rust piece's C
back in turn. The report is `inputs-check.json` in the tool's ledger; it changes no
piece's status.
- Why any file is a fair input: the C program is the reference, so a strange input can
  only show a real difference, never a false one.
- Why not on every verify: thousands of runs per piece per re-check; it is a check of the
  program, run when asked.
- Found by the build: a new name in the ledger's folder locked the project to every
  command until it was added to the list of the ledger's own names.

**Proof.** On the scratch copy of the person's cmark: 123 runs with no setup, all agreeing;
with the 708 test examples copied into `inputs/`, 831 runs, all agreeing.
- *The ways matter as much as the inputs.* cmark has no features file, so those 831 runs
  were one way each (`cmark FILE`, HTML). With a features file of 25 scenarios (five
  output formats, five option sets) the same command ran 21,606 runs (831 inputs, 26
  ways) in 11 minutes on a busy machine: all agreeing. A project without a features
  file is checked thinly, and nothing on screen says so yet.
- *It finds a planted bug and names the piece.* One byte changed in `u-houdini_html_e`'s
  Rust (`&gt;` written as `&Gt;`): on 60 inputs, 30 of 1,560 runs differ, exit code
  red, and "It goes away when u-houdini_html_e is C again": the right piece of 18,
  found in a minute. The piece and the report were put back.

**Left, each waiting for a real case.** How a piece is repaired from a difference (most
likely the failing input becomes a features scenario, so the piece's own verify sees it);
the cockpit row "Real inputs" (next to build); a word on screen when a project has no
features file, and how long a run will take (an estimate from the first runs); inputs
the chat extracts from a project's own test files; generated variants of inputs; the project's other programs, its test
executables, linked with the Rust pieces, which is what a library needs; a change to the
C alone does not make the report read out of date.

## 2026-12-13 — The finish line is within reach: cmark built by cargo alone, by hand

**Context.** The end-state design has been open since 2026-10-21: the piece holding `main`
stays C, and nothing hands the person a Rust program. With all 18 movable pieces of cmark
in Rust on the scratch copy, the question could be answered by building instead of
planning.

**The spike (scratchpad, nothing in the product).** One new crate, `cmark`, with the 18
pieces' crates as path dependencies exactly as the harness wrote them (each is already
`staticlib` and `rlib`), a `use <piece> as _;` line for each so the linker takes it, and
`main.c` written by hand as `main.rs`: about 200 lines, the standard library for
arguments, files and output, and unsafe only for the ten calls into the pieces' C-shaped
functions and one `strerror`. `cargo build --release`, no C compiler, first try: a 576 KB
`cmark` that links only the system library. Against the all-C program: 17,775 runs (711
inputs, five formats, five option sets) byte for byte identical, and the same for
`--version`, `--help`, a bad format, a bad width, a missing width, an unknown option, a
missing file and input on stdin.

**What this settles.**
- The pieces need no change to become one Rust program: they already call each other
  through C-shaped functions that Rust can link as well as C could. The "combined crate"
  is one small crate that depends on them.
- The piece holding `main` is a translation like any other; what differs is its judge.
  No test program can call `main`; the real-inputs check is its judge (the all-C program
  against the cargo-built one), with the features' wrong-input scenarios for the paths
  that end in an error.
- What the person is handed can be a folder: a cargo workspace with the pieces' crates
  and the program's crate, built by `cargo build`.

**Open, for the design.** Where that folder lives and when it is written (an export
step, or kept current in the ledger); the rules for a model-written `main.rs` (where
unsafe may be, how the pieces' functions are declared so a wrong signature cannot pass);
what compares the cargo-built program with the C (the real-inputs check takes a third
program, or the cargo build replaces the mixed one once every piece is in Rust); a
project that is also a library (cmark's `libcmark` and its C API); programs whose `main`
file holds more than `main`; the C compiler's `-D` flags and generated headers (the
version text came from a generated header and was typed in by hand here). The Rust still
reads like C inside; that is a later stage and is said to the person as it is.

## 2026-12-13 — The program's start in Rust: the design

**Context.** The spike above, and a second one the same hour: the same hand-written Rust
with `main` kept as a C-shaped function (`#[no_mangle] extern "C" fn main(argc, argv)`
in a program crate marked `#![no_main]`) is also identical to the C on 17,775 runs and
on the error paths. A map of the code showed where the piece holding `main` is refused
today (migrate's first check, the planner, the status words, the cockpit) and that
nothing in the judge can take a crate without a test program or a crate that depends on
other crates.

**Decision.**
1. *A piece like any other, with two differences.* The model writes the same two files
   (`logic.rs`, safe; `ffi.rs`, the C-shaped door, which exports `main`). The
   differences: its crate is the program (a binary that depends on every other piece's
   crate by path), and its judge is the whole program, not a test program.
2. *What the harness owns.* The crate's `Cargo.toml` (the binary named as the program
   is, one path dependency per accepted piece, nothing else) and its root `src/main.rs`
   (`#![no_main]`, the same two `mod` lines a piece has, one `use <piece> as _;` per
   piece so the linker takes it). Both are written fresh by the harness before every
   build, for where the crate stands: they are never a reason to refuse.
3. *When it may move.* Last: when every other piece of the tool is in Rust and the
   whole-program check is on. Otherwise the refusal names the pieces still C.
4. *Its judge.* Cargo builds the program, with no C compiler. It is compared with the
   all-C program on the three samples, on every scenario of the features file (the
   ones without an input too: they are how a bad option or a missing file gets
   judged), and on real inputs through the real-inputs runs (200 inputs at most in a
   verify, every way; the full check stays its own command). One check for the samples
   each, one per scenario, one for all the real-input runs together.
5. *The other pieces are judged as before*, with the C `main` and their Rust: wherever
   the accepted pieces are built and linked into the mixed program, the piece holding
   `main` is left out. The real-inputs command takes the cargo-built program as "the
   program as it stands" once `main` is accepted.
6. *It goes behind when any piece's Rust changes* (its verdict binds every piece's
   digest), and a re-check runs its judge again.
7. *Why `main` stays C-shaped.* The model's task is the one it already does 18 times
   on cmark; the pieces' rules for the C library, streams and printed output apply
   unchanged; the program starts and ends through the C library exactly as the C did
   (signals, exit codes, flushing), which is what the judge compares.

**Built in three tasks.** The judge and the program crate (verify on a hand-placed
crate); then migrate and promote for it (the request, the candidate, the hand-off);
then the cockpit's words and steps, and a folder the person is handed (an export).

**Known and left.** A wrong signature in `ffi.rs` for a piece's function is caught only
by behaviour, the same standard the pieces' own doors have. A tool with a piece that
stays C (no test found, blocked) cannot reach this stage: a mixed cargo-and-C build is
not designed. A project that is also a library (cmark's `libcmark`) gets no C-facing
library crate yet. Speed is still measured on the C `main` with the Rust pieces. The
Rust still reads like C inside.

**As built and proved, the judge (2026-12-13, 6bcb15a7 and b4d83ad0).** The first task is
on main: the kind `program-differential`, the program crate with the harness's two files
written fresh before every build, `harness verify` on the piece holding `main`, the
piece left out wherever the others are linked with the C `main`, and the real-inputs
command taking the cargo-built program once the piece is accepted (naming it when the C
`main` with every piece's Rust agrees with the C).
- *Proof on the scratch copy of cmark*, with the spike's Rust cut by hand into `logic.rs`
  and `ffi.rs` and three lines added to the plan: `harness verify u-main` GREEN in 176
  seconds: three samples, 25 scenarios, and 5,200 real-input runs (200 inputs, 26 ways)
  agreeing; status set to verified; the program in the piece's crate folder links only
  the system library and runs.
- *Where the build corrected or added to the design.* No capabilities check on the
  program (that check reads a library's undefined symbols, and a linked program has
  none): what the program's start may do is held only by what the runs show. No
  `sys.rs` for it: it uses Rust's standard library for files and streams. The built
  program is copied to where the mixed program stands so the samples and scenarios run
  it unchanged.
- *Seen on the proof and not designed yet: the program's name.* The binary is named
  after the file that holds `main` (`main` for cmark's `src/main.c`), because that is
  the only name the harness has. The folder the person is handed needs the real name
  (`cmark`): asked once when the folder is written, with a sensible default.

**As built and proved, the model writes it (2026-12-13, 84d7869a, 084fb86e, 97f1e120).**
`harness migrate` and `harness promote` take the piece holding `main`.
- *What the request says.* A `[PROGRAM]` section stands where the test program's
  sections stood, and overrides three sentences of the frozen system prompt for this
  piece only: the crate is a program, `std::fs` and `std::process::exit` may be used,
  and `ffi.rs` may call into `logic.rs` and the other pieces as often as the C does. No
  C library function may be declared; the other pieces' functions are declared in one
  `extern "C"` block exactly as given. One line was added after the first read of the
  section: the C library's text for an error number is what `std::io::Error` prints
  before its ` (os error N)` ending (the model used exactly that).
- *What else moved.* The scan of forbidden names has a program form. The driver binding
  of this piece is the empty string. Its crate digest leaves out the two files the
  harness writes (their text depends on where the crate stands, so a promote into
  another folder must not change the digest). Migrate writes the plan's oracle entries
  itself. Refusals, each with the way out: the whole-program check off, another piece
  still C, the wrong kind. `harness gen-driver` refuses the piece: it has no test
  program.
- *Proof on the scratch copy of cmark, no hand-written file.* Six scenarios of wrong
  use were added first (help, version, a missing file, a bad format, a bad width, an
  unknown option), so the error paths are judged and not only the normal output; all
  18 pieces re-checked green on the 31 scenarios. Then one `harness migrate u-main
  --provider external --promote`: one request of 39 KB, answered by an Opus subagent
  from the request alone with 12 KB of Rust in two files; green on the first turn (3
  samples, 31 scenarios, the real inputs), promoted and verified, 331 seconds.

**As built and proved, the folder the person is handed (2026-12-13, 4ef7e894).**
`harness export --to <dir> [--name <program>]` writes a cargo workspace: the program's
crate under its real name, each piece as a plain Rust library under `pieces/`, a README
that says what was checked and what the folder is not (not idiomatic Rust, not reviewed
by a person), the project's licence files, and a marker listing every file it wrote.
- *Safety of the writing.* Everything is assembled and built in the ledger's build
  folder and compared with the all-C program on the three samples before anything is
  copied out. It refuses a folder inside the project, a link, a non-empty folder that
  is not an earlier export, and any file in the way that it did not write. A second
  export removes only the files the marker lists, never through a link, and leaves
  everything else (cargo's `target/`, a person's notes).
- *It refuses a program that is not finished:* the start not accepted, any piece
  behind, the whole-program check off. The name is asked for when the file holding
  `main` is `main.c`; names cargo or a file system would trip over are refused.
- *Proof.* On the scratch copy: the folder written in 3 seconds; `cargo build
  --release` there, from nothing, builds 19 crates in about a second into one program
  that links only the system library; identical to the all-C program on 17,775 runs
  (708 test examples and two documents, 25 ways) and on eight wrong-use command lines.
  After the full real-inputs check of the finished program (21,606 runs agree) a second
  export into the same folder put that line into the README.
- *Seen and left.* One compiler warning shows when the folder is built (an unneeded
  `unsafe` block in a model-written piece). The map does not know the program's real
  name. A library-facing crate (cmark's `libcmark`) is still not made.

**A weakness the proof found: the judge trusted cargo's timestamps (2026-12-13).** A
piece's file was put back from a copy with its old date; cargo kept the library built
from the other bytes, and the judge tested that build while recording the digest of the
bytes on disk. Here it gave a red on a right piece; the other direction would give a
green for Rust that was never tested. The harness's own promote cannot reach it (it
stages into a fresh folder), a restore from a backup can. The rule from now on: the
judge builds from the bytes it records, whatever their dates. *Fixed (3b315776,
2026-12-14):* a stamp of the harness's own in each target folder holds the digest of
every crate built there; when a crate's digest differs from the stamp, or there is no
readable stamp, cargo is made to rebuild that crate with its own clean command, at the
one place the judge runs cargo. The stamp stays in place when nothing needs
rebuilding, so two runs at the same moment cannot disturb each other. Proved on the
case that showed it: a changed byte with an old date is judged red, the right bytes
put back with their old date are judged green.

**As built, the cockpit and the last steps (2026-12-14, 38ad5eb4, 651cd4f2, e818c7e1).**
- *The last piece in the cockpit.* While another piece is still C the piece holding
  `main` reads "moves last (the program's start)" and its card names what is in the
  way; with every other piece accepted it reads "ready — the last piece" and goes like
  any piece, without the test-program step; accepted, the tool's line reads "Done —
  every piece is in Rust; the program builds with cargo alone". The builder's version
  let a plan run take the start only when it was alone; changed before it was pushed,
  because the person's rule is that a whole program runs in one go: a run now takes
  the start after the pieces it moves, and passes it over with a plain line when a
  piece before it was not moved.
- *What only a real project showed.* On the finished scratch project the Inputs row
  said "run again" although nothing had changed: the report lists every piece
  including the start, and the cockpit compared it with the list a mixed build links,
  which leaves the start out. Fixtures built by hand in tests did not show it; a
  headless look at a real finished project did, in a minute. Kept as a habit: every
  cockpit change for a new state is looked at on the scratch project before the
  person is told to pull.
- *The export remembers.* A record in the ledger (folder, name, date, each crate's
  digest) lets the next export need no arguments and lets the status say "written
  to …", "changed since: …" or "that folder is no longer there". One rule added in
  review: a record alone never decides where files are written. A bare export reuses
  the recorded folder only while that folder still holds this program's marker;
  otherwise it refuses and says what to type. The ledger travels with a project, so a
  record may come from another computer.
- *Writing the program from the cockpit (640a669d, 496c7b0e).* A "Program" row after
  Inputs, one act behind a dialog that shows the folder and the name and lets each be
  changed in a one-line field. Two things decided in review. The act's ending words
  put the outcome first and carry no second clause, because at 80 columns the status
  line keeps what follows the last "; " and cut exactly the part that mattered. And
  nothing on screen says "export": the person reads "written to a folder".
- *A check-up before anything else, `harness doctor` (b8b61d08, 4a28f6f3).* Step
  three of "usable by others" is that starting is easy: a stranger missing the C
  compiler, its memory checks or the Rust toolchain should learn it in seconds, with
  the line to type, not in the middle of a run. The rule that shaped it: every probe
  goes through the harness's own runner, so a green check-up means a real run finds
  the same tools; and it builds and runs only a few lines of its own, so it needs no
  permission to run unboxed where there is no safety box. Whether the other two
  programs are the same build is told by file dates for now; an identity built into
  the three programs is the honest way and is not built.
- *One run to the end (2c629bf6, 7b0c5901).* The person's rule is that a whole
  program runs in one go. A plan run that accepts its pieces goes on to the
  real-inputs check and the written folder by itself. The run may write outside the
  project only to the folder its opening dialog named: that sentence is the consent,
  the code checks it was really shown before it writes, and a folder changed later is
  not written to by the run. As built, the outcome is said on the run's card and not
  only on the end line, because at 80 columns the end line is cut before it.

## 2026-12-14 — The first program never seen: cJSON, run cold

**Context.** Step two of "usable by others" is that the tool works on a program it has
never met, with nobody helping. The person said yes to cJSON. The run is done the way a
stranger would do it, and every place it stopped is treated as the tool's fault, not the
project's. The kickoff holds the run's state and the full list of what a stranger would
have hit; this entry holds what was decided because of it.

- *The scan missed the program's start, silently (4a3bd18a, 701f7326).* cJSON writes
  `int CJSON_CDECL main(void)`. The parser read that as two things and no function
  was recorded, so the plan had no piece for the start and the program could never
  have been finished; nothing said so. Two decisions. The fix is narrow: the two
  halves are joined only in the exact shape the parser leaves, so an ordinary
  declaration is never mistaken for a function. And the silence is treated as the
  worse bug: the map already knows, from the compiled objects, which functions each
  file really defines, so the scan now says which ones it did not find, and the plan
  and the status say when no piece holds the program's start. The scan can be wrong
  again on some other shape; it can no longer be wrong quietly.
- *Accept finds out how the program is run by running it (33297c82, 273fb91a).* The
  whole-program check was off until the person added two lines to a file by hand,
  and they learned that at the very end. Accept now builds the C program and runs it
  on the check's three samples in the safety box. One rule decides: the check turns
  on by itself only when every sample ends well and at least one prints something,
  because a C side that ends badly makes every later check red and a program that
  prints nothing gives the check nothing to compare. Otherwise the check stays off
  and the line says what the program said and what to type. Left open on purpose:
  changing the flags does not make earlier verdicts out of date; accept names the
  pieces to check again.
- *A reply may be longer than one answer.* cJSON is one file of 3,206 lines. Measured
  on the person's cmark, the Rust for a big piece is about one and a half times the
  C, so this reply is about 120 KB: more than a chat model can put in one tool call,
  and more than twice the answer size the tool's own settings ask an API for. Until
  now such a piece simply could not be answered (chat) or ended "truncated" after
  the money was spent (API). Decided: length is the tool's problem, not the user's.
  In the chat the answer may come in parts, held in memory by the chat's server and
  joined exactly (being built). For an API the tool will ask for the rest when a
  reply stops at the cap, inside the provider layer so that the record of a try
  still holds one request and one whole reply (designed in the kickoff, not built).
  Not decided: whether a repair should be allowed to answer with edits, not whole
  files; the cost of cJSON's repairs will say.
- *What a time-out does not say.* The first test program for cJSON ran for ever, and
  the only evidence given back was "timed out after 120s". The model found the cause
  by reading (a comparison that doubles its work at each of 1,000 levels), but said
  one line more, the last thing the program printed, would have made it certain. To
  build: a stopped run gives back the end of what it printed.
- *cJSON is a library and the finish line is a program.* The run uses a small program
  that links the library. A library's owner wants a Rust crate with the same C
  interface that their own tests link and pass; that end does not exist and is the
  design to make after this run.

**As run (2026-12-14).** The run reached the end the same day, in four model answers
(the test program twice, the library's Rust once, the program's start once), each
written from the request alone with nothing compiled. The library's 3,206 lines came
back as 103 KB of Rust that was green on the first answer: 79 exported names, 111,633
bytes of test output identical to the C. The written-out folder builds with cargo
alone and prints the same 873 bytes as the C built from the untouched clone.

What the green does not say, recorded so it is not forgotten: the accepted Rust never
gives memory back and keeps its state per thread, where the C frees and has one state
per process. The model said why itself: cJSON hands its structs to callers, safe Rust
cannot follow raw pointers, and the rule that keeps `unsafe` in a thin shim left it no
other way. The judge runs one thread and has no leak check on a Mac, so it cannot see
either. Decided: a green verdict will carry notes, in plain words, for the compromises
the tool can recognise in the Rust it accepted; whether to forbid them, or to give such
a piece a place where `unsafe` is allowed and counted, is a trade-off to put to the
person with a real case in hand, and this is the case.

**The revision, tried the same day (the person: "go with your recommendation").** Asked
the way a person would, with a reviewer's note, the model answered once and the judge
passed it on the first turn. Within today's rules it frees every string and buffer
where the C does and keeps its state once per process; it cannot free the nodes
themselves (one `unsafe` step, which neither file may hold), so it reuses them, and
memory stays bounded by the most nodes alive at once. So the rules are not the wall
they looked like: the first answer took the easy way, and nothing told the person.
Decided: (1) the tool shows such compromises on a green verdict and offers the
revision, with the note written by the tool, as it does for speed; the person decides
(trade-offs go to the user). (2) No new rule in the request for now: it would change
every piece's request, and one case is not evidence that it does no harm elsewhere.
(3) A counted place for `unsafe` helpers in the shim stays an open option for the
person; this result did not need it.

## 2026-12-15 — A revision the judge passed breaks the library's own tests: what the judge cannot see about memory

**Seen.** The outside question was asked for the first time: does a project's OWN test
suite pass on the Rust? cJSON has 163 test cases in 21 programs. 55 of them reach into
`cJSON.c`'s private functions (every test includes the C file itself through
`tests/common.h`), so they test the C whatever is linked; the other 107 use the public
interface and were built against the Rust as a static library, with a stand-in for
`common.h`, and run in the sandbox (`~/code/ruharness-test-downloads/cjson-libspike/`,
`scripts/all.sh` repeats it).

- The first Rust (the one accepted on 2026-12-14, which keeps its memory) passes all
  107, the ten cases of `cJSON_Utils.c` (still C) running on top of it included.
- The revision of 2026-12-14 (asked for with a hand-written note; the entry above
  called it the better answer) and a second revision made today from the tool's own
  note (`--steer-worth-knowing`, built this morning) were both passed by the judge on
  the first turn. Both crash three of the test programs and print wrong text in
  others: 95 of 107 as whole programs, and not the same cases from run to run.
- One cause. Under the rules the Rust may not call C's `free`, so to release a string
  it must know what it handed out: both revisions keep a table of every block, by
  address. cJSON's header lets the caller release a printed string with plain
  `free()`. The table then still holds that address, and the next block the system
  puts there is freed while in use. With every `free(` in the tests turned into
  `cJSON_free(`, both revisions pass everything.
- Why the judge passed them: its test program releases only through `cJSON_free`, so
  it never does what the tests do; the whole program on 229 real inputs did not hit it
  either. The first Rust is right by being simple: it never touches a block again, and
  on these systems Rust's own allocator is C's, so the caller's `free` just works.

**What this changes.**
1. The entry above concluded "the rules are not the wall they looked like". They are,
   for memory that crosses to the C side: within them a model can release memory only
   by keeping a record of it, and that record is wrong the moment the C side frees
   something itself.
2. The offered revision was asking for exactly that. Decided, and at a builder the same
   day: the tool no longer asks a model to release memory. The note it writes covers
   state kept per thread only, and tells the model to leave memory as it is; the memory
   finding stays as information and says why no revision is offered; a revision that
   stops keeping memory (a person can still ask for one with their own note) is shown
   with a caution. The README's journey picture no longer accepts a revised try.
3. The judge needs a second witness, and the project has one: its own tests. They
   found in a second what 111,633 bytes of generated test output did not. "Run the
   project's own tests on the Rust" becomes a step to design (the finish line a
   library needs, asked for on 2026-12-14), with what this run showed it takes: the
   map already lists the 21 test programs, but not that they include the C file, not
   their data files, and the project's build statement (make) does not build them; a
   test that includes the C file cannot judge the Rust until it is given the header
   instead. The same question is being asked of cmark, a program whose tests are
   scripts that take the program's path.
4. The real fix for memory is to let a piece use C's own allocator, through a module
   the tool owns and writes itself, the way pieces that read standard input already go
   through one (2026-11-28). Then what the Rust hands out can be freed by either side,
   no record is needed, and nodes can be freed too. Being proved by hand on cJSON
   before anything is designed (`cjson-memspike/`): a Rust that passes the judge's
   test program, the 107 cases with plain `free()`, and gives all memory back. What it
   does to the promise that the model's Rust holds no `unsafe` (it can then free
   twice, and only running it will show) is the trade-off to put to the person with
   that result in hand. This is the "counted place for `unsafe`" left open on
   2026-12-14, made concrete.

**Rejected.** A rule in the note alone ("keep no record of memory handed out"): the
judge still could not see whether the model kept it. Keeping the offer and trusting
the green: two of two were wrong. Telling the generated test program to release
memory in every way the header allows: worth doing when that request is next changed
(it changes the request of every such piece, so not without runs), but it is a
model's choice each time, and the project's own tests are not.

**cmark, asked the same question the same day.** The program as it stands (C `main`
with the 18 Rust pieces; `~/code/ruharness-test-downloads/cmark-ownspike/`,
`scripts/all.sh` repeats it) passes cmark's own tests exactly as the C does: the 652
examples of the spec, 20 of smart punctuation, 36 regressions, the 579 checks of
`api_test` (linked against the Rust pieces with no library C at all), and, on a shared
library made of nothing but the 18 Rust pieces, the spec again, the 652 round trips
and the status tests. Beyond the suite, every example run thirteen ways and all 2,125
entity names print the same; no leak, no crash, the same peak memory. ONE test fails:
of the 27 pathological inputs (made to catch work that grows with the square of the
input), "unclosed `<!--`" takes 6 to 12 seconds where the C takes 0.07, past the
script's limit, and five more are 4 to 99 times slower though they pass.

One cause, in one piece: the scanners. The C program hands a scanner a pointer into
its text, and the C scanner stops at the first byte that cannot match. The Rust's
shim, to give safe Rust a slice, first walks to the end of the text on every call (22
of its 23 functions), and the parser calls a scanner at every `<` or `[`. The output
is identical, which is all the judge compares, and the real inputs it runs are small.

What it shows:
- The project's own tests are a second witness for a program too, and they include
  something the judge has no notion of: a time limit.
- The tool's own Speed measurement sees it once it is given such an input, and names
  the piece by itself: on a scratch copy (`cmark-speed/`) with a 0.6 MB file of
  unclosed comments, "the program as it stands … 50.1× as slow: CPU 2.61 s against
  46 ms", "u-scanners … 50.5× as slow", the other 17 pieces at the C's speed, and
  ordinary text (the spec fifty times over) 3.9 % slower. So the gap is not the
  measurement, it is that nobody is told to measure a hard input: the project's
  pathological tests are exactly the workloads a Speed file should start from.
- "Make it faster" was then asked for the way a user would (`--steer-speed`, the note
  written by the tool from that measurement); its answer and what the judge, the
  measurement and cmark's own test say of it are recorded in the kickoff.
- Like the memory case, the cause is the shape the rules give the shim, not a
  careless translation: a third thing a tool-owned module could give safe Rust is a
  C string read as it goes, with no walk to its end.

**The speed revision, judged the same day.** On the scratch copy the tool wrote its
note from the measurement, a model answered from the request alone, and the judge
passed it on the first turn. Accepted there and measured again: the scanners piece
went from 2.02 s to 36 ms on that input, the C taking 32 ms. The model found the
cause without being shown the input (the shim counting the whole remaining text
before each call) and fixed it inside the rules: the piece's own entry point, which
knows the text's length, now runs the scanner directly on it, and the shim is
unchanged. It also said what would have pointed it there sooner: the note's list of
usual causes is all inner loops, and this was work per call that grows with the
input. Built the same day: when a workload is at least five times as slow, the note
says so first ("look first for work that grows with the size of the input and is
done again on every call … in ffi.rs too"). So the whole loop exists and works:
a hard input, the Speed measurement naming the piece, Make it faster, the judge,
the measurement again. What was missing was only the hard input. cmark's own tests,
run again on the program with the revised scanners, pass in full: the pathological
ones 27 of 27, no case more than twice the C ("unclosed `<!--`" 0.087 s for the C's
0.079), and not one difference in any example.

**The memory module, proved by hand the same day** (`cjson-memspike/`,
`scripts/all.sh` repeats every check; the crate is in its `crate/`). A Rust cJSON
written under today's rules plus one module the tool would own (`cmem.rs`, 303
lines, nothing about cJSON in it: C's `malloc`, `calloc`, `realloc`, `free` declared
once, and safe items over them):
- the judge's test program prints the same 111,633 bytes as the C, plain and under
  the sanitizers; `test.c` the same 873;
- cJSON's own 107 cases pass in each of 20 runs with plain `free()`, the ten of
  `cJSON_Utils` on top included, and under the sanitizers;
- memory comes back: after one document of 200,000 items the C and this Rust give
  everything back, where the accepted first Rust keeps 88 MB in 1.2 million blocks;
  after 100,000 rounds of parse, print, edit and release the `leaks` tool counts 0
  leaks (189 blocks alive at exit, the C 203);
- with a caller's own allocator installed, every allocation and release goes through
  it in the C's order with the C's sizes (19,760 and 17,798 lines, identical);
- no `thread_local!`, no leak, no table of addresses; `logic.rs` still compiles with
  unsafe code forbidden; and it is faster: 1.3 times the C's time on that loop where
  the first Rust takes 2 times.

What the module gives safe code: a block of bytes it owns (given back when dropped,
or handed to the C side for good), a value placed in C memory as a struct the C side
may free, a C string field, the caller's two allocator functions, and a list of
"blocks to give back" that `logic.rs` fills and only the shim may carry out after the
call. One place in cJSON needs a release in the middle of a call (it frees an old key
and then allocates the new one; done after the call, the order differs from the C in
196 lines of the hook trace), and for that the module has one safe-looking release.

What it costs, said plainly: the word `unsafe` stays out of the model's `logic.rs`,
but whether a release is right is decided there, and the compiler cannot check that.
Ten deliberate mistakes were tried: two do not compile; of the eight that do, the
tool's test program catches six (some only under the sanitizers, and one only it
catches), cJSON's own tests catch four, the two leaks are seen only by counting
hooks or the `leaks` tool, and a mistake where no test goes is caught by nothing.
The accepted first Rust already carries most of these risks in kind (its shim turns
any C pointer into a reference that lives for ever, and its safe code already calls
a caller's `free` function), so the module adds less risk than it seems to, and
removes the reason for the table of addresses that broke.

Not decided here: building it. It changes what "the model's Rust holds no `unsafe`"
promises, which is the person's to weigh (2026-12-14, "a counted place for
`unsafe`"). My recommendation to them: build it as a second tool-owned module beside
the one for streams, given only to a piece whose C takes memory from C's allocator
and hands it across its interface (the scan already lists those calls), together
with two things that make the judge see what it cannot see today: the test program
built with the Rust is run under the sanitizers too (today only the C side is), and
the request for a test program asks it to release memory in every way the header
allows. Pieces already accepted stay as they are.

**The narrowed offer, tested the same day.** With the build that asks about state per
thread only, `--steer-worth-knowing` on the same cJSON piece wrote a note of 610 bytes
(share the state; leave the way memory is taken, kept and released exactly as it is),
one Opus answer came from the request alone, and the judge passed it on the first turn
(try `a-bce791056b8a` in `cjson-steer`). The tool's own line after it was right: the
revision still keeps memory, and (the model could not finish what was asked under the
rules: one pool of released nodes stays per thread, since a node's links are `Cell`s
and sharing them needs an `unsafe impl Sync`) still keeps some state per thread. Then
the outside check (`cjson-libspike`, now four attempts, `scripts/all.sh`): cJSON's own
107 public cases pass in every one of 20 repeated runs and one at a time, cJSON_Utils
10 of 10 on top of it, the print-twice-then-`free()` program finishes. So the fault
of the two earlier revisions is gone with the request that caused it.

One thing more was measured, because this revision is about threads: a C program of 8
threads, each parsing, editing, printing and deleting its own documents 3,000 times
and freeing printed text with plain `free()`, 10 runs each. The C: 10 of 10, 0.058 s.
The first Rust: 10 of 10, 0.043 s. The revision: 10 of 10, correct every time, and
1.19 s, twenty times the C: every allocation and lookup queues at the same few
program-wide locks. With one thread it costs nothing that the tests notice. The judge
does not measure this (it runs one thread), so the tool now says it: in the cockpit's
dialog before the revision is asked for ("With several threads at work at once, the
revision can run slower."), in full on the dialog's card, and on a line after a green
revision made from the tool's note ("worth weighing: one copy shared by every thread
sits behind a lock, so a program that works on several threads at once can run slower
with it"). Not done, and not planned: telling the model how to share (a lock per part,
or state that needs no lock); the first Rust's per-thread state is a fair answer for a
library whose callers set its hooks once, and the person chooses.

**The first slice of "own tests", built the same day.** `harness build --to <folder>`
writes the all-C program (`c/<name>`), the program as it stands (`as-it-stands/<name>`)
and each Rust piece's static library in link order (`as-it-stands/lib/`), built by the
same code the real-inputs check builds them with, into a folder outside the project
under the rules `export --to` follows; it compiles and links only. With it a person
runs their project's own tests twice, by hand, and compares; the page
`docs/topics/own-tests.md` says how, with the two findings above as the reason. The
tool running those tests itself stays to design.

**The older boundary check, tried on the accepted pieces the same day, and a
correction to my recommendation.** The judge has an opt-in check from the benchmark
days (`[unit.oracle] boundary = true`, docs/ORACLE-HARDENING.md B): the test program
linked with the Rust, under AddressSanitizer, with each object the C is handed
replaced by a guarded copy sized exactly as the C uses it. Turned on for each
accepted piece of cmark and cJSON on scratch copies (`boundary-spike/`, `all.sh`,
`results.txt`): it found NO fault in any accepted Rust, and it mostly cannot run
there. It passes on 4 of cmark's 18 (buffer, two escapers, cmark; weakly: most
objects are checked only as wholes), and on 13 of cmark's and on cJSON's library
piece it fails on the C side, before the Rust is looked at: the C keeps a pointer
it was given (a node keeps its allocator), a copied root breaks a linked tree, the
C frees the object it was handed, the test program calls the piece from inside a
call, the measuring run is too slow or too large, a piece takes no pointer at all.
A C-side failure still turns the piece red and takes its accepted state away, so
turned on by default it would un-accept 14 good pieces. Small faults of the check
itself, noted and not fixed (it is opt-in and no mapped project uses it): a return
type written `CJSON_PUBLIC(void)` is not read as returning nothing
(`crates/harness-scan/src/interface.rs`, `returns_void`), so the wrapper does not
compile; "no pointer to guard" is a red result where "does not apply" would be
right; only the second measuring attempt's reason is said; the key is ignored
without a word on the piece holding `main`.
So the sentence above, "the test program built with the Rust is run under the
sanitizers too", must not be read as "turn the boundary check on". What was proved
by hand on cJSON is plainer and enough: the same test program, linked with the
Rust, built with the sanitizers and run on the same inputs, with no guarded copies.
That is what a memory module would need, and it is still not built.

**Revisit when.** The person has answered on the memory module; the own-tests step
is designed.

## 2026-12-15 — The memory module is built: a piece whose C uses C's allocator may give memory back through it

**Decided by the person** (evening, after reading the trade-off in the entry above: the
word `unsafe` stays out of the model's code, but whether a release is right is decided
there and only running shows it): "go ahead and build it".

**What is built** (in three parts; the first two at builders as this is written):

1. *Who gets it.* A unit whose C calls C's allocator, read from the scan's facts as
   the file grant reads its calls: `malloc`, `calloc`, `realloc`, `free`, `strdup`,
   `strndup` (`harness_core::grants::memory_grant`). The scan cannot tell whether the
   memory crosses the piece's interface, so the rule is the wider one and the request
   says what the module is for: memory that crosses goes through it, everything else
   stays ordinary Rust. The piece holding `main` never has it, as with files.
2. *What a granted piece's new attempt gets.* The harness-owned `src/cmem.rs` (the
   text proved by hand, 303 lines over C's `malloc`, `calloc`, `realloc`, `free`:
   `Allocator`, `Block`, `place`, `CText`, `Released`, `finish`, `release_text`), one
   more line in the harness-owned `src/lib.rs`, and a `[MEMORY]` section in the
   request, which lifts two rules for that unit (a wrapper may return
   `cmem::finish(logic::f(...))`; a `pub fn` may return `(value, cmem::Released)`).
3. *What the judge adds.* For a candidate that holds `src/cmem.rs`, one more check,
   `sanitizers-rust`: the same test program on the same inputs, linked with the Rust,
   built with the sanitizers. AddressSanitizer replaces the allocator for the whole
   process, so a block given back twice, used after its release, or never from C's
   allocator is caught although the Rust itself is not instrumented. A failure goes
   back to the model in its repair turn. Leaks are not reported (macOS cannot; kept
   the same elsewhere for now).

**Accepted pieces stay as they are.** The module goes to NEW attempts only (a first
translation, a revision). An attempt recorded before has no `src/cmem.rs`: it is
verified, replayed, promoted and hand-edited exactly as before, its bytes unchanged,
and it gets no new check.

**Rejected.** *Asking the person per piece* whether it may have the module: a question
a person who is not a programmer cannot answer, and one more press on every piece.
*A narrower rule* ("only when memory crosses the interface"): the scan cannot see it;
guessing wrong leaves a piece with no way to give memory back. *The older boundary
check as the witness*: tried the same day, it cannot run on most real pieces (entry
above). *Letting `logic.rs` call `free` itself*: the proof's shape, where `logic.rs`
lists what to give back and only the shim carries it out, made two of ten planted
mistakes impossible to compile.

**Not built yet, in order.** (a) The offer: on an accepted piece whose Rust keeps
memory and whose C has the grant, "worth knowing" should offer the revision again
(today it says the tool offers none), with a note that asks for memory to be given
back through the module. (b) The test program: for a granted unit, ask it to release
what the unit hands out in every way the header allows (plain `free()` included). (c)
Saying it on screen: a piece whose Rust uses the module says so where "worth knowing"
is said, so the trade-off stays visible piece by piece. (d) A switch to refuse the
module for a whole project: not planned until someone asks. (e) The proof with the
tool's own words: cJSON revised from the request alone, judged, then its own 107
cases, the plain-`free()` program, the thread test, memory after a large document,
and its time beside the C.

**Revisit when** (e) has run: if a model cannot produce a correct cJSON from the
`[MEMORY]` section alone, the section is what to change first, not the module.

### The proof with the tool's own request, the same evening

Run on a scratch copy of cJSON (`cjson-mem`) with the build of that evening. `harness
migrate u-cJSON --from <the accepted try> --steer "<a hand note in the words the offer
now uses>"` wrote a 223 KB request holding `[MEMORY]`; an Opus stand-in answered it
from the request alone, without compiling anything. **Green on the first turn**: every
check, `sanitizers-rust` included ("asan+ubsan clean with the Rust linked"); 2,779 lines
of `logic.rs` with no `unsafe`; no `Box::leak`, no address table, no `thread_local!`.

Checked from outside the tool afterwards (`cjson-memproof/`, `scripts/all.sh`,
`results/summary.txt`; no `leaks`, no debugger):

| | C | the first Rust | the new Rust |
|---|---|---|---|
| cJSON's own cases that can run against a separate library (97) and cJSON_Utils (10), 20 runs | all pass | all pass | all pass |
| a printed string freed with plain `free()`, 2,000,000 rounds | right | right | right |
| 8 threads, text right; time | 0.060 s | 0.048 s | 0.060 s |
| blocks outstanding after 20 documents of 200,000 items (counting functions installed) | 0 | 0 | 0 |
| memory still taken after the same without installed functions | about the input | about 96 MB more | about the input |
| time, one thread, parse and print | 1 | 2.04 times | 1.27 times |
| AddressSanitizer on its own tests | clean | clean | clean |

**What is not clean, said as it is.** (1) Not call for call on one path: when growing
the print buffer fails in `cJSON_PrintBuffered`, the C calls the caller's free
function once more with a null pointer and the Rust does not (4 lines of a
19,760-allocation trace; harmless for any correct free function). The tool's test
program does not walk that path, so the judge could not see it. (2) The process is
larger: after 20 large documents its peak is 1.46 times the C's (230 against 158 MiB),
although nothing is kept. Two guesses were measured and ruled out (taking new blocks
with `calloc` in place of writing zeros: no change; growing by a new block and a copy:
10 MiB less after 20 documents, 7 MiB more after one), so the module's code stayed as
it was. The cause was found later the same night, by counting every allocator call from
inside the test program (`cjson-memproof/scripts/bigsizes.c`, `results/sizes.txt`):
for one document of 200,000 items the C makes 1,400,002 allocations; the Rust makes
those and, from Rust's own allocator, 800,002 more small ones (the copy it makes each
time it reads a C string, `CText::to_vec`) and one buffer that doubles up to 16 MiB:
the list of blocks to give back after the call (`cmem::Released`, 8 bytes a block,
1.4 million blocks when a whole document is deleted). All of it is given back; what
stays larger is freed memory the system's allocator keeps. It levels off: at 100 and
200 documents the C's peak is about 340 to 360 MiB and the Rust's about 440 to 480.
Two things follow, neither changed yet. A caller who installs its own allocator
functions sees every block the C would take, but not these extra ones, which go to
`malloc` directly. And the module could cost less: a list kept in small pieces
instead of one growing buffer, and a way to read a C string without copying it.

**What the stand-in had to guess, and what was changed for it.** That `Allocator` and
`CText` are `Copy`; whether a block of 0 bytes may be asked for; what `into_text` does
to a block; whether `from_raw` takes a null pointer: the items' first lines now say
each. The revision note told the model to "say which rule stopped which part" while
the output format forbids any prose: the note now says where (a comment at the top of
`src/logic.rs`).

**Built the same evening, after it.** (a) the offer: kept memory can be asked for on a
piece with the grant (`worth_knowing::memory_granted`), with its cost said before and
after ("the compiler cannot check that each release is right; the judge runs the test
program under a memory checker with the new Rust linked, which sees what that program
does and no more"); the old caution is said only when the new try holds no module.
(b) the test program: `[DRIVER MEMORY]` for a granted piece (release every way the
header allows, hand in malloc'd blocks, go on using the piece after releasing, and
where the caller can install its own functions count blocks and bytes with them).

**A second, independent answer, through the tool's own offer** (`cjson-mem2`, `harness
migrate u-cJSON --steer-worth-knowing`: the note the tool writes, both kinds asked;
another stand-in, from the request alone). The judge first sent it back for a reason
that was the judge's own fault: its two private statics came out of the compiler
named `…E.0.llvm.<n>` (split into parts, then made reachable from another codegen
unit), and the symbol-set check took them for exported names. Fixed in
`crates/harness-oracle/src/symbols.rs` (the shape of a Rust-mangled name allows a
numeric part before `.llvm.`); with it the same answer is green on the first turn.
Outside, the same checks as the first: all of cJSON's cases and the plain-`free()`
rounds pass, 8 threads at the C's time (0.050 s against 0.059 s for the C built
`-O2`), 0 blocks outstanding, 1.29 times the C's time; and this one follows a
caller's allocator **call for call**, byte for byte the C's trace (19,760
allocations, 17,798 releases, the `free(NULL)` included). Its process is as large
as the first answer's (1.46 times the C's peak after 20 large documents), so that
cost comes with the approach, not with one answer's code (the cause is above).

**Still open.** A test program that makes an installed function FAIL at its Nth call
would walk the out-of-memory paths (finding (1) lives there); not asked for yet,
because no generated test program has been read under the new section. The on-screen
line for a piece whose Rust uses the module ((c) above). Finding (2) already
reaches a user who measures: the Speed measurement records each workload's memory
beside its time (information only); whether a much larger process should be said as
a trade-off the way a slow workload is, is not decided.

**Revisit when** a second library has been through it (cmark's `u-cmark` is the next
piece with the grant), or a generated test program under `[DRIVER MEMORY]` has been
read.

### The second library, and the module's second version (2026-12-16)

**The second library.** cmark has one piece with the grant, `u-cmark` (`src/cmark.c`).
A new try of it on a scratch copy (`cmark-speed`, `harness migrate u-cmark --retry
--no-promote`, a stand-in from the request alone, try `a-9b8924d1ccfb`) is green on
the first turn, the memory-checker run with the Rust linked included. So the grant
does not break a piece of another shape. But the answer went around the module, and
it was right to: that piece does not build things out of memory, it IS the wrapper
around the allocator (`xcalloc`, `xrealloc`, and a table `{xcalloc, xrealloc,
free}` that every other piece calls through). The first version had nothing to
resize a block the C side hands in, and no way to name C's own `free` by address.
The stand-in used `std::alloc::System.realloc` with a made-up layout, which is what
the piece's accepted Rust already does, works by how Rust's standard library happens
to be written on Unix, and passes the judge. Its `free` listed one block per call
in a `Released`, which took a list from Rust's allocator at every release.

**What the cJSON measurement said** (`cjson-memproof`, "Round 5" in
`results/summary.txt`; variants of the second answer, nothing else changed):

| | C | first version | list in pieces | and strings read through one buffer |
|---|---|---|---|---|
| peak after 20 large documents | 158 MiB | 230 | 176 | 176 |
| peak after 100 | 428 MiB | 651 | 441 | 441 |
| allocator calls for one document | 1,400,002 | 2,200,004 | 2,202,356 | 1,402,357 |
| largest block | 8.6 MB | 16.8 MB | 8.6 MB | 8.6 MB |
| CPU time | 2.13 s | 2.79 (1.31x) | 2.79 (1.31x) | 2.61 (1.22x, within the noise) |

Every check is the same for all of them (cJSON's cases, the allocator trace byte for
byte the C's, nothing outstanding, the memory checker clean). The larger process was
the one growing list; the extra small blocks cost a little time and no size.

**Decided: the module's second version.** (1) `Released` keeps its first 4 blocks in
place and the rest in pieces of 510 addresses, each dropped once its blocks are given
back: a release of one block takes no memory, a release of a million never moves a
16 MiB buffer. The blocks are still given back only after the call (that is what
lets safe code list them). (2) For a wrapper piece: `cmem::resize_raw(p, len)`, C's
`realloc` on a block the caller hands in, called by the wrapper in `src/ffi.rs`
beside its one call into the logic; `cmem::C_MALLOC` and `cmem::C_FREE`, C's own
functions by address, for a table the C fills with them. Freeing a pointer handed in
stays a `Released` of one block: one way to release, not two. (3) `CText::len`,
`eq_bytes`, `read_into`: reads of a C string that copy nothing or reuse one buffer.
The measured gain is small; they are in because the code showed what the benchmark
does not walk: a lookup by key copied every key it compared. (4) The request says
all three, and that the allocator is reached through the module only; the reply
screen refuses `std::alloc`, `core::alloc` and `alloc::alloc` on a piece with the
grant, so the way around that the judge cannot see is closed in words. (5) The
first version's text is kept by its digest: a try recorded under it is replayed on
it.

**Not decided, found on the way.** The request does not say how C's `abort()` is
written (`std::process` is refused, so models silence the panic hook and panic,
which ends the same way), nor where a `static` C function used as a callback goes
(models write a private `extern "C"` function in `src/ffi.rs`). Both worked twice;
neither is written down for the model.

**The generated test program, read the same morning.** A stand-in wrote a new test
program for cJSON under `[DRIVER MEMORY]` (scratch `cjson-mem`, try `d-0c7a37973f73`,
778 lines; green on the second turn: the first hung in the C's own `cJSON_Compare`
on a 1000-deep tree of objects, which compares every member twice per level). It
runs its cases under five set-ups of the allocator, prints the counts after each,
and hands the library nodes and strings it took from `malloc` itself. Run outside
against every library (`cjson-memproof`, "Round 6"):

| test program | first Rust (keeps memory in its own tables) | first module answer | second module answer |
|---|---|---|---|
| the older one (before the section) | same output as the C | same | same |
| the new one | 14 lines differ, and it crashes in 9 of 18 runs | same | same |

So the section does what it was written for: the older program cannot tell that
Rust from the C, the new one can (that Rust prints an empty string for a value the
caller allocated itself), and the judge agrees (`verify` of it with the new program
is red at the comparison). What the new program still cannot see is the first
module answer's skipped `free(NULL)` on an out-of-memory path: its allocator never
fails and its release function does not count null pointers.

**Decided: the test program is asked for both.** `[DRIVER MEMORY]` now says: the
counting release function counts its calls with a null pointer too, and further
cases make the installed allocation function return NULL at its Nth call, for
several N, never a call whose result the unit's source does not check (the C would
fault there, which is no difference to find). Rejected: asking for every N (the
output limit), and leaving out-of-memory paths to the person's own tests (the
skipped call was found by a hand-written trace program, not by the tool).

**The second version, answered by a model on both libraries (the same day).** Each
a stand-in from the tool's request alone, each green at the judge on the first turn.
cmark's allocator piece (`cmark-speed`, try `a-95b328ea5391`): `Block::calloc(..)
.into_raw()`, `cmem::resize_raw` and `cmem::C_FREE` in the table, no `std::alloc`.
cJSON written from scratch (`cjson-mem2`, try `a-23306c1aae92`, 2,511 + 486 lines;
my brief told that stand-in to follow the C's allocator calls exactly, null releases
included, which is a little more than the request says). Outside
(`cjson-memproof`, "Round 7"), against the C and the first-version answer:

| | C | first version's answer | this answer |
|---|---|---|---|
| cJSON's own cases, plain `free()`, 8 threads, memory checker | pass | pass | pass |
| allocator trace against the C | | byte for byte | byte for byte |
| peak after 20 / 100 large documents | 159 / 428 MiB | 231 / 651 | 176 / 442 |
| allocator calls for one document | 1,400,002 | 2,200,004 | 1,402,358 |
| CPU time | 2.13 s | 2.82 (1.32x) | 2.04 (0.95x) |

So with the second version the Rust is the C's size within a tenth and no slower
than the C on this loop, with nothing kept and every release where the C makes it.
One oddity, not a fault: it takes one 64-byte block once per process and keeps it
(most likely the system lock behind a Rust `Mutex`, made at its first use).

**The test program under the new rule, written by a model and run (the same day).**
A stand-in wrote cJSON's test program from the tool's request (`cjson-mem`, try
`d-67c249b7a487`, 897 lines; my brief warned it of calls whose cost grows fast, which
is more than the request says). The tool passed it against the C on the first turn.
It counts releases of a null pointer and makes the allocator fail at every Nth call
of two scenarios. Outside (`cjson-memproof`, "Round 8"):

| Linked with | Output against the C's | Memory checker |
|---|---|---|
| the answer that skips a `free(NULL)` after a failed grow | 8 count lines differ (`nullfree=1` for the C, `0` for it) | clean |
| the first version's answer that makes the call | identical | clean |
| the second version's answer | identical | clean |

So the fault the earlier test program could not see is now seen, by the counts
alone, and the two right answers are not disturbed. The very first Rust of cJSON
(before the module) also prints the C's output under this program, though it failed
the one before it on values the caller allocated: this program's cases of that kind
do not reach what the other one's did. NOT LOOKED INTO; a test program is one
model's choice of cases, and two of them see more than one.

What this stand-in said the request leaves open (not acted on): a symbol it must
call that no header declares has to be declared in the program, against "everything
except main is static"; whether a failed request counts in the bytes asked for;
which ways of releasing are allowed for a block from the unit's own allocation
function while hooks are installed; who owns the text of a string reference; and
that the reply limit pulls against the coverage asked for (897 lines was what fit).

**Revisit when** a piece whose out-of-memory paths differ from cJSON's meets the
rule (cmark aborts instead of returning NULL), or a test program under it cannot
be made to fit the reply limit.

## 2026-12-16 — The review of where we stand, and the first changes from it

**Why.** The person asked for a review by a separate agent: where to improve, the pain in
the workflow, slow steps, context, scaling, dead code, structure. A Fable lead with seven
Opus readers read the project without building anything and wrote
`docs/reviews/2026-12-16-where-we-stand.md`. Its eight main points and its order of work
("What I would do first") are adopted as the plan; `docs/NEXT-SESSION.md` carries it.

**Decided and built the same day** (each by an Opus builder from a brief, the diff read
before it was taken):

- **The kickoff is one page.** At most 150 lines; `devtools/gates.sh` prints its length. The
  kickoff of 2026-10-21 to 2026-12-16 (2,634 lines, about 200 live) is kept whole in
  `docs/history/`. The pre-push checks, which lived in a session's scratch folder, are
  `devtools/gates.sh`. The no-debugger rule is in `CLAUDE.md`, the one file every helper is
  given. *Turned down for now:* an ideas file, until each idea in the old kickoff has been
  checked against the code.
- **Accepting a try deletes the build folder of every try of that piece** (`harness promote`,
  the automatic accept of a green `migrate`, a recovered promotion; `delete_try_builds` in
  `harness-core/src/adopt.rs`). Sources and records stay; the piece's own build folder stays,
  because every later check links it. *Turned down:* a general clean-up command with storage
  settings. *Found, nothing to fix:* a piece's library is on disk twice because cargo copies
  instead of linking on macOS; the two files most likely share their blocks.
- **The judge times each check, beside the verdict and never in it** (`harness-core/src/
  timings.rs`, `OracleStrategy::verify_timed`). One line on a terminal (`verify: took 12.7 s:
  features 5.9 s, whole-program 4.8 s, differential-driver 0.7 s, the rest 1.3 s`), nothing
  under `--json`, and `timings.json` in the piece's build folder. A verdict stored with and
  without timing is the same bytes. FIRST NUMBERS (zopfli, one piece): the whole-program check
  builds the C program twice (1.1 s and 1.0 s); a test program is validated in full twice,
  6.6 s and then 5.7 s where it now lives, and about 80 % of each pass is the trial changes.
- **`harness doctor` says who writes the Rust**: the chat (`claude` found), an API key (the
  variable is set; its value is never shown), a providers file (its profiles; nothing
  contacted), or nobody yet. A note, never a failure: the exit status is unchanged. With no
  tool missing and nobody found, the last line no longer says "ready to migrate" and names
  the three ways. The command line's hints say "piece" and "test program" and show
  `--provider <name> --model <model>`. `docs/topics/models.md` has "Without Claude Code".
  *Turned down:* failing the check-up when nobody is found (the hand-off always exists);
  changing what is recorded when `--model` is left out (`claude-sonnet-5`: it is part of the
  request's key).
- **What the request left out.** C's `abort()` is written `std::process::abort()`: the request
  says so, the reply screen lets it through on a try whose first request carried the sentence,
  and the judge's capabilities check puts exactly that function in no class for every piece
  (it ends the process, which a panic already does; whether it ends where the C does is the
  comparison's business). A `static` C function handed out by address is a private
  `unsafe extern "C" fn` in `src/ffi.rs`. A symbol the test program must call that no header
  declares gets a plain declaration in the test program. The test program's contract is sent
  once per request, not twice (9,831 characters down to 6,850). *Turned down:* a foreign
  `extern` block declaring C's `abort` (foreign blocks stay refused); a capability class
  "abort" granted only when the C calls it.
- **A test program's output arrives line by line**: one tool-owned C file, linked into every
  build of a test program the judge makes, sets stdout to line-buffered before `main`. The
  bytes are the same; a hang or a crash now shows every complete line printed. Never added
  to a build of the project's own program; the time-out words say which kind of run it was.
  *Turned down:* asking the model to call `setvbuf` (not among the calls a test program may
  make, and existing test programs would not get it).

**Proved by a model, the same day** (build of c2132903; each answer by an Opus stand-in from
the request alone; the brief added nothing beyond "answer this request"):

- *cmark's `u-cmark`* (scratch copy `cmark-speed`, try `a-c137bca46d59`): green on the first
  turn, every check passing, the capabilities check included ("no capability beyond the C
  unit's"). The Rust writes `std::process::abort()` at both places the C calls `abort()`,
  after printing the C's own message, and `xcalloc` and `xrealloc` are private
  `unsafe extern "C" fn` in `src/ffi.rs` without `#[no_mangle]`. What the stand-in said it
  had to guess: whether `xrealloc` falls under the callback sentence or the "a C wrapper
  calls `cmem::resize_raw` itself" sentence (it applied both, which is right), and that the
  request shows `&raw const` only where it needed `&raw mut`.
- *A cJSON test program* (scratch copy `cjson-mem`, try `d-6e96c4562576`, not put in place):
  green on the second turn. It declares `cJSON * cJSON_Duplicate_rec(const cJSON *item,
  size_t depth, cJSON_bool recurse);` once, plainly, and the shape check passed on both
  turns. 124,429 bytes of output, 17 of 18 trial changes caught.
- *The line-by-line change earned its place in the same run.* The first turn never finished.
  The evidence the model got back: "timed out after 120s; 69694 bytes of its output had
  arrived by then, ending: … `nest n=1001 obj=0 len=2002 ok=0 err=1000` (its output arrives
  line by line, so it had printed no complete line after that)". From that and the C in the
  request the stand-in named the cause: `cJSON_Compare` checks an object both ways and
  recurses at each, so a 1,000-deep object costs 2 to the power 1,000 calls. It kept the
  deep case without the compare and added compares at depths 1, 2, 8 and 14.

**Seen in that run, not fixed:** answering the second turn of a hand-off judged the first
turn's test program again, and waited its full 120 seconds again, before it took the answer.
A resumed hand-off should not pay an earlier turn's time-out twice (an open item).

**Two more changes from the review, the same day:**

- **A translation whose reply cannot fit the reply limit is refused before it is sent**
  (`harness-cli/src/reply_size.rs`; the "make it faster" check shares its counting). The
  piece's Rust is estimated from its own C files, headers left out: 1.0 to 1.7 times the
  characters (the accepted pieces of a real project), a token 3 to 4 characters. When even
  the fewest tokens are over `max_tokens`, nothing is sent or recorded and the message
  gives the size, the limit, the setting, the file and a value that fits (the most, rounded
  up to a multiple of 4,096, at most 65,536), or says the piece is too large for any reply
  with a limit. When only the most are over, one warning line and the run goes on. Never
  for the hand-off, a replay, or a "make it faster" try (its own check). A reply that was
  cut short now adds one line: the setting, the file, twice the limit. *Found:*
  `max_tokens` is part of a request's key (the key is a digest of the whole request) and of
  what a replay compares, so a new default would make every recorded try read as "changed
  since" and orphan every waiting hand-off. *Decided:* the default stays 8,192; the message
  is the fix. *Turned down:* a larger default (a model whose own ceiling is lower refuses
  the request outright).
- **A test program is checked in full once, not twice** (`check_in_place_timed`,
  `harness-oracle/src/validate.rs`). The second full pass, where the test program now
  lives, existed since September with no written reason. The one thing it protects, found
  by reading and then shown by a test: `#include "unit.h"` is looked up first in the
  folder of the file that includes it, so a header of that name beside the test program
  changes the build there and nowhere else. The short check: the same bytes; every input
  recomputed as the record carries it; no name a quoted `#include` of the test program
  spells exists beside it; the first three checks run there and equal the earlier ones;
  the -O2 program run once prints and leaves exactly the pinned run; the object is byte for
  byte the one checked. Then the first pass's record is stored. Anything else is the full
  validation, as before, with the same roll-back. zopfli, one piece: 8.3 s down to 0.4 s.
  *Sent back once:* the builder's first version compared the -O2 object and output only; a
  header that changes only the -O0 build (`#ifndef __OPTIMIZE__`) left both identical while
  the full check went red at `opt-levels`. Hence the rule about names beside it.
  *Found, not fixed:* a trial change that reads past an array is caught on one run and not
  on the next (zopfli: 18 of 19, then 17 of 19), so the two passes could store different
  records, and a count near the pass mark could flip (an open item).
- **The trial changes on several cores: read, not built.** They are independent (own
  folder each, shared inputs read-only, results taken in sample order). It needs results
  gathered by index, a worker pool (the pattern of `inputs_check::run_all`), and the runner
  usable from several threads. The risk is a false catch: under load a survivor near the
  3-second mark passes the 10-second limit and counts as caught, which weakens the gate.
  *Decided for when it is built:* at most half the cores, and a trial change that timed
  out is run again alone before it counts.

**The cockpit's half of the stranger's path, the same day** (two builders; every changed
line read as drawn at 80 columns):

- **A program that builds as it is can be accepted at once.** The rule "say how the project
  is built before anything is accepted" exists because a link is not proof of the right
  build: a program can link without the project's own defines and be a different program
  (`docs/PROJECT-MAP-DESIGN.md`; the decision of 2026-10-07). It also made every newcomer
  answer a question about `-D` and `-I` flags, and mapped the project three times. Now,
  when nothing at all says how the project is built (no statement, no
  `compile_commands.json`, nothing that came with the project) and a program with `main`
  links with no choice held, Accept is its Next step: "Accept t-lzg — it builds without
  your project's settings". The card and the dialog carry the trade-off in one sentence and
  the way out. Accepting writes the same statement the build dialog's "nothing to add"
  writes, and the map accept makes anyway becomes the map under it: 2 presses instead of 4,
  one build-and-link pass fewer. The command line has the same rule (`harness project
  accept`; one new event, `project-build-stated`; exit statuses unchanged). *Kept as it
  was:* libraries, a program that holds a choice between files, any guess that has
  something behind it. *The builder's narrowing, accepted:* the project's own Next step
  stays the build question when a neighbouring program did not compile or holds a choice,
  since that hints the build needs settings; the linking program's own row still offers
  Accept. *Turned down:* accepting silently, with no word about the settings.
- **Every "Next" line has something to press.** A difference on a workload with nothing to
  compare opens the note box that changes the Rust (or Hand edit, when the person wrote
  it). A try the command line left waiting says so without a file or a command on the
  bottom line ("its card says where") and Space opens the existing "Drop it?" dialog, Keep
  first. *This reverses an older test rule* that the waiting try's Next step is never Drop:
  answering is not something Space can do, and the dialog cannot delete by accident. An
  unfinished try leads to its own menu. A test program's hand-off posed here is asked again
  (a state that cannot arise today; built and tested by hand-made state).
- **Three pieces in a row not moved: the cockpit runs the check-up itself** (the command
  line's `doctor`, as any other command, never on screen by name) and the stop says what is
  missing with its way out, or that this computer has what a migration needs. Unreadable,
  the old words stay. *Turned down:* naming a command for the person to run.
- **An answer cut short says what to raise:** the bottom line and the run's report say it
  hit its length limit and point at the card; the card carries the command line's own
  sentence with the setting and the value (the sentence's beginning is one shared constant;
  kept in memory for the session, a plain fallback otherwise). The rule that a card never
  names the settings file has one more exception: the line about this limit.
- **With the chat off, the card's terminal command carries the cockpit's own provider.**
  The cockpit has no model option of its own (the model is the project's setting).

**Not decided, the person's:** whether the cockpit's own "Migrate" and "Make the test
program" should call a model provider directly when the chat is off. Today they need the
chat; a person with only an API key is sent to a terminal.

**Two changes to the judge's speed, the same day** (each read before it was merged):

- **A test program's trial changes run several at a time** (`pool`, `settle` in
  `harness-oracle/src/validate.rs`): half the cores at most, `RUHARNESS_TRIAL_JOBS=<n>` for
  one run (1 is the old order of work). Results are gathered by index, and the stored
  validation is the same bytes with one worker and with many (a test compares the files).
  *The rule that keeps the gate honest:* among others, a trial change the test program does
  NOT catch can pass the 10-second limit only because the machine is busy, and would count
  as caught. So a run that ended by the time limit among others is run once more alone,
  and only that run counts; another output, a crash or an exit is final at once. zopfli,
  one piece: the step from 4.8 s to 1.4 s, a whole validation from 6.1 s to 2.7 s.
- **The project's all-C program is built once and kept** (`harness-oracle/src/kept_c.rs`;
  `migration/build/.c-program/<key>/`). Before, every check of every piece compiled every C
  file of the program again, one after another, and deleted the parts. *What the builder
  found:* no existing fingerprint covered the whole program's C; a change elsewhere was
  noticed only because everything was rebuilt. *The key now:* every file of the project
  outside `.git/` and `migration/` by path and bytes, every compile's and the link's
  arguments, the compiler's full version text, the tools' PATH and working folder, the
  sandbox mode. The marker, written last, lists each kept part and every file the compiles
  read as the compiler itself lists them (system headers too), each with its digest, and
  all are hashed again before reuse; anything off is a rebuild from nothing. *Kept only
  under the sandbox:* there, code a model wrote can write nothing but its run's own
  temporary folder; without the sandbox nothing is kept. The tool's own process moves the
  result into place, so no child ever writes the kept folder. The program with the Rust in
  it takes copies of the kept parts under its own names, so its messages and the verdict
  are the same bytes cold and warm (tested, with a changed C file and a changed header).
  The first build compiles on half the cores. zopfli (13 files): the check from 1.3 s to
  0.9 s; the gain grows with the program. *Not wired yet, same compile:* the real-inputs
  check and the export. *Left alone on purpose:* the speed measurement (what it measures
  must not change). *Known cost:* every project file is read at each check (40 ms on
  zopfli; a timed part, "look for the kept C program", so a large program will show it).

**Reading the project's state: the plan read once, each digest hashed once**
(`deps::Lookup` in `harness-core/src/deps.rs`; `unit_report_in`, `now_or_none_in`). The
review had seen the plan file parsed again for every piece. The builder measured first, on a
made-up project (each piece one C file, 0 to 3 dependencies, 70 % accepted), and found the
larger cost the review had missed: every piece hashed again the C or the Rust of every piece
it links, so the same digests were computed once per piece that links them.

| Pieces | Cockpit's reading before | after | `state status` before | after |
|---|---|---|---|---|
| 20 | 45 ms | 13 ms | 24 ms | 11 ms |
| 200 | 3.5 s | 0.2 s | 1.4 s | 0.11 s |
| 2,000 | 619 s | 8 s | 196 s | 4 s |

(Debug build, busy machine, lowest of three; the two "before" figures at 2,000 are one run.)
*The rule:* one look-up per reading, never kept longer: it holds the ids in a table, the
order of the pieces worked out once, and each piece's accepted crate and digests as first
asked. *What changed in meaning, on purpose:* a piece's dependencies are now read from the
plan the caller holds, not from the file again; every caller loads the plan just before. A
piece that reads out of date is still read a second time from the file, with fresh digests,
so a writer's half-done change is still caught. *Proved the same:* old and new code side by
side on four fixtures, three made-up projects (one with changed files) and three broken
plans: the cockpit's whole state and both forms of `state status`, byte for byte.
*Left, each a straight line per piece:* the cockpit parses each verdict twice; the table of
every facts file is rebuilt per piece (about 1 s at 2,000); the adoption file is read once
per piece. The measurement is kept: `crates/harness-tui/tests/state_reading_scale.rs`, run
by name.

**One rule for "has the C changed since the scan"** (`features::since_scan` in
`harness-core`). The command line and the cockpit each had a copy and they disagreed, so a
person could be told "scan again" by one and "up to date" by the other. *Decided:* the
command line's rule is the right one, and it lives once in the core. It answers with two
lists: recorded files whose bytes no longer match or that are gone, and (for a tool made of
a list of files) files a scan would record that the record lacks, such as a new listed file
or a header an `#include` now finds first. The command line counts them and refuses as
before; the cockpit lists them; the chat's tool server reports the same number. *What a
person sees differently:* a file the scan could not read is no longer "changed" for ever;
a file the scan never saw reads "not scanned yet" on its row and on the Next line ("2
files not scanned yet — Scan the project again"), never "changed". *Left:* in a project
given as a folder, the cockpit counts a new C file and the command line's count does not
(its check of the whole program catches it, with other words); the cockpit's summary line
does not count a recorded file whose includes moved.

**Three things written in several places are named once** (the review's "one place for a
rule"): the exit status that means "the judge said no" (10), the words `locked` and
`interrupted` that a failed command writes as the kind of its error, and the largest
answer accepted (512 KiB, written four times across three crates). Nothing printed changed.
*Left:* the other error kinds are still bare words on both sides.

**Two cards that say what was checked, not only that it passed** (the review's point that
a green mark hides how much stood behind it):

- **How strong a piece's test program is**, on the piece's card. The judge has always
  planted small bugs in copies of the C to see whether the test program notices; the
  counts were stored and shown nowhere. The card now reads "Its test program caught 11 of
  13 small bugs planted in copies of the C. It missed: src/blocks.c line 114, line 230."
  (three places at most, then "and 2 more"), "caught all 23", or that it could not be
  measured and why. Only for the test program in place, from a record that is green and
  matches today's C; otherwise the card says nothing. *Known looseness:* "caught" counts a
  crash or a time-out as well as a different output.
- **A real-inputs check that ran the program one way only says so.** On cmark every one of
  831 files agreed and the row read "all agree", though the program had been run one way
  instead of the 25 its features describe. The row now reads "Inputs — one way" (still the
  good colour: nothing differed), its card says every file agreed, the one way, and, when
  no features are stated, that this is why; Space goes to the Features row's own step. The
  Next line states a fact ("Checked one way only — state your features to check more
  ways"); the builder's first words, "Run one way only", read like an order and were
  changed. *Left:* the plan run's closing line still says "831 real-input runs agree with
  the C" without "one way only"; features stated after such a check do not yet prompt a
  new check.

**What a session reads first now says what exists.** `docs/AGENT-BRIEFING.md` opens with
"What the program is today": the user's seven steps, who writes the Rust, what checks it,
what fences it, the eight crates, what it is proven on, what does not exist. The designs
that were never built (the registry of projects, the detector and sandbox settings, two
research plans) moved word for word to `docs/history/BRIEFING-NOT-BUILT.md` with a pointer
left behind, because a new session took them for the program. The old kickoff's ideas are
sorted into `docs/IDEAS.md` (140 lines), which the review had asked to wait until each idea
was checked against the code; they were checked by key words only, and the page says so.

**A made-up program of 150 pieces: what grows** (`devtools/scale-probe/probe.py`; no model,
no download). Everything proven so far ran on programs of 33 C files or fewer. The script
writes a C program of N files that really builds and runs, and, because it wrote every
function, also each piece's test program and Rust; it answers the hand-off itself and times
every command from an empty `migration/` to the exported Rust program. The sandbox stays on.
N = 30 and N = 150 went the whole way, every piece green on the first answer; N = 1,000 and
3,000 went as far as the plan. Nothing stopped, timed out or refused. What it measured:

| Per piece, at piece number | 1 | 25 | 50 | 100 | 150 |
|---|---|---|---|---|---|
| test program made and checked | 3 s | 9 s | 14 s | 38 s | 58 s |
| Rust judged and accepted | 7 s | 8 s | 13 s | 38 s | 58 s |

- **Each new piece costs more the more pieces are already accepted**, so the whole migration
  grows with the square of the piece count: 150 pieces took 2 hours 5 minutes; by the same
  line 400 would take 15 to 23 hours and 1,000 four days or more.
- **The largest cause: every check starts the Rust build tool once for each accepted piece,
  twice** (once as "the pieces it calls", once as "the other accepted pieces"), one after
  another, about 0.1 s each with nothing to build: 26 of the judge's 31 seconds at piece
  150. And `migrate` runs the judge a second time after accepting (the re-check where the
  Rust now lives) without printing its time: the command took 58 s and said 31.
- **The second cause: every build of a test program compiles the C of every piece it calls
  again**, and each planted bug does so once more (26 s at piece 150). The made-up program
  is a worst case here (nearly every piece reaches nearly every earlier one); a real
  program with shorter call chains grows less.
- **Reading the state grows with the square of the FILES on a mapped tool**, before any
  piece moves: `state status` took 0.3 s at 150 files, 15 s at 1,000, 132 s at 3,000. The
  cockpit reads the state every two seconds. (The earlier fix was measured on another kind
  of project and did not show this.)
- **Disk:** each accepted piece's own build folder is 33 to 50 MB (5 GB at 150 pieces, 97 %
  of `migration/`); the piece holding `main` adds 2.3 GB because it builds every piece
  again. 1,000 pieces would need about 65 GB.
- **Not a problem at this size:** looking for the kept all-C program (0.05 s, flat); scan
  and plan (1.3 s at 3,000 files); the map (0.1 s per file: 5 minutes at 3,000, its
  30-minute stop would come near 16,000 files). Accept maps the project a second time
  (twice the map's time).

*Decided from it, at two builders the same night:* an accepted piece is built once per
check and several at a time, the three worker pools become one, and `migrate` prints the
second check's time; the state is read with one include look-up per reading. *Not decided
yet:* whether the second check after an accept can be a short one; compiling the callees'
C once per check; the size of a piece's build folder.

**Why a full check took two hours: the build folder, not the tests and not the compiler**
(2026-12-17, just after midnight). The tests of all six crates run for about 19 minutes; a
full check took 109 to 144. I first told the person the rest was compiling 63 test programs
with full debugger data, and wrote a measurement before changing anything. The measurement
said otherwise:

| Built from nothing, the two heaviest crates' tests | Seconds | Size |
|---|---|---|
| full debugger data (the setting until now) | 47 | 2.1 GB |
| line numbers only | 44 | 1.8 GB |
| none | 42 | 1.4 GB |

So compiling is under a minute. Then the smallest crate, in this checkout's own build
folder: 2 minutes 22 to build after a one-crate change, and 3 minutes to RUN tests that
take 2 seconds, the processor nearly idle (2 to 17 %). The same in an empty build folder:
24 seconds and 2.8 seconds. *The cause:* `target/debug/deps` held 789,678 files, 787,380
of them object files of earlier builds. On macOS the debugger data stays in the object
files, so the compiler leaves each one beside the program it built; after an edit the next
build's object files get new names and the old ones are never removed (shown on one crate:
1,109, 1,616, 2,125, 2,636 object files after three small edits; with debugger data off:
none, and 191 files in all, each time). Every compile and every test start reads that
folder's list. *The second cause, smaller:* the laptop slept twice during the check (16 and
15 minutes, by the power log); a closed lid sleeps whatever asks it to stay awake.

*Decided:* `[profile.dev] debug = false` in `Cargo.toml`. Nothing here may use a debugger
anyway; a panic still names its file and line; a backtrace keeps function names and loses
line numbers. The old folder was moved aside as `target/debug-old-2026-12-16` (95 GB with
its neighbours; NOT deleted: the person has been asked). With an empty folder the full
check took 29 minutes 39 seconds (gate `q6`, two builders working beside it) where the one
before took 2 hours 24. *Turned down:* line numbers only (the object files stay, so the
folder fills again); packing the debugger data (a slow extra step per test program, 63 of
them); merging each crate's test files into one program (no longer needed for speed).
*What this corrects:* the kickoff's "one to two hours" and the script header's "30 to 60
minutes on a busy machine"; every builder's checkout has the same growth, more slowly.
The setting's own full check (gate `q7`, everything built again, three builders working
beside it) took 35 minutes; one test of the trial-change pool failed there and passes
alone: it assumes a second worker thread starts before the first job fails (being fixed
with the one pool). **Also found:** the tests leave their temporary folders under
`target/tmp` for ever (4,103 folders, 23 GB, since October); at a builder: a test removes
its folder when it passes and keeps it when it fails.
**Revisit when** a check slows again: count the files in `target/debug/deps` first.

**The tries in the cmark scratch copy that record the Fable model** (an open item): all 37
were asked by the cockpit's chat between 2026-12-09 and 2026-12-13, in the person's own
runs, before the copy was made. The four hand-offs answered in sessions since (2026-12-15
and 2026-12-16, asked by nobody's chat) record Opus. The rule that handed-off work runs on
Opus was not broken.

**The first fix from the probe: an accepted piece is built once per check, several at a
time** (2026-12-17; `deps::Built`, `deps::inputs_with`, `harness-oracle/src/pool.rs`).

- **One worker pool for the judge.** The three pools of the same shape (the real-inputs
  runs, the trial changes, the kept C program's compiles) are one module. *What did not
  fit one shape:* WHEN a failure stops the hand-out. The compiles stop at the worker that
  met the failure; the trial changes and the real-inputs runs stop only when the failure is
  taken in order, or an interrupt that came later could not win over it. The pool takes
  that choice; each user keeps its own meaning for a failure.
- **Each accepted crate is built once per check** (a check kept no memory between "the
  pieces it calls" and "the other accepted pieces", so a piece in both was started twice)
  **and the crates still to build go on the pool**, half the cores, results in the plan's
  order. Every cargo runs as before under the same sandbox; a crate that does not build is
  still linked as its C; an interrupt is still an error. *Proved the same:* a new test
  judges a caller of four accepted pieces (one that does not build) with one worker, with
  four, and with four from empty build folders, and compares the stored verdicts byte for
  byte; on a copy of the 150-piece project the stored verdict is the same file under the
  old and the new program.

| On the 150-piece copy, a late piece | Before | After |
|---|---|---|
| a check, crates already built | 28.5 to 33.4 s | 8.7 to 9.5 s |
| a check, crates built from nothing | 52.9 s | 17.4 s |
| the real-inputs check | 45 to 48 s | 21 to 37 s |

  Six workers gave three to three and a half times, not six: the builds slow each other
  (believed: processor and disk; no sign of one shared lock).
- **`migrate` says the second check's time**: "migrate: the check again, with the Rust in
  its place: took …" (`promote` the same for its one check), at a terminal only.
  *Decided: the second check stays a full one.* It is what binds the verdict to the crate
  where it lives: the first check built the Rust in the try's folder, the second builds it
  in the piece's own folder, with that folder's older build files and its own lock file,
  and the state's freshness and the recovery after a crash both read that verdict. After
  this change it costs one warm check (about 9 s at piece 150, was 27).
- *A test that failed once under load, fixed:* the pool's test assumed a second worker
  thread starts before the first job fails. Its two jobs now wait for each other.
- **A program's C files are compiled several at a time** (the second step, the same day).
  *Where a test program's check spent its 50 s at piece 150:* the C of the 148 pieces it
  calls was compiled one file after another four times over (the -O2 build 6 s, the -O0
  build 6 s, the sanitizer build 8 s, the planted-bug step's objects 5 s), and one planted
  bug that never ends cost 20 s. The compiles now go on the same pool in every build of a
  program from several C files (the test program's three builds, the judge's C side and
  whole program, the kept all-C program, the planted-bug step's objects). Each compile
  keeps its exact arguments; a failure is the first broken file's in file order, with its
  own words. *Pools never nest:* a job on a pool of several workers builds one file at a
  time, so the judge never runs more processes than one pool's workers. *Proved the same:*
  the test program's stored record with one worker and with four, byte for byte; the stored
  verdict at piece 150 under the old and the new program.

| At piece 150 of the made-up program | Before | After |
|---|---|---|
| the check of a test program | 48.5 and 52.4 s | 34.3 and 36.2 s |
| the same at piece 100 | 20.5 s | 10.0 s |
| each of its three builds | 6 to 8 s | 3 s |

- *Not changed, on purpose:* **a planted bug that never ends costs 20 s.** Its limit is
  10 s and it is paid twice (in the pool, then alone, so that a slow machine is not taken
  for a catch), while the test program itself runs in 0.15 s. A limit tied to the test
  program's own time would save most of it, but it decides what counts as a catch, and only
  a made-up program has shown the cost: an open item, with these numbers. The jump from
  piece 100 to piece 150 was this one planted bug, not growth with the number of pieces.
  The speed measurement's builds stay one after another (they run just before timed runs).
- *What a wrong guess cost:* I had told the builder the callees' C was compiled once per
  planted bug; the code compiles it once per step. Measuring first found the real cause.

**The state of a project accepted from the map is read in seconds, not minutes**
(2026-12-17; `deps::Lookup`, `Resolver::closure_from`, `configuration_entry_with`,
`attempts::current_binding_in`).

- *What was repeated.* Such a project lists its C files in `harness.toml`, and making its
  include rule looks every listed file up on disk (25 to 37 ms at 1,000 to 3,000 files).
  The rule was made again for every piece, in three places: the piece's own source digest,
  the C digests of the pieces it links, and the configuration entry of a piece with a
  verdict. So the reading grew with the square of the files, with nothing accepted yet.
  Also once per piece: the table of the facts' files, the hash of a header every piece
  includes, each file's include names, a copy of the whole file list; and inside the rule
  each include walked the list of listed files.
- *The fix.* The reading's one `Lookup` (the value that already held the plan's look-up)
  makes the rule once, indexes the facts once, reads each file's include names once and
  hashes each file once; the rule finds a listed file through a table. Nothing is kept
  longer than one reading: a check's second reading starts a new one and reads the disk
  again. Public functions keep their signatures; the ones taking the `Lookup` sit beside
  them.

| Files, nothing accepted | `state status`, before → after | the cockpit's reading, before → after |
|---|---|---|
| 150 | 0.32 s → 0.05 s | 0.61 s → 0.05 s |
| 1,000 | 12.9 s → 0.32 s | 29 s → 0.62 s |
| 3,000 | 185 s → 1.0 s | 486 s → 3.5 s |

- *Proved the same:* both forms of `state status` (exit code and both streams) and the
  cockpit's whole state, written out by the old and the new program for four fixtures and
  four file-list projects (pieces accepted, a C file edited, a new header the facts do not
  record): 24 files, the same byte for byte. `state_reading_of_projects` (ignored, run by
  name) times such projects.
- *Left, measured:* at 3,000 files a piece's list of the pieces it links has about 820
  entries and the cockpit builds it twice per piece (0.8 s each: the program's size, not
  repeated work); the checks of what a piece's C calls scan every unresolved call for every
  piece (0.34 s). Not touched, and far larger: at 3,000 files `project map` takes 550 s and
  `project accept` 837 s (accept maps the project a second time).

**Tests remove the folders they make** (2026-12-17). The person asked where the disk went.
Measured: this checkout's `target/tmp` held 4,103 folders, 23 GB; the system's temporary
folder holds 250,993 entries of ours in 923 kinds, an estimated 47 GB (the count times the
average of eight measured of each kind), 180,029 of them older than two days. Nearly all
are copies of a fixture that a cockpit test made and left (about 290 of each of some 900
tests), with 58,875 empty chat folders and 8,934 adoption folders, one per test process.
*The rule, one for every crate:* a folder a test makes is removed when the test passes,
kept and named on stderr when it fails, and `RUHARNESS_KEEP_TEST_FOLDERS=1` keeps
everything. *Done:* the integration tests of `harness-cli` and `harness-oracle` (one guard,
`Scratch`, in `harness-oracle/tests/common/mod.rs`; 43 hand-written removals at the ends of
tests are gone, so the variable holds; a passing run of both leaves nothing). *At a
builder:* the cockpit's tests, where a guard handed to each test does not fit (helpers
return an `App` built on the copy), so the helpers keep a list per test thread, emptied
when the thread ends; and the other crates. *Decided on the way:* no crate loosens
`#![forbid(unsafe_code)]` for this (a hook at the process's exit would need an unsafe
call), so the one folder a test process shares, its adoption file's, is removed by a later
run once it is a day old. What is already on disk is the person's to delete (asked).

**The one-way check, finished** (2026-12-18; the two things the cards' entry above left).
The plan run's line on the check, its end line, its card and the finished program's line
now add ", run one way only" from the same words the Inputs row's status line uses, so no
line says more than the row. And when the features on disk describe a way the last check
did not run (as after stating features following a one-way check), the row reads "Inputs —
more ways" in the colour of a row that wants a look, the Next line reads "Checked one way;
your features now describe 5 ways — check the real inputs again", and Space runs the check
again. *No new field:* the stored result already records each way it ran; they are
compared with the ways a check would run today, and whenever that cannot be told (the
features do not read, an old result does not say its whole-program way) the row stays as
it was: never "behind" on a guess.

**A test that failed once under load, fixed** (2026-12-18): `the_chats_control_keys` sent a
message and then an interrupt, waited for one line in the log and looked for the interrupt
in it. It now waits for both. A full check with four builders alongside took 48 minutes.

**Where a project's disk goes, and the second copy removed** (2026-12-18). Measured on
the finished 150-piece and 30-piece made-up programs. Nearly all of it is one thing: a
piece's static library carries Rust's standard library, 16.5 MB of which about 2 MB is
not debug information, whatever the piece's size. Real bytes kept it twice: in the
piece's own build folder (the copy beside it in `release/` is a clone that takes no
disk, so `du` says 33 MB and the disk says 16.5), and once more in the build folder of
the program crate, which takes every piece as a dependency and so built a static library
of each that nothing reads. 150 pieces: 7.5 GB by `du`, about 5 GB real; everything else
(tries, traces, records, the kept C program) is under 50 MB together.
- *Removed:* a piece written from now on names no static library in its manifest
  (`crate-type = ["rlib"]`), and the judge asks cargo for the one C links
  (`cargo rustc --crate-type staticlib`); the program crate then builds none. A fresh
  30-piece run: 971 MB by `du` against 1,445, the check of the piece holding `main` 5.6 s
  against 7.3, every verdict green, the exported program's files the same bytes.
- *No accepted piece goes stale:* a manifest that names the static library (every piece
  written before) is built with `cargo build` exactly as before: the same library, the
  same verdict, nothing rebuilt. An older project keeps its extra copies until its pieces
  are written again. Building old manifests the new way was tried and dropped: cargo
  gives the crate another build hash, the library's bytes differ, and every piece would
  be rebuilt once with the old library left beside the new one.
- *Also removed:* the symbol-set baseline's build once its list is written (16.5 MB per
  project). *Tried, saves nothing:* one build folder shared by every piece (each piece is
  its own cargo workspace, so the program crate compiled each again under another hash,
  and cargo's lock on the folder would make the several-at-a-time builds take turns).
  *Not built:* stripping debug information from each library (16.5 MB to 2.2 MB measured
  on one; a new tool in the fence, and the library would no longer be cargo's own bytes);
  deleting an accepted piece's build folder (a check at piece 150 then pays 8 s more).
- *The real-inputs check, the export and `harness build` take the kept all-C program:*
  its compiled parts are copied in and only the link runs, so the program is the same
  bytes (the finished program records where its parts were, so copying the program
  itself would have changed it). At piece 150: 21 s and 18 s against 27 and 23.
- *What a wrong guess cost:* the brief said the bytes were "there twice by `du`" and that
  one shared build folder "may be the big one". The first was a clone that costs nothing,
  the second saves nothing; the real second copy was in a folder nobody had looked at.

**A new C file in a project given as a folder** (2026-12-18): the rule for "has the C
changed since the scan" said nothing of it, so the command line said the facts were fresh
while the cockpit, counting on its own, said "1 file not scanned yet". The scan's walk of
the folder moved into harness-core and the rule asks it; the cockpit keeps no count of
its own. A test that had passed by accident (it looked for the wrong mark and matched
two unrelated cells that shared a row) now checks the right one.
*What the full check then caught:* the walk went wherever `harness.toml`'s `source_dir`
pointed, and the cockpit reads a project's state through the rule before its own refusal
of a `source_dir` outside the target. One cockpit test sets `source_dir = "/"` to see
that refusal: it walked the disk, and was stopped by hand after seventeen minutes (the
builder's own full run had sat through it, which is why its run took 48 minutes). The
shared walk now walks nothing of a `source_dir` that resolves outside the target, by its
spelling or by a link, and `harness scan` refuses it in the cockpit's words. *The lesson
for a brief:* a function moved into the shared core loses the checks its one old caller
made first; say which callers will reach it and what each has checked by then.

**Revisit when** a real C program of a few hundred files has printed its times (a download:
asked, not answered). The made-up programs say which costs grow; only a real one says
which of them a person meets.

## 2026-12-18 — The start screen: one screen, one Start, the cockpit behind it

**Why.** The person pointed at Rustify (github.com/erkamyaman/rustify, a desktop app on Rust
Anything): "I like the design for simplicity. I don't want to get rid of the TUI, because I
think a power user would want to go through each step." Then: "build the start screen and
the before you start card", and "make the start screen fun in the TUI too, something
engaging like I am going into a game". It follows what they said on 2026-12-08: piece by
piece key presses make a person give up; the whole program must run in one go.

**What it is.** The cockpit opens on one full screen, and today's cockpit is the detail
view behind it: `d` goes there, `s` comes back (a builder checks the key is free). The
screen is the cockpit's own journey and its Next step, drawn as a title screen. It has no
state of its own beyond "is it up" and "was the run started here": what it shows is read
from the same state the list and the cards read, so the two views can never disagree.

- **Begin** (a project not read yet): the tool's name in big letters, a track from C to
  Rust with five stations (check this computer, read your C, move the pieces, real inputs,
  write it out), the project's folder, and what Space does: two steps that ask no model
  and leave the C as it is. Space runs the check-up, the map, the Accept of the one program
  that builds as it is, its scan and its plan, each started the way the set-up chain
  starts a scan today (no dialog: the screen said what Space does).
- **One thing to decide**: when a step needs the person (several programs, how the project
  is built, a file that did not compile), the screen says so in the cockpit's own Next
  words. A choice it can show is shown in place; anything else opens the detail view on
  the row where Space does it. The start screen never ends in a place with nothing to press.
- **Before you start** (a plan, no run on): the program's name in big letters, how many
  files and pieces, what a run would move and what it leaves and why (the one rule in
  `harness_core::plan_run`, the same `harness run --list` prints), who writes the Rust and
  whether that is ready, the folder the program will be written to, and time and cost from
  this project's own pieces once any has been measured (never a made-up figure). Space
  starts the plan run as "Run the plan?" with `y` does. The folder is on the screen, so
  the consent to write there is given by the same Space.
- **Running**: a crab (Rust's mascot, in plain ASCII) walks the track as pieces finish,
  one cell per piece fills, and four lines say now, last, so far, to go. Esc stops after
  the step in hand, as in the detail view.
- **The end**: the score (pieces, real-input runs, time, cost, the folder) and what was
  not proved; or the pieces that need the person, each with its reason, and Space opens
  the first.

**Rules.** Every word on it is plain; the fun is the big letters, the crab, the cells and
a pulsing "press Space", and one setting turns all motion off. Colour stays a state.
It is not a new `Mode`: the set-up chain, the plan run and the last run's report all wait
for `Mode::Normal`, and dialogs (the chat's sign-in, a typed answer) must still open over
it. An `App` made by a test opens on the detail view as before, so no existing test
changes; the program itself opens on the start screen unless the settings file says the
detail view. The drawing is a module of its own (`start.rs`) that takes a plain
description and knows nothing of `App`.

**Not in it yet.** "Who writes the Rust" is Claude Code's chat only: whether the cockpit
may call a model provider itself was asked twice and is not answered. A verdict of the
"is it worth it" kind is not given: for C the reason to move is memory safety, and no
measured figure of ours says what that is worth to a given program.

**What reading their source showed** (on the web only, never run): Rustify hands a whole
program to the coding tool as one task, three attempts, 4,000 characters of feedback, and
says of the result "Performance was not measured"; Rust Anything times one function with
one loop per side and switches the Rust on at a tie; its profiler refuses C. Their one
screen, their plain closing sentence and their "is it worth it" question are what was
worth taking. An outside assessment of ours against theirs was asked of a Fable agent the
same day (`docs/reviews/2026-12-18-ours-against-rust-anything.md`).

**The outside assessment came back the same day**
(`docs/reviews/2026-12-18-ours-against-rust-anything.md`, a Fable reader who was not told
what the session thinks). Its verdict: not the same wheel. Rust Anything is wide (twelve
languages, centred on JavaScript and Python) and far ahead on everything that makes a tool
reach people: 17,454 stars 33 days after it was made, an install line, a licence, three
operating systems, a page per idea. For C it takes only functions that pass numbers, text
and byte buffers, and refuses any other pointer in these words: "ownership must be
designed". Ours does the part they leave out (whole C files with pointers, memory and
files, the program kept linked at every step, a test program that is itself tested), for a
narrow reader, with no known users, no licence text and no proof beyond 33 files. Checked
by the session in their source and the repository's own figures: the star, fork and
creation figures of both, the C module's first comment and its refusal of pointers. One
sentence of it is too strong: "nobody but the owner may lawfully use ours" (the README and
`Cargo.toml` name MIT OR Apache-2.0; what is missing is the two licence texts).

What it changes in the order of work: (1) the next proof is a C program of a hundred files
or more, with one status page that says what was run and what never was (a download:
asked, still not answered); (2) no new surface in the cockpit beyond the start screen,
which the person asked for and which adds no new act; (3) five things worth borrowing:
a writer that is any command reading the request on standard input (it answers "who
writes the Rust" without the cockpit calling a provider), a first five minutes with no
model that shows the judge passing a right Rust and catching a wrong one, the answer
before the work (the before-you-start card, with "leave this in C" when that is the
answer), inputs at the last check that no request ever showed, and running the C twice to
blank what differs instead of skipping an input; (4) the licence texts and Linux.

**Revisit when** the first person other than the owner has used the start screen from a
folder they brought: where they stopped is what the next version fixes.

**Built the same day** (`crates/harness-tui/src/start.rs` the drawing, `app/start_view.rs`
and `app/start_view/` the states and the begin chain; 25 drawing tests on real fixtures).
What differs from the design above, and why:
- *Space on "Before you start" goes through the real path:* it builds the menu's "Run the
  plan" item with the menu's guards, opens its dialog and closes it with Run, as `y`
  does; a test compares the two runs. A guard's refusal is the screen's note.
- *The begin screen says "leave your C as it is"*, not "change nothing of yours": the map
  and the Accept compile, may run the program in the fence, and write under the
  project's `migration/` folder.
- *The begin chain* starts each step through the confirm's own gates, with no dialog;
  the log says each was "allowed by Space on the start screen". It accepts a program
  only when exactly one can be accepted with no decision; several are a choice in
  place; how the project is built opens the existing one-line dialog over the screen.
  A failed step stops it ("It stopped at: reading your C", Space opens the log); Esc
  stops it after the step in hand; `d` does not stop it.
- *A tool state the design did not name* (every piece in Rust but not written, pieces
  due a re-check) shows "Next" with the cockpit's own Next step, and Space does what
  Space does on the tool's row.
- *The chat's request is the note* ("The chat asks: … — d shows it"), since the chat pane
  is behind the screen.
- *"Who writes" has no usage-limit state outside a run:* the cockpit keeps no current
  flag for it. *The cells line has a fourth count*, "N stay C".
- *Opening:* the program opens on the start screen; `--steps` or `open = "steps"` in the
  settings file opens on every step; `--no-motion` or `motion = false` keeps it still.
  A test's `App` opens on every step, so no existing test changed.
- *The program choice says what a newcomer can read:* the file that holds each program's
  `main`, how many C files it has, and "builds" (the project view says "t-lzg links").
  Words that name a key of the other view ("(i says how)", "; c for details") are left
  off this screen, in one place.
- *Pieces checked on another computer come first* (found by opening the README's own
  example as a newcomer would: a copy of `targets/zopfli`, adopted). The screen named the
  piece under "Needs you first", offered no key, and Space did nothing and said nothing;
  a finished copy listed every piece as needing attention and offered to open one. Now a
  state of its own, before every other: "One thing first: check N pieces on this
  computer", Space runs the step-by-step view's own re-check through its item and its
  guards, and the screen goes on by itself to what is true then; a piece that fails leads
  "Needs you" with why. *The cause:* a piece due that check is not counted as in Rust, so
  it fell to the states for pieces that need the person.
- *Space is never silent:* where a screen offers no action (the chat off, a step at
  work, nothing left to do), the note line says why and the way out.
- *While it works, the screen says the step in its own words* ("reading your C"), where
  it said the other view's ("Map the project: Starting…").
*The pictures* (`devtools/screens/`): a scene for the start screen (`start.svg`, in the
README beside the five minutes; taken with the chat off, and its caption says so). The
journey scene had drifted from the cockpit since 2026-12-15 without anyone seeing: cJSON
is no longer asked how it is built, and Space on the Inputs row became that row's own
extra. Re-made, seven frames. **The lesson:** nothing runs the scenes (they take minutes
and need the downloaded projects), so a change to the journey's words breaks them
silently; run `make.py` after such a change. The first picture's scene (cmark) was
checked the same way.

## 2026-12-18 — `harness run`: the whole plan from one command

**Why.** The cockpit could run a whole plan ("Run the plan"); the command line could only
move one piece, with two commands a piece: 300 commands for 150 pieces, typed in the right
order. The person's rules are "CLI first, runnable from the cockpit too" and "the whole
program must run in one go" (piece by piece, a user gives up). A script, a nightly job or
another agent could not run a plan without writing the cockpit's loop again; the scale
probe had its own copy of it. The review of 2026-12-16 put this first among the changes
that make the tool usable by somebody else.

**What it is.** `harness run [--provider … --model …] [--list] [--to <dir>] [--name …]`.
- *It calls the commands that exist:* for each piece its test program when it needs one
  (`gen-driver`), then its Rust (`migrate`, which judges it, checks it again in place and
  accepts it when green). It holds no lock and keeps no state of its own: each step takes
  the lock and lets it go, and the same command typed again goes on from what the
  project's records say. Ctrl-C is therefore safe at any point.
- *One rule says which pieces a run takes, in which order, and why it leaves the others:*
  `harness_core::plan_run`. `harness plan`'s closing line, `harness run`, the cockpit's
  "Run the plan" and the start screen all read it. Before, the cockpit had the rule to
  itself and `plan` had a second, simpler one, which named a command that would be
  refused (the piece holding `main` while the whole-program check is off).
- *A piece the judge says no to is not moved and the run goes on.* It stops, with exit 1,
  for what is not a piece's fault: a step waits for a hand-off answer (the run prints
  where the answer goes and the command to type again), another command holds the
  project, the C changed since the scan, the model provider failed, or three pieces in a
  row were not moved (then the set-up is the likelier cause: `harness doctor`).
- *A provider's failure is told from a piece's failure* (`is_provider_failure`: a rate or
  usage limit, a refused key, the server down, no answer). Without that, a night's run
  with a dead key would have marked every piece "not moved".
- *After the last piece:* the check on many real inputs, then the program written when a
  folder was given (`--to`) or an earlier export is on record; else the command that
  writes it. A difference ends it with exit 10 and nothing written.
- *`--list` runs nothing:* the pieces in order with what each will go through, and each
  piece left out with its reason and the way out.
- *Exit:* 0 every piece taken is in Rust and accepted; 10 a piece was not moved or a check
  found a difference; 1 stopped; 2 typed wrong.

**Where the command's run and the cockpit's differ, on purpose.**
- A piece whose try waits for a hand-off answer: the command takes it (it is how a
  hand-off run goes on); the cockpit's run does not (the chat owns that try).
- A piece whose newest Rust try the judge said no to, made for today's C and test
  program: the command leaves it out and names `migrate <piece> --retry`, because with a
  paying provider every re-run would otherwise buy a new try of every red piece. The
  cockpit's run tries it again, as it always did: there the person watches and Esc stops.
  *Revisit* if a user of both is surprised by it: one of the two should then change.

**Measured** on the 30-piece made-up program, hand-off answers already written: the
probe's own loop 465 s, `harness run` 523 s (62 runs of it, one per answer), the same 31
pieces accepted, both through the real-inputs check and the written program. The
machine's load was about 45 from other builders, so the 12 % is not a measurement of the
command; reading the project's state again at each run costs 0.05 s.

**Not in it.** Pieces moved several at a time (the judge builds one piece at a time
against the rest; not measured whether it would be safe). A model called by the command
itself for the hand-off ("any command as the writer": asked of the person, not answered).
A time and cost summary per piece (the cockpit's run keeps one; the command prints each
piece's time).

**With it: `harness --help` in the order of a migration** (the same day). It listed the
commands in the order they were written, in the harness's own words ("Reconcile
migration/plan.toml against the facts", "Ledger state queries", lines that named design
documents and ran off the window). Now: one plain line a command, from `doctor` to
`export`, then the rest; a closing paragraph with the four exit statuses; no line wider
than 100 columns; a test holds the order against the binary's own list, so a command
added later cannot be forgotten. Each command's own `--help` keeps every word it had,
after the new line. *Found on the way:* in clap, one option with a long help turns the
whole page to the long layout, so the two global options' long texts are added to each
command below the top (`cli_command`), not written on the top struct. The refusal for
stale facts now says "3 files have changed since the scan (edited, added or removed)":
since the folder rule, an added file counts, and a removed one always did.

## 2026-12-18 — `harness demo`: a first minute with no model

**Why.** The outside assessment's point about the first five minutes
(`docs/reviews/2026-12-18-ours-against-rust-anything.md`): nothing of ours moved without
a model and an account, so a newcomer could not see what is ours, a judge that is itself
checked, before investing. The README's five minutes opened an example in the cockpit,
where every step that matters asks the chat.

**Decided.**
- *One command, no project, about 25 seconds:* `harness demo [--to <dir>]` writes a
  made-up C program of four pieces (`mix`; `fold`, which calls it; `twist`; `main`, which
  reads a file) into a new folder and moves it with the product's own steps: scan, plan,
  the first piece's test program and Rust, `harness run` for the others, the check on
  real inputs, the export to `<dir>-rust`. It never writes into, or deletes, a folder
  that exists (refused, with the way out), and refuses where there is no sandbox.
- *The first answer is wrong on purpose* (the Rust adds 8 where the C adds 7), as turn 1
  of the ordinary try: the judge says no, its words go back as the ordinary repair turn,
  the second answer passes. So what is shown is the real loop, not a staged failure. The
  demo's "the judge said no" line is read from the repair question's recorded evidence
  (the judge keeps only its last verdict), with the checks named as the cockpit names
  them (`check_words` moved to harness-core; the cockpit re-exports it).
- *Who answers is said truthfully and fenced in:* a writer that hands out replies written
  beforehand (`harness_llm::providers::written_beforehand`), recorded on every try as
  provider `demo`, model `written-beforehand`. `providers::resolve` refuses the name
  `demo` from every caller, a profiles file may not define it, and `migrate` and
  `gen-driver` reach it only while this command runs (a flag only it sets). *Considered
  and dropped:* answering through the file hand-off (every step runs twice and the screen
  fills with "awaiting response"), and a made-up model name on the `external` provider
  (the records would say a person or a model answered).
- *The story fits one screen.* The first version printed every line of every step: 85
  lines in 23 seconds, most in the command line's inner words (try ids, "-> oracle",
  absolute paths), and the line that matters had scrolled away when it ended. Now the
  steps' own lines are held back in memory (`report::hold`), the demo's 27 lines and the
  run's per-piece results are shown (`report::shown`), a step that fails prints what it
  held, and `--all` shows everything as it comes. Nothing reads another command's words
  to decide; under `--json` nothing is held.
- *One copy of the made-up program* (`crates/harness-cli/demo/`): the tests of `harness
  run` answer with the same files through the hand-off.
- *It ends by pointing on:* the Rust folder and how to build it, `--all`, the same folder
  in the cockpit (opened for real: "is in Rust ✓ / Done"), then the person's own program.
- *In the documents:* the README's five minutes and `docs/FIRST-HOUR.md` run it right
  after `harness doctor`; `harness --help` lists it second.

**Found on the way.**
- The command line's per-step lines still speak the older words (unit, attempt, driver,
  oracle, "tokens in/out: ?/?", absolute paths), where `harness run`, the demo and the
  cockpit say piece, try, test program and judge. Left as it is: those words are also
  the commands' names and the tutorial's glossary, and the demo no longer shows them by
  default. A pass over them means re-walking the guide's boxes.
- The testing guide's Parts 3, 5, 6 and 7 were walked for real the same day (an Opus
  agent, the built programs, a scratch copy of liblzg) and their boxes made exact: the
  timing lines, the short second check of a test program, a ninth check
  (`sanitizers-rust`) on a piece that handles memory, 15 of 17 planted bugs where the
  guide said 12 of 13. Not run, and unchanged: the steps that use a chat (Part 4, Steps
  6.10 to 6.14, 7.9). The tutorial's table of commands follows today's help.

**Revisit when** the first person other than the owner runs it: do they go on to their
own program, and where do they stop.

## 2026-12-19 — zstd: the first program over a hundred files, and what it made us fix

**Why.** The outside assessment of 2026-12-18 said the idea is sound and unproven at size,
and asked for one thing first: "a C program of a hundred files or more, with one status
page that says what was run and what never was". The person approved the download of zstd
on 2026-12-19 ("yes download zstd and go ahead"). The status page is `docs/STATUS.md`.

**What was run.** zstd 1.6.0 (its development branch), kept in
`~/code/ruharness-test-downloads/`: 150 C files in the project; the `zstd` program is 39
of them, about 45,000 lines, planned as 30 pieces (tool `t-zstdcli`). Nothing was written
by hand. Every test program and every line of Rust came from Opus through the hand-off,
each answer from a fresh agent that saw the tool's question and, on a later turn, the
tool's refusal, and nothing else. Two rules kept the run honest: a writer was never told
by the session why an answer was refused, and a piece whose refusal turned out to be a
fault of ours was set aside until the fault was fixed, not given more turns. (The second
rule was learned on the way: one piece got two more turns before the session read the
judge's code and found the judge at fault; the memory-checker wall below.)

**The result.** `harness state status` says "the program as it stands: 23 of 30 pieces in
Rust (u-zstdcli holds main)". The 23 are 17,518 lines of C (39 in every 100 of the
program's 45,395) and 16,874 lines of Rust, with no `unsafe` in any `logic.rs`. 21 of the
23 passed the judge on the first turn of the accepted attempt (`datagen` and `zstd_common`
took two). The count stood at 10 by midday; eight more followed the afternoon's two fixes
and five the evening's. Of the seven not in Rust, four the model answered `<blocked>`,
each for a real limit (`util`, `fileio_asyncio`, the dictionary builder, frame
decompression); one is refused before any question (the six-file compress core); two stay
in C by rule (`fileio`, `zstdcli`).

The proof, in the tool's own lines. "23 pieces re-checked on the program as it stands —
all green", against ten named ways of use (compress at levels 1, 5, 9, 13 and 19;
decompress four of the project's own `.zst` files; test one). "5,752 runs (719 inputs, 8
ways): the program as it stands … and the all-C program agree on every one (1,352 ended
with an error on both sides)": the inputs are the three samples, 678 project files and 38
files compressed by the zstd installed on this Mac (1.5.7, four levels), which both
programs then decompressed. The test programs, measured the corrected way at 24 counted
bugs each: 21 of the 23 pass (17 to 24 caught; two pieces have fewer places than 24);
`xxhash`'s cannot be measured (its code is in a header); `dibio`'s is one short (14 of 24
where 15 are asked; the planted-bug wall below says why it was left there).

What it does not prove is on the status page. The three that matter most: the program is
not finished (the seven pieces in C hold 61 lines in every 100, `main` among them); zstd's
own tests and its speed were never run; and five pieces, those of benchmark mode and of
dictionary training, were never reached by a run of the whole program, because the first
prints timings and the second needs many files at once. And one correction to our own
numbers: until the ways of use were named in the evening the real-inputs check ran one
way, compress, so the day's three earlier results (681 runs each) said nothing about
decompression. Nothing on screen said so beyond "1 way".

**The walls, in the order the run met them, and what was decided at each.** Forty
commits and seven gates (`q17` to `q23`), all on main the same day.

- *Reading a large project* (`project map`, `project accept`). The first set-up took three
  readings, two tries at accepting, eight answers to a question the tool should not have
  asked and one hand-written line of configuration. Four rules of the map were wrong for a
  project this shape and were changed: a header the compile took from the system is no
  question; a file that only includes others' code as text is no rival of theirs; a test
  folder's stand-in for a system header is not taken for the system's names; "included as
  text by" names only the program's own includers. Later the same day the map was made
  fast: its compiles run several at once on the judge's own worker pool (at most 8), each
  file is compiled once in a run and its object kept for the link checks and for accept
  (at most 512 MB, in the run's scratch folder, gone with it), and an include that sits in
  a branch no compile reached asks nothing. zstd: map 54 to 106 seconds became 21 to 30,
  accept about 100 became 25 to 40; the map file is the same byte for byte whatever the
  number of workers. *Considered and not done:* letting accept skip its own reading of the
  project when the stored hashes match. Accept takes nothing in the map file on trust
  today, and that rule stays until someone decides otherwise on purpose.
- *Pieces the tool could not ask about.* zstd renames functions through macros and defines
  functions in headers. The scan now finds a definition the parser never closed and keeps
  a macro call above a function's head out of its signature; the plan gives a function
  that a header defines and one C file compiles to that file's piece.
- *Questions too large to read.* Eight pieces needed zstd's shared headers, 600 to 860
  thousand characters a question. A question over the limit now shows the headers as the
  build compiles them, at three levels of detail (comments kept on what the piece names
  and on the types a kept struct reaches), and is refused outright above 180,000
  estimated tokens with a sentence that says so. The eight shrank to 90 to 391 thousand
  characters and were asked. The six-file compress core (about 308,000 tokens) is refused
  before any question: a piece that large needs to be cut smaller by the plan, which is
  not built.
- *What a piece's Rust may use.* The grants were read from the calls the scan saw, and
  zstd's thread pool starts its threads through a macro: the tool forbade threads in the
  Rust. Grants now also count what the compiled C object calls. A piece's Rust is also
  told, and allowed, the functions of other pieces its compiled C reaches without a call
  the scan sees (through a macro, or by taking a function's address): the plan's
  `uses_functions`. That gap had sent one piece's Rust to Rust's own clock, which the
  judge refused, rightly.
- *Threads.* The first rule ("start threads with a sized `Builder`, and the standard
  library's read of `RUST_MIN_STACK` is not linked in") was accepted on the strength of a
  one-call test and was wrong: whether that read stays in the object depends on what the
  optimizer inlines. The rule that replaced it does not look at the optimizer. For a piece
  granted threads, exactly one name is excused among the candidate's undefined symbols,
  `std::env::_var_os`, and only when the text of `src/logic.rs` and `src/ffi.rs` proves
  every thread start is sized: the letters `env` appear nowhere in the two files; no
  `link_name`, `asm`, `global_asm` or `naked_asm`; no `include`, `include_str` or
  `include_bytes`, and every `mod` written in place; every `stack_size` is a method call;
  every identifier beginning with `spawn` is a method call directly after
  `.stack_size(…)`. The builder found three ways round the first draft and the session a
  fourth (reaching the function by its mangled name through a declaration); all four are
  closed by those lines. *Known limit:* a thread piece whose own C names hold the letters
  `env` cannot be moved yet. The request says all of this in its `[THREADS]` part; the
  pool passed on its first answer under it.
- *The planted-bug measure of a test program.* Five faults. A file that bakes its own name
  into its messages (`__FILE__`) made every planted-bug copy compile differently, so a
  change that does nothing counted as a miss: copies are now compiled as if they sat where
  the original does (`-fmacro-prefix-map`, used only after a probe shows the compiler
  takes it). When most of the 24 drawn bugs changed nothing, a test program was judged on
  a handful: the draw now goes on, in the same fixed order, until 24 count or 96 were
  tried. Code inside `#if` blocks got no planted bugs at all, so six accepted pieces had
  never been measured: bugs are planted there too, those in branches the build drops drawn
  last. And a refusal now names each missed bug ("line 336 in FSE_writeNCount: `<` made
  `<=`"), in words that can hold nothing of the C but the operator or number changed.
  *Records made before stay good.* Nothing goes out of date; a card under an old count
  says what it is; `harness gen-driver <piece> --measure-again` measures one again with no
  model, keeps the old record when the new measure does not pass, and says how to ask for
  a stronger test program. The fifth fault was the rule "one catch in every function": it
  refused every test program of `fse_compress` for a wrapper (`FSE_writeNCount`) whose
  two drawn bugs no test can catch (a `<` made `<=` where both paths write the same
  bytes; a flag 1 made 2 where the code asks only whether it is zero). A function the
  first draw leaves with two or more counted bugs and none caught is now drawn on in its
  own places, in the same fixed order, until one is caught, its places run out, or 16
  more were tried; a refusal says how far the draw looked ("all 6 of its places tried: 6
  missed"). The counts and the ratio stay the first draw's and the further tries are
  recorded apart (`mutation.drawn_on`), so "caught 20 of 24" means what it meant before.
  `fse_compress` passed on the first further try. The rules number of test programs
  went from 3 to 4 (the draw, `#if` code, the include rule below) and from 4 to 5 (drawing
  on). *Left as it is, on purpose:* `dibio`'s test program is one short under the
  corrected measure. At least six of its ten misses change the code and nothing a test
  can see (a fill nothing reads, the exit code of a failed `fclose`, a bound at two
  billion samples). Two tries at a stronger test program caught 10 and 12 and the
  question was set aside after the second; the piece stays accepted on its first record.
  The tool cannot tell such a bug from a real miss and must not guess: ruling one out is
  the person's call, recorded with its reason (to design, below).
- *The memory-checker comparison.* For a piece that handles memory the judge ran the Rust
  under the memory checker and compared its output with the Rust's plain run. zstd's C
  prints a different size when it is built with the checker on (its work areas gain guard
  bytes), so one piece was refused three times for an answer that was right the first
  time. The Rust under the checker is now compared with the C under the same checker.
  When the C itself prints differently under the checker a red check says so; and when
  the difference goes away with the piece's own C, the check stays red and says the test
  program is what must change. Nothing is excused.
- *A refusal shows the lines.* "First difference at byte 5933" told nobody what to look
  for, and the judge kept neither output. Every "printed differently" refusal now gives
  the line number, up to two lines before it, and the differing line from each side (at
  most 120 characters, non-printing bytes escaped). The checks of a person's own uses
  still quote nothing: their design forbids it, because those bytes are the person's.
  The label that decides between "crashed" and "behaves differently" reads only the
  judge's own words now, not the quoted lines.
- *What the questions said.* Ten things writers had to guess or were told wrongly: the
  build's settings and the machine (both requests now state them; the first version's
  sentence on asserts was wrong for a project that defines `assert` itself, caught by a
  writer the same evening and corrected); a comment inside a foreign block got an answer
  refused (the block is now read as the compiler reads it, comments, strings and
  character literals told apart, and read as strictly as before when that cannot be done
  with certainty); a test program may include the piece's own header the way its C spells
  it, with `..`, when the path resolves inside the project to exactly that header; the
  rule on declaring C functions is said once, as it is checked; a refused test program is
  told `stdin`, not macOS's name for it; the three-second limit on one run is stated up
  front, from the check's own constant; a model's "blocked" answer is printed with its
  reason and what to do next; the real-inputs check says "the program as it stands (N of
  M pieces in Rust)"; `harness run` says when the judge refused the last answer.

- *The real-inputs check.* It counted pieces differently from the status line ("of 31"
  against "of 30": one blocked left-over); both now count through one function. And for
  one program of a mapped project a person's own input files are looked for in
  `migration/tools/<name>/inputs/`: 38 files put in `migration/inputs/` were never run and
  nothing said so. The check now prints how many files of the person's it took and from
  which folder ("no file of your own (put some in … to run them too)"), and the help, the
  judge topic and the README name both folders.

**What the run says about the idea.** Three things. *The model was not the limit.* 21 of 23 pieces passed
on the first answer, from the question alone, the 2,349-line block decompressor among
them; of the six pieces that waited in the evening on a fault of ours, five went in when
asked again and the sixth met a real limit. *The judge earns its place, and was wrong in
both directions on one day.* It refused a right answer three times, asked for bugs no
test can catch, and had accepted six test programs it had never measured. Each fault
showed only because a program this size went through it, and most were first said in
plain words by a writer: the writers' notes were the best source of faults all day, and a
run should always keep them. *What stops a program this size is the tool's reach, not
the method:* what a piece's Rust may touch (files, the environment, signals, a lock in
another piece's struct) and how large one answer may be. The assessment's "sound but
unproven at size" has a first answer: it holds at 150 files for every piece the tool can
ask about, and the list of what it cannot ask about is short and named below.

**Left, and the session's to design** (none started; each is one piece's wall in zstd):
- A piece too large for one answer: the reply limit (16,384 tokens) is our own number and
  was tight at 1,900 lines of C; either it grows with the piece or the plan cuts a large
  piece by file. The six-file compress core, the dictionary builder and frame
  decompression wait on this.
- A C struct shared by two pieces through one address (frame and block decompression),
  and a lock or condition variable kept inside a caller's struct.
- What a file piece needs beyond today's file grant: closing and seeking, asking whether
  a stream is the terminal, C's error number, a file's times, ending the program on an
  error (`util`, `fileio_asyncio`).
- Reading the environment and re-sending a signal (`zstdcli`, `fileio`): until then a
  program like zstd cannot be finished whole, because the piece holding `main` moves last.
- Planted bugs for code that lives in a header one piece compiles (`xxhash`: its test
  program cannot be measured today).
- The piece's-own-C case of the memory-checker check is better caught when the test
  program is validated (plain C against checked C), before any Rust is written.
- A planted bug that changes the code and nothing a test can see (`dibio`), and a function
  whose every place is like that: the person sees the missed bugs and rules one out, with
  a reason that is kept. Trade-offs go to the user; the tool does not decide this alone.
- The question for a stronger test program shows neither the one it replaces nor what that
  one missed (two tries did worse than the old one), and a refusal's list of missed bugs
  ends "and N more" (a writer had to guess six): show all of both.
- The real-inputs check with one way and no named use covers one path of the program
  (zstd: compress only) and its last line reads like a whole proof: say what was not run,
  and offer to name the ways. A way whose output holds timings (benchmark mode) and a way
  that takes several input files (dictionary training) cannot be named today.
- A question's "not built" list names `static inline` helpers the compiled code calls,
  with "do not define or call them": wrong for helpers. A question does not say that a
  piece's stderr may hold lines printed on a timer.
- A cockpit action for "measure again" (today the card names the command).
- Smaller, from the writers' notes (`WRITER-NOTES.md` in the run's log folder): how a C
  enum crosses into Rust; buffer lengths never stated for pieces that read through window
  indexes; the banned phrase "rest of the" voids replies from inside comments; hazards
  read "none recorded" where the C has inputs it does not define; whether stderr counts
  in the planted-bug check; zstd's allocation functions take an extra argument the memory
  module does not cover.
- Unverified, and not to be said upstream before it is checked against zstd's source: a
  writer suspected `FSE_BUILD_CTABLE_WORKSPACE_SIZE` is too small in one case.

**Revisit when** the plan can cut a large piece, or the file and environment grants are
designed: zstd is then the program to finish whole, and `docs/STATUS.md` the page to
update.

## 2026-12-21 — zstd again: a large circle of files is cut, a piece's Rust reaches what its C calls, and the person rules out a planted bug

**Why.** The entry of 2026-12-19 ended with a list of what zstd needed and the tool did not
have. This day took the first three points of that list: a piece too large for one question,
what a file piece needs from C's library, and a planted bug that no test can see. Opus agents
built each change from a written brief, the main session reviewed it, and the full checks
(`devtools/gates.sh`) ran clean three times (`q24` to `q26`). All of it is on main. Then the
pieces that had been waiting were asked for again.

**The result.** zstd stands at 32 of 38 pieces in Rust. It was 23 of 30: the plan has more
pieces because three of them were cut into eleven, not because the program grew. The 32 are
25,537 lines of C, 56 in every 100 of the program's 45,395, and 26,787 lines of Rust (the two
modules the tool writes itself are not counted), with no `unsafe` in any `logic.rs`. As on the
first day nothing was written by hand: Opus wrote every test program and every line of Rust
through the hand-off, from the tool's question alone, with no hint from the main session.

**Decided: a circle of files too large for one question is cut into its files.**
- *What it was.* Files that call each other in a circle were always one piece, whatever their
  size. Six of zstd's files, 596,933 bytes, made one piece that no model could be asked about.
- *The rule.* A circle of more than 100,000 bytes of C is now cut, and each file is a piece of
  its own. `[plan] cut_cycles_above_bytes` in `harness.toml` changes the size; `0` never cuts.
- *The order.* In a circle no order is perfect: some piece must be moved before another that it
  calls. The pieces are ordered so that few calls go to a piece that moves later. Such a call is
  written down as "needs" (the later piece is linked into the earlier one's test) and not as a
  dependency, so the plan's own order never runs in a circle.
- *What is never cut, or never joined again.* A circle that someone already worked on as one
  piece stays one, so no work is lost. The circle holding `main` is never cut, because that
  piece is never linked into another piece's test. A cut the plan already holds stays cut,
  whatever the setting says later: joining the pieces again would have lost the work on all of
  them but one. A piece set aside because its files no longer form a circle now says so; before,
  the plan said its files were gone, which was false.
- *On zstd.* Three circles were cut: six files around the compressor (596,933 bytes), two of
  the decompressor (119,602) and three of the dictionary builder (119,746). They became eleven
  pieces, and seven of the eleven are in Rust today.
- *Its limit.* It cuts between files, never inside one. Three of the eleven are single files
  still too large for one answer.

**Decided: what a piece's C calls in C's library, its Rust may reach too.**
- *The principle.* The Rust of a piece should be able to do what its C does, and no more. Two
  pieces had been declined on 2026-12-19 because their C asks things of C's library that the
  Rust had no allowed way to ask.
- *What was built.* `src/sys.rs`, the module the tool writes into a piece's crate, had nine safe
  functions. It now also covers a stream (C's word for an open file, or for the program's input
  and output) that a caller hands in: read, write, move in it, ask the position, flush, close,
  the end-of-file and error flags, its descriptor (the system's number for it), its buffering,
  and whether it is the standard input, output or error. It also covers opening a stream to hand
  out, asking whether something is the terminal, C's error number (read and set), a file's
  times, the time, `perror`, and on Apple systems a system value by its name.
- *Who gets it.* A piece whose C opens files, as before, or whose C calls one of the names the
  module covers. Its question gains a section, `[C LIBRARY]`, that lists exactly the items that
  stand for the calls its C makes.
- *A fault of our own design, caught before the push.* The main session had designed the stream
  so that it could be copied. Safe Rust could then close one copy and go on using the other,
  which reads or writes memory that is no longer the stream's. Safe Rust is meant to make that
  impossible. Now a stream cannot be copied and closing uses it up, and a test shows that code
  which uses a closed stream does not compile.
- *Two more holes of the same kind*, found by looking for them: a descriptor that Rust and C
  could both close, and C's `strerror`, which may keep its words in one place shared by all
  threads (`strerror_r` is used now).
- *What stays a written rule.* Some things no Rust type can enforce, such as C closing a stream
  that the Rust still holds. C itself leaves them undefined. The module's notes say each one
  where it applies.

**Decided: the person sees every planted bug a test program missed, and may rule one out.**
- *Why it is theirs.* The tool plants small bugs in the C to see whether a test program catches
  them. Some change the code and nothing any test could observe. The tool cannot tell such a bug
  from one the test program should have caught, and it must not guess.
- *How.* `harness gen-driver <piece> --missed` lists every missed bug with a short key and its
  line of C. `--rule-out <key> --because "<reason>"` keeps the decision and its reason in
  `units/<piece>/ruled-out.jsonl`. `--take-back <key>` undoes it. A decision is about the C it
  was made on, and lapses when that C changes.
- *What it changes in the count.* A bug ruled out is still planted and run. If the test program
  misses it, it is not counted and another is drawn in its place; if the test program catches
  it, it counts. The words always say how many were ruled out. The pass rule is the same, 15 of
  24.
- *Why taking one back unseats the pass.* A pass reached with a bug left out is true only while
  that decision stands. When the person takes it back, the pass stops counting, and the tool
  says why and what to do. Otherwise a decision nobody holds any more would go on holding up an
  accepted test program.
- *Ruling out every counted bug is a refusal, not a pass:* nothing would be left to show that
  the test program can catch anything.
- *The newest measure is kept even when it fails* (`driver-measure.json`), so what was missed
  can be looked at without running it again.
- *Proved on a copy* of zstd's `u-dibio`: 14 of 24 caught, and with one bug ruled out 15 of 24.
  On the real run no bug has been ruled out. That is the person's decision, bug by bug.

**What the zstd run showed.** Nine pieces went into Rust, each accepted on its first Rust
answer.

| Piece | Lines of C | Test program (planted bugs caught) | Note |
|---|---|---|---|
| `u-zstd_ddict` | 276 | 23 of 24, first try | |
| `u-zstd_opt` | 1,578 | 20 of 24, first try | the answer was about 48,000 bytes, close to the limit |
| `u-zstd_ldm` | 745 | 19 of 24, first try | |
| `u-zstd_compress_superblock` | 697 | 21 of 24, second try | the first was refused with no more than "sanitizer reported errors" |
| `u-zstdcli_trace` | 173 | not measured, rightly | its functions are switched off in this build, so all 51 places for a bug compile to the original's code; the first piece with the larger module in its crate |
| `u-fileio_asyncio` | 664 | 17 of 24, first try | declined on 2026-12-19; the writer put Rust's own lock in the space the C's lock has inside the struct |
| `u-zdict` | 1,137 | 17 of 24, first try | |
| `u-fastcover` | 772 | 17 of 24, second try | the first missed bugs that only change messages on the error stream |
| `u-util` | 1,977 | 21 of 24, first try | declined on 2026-12-19 for the terminal check, the error number, a file's times and the processor count |

`u-dibio` and `u-benchzstd` are tested together with pieces that were cut, so they were checked
again after the cut: both green. The check on real files (719 inputs, 8 ways, 5,752 runs)
agreed with the all-C program on every run after 27 pieces, after 29 and after 32.

What it does not show is on `docs/STATUS.md`. One point is new. Three of the nine
(`u-zstd_compress_superblock`, `u-zdict`, `u-fastcover`) are never reached by those runs, and
two more (`u-zstd_ldm`, `u-zstd_ddict`) are barely touched, because they serve options and
modes that no named way uses. For these the agreement on 5,752 runs says almost nothing; what
speaks for them is their own test programs.

**Still in C, and why.**
- `u-cover` (1,347 lines): parked. The planted-bug measure said "no bug could be planted" in it,
  which cannot be right for that much ordinary C, and so its test program was accepted without
  being measured. That is a fault of the tool, and its cause is being looked for. The piece's
  Rust is not asked for until it is fixed.
- `u-zstd_decompress` (108,862 bytes, and it shares a large struct), `u-zstdmt_compress` (85,657
  bytes) and `u-zstd_compress` (370,532 bytes, 8,404 lines): too large for one answer, and
  nothing cuts inside a file yet.
- `u-fileio`: its C calls `raise` (it sends itself a signal), which the tool cannot move.
- `u-zstdcli`: it holds `main` and reads the environment. It moves last.

**What the writers' reports showed about the tool's questions.** Each point comes from at least
one writer's own words. The order is the main session's, the most serious first. None is fixed
yet.
1. *A section can describe code that this build switches off.* `[C LIBRARY]`, `[FILES]` and the
   lists of helpers go by the source text. So `u-zstdcli_trace` was told that its C opens files,
   which it does not in this build, and `u-util` was told of three calls the Mac build never
   makes. This is the one that could lead to wrong Rust.
2. *A test program has no approved way to capture what a piece prints to the error stream.* Four
   writers said the question does not say whether that text is compared. It cost `u-fastcover` a
   try.
3. *No sizes or field positions from the C compiler.* Three writers took a lock's size from
   memory, and two worked out the layout of a large struct by hand. A wrong one would still
   build, and would read the wrong memory.
4. *A refusal by the memory checker carries no message, file or line.*
5. *Whether a test program may call other pieces' functions, or whether they are linked in, is
   never said.* Every writer of a test program asked.
6. *The model is shown only ten of the bugs it missed.*
7. *Only read-only streams in memory are allowed*, so what a piece writes after moving in a
   stream cannot be tested.
8. *Places where C leaves the result undefined are not named* (a shift by more than 32, content
   larger than its space). The Rust must choose a behaviour there, and the person should be told
   which.
9. *Smaller:* memory functions supplied by a caller that take one more argument than the memory
   module allows for; a helper that is really a macro for a private function; two rules about
   where a header's helpers live that pull against each other; lists of callable functions that
   name many the C never uses; and `exit_program` called from two threads at once is undefined,
   which the model is not told.

**Decided: name the model that really answers.** The builders and the writers reported their
own model as Opus 5.6 (`claude-opus-5-6`). The briefs had told builders to sign their commits
as Opus 5.5, and zstd's answers of 2026-12-19 were recorded with `--model claude-opus-5-5`.
Which Opus wrote those cannot be told now. From this day a commit is signed with, and an answer
recorded under, the model that the session doing the work names: the builders' commits and the
answers of this day say 5.6. `CLAUDE.md` still names `claude-opus-5-5` for hand-off answers.
The person was asked whether to change that line and has not answered.

**Decided: what may be deleted without asking.** The disk had 65 GB free. With the person's yes,
47 build folders were deleted, 330 GB: 45 builders' build folders, an old build copy
(`target/debug-old-2026-12-16`) and the tests' folder (`target/tmp`), each by its exact, checked
path. The person then gave one standing yes: a builder's build folder goes without asking once
its work is on `main` and the full checks have passed, and only through
`devtools/clean-builder-builds.sh --delete agent-<id>`, which checks each folder first.
Everything else is asked first. The rule is in `CLAUDE.md`. So is a second one: six background
waits had run for eleven days, because each searched for a command by its text and so found
itself. They were stopped, and a wait now never searches that way.

**What the main session records about its own work.**
- Check that an answer file's name is free before handing it to a writer. One kept answer was
  overwritten; its text was restored from the tool's own record.
- Never tell a builder to delete its scratch folders: the person's rule allows the checked
  script and nothing else. Two builders refused, and were right.
- Never copy fresh programs into the test folder while a run is using them.
- A builder signs with the model its own session names, not with one the brief names.

**Left, and the session's to design, in this order:**
1. Repair the planted-bug measure, then move `u-cover`.
2. Ask the C compiler for struct sizes and field positions, give them to the writer, and check
   them when the Rust is built.
3. Fix the questions, by the list above, the first two points first.
4. A file too large for one answer: cut a file into parts, or raise the reply limit by an
   estimate of what the piece needs.
5. The environment, signals, and the module for the piece holding `main`, so that zstd can be
   finished whole in Rust.
6. The cockpit's actions for missed bugs (measure again, ask for a stronger test program, see
   the bugs it missed); and the question for a stronger test program shows every miss.

Also owed: the person's rulings on the bugs that `u-dibio`'s test program missed, each shown to
them with its line of C. The smaller points of the 2026-12-19 list that this day did not touch
are still open.

**Revisit when** a file can be cut into parts, or the environment and signals can be moved: zstd
is still the program to finish whole, and `docs/STATUS.md` the page to update.

## 2026-12-21, the later part — zstd at 34 of 38: the tool stops taking its own blindness for a pass, and a piece whose result varies is not counted

**Why.** The entry above was written at midday. It left a list: repair the way the tool measures
a test program, ask the C compiler for sizes and positions, correct the questions. The rest of
the day did those three and asked for the pieces that had waited on them. Opus agents built each
change from a written brief, the main session reviewed it, and each went through the full checks
before it was pushed. All of it is on `main` (8b94e45e).

**The result.** zstd stands at 34 of 38 pieces in Rust. The 34 are 29,395 lines of C, 65 in
every 100 of the program's 45,395, and 29,581 lines of Rust (the modules the tool writes itself
are not counted), with no `unsafe` in any `logic.rs`. Nothing was written by hand.

| Piece | Lines of C | Test program (planted bugs caught) | Its Rust |
|---|---|---|---|
| `u-cover` | 1,347 | 17 of 24, out of 646 places | accepted on the first answer |
| `u-zstd_decompress` | 2,511 | 23 of 24, out of 1,307 places, second try | accepted on the first answer |
| `u-zstdmt_compress` | 1,948 | 22 of 24, out of 1,108 places, second try | accepted on the first answer, then turned back |

- `u-cover` was parked at midday because the tool could not measure its test program. Once it
  could, the same test program passed. The C keeps a lock (what stops two threads from changing
  the same thing at once) inside a struct. The writer used one lock for the whole process in its
  place. The test program of `u-fastcover`, which uses threads and is linked with this piece,
  passes.
- `u-zstd_decompress` has 60 functions other code may call, and shares a struct of 95,968 bytes.
  It was the first piece asked for with the C compiler's own positions in the question. All of
  zstd's decompression is now in Rust.
- Both second tries had one cause. The first test program called functions that belong to other
  pieces, three of them for `u-zstd_decompress`. That is against a rule the question did not
  state. It does now.

*Checked again.* All 34 pieces were re-checked on the program as it stands, the last time at
18:21, all green. The check on real files (719 inputs, 8 ways, 5,752 runs) agreed with the all-C
program on every run at 33 pieces and again at 34. With `u-zstd_decompress` in, every one of
those runs that decompresses goes through its Rust.

**What went wrong: a piece whose result varies.** `u-zstdmt_compress` compresses with several
threads. Its Rust passed the judge and was accepted. The next re-check turned it back: with the
memory checker on, the test program printed "allocs=16" at one point where the C printed
"allocs=18". That is the number of times the code asked for memory; the number of bytes was the
same.
- *How often.* Of its first nine checks, six passed and three failed. Two of the three failed
  without the memory checker as well. A replay of the recorded answer just after was refused
  too.
- *What it points to.* Several threads work at once, and which gets there first differs from run
  to run. So the count depends on timing. In each failed check the Rust asked for memory fewer
  times than the C at some point. In one of them it asked more often at another point (17
  against 16), and there the C's own count also differed between its two runs.
- *What is not known.* Whether the Rust is wrong, or whether the test program prints something
  that even the C does not keep steady.
- *What was done.* The piece is out of the program and marked in progress. The main session had
  told the person "35 of 38" and corrected it to 34 within the hour.

**Decided: a piece whose result varies is not counted, and is not repaired until the tool can
tell.** A new answer judged by one run could pass by luck, and nobody would know. Being built,
not finished when this was written:
- the runs are repeated for a piece that starts threads, and it is green only if every run
  agrees;
- a refusal says on how many of the runs the result differed;
- such a refusal leads to a repair that carries the evidence. Today the tool says "does not
  reproduce from its traces" and to pass `--retry`, which starts over and tells the writer
  nothing;
- the four accepted pieces that use threads (`u-pool`, `u-fileio_asyncio`, `u-cover`,
  `u-fastcover`) are checked again with the repeats.

**Decided: bugs are planted in code the tool cannot parse, and a file it did not read is no
pass** (4444ddd3).
- *The fault.* The tool reads C with a parser, which gives up on a stretch it cannot follow. The
  bug-planter skipped everything inside such a stretch and said nothing. In `cover.c` the cause
  is a function whose first line is written twice, once for each side of an `#if` (a switch the
  compiler reads): two braces open and only one closes.
- *What it changed.* Places where a bug can be planted, before and after:

| File | Before | After |
|---|---|---|
| `zstd_compress.c` | 0 | 4,828 |
| `cover.c` | 0 | 646 |
| `fileio.c` | 360 | 2,230 |
| `zstd_decompress_block.c` | 2,007 | 2,108 |
| lz4's `lz4.c` | 0 | 2,196 |

  Seven more of zstd's files gained 2 to 18, 29 are unchanged, and none went down.
- *The guard.* If fewer than half of the lines that hold something to change got a place, the
  measure stops and says it is the tool's fault, not the test program's. An old record with no
  places, for C that has code, no longer counts, and the tool names the command that measures
  again without a model.
- *Not fixed.* `u-xxhash`: its code lives in a header and bugs are planted only in `.c` files.
  So its test program was never measured, and it still counts.
- *On the person's own lz4 project*, the main piece's test program will show as out of date
  until it is measured again.

**Decided: the C compiler says how large each struct is and where its fields lie, and the Rust
is checked against it** (5a88af87, de663927).
- *Why.* A struct is a group of values in one block of memory. When C and Rust share one, both
  must agree where each value sits. The writers (always the model) worked this out themselves or
  went from memory. A wrong position would still build, and would read the wrong memory.
- *What it does.* The tool compiles the piece's C with the judge's exact settings and reads the
  numbers from what the compiler wrote; nothing is run. The question gains a section,
  `[LAYOUTS]`. The tool writes a file, `src/layout.rs`, into the piece's crate, and every
  C-shaped struct in the answer must carry one check line. A wrong position then stops the build
  and names the field, for example: "the C compiler has field `staticSize` of `ZSTD_DCtx` at
  byte 30168; your `DCtx.static_size` is at byte 30160".
- *A large struct need not be copied whole.* The Rust may copy only its first part, used through
  a pointer the C gives, or treat it as a closed block.
- *What it showed on the Rust already accepted.* Of the 131 copies the writers had made, 130 could be
  compared, and every one agrees with the compiler, on size and on 796 field positions. The
  other one matches no C type. So no accepted piece was reading the wrong memory. Three writers
  had taken a lock's size (64 and 48 bytes) from memory, and were right.

**Decided: the question for a test program says what it is held to** (4c46294c). A writer used
to learn three things only by being refused.
- *What it may call* is one list now, read by both the check and the question. Functions of
  other pieces are refused although they are linked in. The question says so, and says what to
  do about an argument that only another piece can make.
- *The error stream* (where a program writes its messages) was always compared, byte for byte.
  The question had said not to write there, and not that it counts. It now says so and gives the
  approved way: make the piece print its message, and mark the case with a line of the test
  program's own on the same stream.
- *A refusal by the memory checker* carries the checker's own words. The one that read only
  "sanitizer reported errors" at midday now reads "huf_compress.c:945:55: runtime error: shift
  exponent 64 is too large for 64-bit type 'size_t'".
- *How to wait for threads, and which compile settings apply,* are said too.
- No rule of judgement changed, so no accepted test program has to be asked for again.

**Decided: the question for a piece's Rust says what its C does in this build** (8b94e45e).
- *What it does.* C source often holds code that a given build switches off. The tool now asks
  the compiler what the piece defines, calls and reaches in this build, and the question follows
  that and not the source text. What a piece is allowed, by the person's recorded grants, is
  unchanged.
- *What had been wrong, over the 38 pieces.* `u-zstdcli_trace` was told its C opens files, which
  it does not in this build. `u-util` was told of three calls the Mac build never makes. Five
  pieces were told their C calls `fwrite` where it calls `fprintf`: the compiler swaps one for
  the other to save time, and the tool had read the result of the swap. About twenty functions
  in six pieces were listed as "not compiled" though they are. Many pieces were offered
  functions their C never calls, and several were not told of helpers their C uses.
- *One piece*, `u-zstdcli_trace`, holds a grant its build never uses.
- *Checked on 33 accepted answers*, judged again with the new build from their own records: 30
  are green. The other three are refused, and the older build refuses them too, with the same
  words: `u-zstd_common` "does not reproduce from its traces", and the check of the test program
  is out of date for `u-dibio` and `u-benchzstd`. The cause is being looked into. The records
  were not touched.

**Decided: a test program may still not call functions of other pieces, for now.** The rule
exists so that a test program cannot tell the C side from the Rust side and copy an answer.
Without it a test program could make a dictionary or a group of threads to pass in, but it would
be less independent, and a failure would no longer say clearly whose fault it is. The two test
programs that ran into the rule caught 23 and 22 of 24 planted bugs without it. *Revisit when* a
test program fails the rule of 15 in 24 because of an argument it cannot make.

**The full checks.** Four runs, `q27` to `q30`. In `q29` one test of the cockpit failed
(`the_hint_line_says_what_the_selected_row_is`, already on the list of tests that fail by time
on a busy machine) while two builders were compiling, and passed when run alone. The other three
were clean. Tests at `q30`: core 483, llm 398, oracle 731, cli 259, tui 981, mcp 99, and scan
135. Each finished builder's build folder was deleted through
`devtools/clean-builder-builds.sh`, about 5 GB each.

**What the writers' reports added to the faults in the questions.** Of the midday list's nine
points, the changes above answer the first five. The rest are still open, but for the lists of
functions the C never uses. New since then:
- There is no approved way to use a C lock, or to put something in its place. Five writers had
  to invent one.
- zstd lets its caller supply the functions that hand out memory, and those take one more
  argument, `opaque`. The memory module the tool writes has no place for it. Three writers
  called the caller's functions directly.
- The advice "thin wrappers, safe logic" fits poorly a piece whose data is raw memory shared
  between threads. One writer used about 35 small wrappers.
- The limit on a reply, 16,384 tokens (a token is a piece of a word), was the hard part for both
  large pieces. The writers put their answers at 15,000 to 16,500, which leaves no room for a
  repair. One made its exported functions with a macro, code that writes code, to save room.

**Still in C, and why.**
- `u-zstdmt_compress`: in progress, above.
- `u-zstd_compress` (8,404 lines): its question would be about 235,000 tokens against a limit of
  180,000, and nothing cuts inside a file.
- `u-fileio`: its C calls `raise`, which sends a signal.
- `u-zstdcli`: it holds `main` and reads the environment. It moves last.

**In flight when this was written, not done:**
- The work on varying results, above.
- A trial of cutting a large C file, by a fixed method and not by a model, into several C files
  that together are the same program, so that `zstd_compress.c` can move as several pieces.
- The question for a test program made to follow the build, as the question for the Rust now
  does; and the question for the Rust saying what to do with a C lock.

**Next, in this order:**
1. The work on varying results lands, then `u-zstdmt_compress` is repaired through the tool.
2. A file too large for one answer. The trial decides how.
3. Signals and the environment in the tool's own module, for `u-fileio` and the piece holding
   `main`, so that zstd can be finished whole in Rust.
4. Planted bugs for code in a header (`u-xxhash`).
5. The reply limit against large pieces.
6. The memory module's functions with the `opaque` argument.
7. The cockpit's actions for missed bugs; and the question for a stronger test program shows
   every miss.

Still owed to the person: the bugs `u-dibio`'s test program missed, each with its line of C, for
their ruling.

**Revisit when** the repeated runs are in: `docs/STATUS.md` then says whether the four accepted
pieces that use threads held.

## 2026-12-21, the evening — zstd at 35 of 38: a result counts only when it is the same on every run

**Why.** The entry above ended with a piece that had been accepted and then turned back, because
its result was not the same from run to run, and with a first point to do: make the tool able to
tell. The evening did that, moved the piece, corrected two questions, and tried out how a file
too large for one answer can be cut. As before, Opus agents built each change from a written
brief and the main session reviewed it before it was pushed.

**The result.** zstd stands at 35 of 38 pieces in Rust, all verified on the program as it
stands. The 35 are 31,343 lines of C, 69 in every 100 of the program's 45,395, and 30,783 lines
of Rust, counted as in the entries above (the modules the tool writes itself are not counted),
with no `unsafe` in any `logic.rs`. Nothing was written by hand.

**What was wrong with `u-zstdmt_compress`: its test program.** This piece compresses with
several threads (parts of a program that work at the same time). The entry above did not know
whether the fault was in the Rust or in the test program. The builder who looked into it ran the
test program again and again on the C alone. It printed how many times the code had asked for
memory, and that depends on which thread runs first. The builder counted a different result in 6
of 40 runs alone, and in 17 of 40 with four running at once. A test program that does not agree
with itself on the C cannot judge any Rust. The piece had been accepted on two checks that
happened to pass.

**Decided: a result counts only when it is the same on every run** (01ace186).
- *Which pieces.* A piece "runs threads" when its C calls `pthread_create` (C's way to start a
  thread), or when a function it calls does, however far down. In zstd these are eight.
- *How many runs.* Each build of such a piece's test program is run up to 20 times, four at
  once: with the C and with the Rust, plainly and under the memory checker. After a minute of
  repeats the tool stops early, but never before 8 runs. Nothing is built twice.
- *Before a Rust is blamed*, the C is run up to 40 more times. If the C varies after all, the
  test program is at fault and the tool says so.
- *A planted bug counts as caught* only if two further runs show it too. This can only lower
  what a test program is credited with.
- *A piece without threads* has its Rust run twice instead of once.
- *The words.* A test program that varies on the C is refused with "the test program does not
  give the same result on every run with the C itself", how many of how many runs differed, and
  the first difference. The tool can then ask for a repair that tells the writer what varied.
  Before, it said only "does not reproduce from its traces".
- *A lucky check does not undo it.* A result once seen to vary stays refused until the test
  program or the Rust changes.
- *Older passes.* A threaded piece accepted on single runs reads as out of date, and `harness
  verify --behind` makes the check again without a model.
- *Its limit.* Twenty runs miss a fault that shows one time in twenty about one time in three.
- *An older puzzle, answered.* The recorded answer of `u-zstd_common` was refused when judged
  again because a rule that had once turned down one of its replies has since been loosened. The
  tool now adds that to its message, and that it says nothing against the piece's Rust.

**What the rule showed on zstd.**
- *The seven threaded pieces already accepted* (`u-pool`, `u-fileio_asyncio`, `u-dibio`,
  `u-benchzstd`, `u-zdict`, `u-cover`, `u-fastcover`) were checked again under it: all green,
  the same on each of 20 runs. The entry above spoke of four; three more reach a thread through
  a function they call.
- *`u-zstdmt_compress`.* Its new test program gives the same on every run and catches 19 of 24
  planted bugs. The old one had been credited with 22. The two numbers are of two different
  programs, and the old one's catches were counted on one run each, so some may have been its
  own wobble. Nobody measured how many. The lower number is the one to trust.
- *It was not a repair.* The question for that test program was asked from scratch. It held
  neither the old program nor what had varied. So the repair question this change adds has not
  yet been used on a real piece.
- *The Rust was asked for afresh too*, because the question had changed that afternoon
  (8b94e45e) and an answer belongs to its question. The new Rust was green on its first answer.
  The first Rust was never tried with the new test program: whether it was right is not known.
- *Checked again.* The 34 other pieces: all green. The piece itself, three more times: green.
  The check on real files with 35 pieces: the same result as the all-C program on 5,752 runs.

**Three larger input files, and what they show.** None of the 719 files was above 512 KB, and by
zstd's own C the program hands its work to worker threads only above that size. So the
real-files check had never gone through this piece's main work. Three files were made from
zstd's own source files, with nothing downloaded: 700,000, 3,000,000 and 4,000,000 bytes. The
check then agreed on 5,776 runs (722 files, 8 ways); 1,358 of them ended with an error on both
sides. Two things must be said beside that number:
- That the 18 runs which compress these files go through the worker threads is a reading of the
  source. The tool does not report it.
- By the same reading only two of the 18 (the two largest files at level 1) are cut into more
  than one job. In the other 16 a single worker does everything. A file above 8 MB would give
  several jobs at the usual level too.

**`u-dibio` got a stronger test program.** Its test program caught 14 of 24 planted bugs, one
short of the rule. The entry above left its missed bugs to the person, to rule out one by one.
Instead a stronger test program was asked for and accepted at 15 of 24, exactly the rule, and
the Rust is green against it. No planted bug had to be ruled out.

**Decided: the question for a test program follows the build too** (87568d20). C source holds
code that a given build switches off. Since the afternoon the question for a piece's Rust has
told only what this build compiles. The question for its test program still read the whole
source: a piece whose file code is switched off was told that its C reads and writes files, and
seven pieces were told that functions they do compile are "not compiled". Both questions now
read the same answer from the C compiler, so they cannot contradict each other. What a test
program is allowed did not change, and no accepted one has to be asked for again.

**Decided: the question for a piece's Rust says what stands for a C lock** (2a5cd43f). A lock
keeps two threads from changing the same thing at once. Rust may not call C's lock functions
here, and the question gave no approved replacement, so each writer had to invent one. The
question now has a section on it, for a piece whose C uses a lock: which of Rust's own locks to
use, where it may live, how it is made and dropped, and what order between the threads must
stay. When code outside the piece takes the same lock, a Rust lock would keep nobody out; the
writer is told how to see that and to answer that the piece cannot be moved. The judge would
most likely not find that case by itself. No rule of judgement changed. The question for
`u-zstdmt_compress` was asked before this section was on `main`, so no real piece has been
written with it yet.

**Proved in a trial, not on `main`: a file too large for one answer can be cut into parts.**
- *What was tried.* A cutter, a fixed method and not a model, cuts one C file between its
  functions into several C files that together are the same program. With parts of up to 60,000
  bytes of functions it cut `zstd_compress.c` into 6, `fileio.c` into 3 and `zstd_decompress.c`
  into 2.
- *What proves it.* The cut program compiled with no new warnings. With all three files cut it
  gave the same results as the uncut one on 2,532 pairs of whole-program runs. The builder also
  reported 2,844 pairs with only `zstd_compress.c` cut. No difference was seen.
- *How widely it works.* Of 52 other files of zstd, lz4 and cJSON, 47 could be cut and passed the
  checks of the compiled parts (two of them came out as a single part). Of the other five, four
  were refused with a reason before anything was compiled, and one failed a check: private data
  would have stood in two parts.
- *The price.* Functions that were private to the file can now be called between its parts; in
  `zstd_compress.c` 56 of them. And each part becomes a Rust crate (a package of its own), so
  the finished Rust keeps the seams of the cut.

**Decided: how the tool will use the cut.**
- A file above 110,000 bytes is cut into parts of about 40,000 bytes. The parts are kept beside
  the plan, and the person's source is never written over.
- A cut is used only if it passes four checks: it compiles, the exported names match, the private
  data match, and the whole-program runs match. Otherwise the file stays whole, with one line
  saying why.
- The piece holding `main` is never cut, and a file already moved whole stays whole.

**The full checks.** Two runs, both clean. `q31`, on the first change: core 485, llm 401, oracle
741, cli 264, tui 981, mcp 99. `q32`, on all three, from 19:38 to 20:03: core 485, llm 411,
oracle 743, cli 264, tui 981, mcp 99. The scan tests, run beside them: 135 both times.

**What the evening's run showed wrong in the tool, not fixed yet.**
1. The question for a stronger test program starts from scratch. It shows neither the old program
   nor the bugs it missed.
2. When a stronger test program replaces the old one of a verified piece, `harness verify
   --behind` says "nothing to do" while `harness state status` prints that status and evidence
   disagree. Checking the piece by name clears it.
3. The status line and `harness migrate` can disagree about whether the check of a test program
   is out of date.
4. No bug can be planted in code that lives in a header, so `u-xxhash`'s test program is still
   unmeasured.
5. `u-pool`'s accepted Rust never drops its locks when a pool is freed: a small leak that no
   check reports.

**Still in C, and why.**
- `u-zstd_compress` (8,404 lines): too large for one answer.
- `u-fileio`: its C sends itself a signal (a message from the system, such as "stop").
- `u-zstdcli`: it holds `main` and reads the environment (settings given from outside). It moves
  last.

**Being built when this was written, not on `main`, so not done:**
- (a) The cut, wired into the plan and the builds. The builder's first plan on a copy of the zstd
  run cut `zstd_compress.c` into 9 parts, the same on 3,722 runs. It left `fileio.c` whole,
  because one of its private functions has a name already in use elsewhere and prints that name.
- (b) The first four faults in the list above.
- (c) Two new permissions the person can give a piece: reading the environment, and signals, with
  words that say no test sends a signal.

**Next, in this order:**
1. (a), (b) and (c) onto `main`, each reviewed and through the full checks.
2. `harness plan` on the real zstd run, then the parts of `zstd_compress.c`, piece by piece.
3. Ask the person for the two permissions on the real run, then `u-fileio`, and `u-zstdcli` last.
4. The reply limit of 16,384 tokens, which the writers of the two largest pieces nearly reached.
5. The memory module's functions with zstd's extra `opaque` argument.
6. `u-pool`'s leak.
7. The cockpit's actions for missed planted bugs.

**Revisit when** a varying result slips past the 20 runs, or the first parts of `zstd_compress.c`
have been moved: then it is known whether parts of 40,000 bytes suit a writer.

## 2026-12-21, the night — zstd at 39 of 46: a file too large for one question is cut, and the memory checker turns out to judge a different C

**Why.** The entry above ended with three things being built. The first of them, cutting a C file
that is too large for one question, went onto `main` in the night and was used on the real zstd
run. The run then met a fault of the tool's own that nobody had expected.

**The result.** zstd stands at 39 of 46 pieces in Rust. The program did not grow: one piece became
nine. The 39 are 34,458 lines of C, 76 in every 100 of the program's 45,395, and 36,277 lines of
Rust, counted as in the entries above (of a part of the cut file, only the lines of its own
functions), with no `unsafe` in any `logic.rs`. Nothing was written by hand.

**Decided and built: `harness plan` cuts a C file that is too large** (161f4bf1, 35dca25e,
1fa9788e, 0f69ea90, 683e60f4).
- *When.* A file above `[plan] cut_files_above_bytes` (110,000 unless the project says otherwise)
  is cut into parts of about `[plan] cut_part_bytes` (40,000), made of its own functions. The parts
  are written beside the plan, never into the person's source.
- *Four checks before a cut counts.* Every part compiles with no new warning. The parts together
  give the names the file gave, and none clashes. No private variable that can change ends up in
  two parts. And the whole program built from the parts gives the same result as the original, on
  the scenarios and on the input files. No new run is started after 120 seconds.
- *A cut that could not be checked is not recorded* (a time-out, a fault of the computer's): the
  plan goes on, says why, and the next one tries again. A cut that fails a check is recorded, and
  the file stays one piece.
- *What was judged before the cut* counts only while the original file and its headers still have
  the digest on record (a digest is a short fingerprint of a file's content).
- *A cut can be made again* with `harness plan --cut-again FILE`.
- *What it costs.* Functions that were private to the file can be called between the parts. Each
  part becomes a Rust crate of its own. Speed was not measured. And "the same result" is shown on
  the runs that were made; it is not proven.

**The lesson of the night: the gate was clean on a version with a real fault.** The full checks
passed on 1fa9788e (`q33`, 20:29:26 to 21:01:58).
- *The first review.* A reviewer who only read the code, and had not built it, then found three
  things. A verdict made before a cut stayed "fresh" after the C file was edited. No test made any
  of the four checks fail. And "the same result" counted runs where both sides ended in an error.
- *The second review.* The repair (0f69ea90) had a fault of its own: when a file could no longer be
  cut, the pieces left over from its parts made `harness plan` refuse, for good.
- *The third review* cleared the repair of that (683e60f4).
- **Decided:** a change that touches whether a verdict is current, what a piece is permitted, or
  what the person is told gets an independent review, by someone who only reads, BEFORE the gate.
  It is pushed only when the reviewer clears it and the gate is clean on that exact code. *Why:*
  the gate runs the tests we thought of. It cannot see the test nobody wrote.

**The full checks.** `q34` (21:54:21 to 22:26:20) was not clean: one test of the judge's speed code
failed (`stale_launchers_go_but_never_one_in_use`). It passed in `q35` and `q36`; the logs do not
say why it failed. `q35` was on work that is not on `main`. `q36`, 22:53:51 to 23:19:23, was clean on
683e60f4: core 491, llm 411, oracle 753, cli 274, tui 981, mcp 99, and scan 155.

**What the cut did on zstd** (23:20:17 to 23:22:32).
- `lib/compress/zstd_compress.c` (370,532 bytes): "cut into 9 parts. The program built from the
  parts gave the same result as the original on 3,662 runs (all 10 of its scenarios, and 456 of 723
  input files in 8 ways). On 836 of these runs both ended with an error. Not run, for time: 267
  input files. 61 functions that were private to it can now be called between the parts".
- `programs/fileio.c` (155,023 bytes) "stays one piece: it could not be cut: line 1441:
  `ZSTD_cycleLog` is taken, and its body prints its own name". The name is used by another file too,
  so the part would need a new one, and the function would then print the new name.
- All 35 pieces already in Rust were re-checked on the cut program: green. The count became 35 of
  46.
- A fourth larger input file (8,300,000 bytes) had been added at 20:15, beside the three of the
  evening, all made from zstd's own sources. The check on real files is now 5,784 runs (723 files,
  8 ways), and 1,360 of them end with an error on both sides. The new file was meant to be large
  enough for several jobs at zstd's usual level. By the C it is not: that takes 8,388,608 bytes. It
  gives several jobs at level 1 only.

**The nine parts.** All nine have an accepted test program.

| Part | Lines of its functions | Planted bugs caught, of 24 | Test program | Its Rust |
|---|---|---|---|---|
| 1 | 1,069 | 24 | first answer | refused at the memory checker, parked |
| 2 | 741 | 23 | first answer | refused at the memory checker, parked |
| 3 | 802 | 23 | first answer | not asked for |
| 4 | 839 | 23 | first answer | refused at the memory checker, parked |
| 5 | 791 | 23 | one repair | accepted on the first answer |
| 6 | 833 | 18 | first answer | not asked for |
| 7 | 786 | 22 | one repair | accepted on the first answer |
| 8 | 796 | 21 | first answer | accepted on the first answer |
| 9 | 742 | 18 | first answer | accepted on the first answer |

- *The two repairs* were made from the tool's own refusal, with no hint from us. Part 5: "the -O0
  build prints something else than -O2" (the same program built without and with the compiler's
  speed work). The test program copied a stretch of memory onto itself with `memcpy`, which C does
  not allow; one line changed it to `memmove`. Part 7: "1 of 22 runs differed from the others". Its
  writer took the two values that depend on timing out of what is printed.
- *Checked again.* With parts 7, 8 and 9 in, 37 pieces were re-checked, all green (23:54:51 to
  00:02:22), and the check on real files agreed on all 5,784 runs with 38 of 46 in Rust. With part 5 in
  as well, the 38 others were re-checked, all green (00:08:50 to 00:17:08), and the check on real
  files agreed on all 5,784 runs with 39 of 46 (done at 00:20:27).
- *Parts can be answered side by side.* Accepting one part's Rust did not change the questions the
  other parts were waiting for.
- *Part 8 is reached by no run of the whole program*, and part 9 hardly, by the tool's own map of
  what each named way calls. They rest on their test programs.
- *The Rust of parts 5, 7, 8 and 9 was not run under the memory checker.* The tool does that only for
  Rust that gives memory back to C itself, and theirs does not. 15 of the 39 pieces have that check.

**What went wrong: with the memory checker on, zstd's C is a different program.** Parts 1, 2 and 4
were the only ones judged whose Rust gives memory back to C itself, and all three were refused at
that step.
- *The cause.* `lib/compress/zstd_cwksp.h` (lines 227 and 368 to 383) sees that it is being built
  with the checker. It then adds 128 spare bytes on each side of the blocks in its working memory,
  and marks memory off-limits through the checker's own interface (`__asan_poison_memory_region`).
  It does so unless the switch `ZSTD_ASAN_DONT_POISON_WORKSPACE` is defined.
- *Part 1.* The test program prints whether a given size was enough. "The plain run printed
  "static off=0 size=5281 made=1", the checked run "static off=0 size=5281 made=0"". No Rust can
  match both, and the tool said so: "the test program is what must change".
- *Part 2.* The Rust wrote where the checked C had marked memory off-limits: "use-after-poison".
  The C alone also printed two different sizes: "ectx0 1095383" and "ectx0 1097687".
- *Part 4.* "zstd_compress.c:2676:9: runtime error: store to null pointer". That line is not in part
  4 but in part 3, which is still C. Our reading, not proven by a run: `u-zstd_ldm`, accepted long
  ago, works out in Rust how much memory a table needs, without the spare bytes. The checked C then
  takes memory with them, and the last block it asks for no longer fits. When the test program was
  accepted, every other piece was linked as C, and the same run was clean.

**Two faults of the tool, both ours.**
- *It accepted test programs that could not judge.* Before accepting one it does run it with the C
  under the memory checker, and asks that the run be clean and the same each time. It never compares
  what that run prints with what the plain run prints. For parts 1 and 2 that would have shown the
  difference before any Rust was asked for. So three Rust answers were paid for that no judge could
  accept.
- *It asked the wrong writer.* When it finds this while judging the Rust, it writes a repair question
  for the Rust, though its own evidence says that the C alone already differs. Those three questions
  were handed to nobody.

**Decided, not built: the fix.**
- (a) A test program is accepted only if, linked with the C built for the memory checker, it also
  prints the same as in the plain build. Otherwise it is refused, with the line that differs.
- (b) The judge of the Rust never asks the Rust's writer in that case. The test program stops
  counting, the Rust answer is kept, and the next question is for the test program.
- (c) `harness plan` notices C that calls the checker's own interface. It says so with file and line,
  and names the switch the C itself guards it with. A setting gives defines (switches for the
  compiler) that are used only in the checker's build.
- (d) The question for a test program says that the checked run is compared.
- (e) The refusal's words name the C's own marking.
- *What (a) alone does not catch* is part 4, if our reading is right: with every other piece in C the
  checked run was clean. There it is (c) that helps.
- *Turned down:* leaving the memory checker out for such a piece. It is the only check that sees a
  block given back twice.
- *The person's to decide:* setting zstd's own switch on the real run. The checker then no longer
  sees zstd's own markings inside its working memory. Not asked yet.

**Built and in review, not on `main`.**
- *Permissions for the environment and for signals:* `harness allow <piece> environment|signals
  --yes`, and `--take-back`. Decided in review: a yes counts only if this computer recorded it, so a
  yes inside a downloaded plan gives nothing. Nothing of an accepted piece is rewritten for lack of a
  yes. A yes does not survive its file being cut; each part asks for itself, and a part's yes goes
  when a new cut changes that part's text. The third review found that going back to an older try
  (`harness promote … --replace`) could run a Rust whose yes was taken back. That is being fixed.
- *Four small gaps from the evening's list.* The question for a stronger test program shows the one
  in use and the planted bugs it missed. `verify --behind` takes pieces whose test program was
  replaced. One decision says whether a test program still counts. Bugs are planted in a piece's own
  header code (`u-xxhash`: from 0 places to 548, on a copy). One review, seventeen points, all done;
  it is being joined onto the file cut.

**What the writers of the nine parts said, not fixed yet.**
- The limit on a reply, 16,384 tokens, is tight for a part; seven writers said so.
- The question for a part does not show what the functions of its sibling parts require, nor whether
  a test program may repeat a struct that is defined only in the `.c` file.
- It says asserts (the C's own checks on itself) are live, though this project turns them off.
- The refusal "the -O0 build prints something else than -O2" gives lengths and a position, and not
  the line that differs.
- There is no approved way to place a buffer at a multiple of 64 bytes, and no room in the memory
  helpers for an allocator that takes an `opaque` argument.

**Known limits of the cut, none of which blocks.** The message for a lost record should say to run
`harness plan` again first. No test covers "the record is lost, work exists, the file must stay
whole". That the file holding `main` is never cut is checked only for a first cut. Past 2,000 input
files the rest are "not run, for time". And each cut file is checked with the others whole, never
several cut together.

**What the main session got wrong this night.** It twice wrote clock times from memory that were about
half an hour ahead of the logs. It believed it was near the limit of its context when the usage tool
said 65%. Both have one answer: read the log or the tool, then write. The first account of the memory
checker, that the tool never ran a test program under it with the C, was also wrong, and was corrected
from the records while this entry was written.

**Still in C, and why.**
- Parts 1, 2, 3, 4 and 6 of `zstd_compress.c`: they wait for the fix above.
- `u-fileio`: signals; and it cannot be cut.
- `u-zstdcli`: it holds `main` and reads the environment. It moves last.

**Next, in this order:** the permissions onto `main`, then the four gaps, then the memory-checker fix,
each reviewed before the gate; then the five parts, and the two pieces that need the person's yes.
The kickoff has the detail.

**Revisit when** the five parts are judged again: then it is known whether the reading of part 4 was
right, and whether parts of 40,000 bytes suit a writer.

## 2026-12-22 — Permissions a person gives, one answer on whether a test program counts, and a third answer that took four rounds

zstd stands where it stood, at 39 of 46 pieces in Rust. This entry is about the tool. Two changes went
onto `main`: the permissions, and the four small gaps. A third, the fix for the memory checker, is built
and in review and is **not on `main`**.

**Decided: two things a piece's Rust may do only when the person says yes.** They are reading the
environment (settings given to a program from outside) and handling signals (messages from the system,
such as "stop"). `harness allow <piece> environment` (or `signals`) shows what the yes means and what the
checks do not see of it. `--yes` records it; `--take-back` takes it out.
- *Why a yes is needed.* The checks see only part of either. Every judged run has the same small
  environment, with none of the person's own settings in it, unless an input sets some. And no run is
  ever sent a signal: in the piece's test program a stand-in writes down which signals the code asks
  for. What the Rust does when a real one arrives is not compared, and the tool says so.
- *What stays refused, yes or no:* changing the environment or walking through it, and every other way
  to change how signals reach a program.

**Decided: what a yes covers.**
- *It counts only if this computer recorded it.* A plan can be downloaded, and a yes written inside it
  is somebody else's.
- *It is asked before anything moves.* A try that does what waits for a yes is refused by `promote`,
  `promote --replace` and `migrate`, and nothing has changed after the refusal.
- *Nothing of an accepted piece is rewritten for lack of a yes.* Taking a yes back stops new work and new
  checks on that piece. It does not break a program that works.
- *Each permission is checked by itself.* A yes to the environment is none to signals.
- *A yes is for the C the person was asked about.* It does not survive its file being cut into parts:
  each part asks for itself. A part's yes goes when a new cut changes that part's text.
- *One waiting piece does not hold up the others.* `verify --behind` passes over it, checks the rest,
  names it with the reason and the command, and ends with exit 1, so the run never reads as clean.
- *The piece that holds the program's start has no test program,* so there the text of the Rust is all
  there is to go by. It is read by names, not by calls. The accepted Rust is asked too, not only a new
  try. Three ways round the names (`link_name`, a `path` attribute, `include!`) are red.

**What independent reviews found after the builder's own tests had passed.** This is the lesson of the
change. By the session's notes it was read five times.
- The first readings found that a yes inside a project counted as the person's own, that taking a yes back
  took working Rust out of the program, and that the checks did not say what they had not compared.
- The third found that going back to an older try (`promote --replace`) could build, run and accept a Rust
  whose yes had been taken back.
- The fourth found spellings that the text check missed: a function handed on as a value, one brought in
  under another name, the whole module under another name, everything in it taken at once. It also found
  that checking the accepted Rust again never asked the question.
- The fifth found a fault in the repair of the fourth. `main.rs` is the tool's own file and is written
  again before every build, so what a person types there never runs. The new check read it all the same,
  and turned an accepted program red for a line that was gone at the next check. It is passed over now.

The first four readings came before the first full gate on this work (`q37`). The fourth let its two
points wait, so the repairs of the fourth and the fifth went in after that gate, and `q38` ran on them.
*Why the tests missed all of it:* the builder tests the ways in that it thought of; somebody who did
not build it looks for the others.

**A test that passed or failed by luck.** One test plants a Rust whose result differs from run to run, and
expects the tool to notice within twenty runs. That Rust differed on one run in four, so all twenty agreed
about three times in a thousand. The gate met one of those times. It now differs on one run in two, and
twenty runs all agree about twice in a million. *The lesson:* a test that rests on chance needs its odds
worked out and written beside it.

**The four gaps are closed.** What each was, and what the tool does now:
- *A question for a stronger test program started from nothing.* It now shows the test program in use, each
  planted bug it missed (the function, the line of C, the change), and each bug the person ruled out, with
  the reason.
- *A piece whose test program had been replaced had to be re-checked by name.* `verify --behind` now takes
  every piece whose check is out of date for a reason that a re-check clears, and says the reason.
- *Different commands gave different answers on whether a test program still counts.* There is now one
  answer, and every command and the cockpit ask for it. `harness gen-driver <piece> --measure-again`
  measures one again with no model, and so does the cockpit ("Measure its test program again"). What is
  out of date gives its true reason; a piece is no longer called a contradiction when it is only behind.
- *No bug was ever planted in code that a header holds.* It is now, when that code is the piece's own. The
  bug goes into a copy; the header itself is never changed.

**On the real zstd run** the hashing piece's test program was then measured, with no model, in 4.3 seconds:
"caught 24 of 24 planted bugs — 548 places a bug could go, 33 tried: 6 compiled to the same code as the
original (thrown out), 3 did not build, 24 counted". Before, its strength had never been known. After it
all 39 pieces read verified and current.

**The lesson that matters more than the four gaps: a third answer to a yes-or-no question.**
- *How it began.* A piece whose test program the tool could not measure was told to "measure it again",
  for ever. The small fix was a record that says "could not be measured". So "does this test program
  count?" now had three answers: yes, no, and "we could not tell".
- *What followed* was four rounds of review, because each round closed only the places somebody had
  spotted. First, the new record could take the place of a real measure. Then new Rust could still be
  accepted on it, by asking for a changed Rust, by `promote`, and by the cockpit's "Make it faster"; and a
  later measure that failed was hidden behind it.
- *What ended it* was the rule, stated once: **a "could not be measured" record is a note, never a pass.
  It lets the run, the build, the export and the re-check go on, and they say so. It never lets a command
  make, accept, replace or steer Rust for the piece. Any real measure, passed or failed, rules over it.**
  It is one function in the code (`Check::judges_no_new_rust`).
- *And a list.* The builder was asked for every place that reads the record, and which side of the rule
  each is on. The list found two that nobody had spotted: the scoring step (`bench`) counted such a piece
  as verified, and the cockpit still offered six actions that replace its Rust.

**Decided, a working rule:** a change that adds a state many places read gets a stated rule, and a list of
its readers, in the FIRST brief. *Why.* Reviewing place by place finds the places one at a time.

**Known limits.**
- `harness verify` asks nothing about the test program's own check, as before. So Rust changed by hand in
  such a piece's folder, and then re-checked, is accepted on a test program that nobody measured.
- A piece already in Rust that is allowed signals later needs a new test program: the old one was made
  before the tool wrote down what a piece asks for.
- A piece in Rust whose measure no longer counts, and which the tool cannot measure, stays "out of date"
  until the tool is mended. The terminal's `harness export` still writes the program and says so. The
  cockpit keeps the piece on its Next line and refuses to write the program.

**The gates.** All three ran the six crates.

| Gate | On | From, to | Tests passed: core, llm, oracle, cli, tui, mcp | Result |
|---|---|---|---|---|
| `q37` | the permissions | 00:40:58, 01:04:17 | 506, 415, 762, 285, 984, 100 | one failed in cli: the test of luck above. Alone it passed four times out of four; then it was mended |
| `q38` | the same, with the last two repairs | 01:39:17, 02:07:59 | 508, 415, 762, 287, 983, 100 | one failed in tui: "timed out waiting for the chat's runtime", a timed test on a busy machine. Alone, its file passed twice, 7 of 7 |
| `q39` | the four gaps on top | 03:51:52, 04:14:05 | 511, 424, 769, 294, 996, 101 | clean |

`harness-scan`, which the gate runs apart, passed 155, 155 and 157.

**The memory-checker fix: built, in review, NOT on `main`.** Its design is in the entry before this one.
All that follows was seen on a COPY of the zstd run, by the session's notes; the real run was not touched.
- *It does what was designed.* `harness plan` names the C that changes under the checker and the switch it
  seems to offer. Without the switch the three kept answers are refused, now for the right reason. With it
  they were judged again, with no model, and accepted: 42 of 46 on the copy.
- *The first review found that the tool explained a possible real fault away.* It said "no model can repair
  that" when another piece's Rust had a part in the failure. It now looks for that piece: each accepted
  piece alone as Rust, all the others as C. On the copy it names `u-zstd_ldm`.
- *The cause is in zstd's own source,* so our reading of part 4 was right. `ZSTD_ldm_getTableSize` adds up
  sizes with a helper that adds 128 bytes on each side of a block when the checker is on. The Rust is right
  for the normal program, so it asks for too little there.
- *The second review found that the search's words still said more than it saw.* The rule given: it says
  only what it saw, and it names a piece only on evidence that repeats.
- The second round, the join with the four gaps, is being built.

**Found on the copy, and true of the real run.** The accepted Rust of `u-timefn` counts time from its own
first call, so it can read a time of exactly 0, which the C never does. It was accepted on runs where that
did not happen. A re-check may turn it red, and the tool will then ask for its repair.

**Asked of the person on 2026-12-22, not answered; nothing is recorded or set before they do.**
- Whether `u-zstdcli` may read the environment, and `u-fileio` handle signals, on the zstd trial.
- Whether to set zstd's switch, `ZSTD_ASAN_DONT_POISON_WORKSPACE`, for the memory-checker builds of that
  trial. What it costs, in the tool's words: "the checker may no longer see what the C marks for it itself,
  so a fault there may go unseen".

**Next:** the memory-checker fix onto `main`; then, once the person has answered, the seven pieces left of
zstd. The kickoff has the order.

**Revisit when** a piece allowed signals or the environment is judged for the first time: then it is known
whether what the tool says it did not compare is enough for the person to decide by.

## 2026-12-22, the morning — The memory-checker fix is on `main`: a check with no verdict is neither green nor red, and a line that promises "no model" keeps it everywhere

The fix that the last two entries describe as designed, and then as in review, went onto `main` at 08:39
(32 commits, gate `q40`). zstd's real run has the new programs and stands where it stood: 39 of 46 pieces
in Rust, all 39 verified and current. The seven left are held until the person answers.

**What the tool does now.** The memory checker is a special build of the C that catches misuse of memory.
Some C notices that it is being checked and does something else. Then the judge was comparing the Rust
with a different program.
- *A setting for those builds alone.* `memory_checker_defines`, under `[oracle]` in `harness.toml`, gives
  switches to the builds with the memory checker and to no others. `harness plan` says when the C names
  the checker, where, which pieces read it, the switch the C seems to offer, and what it may cost. The tool
  never sets it.
- *A test program is accepted only if the C prints the same in the plain and in the checked build.*
- *The C is asked before the Rust is blamed.* When a check with the memory checker fails and all the others
  pass, there are three cases. The C is clean there: the failure is the Rust's. The C fails, but not when
  every other piece is C too: the Rust of another piece has a part in it. The C fails even then: the cause
  is the test program, or something that changed since it was accepted, or it does not happen on every run.
- *In the last two cases there is no verdict,* and the tool never makes one up. It is stored, and every
  place that shows the piece says it. An accepted piece keeps its Rust and its last result, and no longer
  counts as current. `verify --behind` goes on with the others, names it at the end and exits 1.
- *An answer that was paid for is kept,* and judged once the cause is gone. It is kept for the C it was
  given; when that C changes, the next try asks anew.
- *A repair that an older version asked of the wrong writer is taken back,* once, and moved, not deleted.
- *The search for the piece behind a failure* tries each piece alone as Rust, with all the others as C. It
  names one only when it happens twice, and says only what it saw. When the checker reported no fault in
  memory, it says that the cause is not known.
- *`harness run` does more by itself.* For a piece still in C it measures an outdated test program again,
  which asks no model, and goes on to the Rust. It judges only the kept answers that are its own: one that
  the cockpit's chat asked for, or that another model gave, it leaves out, and names the command. It says
  how many pieces in Rust are behind, and that `harness verify --behind` checks them.
- *A test program once seen to vary is never cleared by the same text passing once.* A new one is needed.
- *A checker's report shows a Rust function as Rust writes it.*

**Five readings by an independent reviewer,** by the session's account; the order of the commits fits it.
- *The first two* found that "no model can repair that" explained a possible real fault away; that an
  accepted piece kept its old green when its re-check could not be judged; and that the search's words
  claimed more than it had seen, in four situations.
- *The third:* `harness run` promised to measure test programs again by itself, and did not. The cockpit did.
- *The fourth:* `harness run` promised that no model is asked for a kept answer, and then asked one, when
  the cockpit's chat had asked for that answer. Three of its findings were this one promise, broken in
  different places. The builder found a fourth, in the main session's own wording.
- *The fifth* found nothing to fix first.

The words are now the same everywhere, from one place in the code: it "asks a model only if the judge says
no to it or its question has changed since".

**Decided: a line that promises no model, no cost or no call is true on every path that prints it, or it is
not printed.** The brief that repairs such a line orders the list of every place that prints it. *Why.* The
person decides by these lines whether to press the key, and a promise that holds on most paths is found out
on the one where it costs money.

**The gate.** `q40` on `1ae0a498`, from 08:14:59 to 08:38:46: clean. Tests passed: core 531, llm 429, oracle
788, cli 308, tui 1001, mcp 102; `harness-scan` 157.

**The proof, on a COPY of the zstd run, with zstd's switch set. It does not count for the real run.**
- `harness run --list` said that 39 pieces in Rust were behind. (A copy moved to a new folder has to be
  checked again in any case.)
- One `harness run`, 235 seconds: it measured the test programs of parts 4, 1 and 2 again (23, 24 and 23 of
  24 planted bugs caught), judged their three kept answers with no question to a model, and accepted them.
  It measured part 3 (23 of 24) and stopped at the question for its Rust. It did not reach part 6.
- `harness verify --behind`, 468 seconds: "41 pieces re-checked on the program as it stands — all green".
- The copy then stood at 42 of 46, all 42 verified and current.

**On the real run** the test programs of parts 1, 2, 3, 4 and 6 now read "measure it again": they were
accepted before this comparison existed. The next `harness run` does that itself. It waits for the switch.

**Known limits.**
- A measure that cannot be made is tried again on every run. It costs time, never a model.
- When the only sign that a test program varies is in the judge's last verdict on the Rust, a new measure
  does not ask about it. It reads the test program's own records.
- The cockpit and `harness run` differ in two cases: a try that passed and waits for the person, and a last
  check that was red. `run` measures the test program first; the cockpit leaves the piece out. Neither
  accepts anything there.
- A kept answer whose question changed, while its C did not, is never judged, and the tool does not put it
  away by itself (`harness drop-try` does). Being mended with the questions, below.
- `run --list` reads the pieces twice, about a quarter of a second more on zstd. Being mended.
- The clock piece `u-timefn` can read a time of exactly 0. On copies it was checked again six times: red
  once, at 01:50, for exactly this ("getTime nonzero=1" from the C, "getTime nonzero=0" from the Rust), and
  green five times.

**Decided, not built: a piece that reads the clock is judged on twenty runs,** as one with threads is.
*Why.* `u-timefn` shows that one run can be luck there too. It makes meeting a rare difference likelier. It
does not make it certain.

**In review, NOT on `main`: what the writers of zstd's Rust met in the tool's questions.** Thirteen commits
so far.
- A refusal of a test program shows the first line that differed, not only a position.
- A handed-off answer has no reply limit, and the request file itself says how to answer.
- A part of a cut file keeps the comment above a neighbouring part's function, which often says what a
  caller must see to.
- The questions say what they had left unsaid: on types private to a file, `assert`, aligned memory,
  allocators that take an extra argument, and function pointers.
- What a try has seen fail stays seen when it is run again.
- *Its last round is being built:* a kept answer survives changed question words.

**Decided: programs with that work do not replace the trial's until a copy proves it.** An answer is found
by the exact bytes of its question. New words give every question a new key, so the three kept answers would
not be found, and they would be paid for again.

**Also being built,** the reviewer's smaller points on the memory-checker fix: lines that say "at no cost"
where that holds only for the hand-off; the free measure offered after the C was mended; three red measures
in a row no longer sending the person to `harness doctor`; an open question in the cockpit that shows no
answer file; and the double reading above.

**Next, in this order:** the question work, with gate `q41`; the real zstd run, once the person has answered;
the clock pieces. The kickoff has the detail.

**Revisit when** the person has answered about the switch: then the three kept answers are judged on the real
run, and it is known whether what the copy showed holds there.

## 2026-12-22, the afternoon — What once varied varies for good, and a run that did not end proves nothing the first time

Two follow-ups to the memory-checker fix went onto `main`: nine commits (gate `q41`, pushed at 10:55) and
fourteen (gate `q42`, pushed at 13:55). Both are about one question: when may the tool trust a test
program? zstd's real run has the new programs and stands where it stood, at 39 of 46.

**What the tool does now.**
- *A test program that did not pass is measured first, for nothing, once something was mended:* its C, its own
  text, or a piece it is linked with. Before, a model was asked at once.
- *What was found to vary is written down.* The piece's folder holds a list, `found-to-vary.jsonl`: the C, the
  text of the test program and the linked pieces it was found on. It is only ever added to.
- *What the judge finds of a test program goes on that list too,* when every piece linked with it was C.
  `harness verify` holds a result that passes to the list, so a lucky run does not turn it green.
- *A run that did not end in time, or could not be started, is first a note.* The tool keeps every record as it
  was, says "A busy machine does that too, so it says nothing certain", and names the free measure. The
  second time on the same files it is a result.
- *A run that ended and printed something else is a result at once.* No busy machine does that.
- *A measure that does not pass is a result, and stops no run.* After three in a row, one line names
  `harness doctor`, and the run goes on.
- *Lines that promised a replay "at no cost" now say it of a hand-off only.* With a model connected directly
  every turn is a new call.
- *`harness run --list` reads the pieces once.* On a zstd copy with 42 pieces behind that took it from 3.26
  to 1.65 seconds, by the builder's measure.

**Decided: what was once found to vary on a set of files varies on those files for good,** whatever was
measured in between, and in whatever order the linked pieces are listed. *Why.* A pass after such a finding
is luck. If only the last finding counts, an edit that is made and then undone gives the old text a clean
start. The way on is a new test program, or a mended one. The tool compares bytes, so a changed comment
also counts as other files; the page on test programs says to change what varies.

**Decided: a run that did not end says nothing certain about a test program that is in place.** First it is a
note, the second time a result. *Why.* A busy machine does it to a good program too. A note is never a pass,
is never put on the list, and stops no run. A test program that a model has just written gets no such second
chance: there the model mends it.

**Decided, then reversed the same day: what the judge finds of a test program is recorded.** The main session
first decided not to, for fear of blaming the test program for the Rust of a neighbouring piece. The
reviewer showed what that left open. The tool stops and stores nothing, and the same Rust can be accepted
later on a lucky run. The reviewer also gave the rule that settles it: record it only when no linked piece is
in Rust, because then the test program ran as it does in its own check.

**Decided, NOT on `main` yet: in a question of trust every doubt answers "made elsewhere", never "made
here".** *Why.* A wrong "elsewhere" costs one more check. A wrong "here" lets a result count that nobody on this
computer made. It is part of the work in review, below.

**What the reviews found,** by the main session's account; the order of the commits fits it.
- The first version remembered only the last text that varied, so an older one could come back clean.
- The list that mended this then made a busy machine's time-out a finding for good. That version was on
  `main` after `q41`, and the trial's programs were held back until the note was in.
- In one narrow case the note made the judging of Rust milder: a run of the C that was cut off could clear a
  Rust that varies. Mended before the gate.
- `migrate` still called a run of the C that did not end a fault of the test program. Mended too.

*The lesson:* each repair of a rule about trust opened a new way round it, and it was the next reading, not
the tests, that saw it.

**The gates.** Both ran the six crates and were clean.

| Gate | On | From, to | Tests passed: core, llm, oracle, cli, tui, mcp | `harness-scan` |
|---|---|---|---|---|
| `q41` | `88dd3b59` | 10:24:21, 10:55:25 | 531, 429, 788, 312, 1001, 102 | 157 |
| `q42` | `066896c7` | 13:20:03, 13:54:35 | 532, 429, 791, 325, 1002, 102 | 157 |

**Shown on fresh COPIES of the zstd run. They do not count for the real one.**
- An untouched copy reads word for word the same with the final build as with an earlier one.
- With zstd's switch set, one `harness run`, 201 seconds, measured the test programs of parts 4, 1 and 2
  again, accepted their three kept answers with no question put, and stopped at part 3's question.
- `harness verify --behind`, 428 seconds: "41 pieces re-checked on the program as it stands — all green". The
  copy stood at 42 of 46.
- The note was shown on a real piece, `u-divsufsort`, given a limit of one second: "1 of 1 run did not end
  within 1 second". Its check still counted. With the limit put back it was measured in 13 seconds, 17 of
  24 planted bugs caught, and the note was gone.

**On the real run** the status after the new programs (13:55) has no line that differs from the one of 08:39,
but for the clock. The switch is not set and the two permissions are not given: the person was asked again
and has not answered.

**Known limits.**
- A test program that hangs once in very many runs may never be caught twice in a row, and then it counts.
  Accepted: the other choice blames good test programs for a busy machine.
- On `main` the tool knows "it varies" by name only for pieces that run threads. For the others the check does
  not pass, and nothing goes on the list. The work in review adds them.
- A compiler that runs out of time during a measure is still a result at once.
- A line that an earlier version put on a list for one time-out stays in the file, and nobody goes by it.
- With a model connected directly, "the answer is kept, and the same command judges it again" is not true yet.
  It is true of a hand-off. The work in review makes it true.
- An older version of the tool stops at a line of the new kind in the list. So a project never goes back to an
  older build.

**In review, NOT on `main`: the question work,** thirty commits by now, read six times by the reviewer, by the
main session's account. Beyond what the last entry says of it:
- A kept answer is judged first, whatever its question would say today. Shown on two copies: the three kept
  answers were accepted with no question put, though the questions have new words. The next piece's question
  did get a new name, and stands beside the old one.
- Rust once seen to vary is remembered, as a test program is.
- What decides is read from the records, never from a file's time. A copy made with plain `cp -R` squeezed the
  times of 317 files into four seconds and lost the order of most of them, and must read the same.
- A question that a newer one took the place of is shown as replaced.

It still has to be joined with the two landings of today, and read once more. **Before its programs reach the
trial,** they go into a staging folder, the trial's status is read with them, and the two are compared.

**Also in review,** a last small round on the memory-checker work: Rust is no longer blamed for a run of the C
that was itself cut off; the words quote a run that says more than a time-out; a C that never ends is
"could not be judged", and the answer is kept; and three such in a row stop a run, because with a connected
model each one is paid for.

**Later, in the kickoff's list:** "made elsewhere" by a list of what this computer made (today the tool lists
what came with a project, so a result changed after the adoption reads as made here); a hand-off run that
first does all the work that asks no model; a compiler time-out as a note.

**Next, in this order:** the question work and the small round, with gate `q43`; the real zstd run, once the
person has answered; the clock pieces. The kickoff has the detail.

**Revisit when** a test program is found that hangs now and then: then it is known whether two in a row is the
right line.

## 2026-12-22, the evening — zstd is whole in Rust: 46 of 46 pieces, and the same result as the C on 5,784 runs

zstd's command-line program (150 C files in the project, about 45,000 lines in the program) is the first
large program this tool has moved whole. The Rust program builds with cargo alone. What the runs do not
prove stands below, and belongs beside the result wherever it is told.

**The person's yes, 18:13.** Three questions had been waiting: may the file handling (`u-fileio`) handle
signals, may the program's start (`u-zstdcli`) read the environment, and may zstd's own switch,
`ZSTD_ASAN_DONT_POISON_WORKSPACE`, be set for the builds with the memory checker. They asked first what the
three meant. They were told in plain words, with a recommendation to say yes, and answered "then let's go
for it". The switch went into the trial's `harness.toml` at 18:46, for those builds alone. Its cost stays:
the checker may no longer see what zstd marks for it.

**Three landings.** Each was read by an independent reviewer before its gate, and each gate was clean.

| Gate | On | From, to | Pushed | Tests passed: core, llm, oracle, cli, tui, mcp | `harness-scan` |
|---|---|---|---|---|---|
| `q43` | `1d5c4772` | 18:01:39, 18:45:03 | 18:45 | 535, 429, 803, 333, 1004, 102 | 157 |
| `q44` | `5cb45052` | 20:45:33, 21:29:43 | 21:30 | 546, 476, 809, 350, 1007, 102 | 158 |
| `q45` | `7b487251` | 22:34:16, 23:15:21 | 23:15 | 551, 476, 810, 355, 1008, 102 | 158 |

- *`q43`, sixteen commits: runs that were cut off.* "The C did not end: could not be judged" is said only
  when every failed check is a run that was cut off and at least one of them is the C's. Any other fault
  seen beside it is a red. Three new answers in a row that cannot be judged stop a run. A compiler that runs
  out of time is a note the first time too.
- *`q44`, 49 commits: the question work, joined with the above.* The hand-off's request has no limit on the
  reply and says how to answer. A difference is shown as the first line that differs. The questions have
  better words for types, `assert`, alignment, allocators and function pointers. A kept answer is judged
  before anything new is asked. Rust that was seen to vary is remembered (`rust-found-to-vary.jsonl`), and
  Rust that was only cut off counts against it the second time in a row. What a cut-off run said holds only
  under the time limit it was seen with. "Made elsewhere" is read from the adoption file's digests, and
  `harness verify --made-elsewhere` checks those pieces here.
- *`q45`, fourteen commits: the rule below, and small points.* A longer limit is advised only where it can
  help. `verify` names a busy machine only when nothing else failed. An answer that was there before does
  not count towards the three that stop a run. A repair may add what the request's own rules ask for. The
  question says that Rust may declare C functions only where a section names them, and what stands for a
  clock. One end-to-end test had been dropped by accident and is back.

**Decided: a unit that is set aside is no piece of the program when none of its files is C of its own any
more.** Each file has left the project, or is held by a unit that is not set aside. Such a unit is not
counted, holds nothing back, and `export` passes over it. Where it is named, the reason is said. *Why.* On
the real run `harness run --list` said that the last piece "moves last, but u-parent-race is still C". That
was a unit the planner had set aside because its file is no longer among the program's files. No one could
ever have moved it, so zstd could never have been finished or written out.

*What still holds the last piece back:* a file that is still in the project and that no live unit holds.
There is one question for this, `harness_core::program::no_piece`, and every reader asks it. The reviewer
tried every way the planner sets a unit aside, and found none by which C that nobody stands for gets past,
given a scan that is up to date. Until the plan is made again, a unit whose files have just gone still
counts as a piece.

**The real run, from 39 to 46.** Every model answer came from an Opus writer (`claude-opus-5-6`) that saw only
the tool's own question, through the hand-off, with no hint from the session.

| | Pieces | |
|---|---|---|
| 18:50 | 42 | Parts 4, 1 and 2 of `zstd_compress`: the three kept answers, accepted with no model asked |
| then | 41 | The re-check after them found `u-timefn` red |
| 19:03 | 42 | `u-timefn` repaired by one writer through the tool's own repair question; twelve re-checks, all green |
| 21:44 | 44 | Parts 3 and 6, each on its first answer, with the new questions |
| 22:21 | 45 | `u-fileio`: a test program that catches 22 of 24 planted bugs, then 4,974 lines of Rust, both green on the first answer |
| 23:27 | 46 | `u-zstdcli`, the program's start, 2,840 lines, green on its first answer, moved with `harness run` |

The same `harness run` went straight on to the check on real inputs: 723 files in 8 ways, 5,784 runs. The
Rust program and the C program agree on every one; 1,360 end with an error on both sides. The status then
says 46 of 46, all verified, green and current. At 23:30 `harness export` wrote the program as a cargo
workspace of its own: 182 Rust files, 70,651 lines, no C file, and a README that says what was checked and
names 13 pieces with something worth knowing.

**The clock piece was a real fault.** `u-timefn` counts from its own first call, so its first reading could
be 0, which the C's never is. It had been accepted, and had passed re-checks since; on copies one check in
nine had shown it. Here the red came on the real run, and the tool's own repair mended it. It is one more
reason for the decision that is not built yet: judge a clock piece on twenty runs, as pieces with threads
are.

**What is NOT proved.** Say it wherever the result is said.
- No test sends a signal. Ctrl-C in the middle of work was never compared.
- No run set a variable the program reads (`ZSTD_CLEVEL`, `ZSTD_NBTHREADS`): a Rust that ignored them would
  pass.
- Thirteen pieces give C's memory back themselves, and the compiler cannot check that.
- The writer of the last piece could not call the C's "is this a terminal" helper, because the question
  gives no way to C's three standard streams. It wrote the lines of one tracing option from memory.
- Speed was not measured on the finished program, and zstd's own tests were not run on it.
- The Rust reads like the C it came from, and no person has reviewed it.
- It is one program, on one computer (macOS).

**What the writers met in the questions,** not mended yet:
- The request still carries `max_tokens` beside the words that say how to answer.
- Nothing gives C's `stdin`, `stdout` and `stderr`; `mmap` is not listed; `__FILE__` and `_POSIX_VERSION`
  are not given.
- It is not said which `assert` counts after `<assert.h>`, nor how `eprint!` stands to C's error stream.
- A plain `malloc` goes through a helper that zeroes the memory. "Logic may not release C memory" fits badly
  where the C frees inside the very call that creates.
- zstd leaves out its crash handlers when it is built with the memory checker, so the record of signals
  differs between the two builds.

**Known limits of the new rule,** six, all in the reviewer's list and next to be mended:
- `migrate` and `verify` on the last piece, and `export`, do not refuse an out-of-date scan as `run` does.
- `promote` and `override` take a unit that is no piece.
- `allow` and the permission lines of `plan` still name such units.
- The way back that is offered is wrong for a file that is still on disk but left out of the program's
  files.
- The refusal for a unit whose C other pieces hold names no way back.
- A file that stays in the program with no public function left holds the last piece back for good, and no
  line says why or what to do.

**Next, in this order:** those six, with gate `q46`; what the writers met; two slips in the exported README
(one piece is listed twice under Worth knowing, and one sentence stands between two list items); then what
was open before, the clock pieces first. The kickoff has the detail.

**Revisit when** a second large program is moved: then it is known how much of this was zstd's own. And when
a set-aside unit is ever found to hold C that no piece stands for: then the rule was too mild.

## 2026-12-23 — What finishes a program asks for a current scan, and a unit that is no piece is refused by every command that could accept it

**Seen.** The reviewer's read of the leftover-piece rule (2026-12-22, the evening) left six smaller findings.
Two were ways round the rule: `migrate` and `verify` on the piece that holds the program's start, and
`export`, given by name, did not ask whether the scan was current as `run` does, so a file put back since
the last scan was not seen; and `promote` and `override` accepted an old green try of a unit that is no
piece, which made it a piece again. Each got a test that failed before the mend: `export` wrote a whole
program without the file that had been put back, and `promote` set the leftover unit to verified.

**Decided.** One sentence holds the rule: every command that can change what such a unit is, or that
finishes the program, asks the one question (`harness_core::program::no_piece`) on a scan that is current.
"Current" is read from the files' hashes, never from a file's time. The check is paid only where the
program is finished (the last piece by any route, `export`, `inputs check`, `build --to`); checking any
other piece scans nothing. A refusal says what is true of the file (gone; there again; left out by a
hand-written list, the source folder or the project map; a part of a cut file) and names commands that
exist: no command puts one file into a list the project map made, so the words name `project map` and
`project accept <id>`. A file that stays in the program with no function other files call still holds the
last piece back (the safe side), and now says why and what a person can do. The written-out program's
README lists each piece once with all its notes.

**On `main`** as `e852d09d` (nine commits), after an independent read that found nothing to mend first and
a clean gate `q46` (core 553, llm 476, oracle 810, cli 357, tui 1010, mcp 102; scan 158). On the finished
zstd trial the new programs changed one unit's lines and nothing else (46 of 46), and `export` wrote the
program again with them: the three samples identical, 13 pieces under Worth knowing, each once.

**Left, and next.** One way to finish with C that nobody checked is still open, older than this work: a
hand-written file list where `old.c` is swapped for `new.c` that defines the same functions, then `scan`
without `plan`; the old piece still counts as accepted and `export` writes its Rust. The mend: what
finishes the program works out the plan in memory as `plan` does and refuses with "run `harness plan`
first" when a piece would be added or set aside ("every C file is held by a unit" would wrongly refuse
files that hold only variables or static functions). Seven smaller points go with it; the kickoff lists
them. Proposed and not built: a command that drops a set-aside unit whose compiled file defines nothing
other files can use.

**Built the same night, on `main` as `ae5e1300` (gate `q47`, clean: core 554, llm 476, oracle 810, cli 358,
tui 1010, mcp 102; scan 158; an independent read before the gate found nothing to mend first).** The rule:
a program is finished only on the plan `plan` would write now. `planner::plan_in_memory` is the one way of
planning, which `harness plan` itself uses; `program::is_todays` checks the scan, then the plan, wherever a
program is finished (the last piece by `verify`, `migrate`, `promote`, `override`, and its judge; `inputs
check`; `build --to`; `export`; `run` at its start, with `--list` and at its closing re-read). A refusal
names the first difference and the command. A person's own `blocked`, notes and order are no difference; a
changed `files` line or a unit added or deleted by hand is, and `plan` settles it. The builder tried the
swap with the check off: it was already refused, as "behind", with no way on. The real hole was a new C
file that was scanned and never planned: six finishing commands ended with success and never named it.
Both now refuse and name `harness plan`. The check costs about a tenth of a second on 151 files. On the
finished zstd trial the new programs were read BEFORE the gate and the push (`run --list`: every piece is
in Rust and accepted), and `export` wrote the program again after it.

**Is any way left?** None that the builder or the reviewer found. Two things stay true and are said here:
C in a file with only variables or private functions is held by no piece, by design, and nobody is told
at the finish; and with a damaged or missing project map the check can name the wrong command (`plan`,
which would set aside a piece that exists only through a header's functions). The second is the kickoff's
first item.

**Revisit when** a program with a hand-written file list is finished: the check has only met mapped ones.

## 2026-12-23, the morning — What a writer had to guess is kept and shown as its own word, and the questions give facts from the C as built

**Seen.** Four Opus writers answered the tool's questions for zstd's last pieces through the hand-off.
Every answer was accepted on the first try, and every writer said in its report to the session what the
question had not told it and what it therefore guessed: a version number the program prints, `__FILE__`,
the wording of one tracing option's lines, which `assert` counts, a helper it could not call for want of
C's standard streams, a C call (`mmap`) the question does not offer. No check saw any of it, and the tool
kept none of it: a person running the tool without that session would never have known.

**Decided: the rule for a writer's notes.** What a writer says it guessed, or could not do as the C does,
is the writer's own word, not a finding. The question asks for it (an optional line `RUHARNESS_NOTES`
after the files, then at most 8 notes of 300 characters); the tool keeps it with the try, made safe to
show; it is shown as the writer's words wherever that piece's "worth knowing" is shown (`verify`,
`migrate`, `promote`, `gen-driver`, the cockpit's line and cards, harness-mcp, the written-out program's
README), each time with "no check looked at it"; and it never changes a verdict, a count, or whether
anything is current. An answer without notes is as good as before. A repair's notes join the earlier ones,
because the files may still hold an earlier guess. A note is a model's text: it is never followed and
never quoted into a question.

**Decided: fewer guesses.** The questions now say, from the judge's own compiled C: whether `assert`
checks in this piece (from the object's undefined symbols; where the system is not known the older
sentences stay); the values of the macros the piece's text uses that system headers or the compiler
define (at most 60; changing ones such as the date are never in it, so a question's text and key stay the
same from run to run; nothing of the person's own paths); which lines of the C ask whether a memory
checker is on (a text search, said as one). One rule each for a C call the question does not offer (do
the same with what is offered if nothing outside can tell, and note it; otherwise answer blocked and name
the call) and for error output. In a hand-off's request file the number that is no limit is called
`max_tokens_if_called_directly`; the question's key is unchanged and files with the old name are read.

**Also in this landing.** A project map that is damaged, gone or older than the C is asked for first, by
the plan check and by `harness plan` itself, which used to write a plan with an accepted piece set aside
(one line of warning, or none) and now refuses before writing. The written-out program's README names C
files that no piece holds, where a program has them.

**On `main`** as `281f0636` (thirteen commits; some in between do not pass and one was never compiled by
itself: a search of history for a fault will meet them), after an independent read that found nothing to
mend first and a clean gate `q48` (core 558, llm 486, oracle 812, cli 361, tui 1011, mcp 102; scan 159).
The staged programs read the finished zstd trial before the push exactly as the programs in use did, and
`export` wrote the program again after it.

**Left.** A piece whose C prints its own file name cannot pass: the C prints this computer's full path
and the Rust's writer is told the short one; only one of the two writers is warned. The choice is the
judge's: build the C with the project's root mapped away, which puts every verdict behind once, or keep
such messages out of test programs. Seven smaller points of the reviewer's are in the kickoff. Nothing
was run on Linux.

**Revisit when** the first writer's notes come back on a real piece: are they what a person needs to know,
or noise? Eight notes of 300 characters was a guess of ours.

## 2026-12-23 — The critic's review: the result is real, two things said were not true, and the numbers were read too strongly

**Seen.** The person asked for an independent critic, "to verify we aren't cheating and making test runs
work. We don't want to create code to pass tests, or make false claims." One agent on Fable 5.2 read the
code, the trial, the records and the session's own messages. It ran no program of ours, and it was told that
the session which led the work was the party under review. Its report is kept whole:
`docs/reviews/2026-12-23-critic-is-the-result-real.md`.

**The verdict.** The result is real. The critic found no C in the finished program, no judge bent, no input
special-cased, no record edited to look right, and no code pushed that had not been cleared. Two things told
to the person were not true. And a reader is misled mainly by what was left out.

**Two things that were not true.**
1. *"Your ten feature scenarios" were not the person's.* The session that led the work wrote them on
   2026-12-20, and made the 42 input files too. The person was told "your" three times. That was false, and
   they have now been told so. The scenarios are narrow: four decompressions of zstd's own tiny golden
   files, five compression levels on one generated sample, one `-t`. So the party under review chose what
   "the same" means, and chose little.
2. *"What is not proved is also in that README" was half true.* The written-out README states three of the
   six points: thirteen pieces give C's memory back themselves, no test sends a signal, no person has
   reviewed the Rust. It does not state the guessed wording of the tracing option, the two variables no run
   set, or that speed was not measured. Those stood only in `docs/STATUS.md` and here. The README is what
   travels with the program.

*A third, which the session found itself after the report.* While the critic was reading, the person built
the written-out program and saw it finish in 0.04 seconds. The session told them that was because the tool
had built that folder already. That was a guess, said as a fact, and it was wrong: the build folder there
was made at 09:47 that morning, by the person's own first run of the command, and what they showed was a
later run. The tool builds the written-out program to check it and leaves no build folder in it. The person
was told the same day.

**True, but said too strongly, or with something left out.**
3. *The program's start is the least checked piece, and we did not say how little.* `u-zstdcli` (2,190 and
   643 lines, about 68 long options and 29 short ones) has no test program and no planted-bug measure. Its
   whole check is runs of the whole program on eight forms of the command, always to a pipe: `-c`, `-c` at
   levels 1, 5, 9, 13 and 19, `-d -c` and `-t`. Never compared with the C: `-h`, `-H`, `-V`, `-l`, `-b`,
   `--train`, `-o`, writing `file.zst` beside the input, `--rm`, `-f`, `-r`, `-q`/`-v`, `--long`, `-T`,
   `--ultra`, `--fast`, `-D`, `--patch-from`, input from stdin, the names `zstdcat` and `unzstd`, and either
   variable it reads. One case is known: the Rust prints `_POSIX_VERSION defined: 200112L`, and the same for
   `PLATFORM_POSIX_VERSION`, as fixed text that its writer guessed, where the C prints what the build
   defines. No run used `-V -vv`, so nobody knows whether they match.
4. *"5,784 runs, decompression included" reads as more than it is.* 4,338 of the runs compress. Of the other
   1,446, 1,360 end in "not a zstd file" on both sides. That leaves 86 runs, on 43 files, that really
   decompress or test. Of 676 project files among the inputs, 449 are under 4 KB.
5. *"In Rust" is not "safe Rust".* The critic counts 2,325 mentions of `unsafe` in the finished program. The
   session counted again the same day, with what each number counts: the keyword is used 2,130 times in
   code, 1,231 of them in the 46 `ffi.rs` files the model wrote and 899 in the helper modules the tool
   writes itself (`cmem.rs` 567, `sys.rs` 332); the other 195 mentions are 182 in the lines of each piece
   that forbid `unsafe` or name it, and 13 in comments. The 46 `ffi.rs`
   files (11,858 lines) hold 597 unsafe blocks and 563 exported functions in the shape of C,
   and pieces call each other only through such functions. The 46 `logic.rs` files (39,031 lines) hold no
   `unsafe`, which the tool enforces, and 397 mentions of raw pointers. We gave the second fact without the
   first.
6. *"From the question alone" was a rule, not a lock.* The writers were agents with file tools and a shell,
   told to open nothing else. Several said they listed folders or ran small scripts on their own drafts.
   Their answers are larger than a direct call may be: 158 KB for `fileio` and 102 KB for the start, where
   the trial's settings allow 16,384 tokens. The limit was lifted for the hand-off on 2026-12-22
   (`859407ad`, `e8267cb1`). So this is a result of the hand-off, not of the tool calling a model.
7. *Two writers' choices are not in the written-out README.* `u-fileio` reads a dictionary file into memory
   where the C maps it (`mmap`); its writer said that a strict reading might have called for answering
   "blocked". And the README says nothing of what the start's writer guessed.
8. *The planted-bug measure is a small sample under a mild rule.* Over 45 test programs: 30,874 places for a
   bug, 1,023 tried and counted, 882 caught, 141 missed. The rule passes a test program that misses 9 of 24.
   The lowest: `u-dibio` 15 of 24, six pieces at 17 of 24, `u-timefn` 10 of 13, `u-zstd_common` 2 of 2, and
   `u-zstdcli_trace` with none counted, because its functions are switched off in this build. "22 of 24" for
   `u-fileio` means 24 tried out of 2,230 places.
9. *One test program answers an earlier wording of its question.* The one of `u-zstd_decompress_block` was
   written for the request `b4c60905`. On 2026-12-20 the session filed it again, by hand, against the
   re-worded request `e288a6a8`. The text is the writer's, unchanged. Until now only a file of the session's
   own said so.
10. *"Six of the last seven on the first try" left things out.* Three of the seven (parts 4, 1 and 2) were
    answers written a day earlier, judged again after the switch was set and the tool was changed. Parts 3
    and 6 were held back until the questions were better. The trial as a whole took about 132 answers, and
    15 test programs and 8 pieces of Rust needed a second or a third.
11. *The memory-checker switch is project-wide.* It holds for every piece's builds with the checker. The
    person was told that it weakens the check "on those pieces".
12. *"An independent reviewer" is one Opus agent,* kept across all rounds and briefed each time by the
    session. It reads and runs nothing. Each landing was cleared by it before its gate, and where it said
    no, nothing was pushed.
13. *Two gaps in the gate.* `harness-detect` (13 tests) is in none of the six gate logs, `q43` to `q48`. And
    the guide's check was not run by the gate on the commits that changed documents only and were pushed
    after a gate; the session says it ran that check by hand, on the tree, before each such push.

**What the critic checked, and it holds.**
- The finished program has no C file and no build script, names no crate but its own, and links only the
  system's library. Of the two programs compared, one held no Rust and the other no compiled C.
- Every piece's Rust is the text of its accepted answer, byte for byte, in the trial and in the written-out
  program. Every test program stands in a writer's answer.
- No sample, input name or hash is named in the Rust. The judge compares output, error stream and files left
  byte for byte, and asks the C again before a difference counts.
- All 46 verdicts are green, current and of the same Rust everywhere, with no override and no ruling by
  hand. The writers' prompts held no hints. `u-timefn` was a real fault and a real repair.
- The numbers in the records match, and so do the six gates. Of 3,027 test names 7 went since 2026-12-19,
  each in a commit that says why.

**What it could not check without a run:** the options never compared; decompression of files of real size;
zstd's own tests with the Rust program in the C's place; Ctrl-C in the middle of work, and speed; a clean
build of a fresh copy, offline; `harness-detect`'s tests; whether a writer opened a file besides its
question. It did not trace the twelve green re-checks of `u-timefn`.

**Decided: a claim that is found wrong is corrected the same day,** to the person if it was said to them,
and in the record if it was written there. Older entries stay as they were written; this one corrects them.

**Decided: a number is said with what it counts.** Not "5,784 runs" alone, but how many forms of the
command, and how many of the runs did real work.

**Decided: the README of a written-out program must itself say how narrow its checks were.** *Why.* It is
the only page that travels with the program, and nobody who gets the program has read ours. This is work on
the tool and is not built; so is the wider comparison. Both stand first in the kickoff.

**Revisit when** the wider comparison has been run: say then what it found, whichever way it comes out.

## 2026-12-23 — The C's own file name is the same on every computer (gate `q49`)

**Seen.** C can print the name of its own source file: `__FILE__`, in an error message or a failed `assert`.
The judge gave the compiler each file by its full path, so such C printed this computer's folders. No Rust
could print the same, and on the next computer the C itself would print something else. A piece that did so
could never pass, and each answer would have been paid for in vain.

**Decided: in every build of the project's C whose program is run or whose code is compared, `__FILE__` is
the file's path from the project's root** (the compiler's flag `-fmacro-prefix-map`). *Why.* The Rust can
print that, and every computer gives the same answer. The full path stays, for the whole project, where the
flag cannot be used: a compiler that does not know it (gcc before 8, clang before 10), a project path with
`=` in it, and C that includes itself.

**Decided: the questions give the value read from the build, never one worked out from the file's place.**
*Why.* It can differ: generated C may name another file, and a compiler may take the flag and do nothing
with it. Both questions say it, the one for the test program and the one for the Rust.

**Decided: C that includes itself is recognised,** by `#include __FILE__`, by `__BASE_FILE__`, through a
chain of macros or a `-D` flag. *Why.* Such an include finds its file by the full path only, and the C would
stop compiling.

**Decided: there is a way on for what we did not foresee:** `[oracle] full_file_paths = true` in
`harness.toml`. It is off by default, and then nothing is recorded and nothing goes out of date. Changing it
puts the verdicts behind, and `harness verify --behind` settles them with no model. One case does ask a
model: a test program, of a piece not yet in Rust, whose output then holds the project's folder is refused,
and a new one is asked for. *The setting does not touch how a file is cut:* the parts of a cut file name it
by its path from the root in any case.

**Decided: a test program whose output holds the project's folder on this computer is refused,** with the
setting on or off. *Why.* The C agrees with itself here, yet the same check in another folder would not give
the same answer. *These words are not said of a red sample of the whole program.* A program that prints the
name of its input file prints the folder on both sides, and rightly.

**No verdict made before is put behind.** *Why.* No Rust knew the full path, so a piece that was green
cannot have had it in an output that was compared.

**The road, and what the review before the gate is for.** The first five commits had a yes from the
reviewer, with smaller points. The main session held them back all the same: the question stated a value of
`__FILE__` that nobody had read, and a project that includes itself would have stopped compiling with no way
on. With that added, the reviewer said no twice.
- *The first no, for two things.* The builder had added a rule of its own: no cutting of a file that uses
  `__FILE__` while the setting is on. It also stopped a cut that existed from being made again, a dead end.
  And one refusal had lost the line that names the setting. The ruling: the setting does not touch cutting
  at all.
- *The second no, for one thing.* The words about the project's folder had been added to a red sample of the
  whole program, where they can be false. The ruling: they come out whole. A sentence that can be false, in
  a question that costs money, is worse than none.
Then came the yes, and nothing had reached `main` before it. *The lesson:* both times the fault was in what
had been added to mend something else, so the mend is read again too.

**A test that failed once.** In the builder's full run the cockpit's test
`view::tests::map::no_act_or_item_lacks_a_line` failed with "this folder already holds migration results
made elsewhere", and passed when it was repeated. It was not put on the list of timed tests. The reviewer
found a cause by reading; no run has shown it. The walk over all screens (`each_fixture`) makes the same
scratch folder 21 times. Any command that writes the list of trusted folders drops each entry whose folder
is not there at that moment, and writes the list a little later. The tests' own helper (`testing::adopt`)
first reads the list without the lock, and may still see the entry that is about to go. The helper and the
dropping are from 2026-10-08, the walk from 2026-12-02. The mend, not done: the helper always records the
folder, under the lock.

*Until it is mended, in a gate:* that sentence from a test that makes the same scratch folder again (the
three walks: "line-walk", which is this one, "space-walk" and "words-walk") fits the cause, so the suite is
run again and it is noted. From any other test it is not explained, and it counts. In gate `q49` it did not
happen.

**Two faults a person can meet,** found on the way, on `main` before this round and not mended:
- *A project whose folder is missing for a while is forgotten.* It was moved, or its disk is not plugged in,
  while any command writes the list. Its entry is dropped. Later the project reads as "made elsewhere", and
  the yeses given with `harness allow` are gone too.
- *Two commands at once on a new project.* The first records the project only when it ends. The second is
  refused as "made elsewhere" and told to add `--adopt`, which would delete build folders and mark the
  verdicts as made elsewhere.

**The gate.** `q49` on `1f90b5d7` (thirteen commits), 10:13:02 to 10:55:31, clean, no test run twice: core
561, llm 489, oracle 820, cli 367, tui 1011, mcp 102. Beside it, by hand: `harness-scan` 160 and, for the
first time, `harness-detect` 13. Pushed at 10:55.

**On the real zstd run.** Before the gate the new programs read it with no line of its status different.
They went to it at 10:56:43. From 10:56:49 to 11:00:28 the check on real inputs agreed again: 5,784 runs,
which are 723 files in 8 forms of the command, 1,360 of them ending in the same error on both sides. It is
the same narrow check as before (the critic's entry, above). `u-fileio` was judged again, green; the program
was written out again, with its three samples identical; 46 of 46, and no line of the status different. That
shows only that nothing compared there depended on the full path.

**Not proved.**
- Which of two matching flags gcc takes. Only Apple clang 21 was tried; for gcc it rests on memory of how it
  is written.
- Anything on Linux.
- The refusal looks at what a test program prints, not inside the files it leaves in its folder. A path to
  the project that goes through a link is not noticed either.
- A red from `harness verify --behind` after the setting is turned on says nothing of why.
- The cause of the test that failed once was read, not reproduced.

**Next, after the critic's items:** the two faults and the race above. And three small points of the
reviewer's. When a file was cut only this minute, `harness plan` says how to keep a file whole but not how
to undo the cut (`crates/harness-oracle/src/cut.rs`): it should name the way, or say plainly that this cut
stays. The advice to take `full_file_paths` out (`crates/harness-cli/src/gen_driver.rs`) should begin "if it
is `__FILE__` that prints it". And `docs/topics/judge.md` still says "so no Rust can print it", which is
more than is true.

**Revisit when** a project is built with gcc; when a person meets either fault of the list of trusted
folders; or when a piece is refused for real because its test program prints the project's folder.

## 2026-12-23 — The wider comparison: 32 scenarios and 19,680 runs, nothing differs, and a false sentence of the tool's own

**Seen.** The critic's review said that zstd's start had been compared with the C in eight forms of its
command only, that 86 runs really decompressed or tested something, and that nobody knew whether some lines
a writer had guessed were right. The entry on it asked for a wider comparison, and to say here what it
found, whichever way it came out. It was run the same day on the finished program, by the main session. **It
found no difference.** Nothing had to be repaired, and no model was asked.

**The scenarios, and whose they are.** The trial's file went from 10 to 32, the most the tool takes. The
first ten are the session's, of 2026-12-20. The 22 new ones are the session's drafts too, and the file
itself now says so. The person has not chosen any. The 22:
- *Help and version:* `-h`, `-H`, `-V`, and `-v -v -V`, whose output holds lines the critic named as a
  guess.
- *Writing a file:* the input alone, which writes `.zst` beside it; `--rm`; `-o out.zst`; and `-v -c`.
- *Settings:* `--ultra -22`, `--fast=3`, `--long`, `-T2`, `--no-check`, `--zstd=wlog=20,hlog=18,strategy=6`.
- *Two wrong uses:* an unknown option, a file that is not there.
- *Looking inside:* `-l`, `-l -v`, and `-d` to a file.
- *The environment:* `ZSTD_CLEVEL=19`, `ZSTD_NBTHREADS=2`, `ZSTD_CLEVEL=abc`.

**What was run.**
- `harness features map`, 11:02:54 to 11:03:46: all 32 scenarios ran on the C.
- `harness verify --behind`, 11:03:57 to 11:24:02: all 46 pieces checked again, all green. That is 1,472
  comparisons of the whole program (46 times 32), each of exit status, output, error output and the files
  left. Each scenario runs on one small input, or on none.
- 97 larger compressed files were added to the inputs. The session made them with the zstd installed on this
  Mac (1.5.7), not with the trial's own C: 76 from 38 of the project's files of 64 KB to 420 KB (levels 3
  and 19), 16 from the session's four large files of 0.7 to 8.3 MB (levels 1, 3, 9 and 19), four more of the
  largest (`--ultra -22`, `--long=27`, `--fast=5`, `--no-check`), and one file that holds two compressed
  ones. The inputs are now 820: 3 samples, 678 of the project's files, 139 made by the session.
- `harness inputs check`, 11:24:38 to 11:35:09: 19,680 runs, which are 820 inputs in 24 forms of the
  command, the 8 of before and 16 from the new scenarios. The Rust program and the C program agree on every
  one, and none was skipped.

**What those runs did.** 19 of the 24 forms compress: 15,580 runs. Five expect a compressed file (`-d -c`,
`-t`, `-d`, `-l`, `-l -v`): 4,100 runs. In all, 3,395 runs ended with the same error on both sides; the tool
does not record in which forms. By the session's own reckoning about 140 inputs are compressed files that
can be read (135 it made, 5 of the project's), so about 700 runs of those five forms did their work, against
86 before, and now on files of up to 8.3 MB. (4,100 less 3,395 is 705, so the reckoning is five runs off or
an input more counts; nobody has looked which.)

**What it shows.**
- The program's start behaves like the C in 32 scenarios and 24 forms, where it had been eight forms. Both
  variables it reads were set, and a wrong value was tried.
- The guessed lines are right on this Mac: the long version text is the same 245 bytes. They are still fixed
  text, where the C prints what the build defines.
- In every form that compresses, both programs give the same bytes.

**What it does not show.**
- Never compared, because a scenario cannot say it today: input on stdin; a dictionary (`-D`);
  `--patch-from`; the names `zstdcat` and `unzstd`; a folder (`-r`), `--filelist`, `--output-dir-*`;
  `--train`; the benchmark (`-b`).
- Not tried, though it could be: `-q`, `-f`, `-k`, `-M`, `--adapt`, `--rsyncable`, `--single-thread`, output
  straight into a file.
- zstd's own tests were not run on the Rust program. No signal was sent and no speed was measured. It is one
  Mac.
- That the Rust reads what the trial's own C wrote was not run as such: the compressed inputs come from zstd
  1.5.7 or from the project.
- The session chose the scenarios and the inputs. Until the person has decided which stay, "the same as the
  C" means the same on what the session chose.

**Two faults of the tool, found by this.**
- *It said something false.* The check ended with "run with no flags or with --rm or with -o out.zst, every
  input gave the same output: the program does not seem to read its input that way". Run so, the program
  writes a file and its standard output is empty, whatever the input. The tool makes that remark from the
  exit code and what is printed alone, and does not look at the files left. The same words would go into the
  README of the written-out program.
- *No way to a fingerprint it asks for.* `harness features save --expect` wants the fingerprint of the
  scenario file as it is, and nothing on the command line gives a person that one. So the file was written
  by hand, as the first ten were.

**Decided: the program is not written out again until the false remark is mended** (gate `q50`, with a
builder). *Why.* The README travels with the program. The one written at 11:00 says 10 scenarios and 5,784
runs. That was true when it was written, and it says less than is checked now, which is better than one
false sentence.

**Decided: the scenarios stay the session's drafts until the person has chosen,** and are called so wherever
the result is said.

**On whose word.** The times and counts of the real run come from its logs, as the main session gives them.
What the tool counts as a form, the limit of 32 and both faults were checked in the code for this entry.

**Revisit when** the person has chosen among the scenarios; when a scenario can give stdin or a second file;
and when zstd's own tests are run on the Rust program.

## 2026-12-23 — The tool says by itself how far its checks reach (gate `q50`)

**Seen.** Two things of the same day. The critic found that the session had read its numbers too strongly.
The wider comparison found a false sentence of the tool's own: that the program "does not seem to read its
input that way", said of forms that write a file. A person who gets an exported program had no way to know
how far the checks reach unless somebody told them by hand. So the tool says it itself, in the README it
writes, from its own records and nothing else.

**The rule of the round,** given in the first brief: no sentence says more than a record holds. A record
that is missing, one that is out of date and one that cannot be read are three different things, and are
said in three different ways.

**Built,** in 29 commits (`62864e2c..78a71558`: 41 files, 5,966 lines in) by one Opus builder.
- *The false remark.* "Every input gave the same output" is said only when the exit code, the output, the
  error output and the files left are the same for every input, and no run of that form was skipped. It is
  stored as `one_result`. The older `one_output` is not read, so of an older report nothing is said.
- *The check on real inputs counts by form of the command:* the runs, those with the same result, and of
  these the ones that ended in the same error.
- *Every exported README has a section "How far the checks reach".* Its paragraphs: the runs of the whole
  program, as a person would type them; the real inputs, with a table by form; how much of the C the
  scenarios run; the program's start; the pieces' test programs, with the rule as applied; `unsafe` Rust, by
  kind of file; speed; the speed of single pieces; results that changed from run to run; who wrote the Rust,
  and how it was asked; the environment. `docs/SCHEMAS.md` has them in a table, each with the record it is
  made from and what is said when that is missing.
- *A run that was skipped is not said to agree.* The README's row for the real inputs, the summary line, the
  demo and the cockpit count those that do ("828 of 831 runs agree").
- *`harness export` ends with one line on how far the checks reach,* which names the differences on record,
  by the function told of below.
- *From gate `q49`:* the race in the tests' set-up is mended. *From the wider comparison:* a refused
  `features save` or `perf save` gives the fingerprint it wants. *And* the message on a file cut this minute
  says "this cut stays: no command takes it back".

**Four reads before the gate, and what each caught.** One Opus reviewer read and ran nothing. The session
briefed it, so as before it is not independent of how the session sees things.
1. *No.* Five things the README could say that would be false: "The tool called it", in the demo's README
   and of a replayed answer, where no model was called; that no variable was set, under a table that shows a
   run with one; that a way of calling the program was never compared, when it had run on real inputs; that
   every piece had at least one of its functions run, counting a piece that is only data; and "Not measured"
   or "was not run", of a record that is out of date or cannot be read. Seven smaller ones went with them,
   such as the judge's three samples counted among the files without a word, and "agree on every one" beside
   skipped runs.
2. *No.* The paragraph on speed dropped every row that is not a figure. A workload on which the Rust behaved
   differently from the C read "Not measured", or was left out beside "measured on 2 workloads". The
   reviewer said that it had missed this on the first read.
3. *No.* The speed files of single pieces were not read at all. "It behaves like the C wherever it was
   compared" was still said over an older report that held differences, over a speed run that ended
   otherwise than the C, and over a record that cannot be used. And the line on the screen was silent on a
   difference the speed measure had found.
4. *Yes:* "To fix before main: nothing."

**Decided: the README no longer says that the Rust "behaves like the C wherever it was compared".** That
sentence stood under "Worth knowing" in every exported README. *Why it goes.* It is true only if the tool
knows every record in which a difference can stand, and three reads each found one more it did not know. The
README now says: "It is meant as a faithful translation of the C. "How far the checks reach", above, says
what was compared with the C and what was found." When a difference is on record, one sentence is added.
This fails safe: a record that is ever missed costs a pointer, not a false claim. The builder, on its own,
took the same claim out of the opening: "only after it passed the checks against its C that are told of
below". The old sentence stood in the zstd export of 11:00 this day. By the records it was true there:
nothing differed, and no speed was measured.

**What ended the rounds.** The session asked the builder for a list of every file the tool writes that can
hold the Rust run beside the C, each with the paragraph that reads it or the reason none needs to. The list
found a record that nobody told: `units/<id>/rust-found-to-vary.jsonl`, what a check saw vary from run to
run of the Rust in use. It has its paragraph now. One function, `harness_core::reach::differences`, decides
which differences are on record; the added sentence and the screen's line read it and nothing else.

*The list's other half, kept here because no other page has it: the records that need no paragraph, and
why.* It is the builder's, and the reviewer checked it against the code that writes them. Tries that were
refused or replaced (`attempts/**`): if the same text is in use, it was judged again and passed. What the
test program did against the C and its planted mistakes (`found-to-vary.jsonl`, `driver-measure.json`,
`driver-not-measured.json`, `ruled-out.jsonl`, `driver-attempts/**`): no Rust is run there. A person's
decisions (`superseded.jsonl`). Runs cut off once that a later check of the same Rust cleared
(`rust-not-ended/withdrawn/`). Limits and lists (`perf/budget.toml`, `perf/workloads.toml`). What was
written where (`export.json` and the markers in the output folders). Scratch (`build/**`). What is about
the C alone (`observer/*`, `plan.toml`, `facts.jsonl`, `cut/`, `map/`). The reviewer named four more and
called them harmless: `units/<id>/withdrawn/`, `oracle-latest.md`, `plan-run.json`, `cockpit.log`.

**Decided, for later work: a sentence that says "all", "every", "never" or "wherever" about what was
compared is written only beside a list of every record that could contradict it.** Otherwise it is not
written.

**The gate.** `q50` on `78a71558`, 16:08:57 to 16:51:48, clean, every line read, no test run twice: core
584, llm 490, oracle 832, cli 367, tui 1,012, mcp 102, scan 160, detect 13. For the first time all eight
crates went through the script itself. Pushed at 16:52. Before it the staged build had read the real zstd
run with no line of its status different.

**On the finished zstd, with the gate's build,** by the main session's account of the logs. No model was asked.
- `harness inputs check`, 16:52:31 to 17:02:55: the same 19,680 runs (820 inputs in 24 forms), and the two
  programs agree on every one. The false remark is gone.
- `harness export`, done at 17:03:03: written out again, three samples identical. Status: 46 of 46.
- *The question the wider comparison left open is answered.* The 3,395 runs with the same error all stand in
  the five forms that expect a compressed file: `-d -c` 680, `-t` 680, `-l` 677, `-l -v` 677, `-d` 681. So
  705 of those 4,100 runs did the work: 419 really decompressed or tested a file (140, 140 and 139) and 286
  listed one (143 and 143). The forms differ in which files they take, which "about 140 files" had not
  allowed for.
- *The 32 scenarios run 555 of the 1,563 functions of the C that could be watched;* 72 could not be. 13
  pieces have no function in their own files that any scenario runs: `u_datagen_rs`, `u_divsufsort_rs`,
  `u_entropy_common_fse_decompress_rs`, `u_error_private_rs`, `u_huf_decompress_rs`, `u_lorem_rs`,
  `u_benchfn_rs`, `u_zstd_compress_superblock_rs`, `u_zstd_compress_8_rs`, `u_zstd_preSplit_rs`,
  `u_zdict_rs`, `u_fastcover_rs`, `u_dibio_rs`. Of `u_cover_rs` none was seen and some could not be watched.
  `u_xxhash_rs` has none in its own files that could be watched.
- *The start's last check* ran 4,800 runs (200 inputs in 24 forms), 810 with the same error.
- *Planted mistakes:* over the 44 pieces measured, 882 of the 1,023 that counted were caught; 1,524 were
  tried, of 30,823 places. The critic's 30,874 places also counted the 51 of `u_zstdcli_trace_rs`, none of
  which counts.
- *`unsafe`:* 1,231 in the 46 `ffi.rs`, 899 in the 90 files the tool writes itself, none in the 46
  `logic.rs`: the same as the session's own count of the morning.
- *Who wrote the Rust:* `claude-opus-5-6` 24 pieces, `claude-opus-5-5` 22. These are the names given with
  the answers; the README says that the tool did not call the model.

**The session's reading, said as its own:** the 555 of 1,563 functions is the soberest number of the day.
The 32 named runs reach about a third of the functions, and none of them reaches the Huffman decoder or the
reading of the entropy tables, because the four compressed files they decompress are zstd's small edge
cases. The runs on real inputs decompress ordinary files and very likely reach both, but the features map
watches the scenarios only, so no record says so.

**Known, and not mended.**
- One unreadable file in a piece's `rust-not-ended/` makes the tool drop a finding it had already read from
  `rust-found-to-vary.jsonl` (`seen_of_crate`, `crates/harness-core/src/rust_varied.rs`). The README names
  the file and says that what was seen "is not known", and the difference is not counted. It takes a file
  damaged by hand or written by a newer tool. It is against the rule that a known difference is never
  silent, so it is mended first.
- Runs cut off twice in a row count as a difference from the C, also when the limit was shorter then and the
  Rust has passed since. The words say that they were cut off.
- "What was measured of single pieces is told next" can be followed by nothing but a file that cannot be
  used.
- The test that walks 17 cases of differences has them typed by hand. A new kind of difference does not
  compile without words for the screen's line, but nothing forces a case for it.
- Rust that builds of 2026-12-21 and 22 saw vary stands only in `attempts/**/varied.json`, and is not told.
  The zstd run has no such file.
- The same Rust text once judged wrong under an earlier C or test program, and green today, is not told. A
  latest verdict that was replaced is lost the same way.
- The tool's own helper files are not in the digest that says "the same Rust", and the paragraph on varied
  results does not say so.
- The total of functions may be too high; the features map covers the scenarios only; speed is measured with
  the program's start still in C.
- The tool's dates are UTC. The export of 17:03 on the 23rd reads 2026-12-24; the README says UTC, the
  status line does not.
- Not read by the reviewer: how `harness perf show` and the cockpit word the same rows on speed. Not run: a
  real speed measure of single pieces; the tests' records are written through the tool's own writer. Not
  tried: a person's own `cargo build --release` of the new export; the export's own build passed.

**Next, in this order:** the unreadable file, with the smaller points above; then the tool records which
pieces and functions the runs on real inputs reach, so that the README can say it. The kickoff has the
detail.

**Revisit when** an exported README is found to say more than a record holds, or a difference is found that
`differences` does not know.

## 2026-12-24 — The tool records what the runs on real inputs reach of the C (gate `q51`)

**Seen.** Gate `q50`'s README said of zstd that 13 of the 46 pieces are reached by none of the 32 named
runs, and that whether a run on a real input reaches one "is not recorded". The features map watched the
scenarios only, so the soberest number of 2026-12-23 had no answer in any record.

**The rule of the round,** written in the first brief. No sentence says more than a record holds. A record
that is missing, one that is out of date and one that cannot be read are said in three different ways. A
sentence with "all", "every", "never" or "wherever" about what was compared is written only beside a list of
every record that could contradict it. And the tool never says that a piece is reached by no real input:
only by none of the runs it watched, with their number.

**Decided: `harness inputs check` watches some of its own runs, and records which of the C's functions they
run.** 38 commits by one Opus builder, `20ba39e3` to `46c09d07`, taken onto `main` by fast-forward: 26
files, 4,521 lines added, 454 removed.
- *How.* First the two programs are compared as before, `inputs-check.json` is written and the comparison's
  result line is printed. Then some of the same runs are made again on a copy of the C in which each
  function leaves a note when it runs (the copy that `harness features map` builds): the same forms of the
  command, on the first files the comparison ran on, at most 200, the judge's three samples among them, 10
  seconds a run.
- *What counts.* A watched run counts only when the plain C ended by itself, the copy ended by itself, the
  two gave the same result (exit code, both outputs, files left), and the notes could be read. The others
  are counted by reason, and each reason names what happened, to the C or to the copy.
- *The record* is a file of its own, `<ledger>/features/real-inputs.json` (`docs/SCHEMAS.md`): what it was
  made from (the C and how it is built, the scan, the program's name, the kind of computer, the forms, the
  files); the comparison it belongs to, by its time and its numbers of runs and files; how many runs count,
  and the rest by reason; the functions seen to run; those that could not be watched; or why nothing could
  be watched.
- *The comparison never depends on it.* Its report is on disk and its line on the screen before the first
  watched run. Whatever the watching comes to is a line, and the exit code is the comparison's; an interrupt
  ends the command. `inputs-check.json` keeps its form.
- *What is told.* The exported README's paragraph on how much of the C the scenarios run now also tells how
  many runs were chosen to be watched, on how many of the files, how many count, how many functions they
  were seen to run and how many of those no scenario ran; then the pieces no scenario reaches, by whether at
  least one watched run did. The check prints one or two lines of the same at its end. The cockpit's dialog
  names the second file.

*With it, six small mends left from gate `q50`,* the first six commits. An unreadable file in a piece's
`rust-not-ended/` no longer drops a finding already read from `rust-found-to-vary.jsonl`. Runs that were
only cut off, under a shorter time limit than today's, are told as that and no longer counted as a
difference (the judge's own rule) (since the first read, one that could not be started is said to be so).
"Is told next" with nothing after it is reworded. The test over the kinds of difference fails when a kind
has no case. `docs/SCHEMAS.md` says that `attempts/**/varied.json` is not read. And `harness state status`
says UTC with the export's date.

**Four reads before the gate, and what each caught.** Two Opus reviewers, read only: the one of gate `q50`,
and from the second read on a fresh one, who was not told the first one's findings. The session briefed
both, so as before neither is independent of how the session sees things.
1. *No* (the first reviewer). The six small mends were sound. In the watching: the C was blamed for what
   only the copy did; a watching that never happened was told as "last watched … 0 runs, 0 functions"; "1 of
   the 3 runs … on 3 of its 3 files"; "of which no scenario ran" counted functions the map could not watch;
   the files were listed anew after the comparison, so that a file added meanwhile made the tool call its
   own fresh record unreadable; a sentence about the Rust ("not on record") was false when the start's own
   check had covered it; totals were said as exact; and a line of a test could not fail. The session added
   two: the comparison's result was printed only after minutes of watching, and an error of the watching
   could take the place of the comparison's exit code.
2. *No* (both). The first reviewer named four sentences: "last tried"; "the files changed", when only the
   scan could not be read; "the program's C changed", when only its build settings had; and a date that was
   the watching's own, a day off across midnight. The fresh one: a piece named as reached while the report
   was out of date, missing or unreadable, so that "reached" read as "covered"; "was not run" one paragraph
   above "of the 60 runs that check made"; "only its own test program checked it" beside the runs of the
   start's check; the program's name, which the record was not held to; a C program that differs from
   itself, blamed on the copy; and "one of the 40 watched runs", which reads as exactly one.
3. *No* (both), for two of three additions the builder had made unasked. One said that a piece's C "stood in
   for its Rust". The fresh reviewer showed, and the session confirmed in the code, that this is false
   whenever a README can be written: with the program's start in Rust, the program compared is the one cargo
   builds from the crates, and `in_use: "c"` says only that a separate build of that piece as a library came
   to nothing. The other named "the runs of the speed measure" where the measure had started nothing. A test
   had also lost one of its assertions.
4. *Yes* (the fresh reviewer): "To fix before main: nothing." The first reviewer had said that the session
   could check its two last points, and the session read them in the diff.

**Decided: the record of watched runs counts only beside the very report it was made with.** *Why.* The
builder's first design held it to the C, the scan, the forms and the files, and not to the Rust, "because
only the C is run". That is true of the record and wrong for the README, where a piece "reached by a watched
run" reads as a piece the comparison covered. The session first took out a sentence about the Rust that
could be false, and the fresh reviewer showed that without it the list misled. So the record holds the
report's `ran_at` and its totals, and is current only when `inputs-check.json` is of the program as it
stands, ran runs, and has that time and those totals. In the other states it no longer holds, each is told
in its own words, and nothing of it is counted. Pieces are named as reached in one state only: where the
report told just above compared those very runs.

**Decided: of the speed measure no more is said than that it "may have run the program too",** and that what
any run of it ran is not known. *Why.* An "only" needed a caution there, and sorting the measure's outcomes
had just gone wrong once. This says less, and cannot be false. The unasked sentence about the C was taken
out, not mended: a sentence that is not written cannot be false.

**What the builder's own list found.** With the first ruling the session asked for a list of the states in
which a piece can be named, and beside each the records that could contradict it. It found two places: the
speed measure's runs and an older report, beside "only its own test program checked it"; and "only the
judge's three samples were run", which now begins "As far as the records here tell".

**The round's clock,** local time, by the main session's account: the builder went out at 17:09 on
2026-12-23 and reported at 18:17; the first read was back at 18:24, the mends at 19:24, the two second reads
by 19:33; the computer slept overnight while the builder's tests ran; the second mends were back at 10:42 on
2026-12-24, the third reads by 10:47, the last mends at 11:33, and the yes right after.

**The gate.** `q51` on `46c09d07`, 11:34:48 to 12:18:10 on 2026-12-24, all eight crates, clean, every line
read, no test run twice: core 596, llm 490, oracle 838, cli 369, tui 1,012, mcp 102, scan 160, detect 13.
Pushed at 12:18:23. Before it the staged build had read the real zstd run: one line of its status differed,
the export's date, which now ends "UTC".

**On the finished zstd, with the gate's build,** by the main session's account of the logs
(`~/code/ruharness-test-downloads/zstd-logs/`). No model was asked.
- `harness inputs check`, 12:18:39 to 12:32:30, the comparison first: "19,680 runs (820 inputs, 24 ways):
  the Rust program and the C program agree on every one (3,395 ended with an error on both sides)".
- *Then the watching's two lines:* "watched 4,800 of the 19,680 runs: they were seen to run 756 functions of
  the C, 210 of which no scenario ran; the scenarios and these runs together were seen to run 765
  functions", and "no scenario and none of the 4,800 watched runs was seen to run a function in the own
  files of 10 pieces in Rust: u-datagen, u-divsufsort, u-error_private, u-lorem, u-benchfn, and 5 more".
- *The record:* 200 files in 24 forms, 4,800 runs watched and none not counted, 756 functions, 72 that could
  not be watched. The 200 files are the first of the list: the judge's three samples, the 139 the session
  made (135 of them compressed with the zstd 1.5.7 on this Mac), and 58 of the project's own.
- *Time:* 13 minutes 51 seconds, where the same check without the watching took 10 minutes 24 seconds the
  day before.
- `harness export`, done at 12:32:38: written out again, three samples identical, 13 pieces with something
  worth knowing. Status: 46 of 46.
- *The new README* differs from the one before only in the paragraph on how much of the C is run. The
  scenarios' sentence is as it was (555 of the 1,563 functions the tool could watch, 72 not watchable).
  After it come the watched runs, with "Watching tells what the C runs, and compares nothing".
- *Reached by no scenario and by at least one watched run, 3 pieces:* `u_entropy_common_fse_decompress_rs`,
  `u_huf_decompress_rs`, `u_zstd_preSplit_rs`.
- *Reached by no scenario and by none of the 4,800 watched runs, 10 pieces:* `u_datagen_rs`,
  `u_divsufsort_rs`, `u_error_private_rs`, `u_lorem_rs`, `u_benchfn_rs`, `u_zstd_compress_superblock_rs`,
  `u_zstd_compress_8_rs`, `u_zdict_rs`, `u_fastcover_rs`, `u_dibio_rs`. The README goes on: "As far as the
  records tell, only their own test programs checked them (what 14,880 other runs of that check ran is not
  known, nor what the runs on real inputs in the last check of the program's start ran)."
- Of `u_cover_rs` none was seen and at least one function could not be watched, "so one of these may have
  run it". `u_xxhash_rs` has no function in its own files that the tool could watch.

**The session's reading, said as its own:**
- The question of 2026-12-23 has its answer in a record. Of the 13 pieces that no named run reaches, 3 are
  reached by at least one watched run, the Huffman decoder and the reading of the entropy tables among them,
  which the session had called very likely the day before. Those 4,800 runs are among the 19,680 that were
  compared and agree. The other ten were reached by none of the 4,800.
- What the ten and `u_cover_rs` are, by their names: the benchmark and its data makers (`u_benchfn_rs`,
  `u_datagen_rs`, `u_lorem_rs`); the training of dictionaries (`u_zdict_rs`, `u_fastcover_rs`,
  `u_divsufsort_rs`, `u_dibio_rs`, and `u_cover_rs`, of which it is not known); the error texts
  (`u_error_private_rs`); and two parts of the compressor (`u_zstd_compress_superblock_rs`,
  `u_zstd_compress_8_rs`). `--train` and `-b` cannot be written as a scenario today.
- Named and watched runs together were seen to run 765 of the 1,563 functions the tool could watch, about
  half. Of the other half no record says that a run of the whole program ran them; 14,880 runs of the check
  were not watched.

**Known, and not mended.**
- *Older than this round, found in it.* When the program is the one cargo builds (its start in Rust) and a
  piece's separate build as a library fails, the check's progress line says "its C is used", and the result
  line's "(N of M pieces in Rust)" counts the piece as C, though its Rust is in the program that ran. The
  readers of `in_use` to look at: `crates/harness-oracle/src/inputs_check.rs` (about line 342),
  `crates/harness-core/src/inputs_check.rs` (about line 900), `crates/harness-oracle/src/build_to.rs` (about
  lines 196 and 203). First in the next change here.
- The judge's older rule lets go of a finding whose runs could not be started, or whose end could not be
  waited for, once a run is given more time, as it does for runs cut off by the clock. The README now names
  each for what it was; how it counts was not changed.
- When the check is ended during the watching without Esc, the cockpit's plan run looks only at the report
  and goes on to write the program. The report does agree, so nothing false is written; that window was a
  moment, and is now as long as the watching.
- `harness run` passes over the check when its report is current, so a project whose report is older than
  this build gets no record of watched runs until someone runs `harness inputs check`.
- The compiler is part of neither record, this one or the features map; `docs/SCHEMAS.md` says so.
- An unreadable `inputs-check.json` or speed record is not mentioned beside "As far as the records here
  tell, only …"; each one's own paragraph below says it.
- When the only row on speed is of a program that did not link, the README says that the speed measure "may
  have run the program too", and further down that the program did not link.
- No test makes a copy that prints too much or cannot be started. A file that changes while the watched runs
  go has no test. The interrupt is tested on a small helper only.
- Not read by either reviewer: the code that puts the notes into the copy (`probebuild.rs`, `probecopy.rs`,
  `fnprobe.c`), which this round did not change; and the cockpit's key handling for a stop.
- Dates still without "UTC": the README's "it was made on …" for an older report on real inputs; the
  cockpit's "written to … on …" lines and its verdict day; a ruling's date in `missed.rs`; the chat's
  proposal date; the date a speed budget was accepted; the export's refusal "was written to … on".
- The watching about doubles `harness inputs check` on a small project (zopfli, 255 runs: 12 seconds to the
  comparison's line, 25 with the watching). It is bounded by 200 files times the forms, each run made twice.
- Not looked at: whether the exported folder builds by a person's own `cargo build --release` (the export's
  own build passed); the cockpit's screens with the new record.

**Next:** the older fault with `in_use`, first; then what is left of the zstd comparison. The kickoff has
the order.

**Revisit when** a person reads the paragraph and asks what "watched" means; in a project where the copy
does not build; at the next change that touches `in_use`.

## 2026-12-24 — Three answers from the person

**Asked** in plain words on 2026-12-24, with the session's recommendation beside each of five open
decisions. **Answered** the same day, in these words: "keep all 32, change the model name, yes to macOS
only".

- **The 32 zstd scenarios all stay.** The session wrote every one of them (ten at first, twenty-two more on
  2026-12-23) and the person kept them as they are. They are still the session's choice of what "the
  same as the C" means, now with the person's yes; they are not scenarios the person wrote.
- **`CLAUDE.md`'s hand-off line names `claude-opus-5-6`** in place of `claude-opus-5-5`. Since 2026-12-21
  every Agent started with `model: "opus"` has reported that id as its own, and a writer's `--model` is
  the name the writer gives. One word changed in `CLAUDE.md`, nothing else.
- **The README says "macOS only, for now"**, under "Where does it run, and what does it touch?". Everything
  on record was run on one Mac; on Linux the tool runs only without its sandbox.

**Still open,** and nothing of it is done before an answer: the two licence texts and the name on the
copyright line; whether the leftovers on disk may be listed for deleting; whether the cockpit or the
command may call a model itself.

## 2026-12-24 — A piece in the program cargo built is never called C (gate `q52`)

**Seen.** The fresh reviewer of gate `q51` found it, and it was left there as known and not mended. Once the
piece holding `main` is accepted, the program the check compares is the one cargo builds from that piece's
crate, and every piece in it is Rust. The check still built each other piece apart as a library. When one of
those builds came to nothing, it said "its C is used", counted the piece as C in "(N of M pieces in Rust)"
and wrote `"in_use": "c"` in `inputs-check.json`, though that C was in no program that ran.

**The rule of the round,** in the first brief: what the check says is in the program is what is in the
program that ran. When the program compared is the one cargo builds, every piece in it is Rust, and no line
on the screen, no count and no record says C of any of them. That a piece's separate build as a library came
to nothing is said as that, and as nothing more. The brief's first order: before changing anything, list the
readers of `pieces[].in_use`, and say why the libraries are built at all for a program cargo builds.

**What the list found.** Read again in the code as it is now:
- *These say or count it:* the progress line of `harness inputs check` and of `harness build --to` (one
  place, `build_two`); the count in the result line; the report's field; `build --to`'s own count, and
  `fell_back` in its event. The cockpit shows the result line's words.
- *These do not read it:* whether a report is current; `harness run`; the exported README; the export;
  `harness demo`; the chat's tools.
- *Why the libraries are still built there:* the search for the piece behind a difference links trial
  programs with the start in C; `build --to` hands the library files over; and the report's list of pieces
  is taken from them.

**A second fault from the same root,** older than this round. The builder found it while making that list.
To find the piece behind a difference, the check first tries the program with the start back in C. When a
piece has no library, that trial program holds that piece's C too. So when the fault was that piece's, the
difference went away, and the check said "It goes away when <the start> is C again": the start was blamed,
and the cockpit offered to open it. The builder showed it with a test: the Rust of `u-callee` wrong and its
library not building, the start named, `u-callee` never tried.

**Decided: what is said of a piece is what is in the program that ran; and when the search for the piece
behind a difference cannot tell, it names nobody.** *Why the second.* A wrong name sends a person to the
wrong piece. The search does not try to be clever for the pieces it could still have told apart. Eight
commits by one Opus builder, `0b0124df` to `6a4fe1e7` on `main`: 15 files, 643 lines added and 49 removed,
tests among them.
- *The program cargo built.* Every piece is recorded, counted and shown as Rust, in `harness inputs check`
  and in `harness build --to` (its `fell_back` is empty there). A library that did not build is one progress
  line: "u-callee's Rust did not build as a library of its own this time; its Rust is in the program cargo
  built". It does not say "verify it to see why": after a time-out that happens once, verifying may show
  nothing.
- *While the start is still C,* nothing changes. The tool links the program itself, the piece's C is what it
  links, and "its C is used (verify it to see why)" and the count are true.
- *When cargo's build of the program fails,* no program was made. The session first ruled that nothing
  changes there. The reviewer showed that "its C is used" then speaks of a program that does not exist, and
  the session took its ruling back: the line is now "u-callee's Rust does not build now (verify it to see
  why)". The report there is as it was; it says that the program did not link.
- *A difference in a program cargo built, when a piece has no library.* No piece is named, no trial program
  is built, and the check says why and what to do: "Which piece is behind the first difference could not be
  found: u-callee's Rust did not build as a library of its own, so the trial programs that look for it would
  hold u-callee's C. Verify u-callee, or run the check again." Of several pieces it says "the Rust of u-1
  and u-2 did not build as libraries of their own … would hold their C. Verify them, or run the check
  again."; at most five are named, then "and 2 more".
- *The report.* `named` is null there, and a new field, `no_library`, lists the pieces. It is written only
  in that state, so no other report's form changes, and the schema's version is the same. A build of the
  tool from before this round still reads such a report: it sees no named piece.
- *The cockpit* shows that sentence in the place of "The first one goes away when … is C again". Its Next
  line is "Read the differences below; the piece behind them needs a change" and opens nothing, and the menu
  has no "Open piece …".
- *A report already on disk* can still hold the wrong name, and still counts as current while no piece's
  Rust changes. `harness_core::inputs_check::name_may_be_wrong` tells it (the table below). Then the cockpit
  does not repeat the name: "An older version of the tool made this check, and the piece it named as behind
  the first difference may be the wrong one. Run the check again." Its Next line is "Check the whole program
  on real inputs again", which starts the check, and no piece is offered. The quote of an out-of-date report
  ("… which said: …") leaves the name out by the same function. The command prints only the report it has
  just made, and `harness run` makes the check again when a report holds a difference.
- `docs/SCHEMAS.md` and three topic pages (`judge.md`, `own-tests.md`, `cockpit-reference.md`) say what the
  code does. In `own-tests.md`: a piece with no library is not in `build --to`'s list, so its C files are
  kept.

*When an older report's name is held to be possibly wrong,* as the function and its test have it. It is when
a program was compared, the start is among the report's pieces, another piece is recorded `c`, and the start
is what is named:

| The report | Its name may be wrong |
|---|---|
| All four hold | yes |
| The program did not link (`mixed_link` holds words) | no |
| The start is not among its pieces: it was C in the program | no |
| No other piece is recorded `c` | no |
| Another piece is named, not the start | no |
| No piece is named | no |

**Three reads before the gate, by one Opus reviewer,** read only: the fresh one of gate `q51`, who had found
the first fault. The session briefed it, so as before it is not independent of how the session sees things.
1. *Not asked for a yes.* The builder's first report came with the second fault, and the session ruled on it
   before any read: no piece is named.
2. *No,* for one sentence. The rest held: what the new code writes keeps the rule; what is compared,
   counted, recorded or current does not change for any other program; an older build reads a report with
   the new field; the readers of `named` cope with null; and the tests can fail on what they claim. The
   unreadable `Cargo.lock` is a true stand-in, since cargo reads the lock file of the crate it is run on and
   not a dependency's; and that cargo's program really held the piece's Rust is proved by the test in which
   the fault is only in that piece and all 4 runs differ. The one sentence: the cockpit still said "The
   first one goes away when u-main is C again" from a report an older build had written. As something that
   may follow, it named the line "its C is used" where cargo's build failed, on which the session then ruled
   against its own first ruling.
3. *Yes:* "To fix before main: nothing."

**Tests.** The builder saw each of these fail before its mend. In harness-oracle:
`a_piece_whose_own_library_does_not_build_is_rust_in_the_program_cargo_built` and
`no_piece_is_named_when_a_piece_has_no_library_of_its_own`. In harness-cli, one of the same name as the
first: `inputs check` with the start in Rust, and `build --to` with the start in Rust and in C. In
harness-core: `a_name_may_be_wrong_when_the_start_is_named_and_another_piece_is_c`. In harness-tui:
`a_name_that_may_be_wrong_in_an_older_report_is_not_repeated`, and a new state in `the_card_in_each_state`.
One was written with its mend and not seen failing: the wording for several pieces
(`why_no_piece_is_named_names_the_pieces_without_a_library`). None sleeps: a piece's library is made to fail
with an unreadable `Cargo.lock`. One expected text changed, the builder's own from earlier in the round (the
line where cargo's build failed).

**The round's clock,** local time on 2026-12-24, by the main session's account and the commits' own times:
the builder went out at 12:58; its first three commits are of 13:03, and its first report, with the second
fault, came at about 13:40; the mend's commits are of 13:45 and its report came at about 14:28; the
reviewer's no was back by 14:31; the last commits are of 14:33 and their report came at about 15:16; the
reviewer's yes was back by 15:18.

**The gate.** `q52` on `6a4fe1e7`, 15:18:40 to 16:02:10 on 2026-12-24, all eight crates, clean, every line
read, no test run twice: core 598, llm 490, oracle 840, cli 370, tui 1,013, mcp 102, scan 160, detect 13.
Pushed at 16:02:21. That commit is the one of the person's three answers plus the builder's eight, and its
code is equal to the code the reviewer cleared. Before the gate the staged build had read the real zstd run
with no line of its status different.

**On the finished zstd, with the gate's build,** 16:02:33 to 16:16:32, by the main session's account of the
logs (`~/code/ruharness-test-downloads/zstd-logs/`). No model was asked. Every library of zstd's pieces
builds, so the round should change nothing there, and that is what was looked for.
- `harness inputs check`: "19,680 runs (820 inputs, 24 ways): the Rust program and the C program agree on
  every one (3,395 ended with an error on both sides)". The two lines on the watched runs are word for word
  those of gate `q51` (4,800 runs watched, 756 functions, 765 with the scenarios, ten pieces). No line says
  "library of its own", "its C is used" or "does not build now". It took 13 minutes 50 seconds.
- *The report* against the one kept from before, field by field: only `ran_at` differs. All 46 pieces are
  `rust`, no piece is named, and there is no `no_library`. In the record of watched runs only `ran_at` and
  `of` differ, which are the new report's.
- `harness export`: written out again, three samples identical, 13 pieces with something worth knowing.
  Status: 46 of 46; one line differs, the export's date. The new README differs from the one before in two
  lines, both the date (2026-12-25, in UTC).

**Known, and not mended.**
- When a library is missing, the piece behind a difference is not looked for at all, also where the search
  could still have told some pieces apart.
- The quote of an out-of-date report can still give an older report's count, "(2 of 3 pieces in Rust)". It
  is worded as what that check said.
- An out-of-date report whose plan now has another start, or whose plan cannot be read, can still be quoted
  with the old name.
- A report from before this round with `"in_use": "c"` in a program cargo built is not rewritten. It can be
  told apart (the start is among its pieces and `mixed_link` is null), and `docs/SCHEMAS.md` says what `c`
  means there.
- With the start in C and no accepted piece's Rust building, `harness inputs check` says "its C is used" for
  each piece and refuses right after ("no piece's Rust builds now, so the two programs would be the same");
  only the all-C program was built. It is older than this round and not false, but the words used where
  cargo fails would fit better.
- `perf::launcher::tests::stale_launchers_go_but_never_one_in_use` failed once in the builder's first full
  run ("removed once free"), and passed alone and in a repeat of the oracle's unit tests. It had failed once
  in a gate before (`q34`), and `docs/IDEAS.md` has it as one that flakes. This round does not touch that
  code. Its message is not about time, so it stays an open fault and is not called a timing matter.
- The builder found about 2,700 folders named `harness-tui-in-…` in the system's temporary folder, nearly
  all from earlier test runs. A test that fails keeps its folder; whether tests that pass leave some too was
  not looked into. Not measured and not touched: they are on the list of leftovers for the person.
- Not looked at: a real project in which a library does not build (the tests make it happen by force); the
  cockpit's screens with the new sentences, by a person or as a picture.

**Afterwards.** The builder's build folder (8.6 GB) was deleted with `devtools/clean-builder-builds.sh`,
listed first, under the person's standing yes. Its worktree and branch remain.

**Next,** already briefed as round `q53` and being built: a scenario may give its input on the program's
standard input, and the limit of scenarios goes from 32 to 48, since the 32 of zstd, which the person kept,
fill it.

**Revisit when** a real project has a piece that builds inside the program and not as a library of its own;
when a person meets "could not be found" and does not know what to do next; at the next change to the search
for the piece behind a difference.

## 2026-12-24 — A scenario may give its input on standard input (gate `q53`)

**Seen.** The critic of 2026-12-23 found the zstd comparison too narrow, and the list of what a scenario
could not say began with standard input: every run of a scenario had an empty one, and a `stdin` key was
refused as unknown. zstd reads its input there when it is given no file. And zstd's 32 scenarios filled the
limit of 32.

**The rule of the round,** in the first brief. A scenario may say that its input is the program's standard
input, as a file or through a pipe. What the program then reads there is the input's bytes and nothing else,
the same for each program that runs that scenario (the C, the Rust, the copy that notes what runs). A run
without the key keeps an empty standard input as before, and no features file, digest, verdict, report or
record that exists changes a byte or goes out of date because the key exists. The brief's first order:
before changing anything, list the places that run a scenario or a way made from one, and those that read or
show one.

**What the lists found.** Read again in the code as it is now:
- *One function runs them,* `Confinement::run_scenario` (`crates/harness-oracle/src/confine.rs`), with five
  callers outside tests: the judge of a piece; `harness features map`; the check of a C file cut into parts,
  which the brief had not named; the runs of `harness inputs check`, which also serve the search for the
  piece behind a difference and the check of the program's start; and the watched runs after that check.
- *Not scenarios:* `doctor`'s own test program, the speed measure's workloads, and the pieces' test
  programs.
- *These read or show one:* the loader; the features digest; the ways in a report and in the record of
  watched runs; the comparisons that ask whether two ways are the same; the lines that show a run, in the
  exported README, in `inputs check`, in a cut's refusal and in the cockpit; and two texts given to a model,
  the chat's brief and the propose tool's description.

**Decided: a scenario with an `input` may say `stdin = "file"` or `stdin = "pipe"`.** Ten commits by one
Opus builder and three small ones by the session, `bd562467` to `165a52e3`: 27 files, 1,759 lines added and
242 removed, tests and documents among them (under `crates`, 22 files, 1,687 added and 216 removed).
- *"file":* the program can measure the input and jump about in it, as with `program < file`, and cannot
  write to it. The file lies outside the folder the program runs in, with the fixed time an input has, and
  is opened for reading only. The run's folder is then empty.
- *"pipe":* the program gets the bytes as from `cat file | program`. A thread of its own writes them and
  closes the pipe after the last one, while the harness goes on reading what the program prints and watching
  the clock. The harness keeps a reading end too: once the program is gone it reads the rest away, so the
  thread ends whatever the program read, also when a process the program started still holds the pipe. The
  pipe is made under the same lock as the start of the program, so that no program started beside it takes a
  writing end along: the first would then never see the end of its input. No new crate.
- *Refused, each with the way out:* another value ("stdin "x" is not allowed — write stdin = "file" to give
  the input as `program < file` does, stdin = "pipe" to give it as `cat file | program` does, or leave it
  out for an empty standard input"); the key without an input; and the key together with `{input}` among the
  arguments, since the input then has no name in the folder. An input with neither `{input}` nor `stdin` is
  refused as before, and the refusal now names both ways out.
- *What existed stays as it was.* The key is in the features digest, in a report's ways and in the record of
  watched runs only when it is written, and no schema version changed. Three tests hold it: zopfli's
  features file gives the digest that its committed map and verdict hold, and a report and a record of
  watched runs without the key are written as they were.
- *Two ways that differ only in the key are two ways.* One function, `Shape::same_way`, now answers that for
  the making of the ways, for whether the record of watched runs is current, for the cockpit's "more ways"
  and for the README.
- *Shown.* A way reads `-c (standard input from a file)` or `-c (standard input from a pipe)`. A run reads
  as a person types it, in the cockpit and in the exported README: `gzip -c < sample_text.txt` and `cat
  sample_text.txt | gzip -c`.
- *The limits.* A features file may hold 48 scenarios, 32 before. The limit of ways in the check on real
  inputs is now worked out from it (one more, so 49, 33 before), so a full features file leaves no way out.
- *The documents.* `docs/SCHEMAS.md`, `docs/topics/features.md` (a new section, "Input on standard input")
  and `docs/topics/judge.md`; the testing guide and the features design were brought in line by the session.

**An older fault mended on the way.** The cockpit showed a scenario's variables after the program's name
(`gzip LEVEL=9 -c`), which typed in a shell hands `LEVEL=9` to the program as an argument. The reviewer saw
it, because the new lines read as something to paste. *Decided:* the variables stand before the name
wherever a run is shown, each word quoted where a shell needs it, and the cockpit and the README make the
line with one function (`harness_core::features::typed`). Nothing stored is made from that line.

**Two reads before the gate, by one fresh Opus reviewer,** read only. The session briefed it with the rule
and eight questions, and not with the builder's conclusions; it chose the questions, so as before the
reviewer is not independent of how the session sees things.
1. *Yes for the gate, with one thing to mend first:* the chat's brief contradicted itself, since its rule on
   arguments still said that `{input}` appears exactly once whenever an input is set. It found no fault in
   how programs are run, compared or recorded, and made its own lists: the five callers above, and the
   places that start a program without the lock. One of those, `/bin/kill` at the end of a run, can run
   beside a scenario's run on another thread; it ends within milliseconds, and the worst it can do is delay
   a program's end of input by that long. Not blocking, and mended all the same: the order of the variables;
   a comment that was not so; a missing test, of a piped run stopped for printing too much; and sentences in
   the documents that were true only without the key.
2. *Yes:* "To fix before main: nothing." It read the five mending commits and the session's sentence in the
   chat's brief, and confirmed that no line of the exported README changes by the new order, that the
   cockpit's lines change only for a variable and for an argument that holds `#`, now quoted, and that
   nothing stored is made from the line.

**Tests.** New in harness-core: `a_file_without_the_stdin_key_keeps_the_digest_on_record`,
`a_scenario_may_give_its_input_on_standard_input`, `a_run_is_shown_as_it_is_typed`,
`a_report_without_the_stdin_key_is_written_as_it_was`, `an_input_on_standard_input_makes_a_way_of_its_own`,
`an_input_on_standard_input_is_written_as_a_shell_takes_it`,
`a_record_without_the_stdin_key_is_written_as_it_was` and
`a_record_of_other_standard_input_is_of_other_forms`. In harness-oracle:
`a_scenario_may_give_its_input_on_standard_input`, `a_pipe_is_fed_whatever_the_program_reads_of_it`,
`a_piped_run_that_prints_too_much_is_stopped`, `a_run_leaves_no_descriptor_open`,
`a_run_that_differs_says_how_its_file_was_given`, and from end to end in `tests/stdin.rs`
`the_judge_gives_both_programs_the_scenarios_standard_input` (a Rust that reads standard input as the C does
is green; one that takes it to be empty fails exactly the two scenarios that give something there),
`the_features_map_notes_what_runs_on_that_standard_input` and `real_inputs_are_given_on_standard_input_too`.
In harness-tui: `an_input_on_standard_input_is_shown_as_it_is_typed`,
`a_proposed_scenarios_standard_input_always_shows` and `a_way_on_standard_input_is_a_way_of_its_own`.

The builder reported seeing tests fail by breaking the code on purpose, in 16 ways in the first part and
three in the second; with the pipe not emptied the test hung and was stopped after 60 seconds. Not seen
failing: the tests of the limits 48 and 49, of a cut's words, of the brief's new line, and the cockpit's
test of the list of ways. Expected texts changed: the loader's `stdin = "x"`, now a refused value (the list
of keys is tested with a misspelt one); the two limits; and the scenario's line with variables.

**The round's clock,** local time on 2026-12-24, by the main session's account and the commits' own times:
the builder went out at about 16:17; its first commit is of 16:23, its documents' commit of 16:39, and its
report came at about 17:22, after its full test run; the reviewer's first read was back at about 17:29; the
mends' commits are of 17:30 to 17:33 and their report came at about 17:48; the second read was back by
17:51.

**The gate.** `q53` on `165a52e3`, 17:51:17 to 18:34:57 on 2026-12-24, all eight crates, clean, every line
read, no test run twice: core 606, llm 490, oracle 848, cli 370, tui 1,016, mcp 102, scan 160, detect 13.
Pushed at 18:35. Before it the staged build had read the real zstd run with no line of its status different:
nothing there went out of date because the key exists.

**On the finished zstd, with the gate's build,** by the main session's account of the logs
(`~/code/ruharness-test-downloads/zstd-logs/`). No model was asked.
- *Twelve new scenarios,* saved at 18:35 through the tool's own command. The features file now holds 44 in
  11 features. The session wrote the twelve, the file says so, and the person decides which stay. Six
  compress what comes on standard input: `-c` with the text sample as a file, and the same through a pipe;
  no arguments, through a pipe, with the output to a file; `-o out.zst`, as a file; `--stream-size=30014
  -c`, through a pipe; and `-c` on the empty sample, through a pipe. Six decompress it: `-d -c` on
  `block-128k.zst` as a file, and the same through a pipe; `-t` and `-l` on it through a pipe; and, through
  a pipe, `-d -c` and `-d -c -f` on the text sample, which is not compressed.
- *The features map* ran the 44 on the C. Of the twelve, ten end with exit 0 and two with exit 1 (`-l`, and
  `-d -c` on what is not compressed): wrong uses, as meant.
- *The re-check of the pieces,* 18:36:35 to 19:01:28: "46 pieces re-checked on the program as it stands —
  all green". In it the program's start ran 6,800 runs (200 files in 34 forms), 919 ending with the same
  error on both sides, and the two programs agree on every one (4,800, 24 and 810 before).
- *`harness inputs check`,* 19:01:28 to 19:20:38: "27,880 runs (820 inputs, 34 ways): the Rust program and
  the C program agree on every one (7,078 ended with an error on both sides)". The 24 forms from before have
  the same counts as before (19,680 runs, 3,395 of them the same error). The ten new forms have 820 runs
  each, 8,200 in all. Twelve scenarios make ten forms because two share a form with another.

| The new form, on standard input | Runs | Same error on both sides |
|---|---|---|
| `-c`, as a file | 820 | 0 |
| `-c`, through a pipe | 820 | 0 |
| no arguments, through a pipe, output to a file | 820 | 0 |
| `-o out.zst`, as a file | 820 | 0 |
| `--stream-size=30014 -c`, through a pipe | 820 | 807 |
| `-d -c`, as a file | 820 | 680 |
| `-d -c`, through a pipe | 820 | 680 |
| `-t`, through a pipe | 820 | 680 |
| `-l`, through a pipe | 820 | 820 |
| `-d -c -f`, through a pipe | 820 | 16 |

- So 3,683 of the 8,200 new runs ended with the same error on both sides, and 4,517 without an error. Of
  `-l` the tool says that "every input gave the same output: the program does not seem to read its input
  that way". That zstd refuses to list from standard input is the session's reading.
- *Watched after it:* 6,800 of the 27,880 runs, the first 200 files in the 34 forms. They were seen to run
  762 functions of the C, 163 of which no scenario ran. The 44 scenarios alone run 608 (the 32 ran 555).
  Together 771 of the 1,563 the tool could watch (765 before). The other 21,080 runs were compared and not
  watched.
- *The pieces.* The twelve new scenarios reach none of the 13 pieces that no scenario reached before. Four
  of the 13 are now reached by a watched run: `u_error_private_rs` newly, beside
  `u_entropy_common_fse_decompress_rs`, `u_huf_decompress_rs` and `u_zstd_preSplit_rs`. Nine are reached by
  neither: `u_datagen_rs`, `u_divsufsort_rs`, `u_lorem_rs`, `u_benchfn_rs`, `u_zstd_compress_superblock_rs`,
  `u_zstd_compress_8_rs`, `u_zdict_rs`, `u_fastcover_rs`, `u_dibio_rs`. Of `u_cover_rs` it is not known,
  because a function there cannot be watched.
- *`harness export`,* done at 19:20:45: written out again, three samples identical. Its README lists the
  twelve runs as a person types them, and the ten forms in its table. Status: no line different from before
  the round, and the 46 pieces are current again.

**What this shows, and what it does not.** Shown: zstd's Rust and its C give the same result when the input
comes on standard input, as a file and through a pipe, compressing and decompressing, in the twelve
scenarios and on 820 files in ten forms. Not shown: anything typed, or a stream without an end (each run
gets one file's bytes); a run stopped in the middle; another computer than this one Mac; and compressed
files other than those made by zstd 1.5.7 or lying in the project. Still never compared with the C:
dictionaries (`-D`), `--patch-from`, the names `zstdcat` and `unzstd`, folders (`-r`), `--filelist`,
`--train`, the benchmark (`-b`), zstd's own tests, signals, and speed. Nine pieces still rest on their own
test programs alone, as far as the records tell.

**Known, and not mended.**
- *A pipe brings chance with it.* How many bytes one read gives depends on timing. A program that shows
  that, or takes a short read for the end, can answer differently from run to run. Usually the second run of
  the C shows it and the scenario is skipped; by bad luck both can agree and the Rust differ. The same sign
  can also be a real fault, a Rust that takes the first part for the whole input. `docs/topics/features.md`
  says both.
- A way's words and the preview of a chat's proposal show a variable's value without quotes (`WORDS=two
  words`). Neither is a line to paste, and the first is stored in a verdict's detail, so it was left alone.
- A cut's refusal names no variables: two ways that differ only in a variable read alike there (older than
  the round).
- Not tested: a piped run stopped by an interrupt; that the pipe is made under the lock (moving it out would
  pass every test); and, from end to end, the key in the check of the program's start and in a cut's
  comparison, which share tested code. If the thread that feeds the pipe ever failed to end, the test of the
  pipe would hang, not fail: a stuck test there means that thread.
- More scenarios can mean more time: the largest possible `inputs check` goes from 66,000 to 98,000 runs.
- An older build of the tool refuses a features file with the key (an unknown key, the right failure), and
  reads a report with such a way without showing how the input was given.
- Still not to be said in a scenario: a round trip (decompress what a run before it compressed), a second
  file, the program's name, a folder.

**Revisit when** a real program gives different results from run to run on a pipe; a person needs an input
on standard input that is not one file's bytes (typed lines, a stream without an end); the limit of 48 is
reached.

## 2026-12-24 — A scenario may put more files beside its input (gate `q54`)

**Seen.** After gate `q53` the list of what the zstd comparison never ran began with the options that need a
second file: a dictionary (`-D`), `--patch-from`, and training a dictionary (`--train`). A scenario's run
started in a folder that held its input and nothing else. Of the nine pieces that no scenario and no watched
run had reached, four belong to the training of dictionaries (`u_zdict_rs`, `u_fastcover_rs`,
`u_divsufsort_rs`, `u_dibio_rs`), and so does `u_cover_rs`, of which the tool could not tell.

**The rule of the round,** in the first brief, and now at the top of `crates/harness-core/src/beside.rs`. A
scenario may name more files to stand beside its input in the folder the program runs in. Every run of that
scenario, by every program that runs it (the C, the Rust, the copy that notes what runs), starts with exactly
those files and the input: the same names, bytes and times. A file that was there before the run counts as
left by the run only if the run changed it. Every run of a scenario without the key starts as before, and no
features file, digest, verdict, report or record that existed changes a byte or goes out of date because the
key exists. The brief's first order: before changing anything, list every place that prepares a run's folder
or looks at what a run left, and every reader of a scenario or of a way of running.

**What the lists found.** Read again in the code as it is now:
- *One function still prepares every folder,* `Confinement::run_scenario`
  (`crates/harness-oracle/src/confine.rs`), with the same five callers outside tests as in `q53`: the judge
  of a piece, the features map, the check of a cut, the check on many real inputs, and the watched runs. It
  writes the input and then the files. Each is created new, so a name already taken is an error and never an
  overwrite, and all get the one fixed time.
- *Four places look at what a run left:* the judge (the C against the Rust, and the C against itself), whose
  comparison the check of a cut uses too; the check on real inputs; the features map's count of files left;
  and the watched runs, which compare the whole folder.

**Decided and built.** Sixteen commits by one Opus builder on `q54-files`, in three rounds: four
(`08907c8f..056a5b09`), six after the first review (`056a5b09..4a8e75ca`), six after the second
(`4a8e75ca..031c0ff4`). They were taken onto `main` by cherry-pick and, by the session's account, proved
equal at each step in `crates`, `Cargo.toml`, `Cargo.lock`, `docs/SCHEMAS.md` and `docs/topics`. Three more
commits are the session's: the testing guide, the features design and the tutorial; one sentence of the
cockpit's explanation of a skip; and the Save dialog's sentence after the third review, with one test case
and two lines of `docs/SCHEMAS.md`. From `08907c8f` to `1a89d8b4`: 46 files, 3,139 lines added and 417
removed, tests and documents among them (under `crates`, 39 files, 3,032 added and 369 removed).
- *The key:* `files = ["tests/small.dict", "sample:rand"]`, 1 to 8 entries. Each is written as an `input` is
  (a sample, or a file of the project by its path, under the same rules, at most 8 MiB) and has in the folder
  the name an input of that writing would have. It is allowed with an `input` or without one, and with
  `stdin`.
- *Refused, each with the way out:* something that is not a list; an empty list ("`files` is empty — name at
  least one file to put in the program's folder, or leave `files` out"); a ninth entry ("9 files; at most 8 —
  take some out"); an entry that is not a string ("write it in quotes"); two files of one name, and a file
  with the input's name ("would have the same name in the program's folder as …", then "rename one of the
  files, or take this one out of `files`"). Capital and small letters count as the same, as in a Mac's
  folder, and the refusal says so where that is the reason. With `stdin` the input is not in the folder;
  such a name is refused all the same, in words of its own.
- *12 arguments,* 8 before, in a commit of its own: training a dictionary names its files as arguments.
- *A file that cannot be used* when a run comes makes that scenario a skip of its own that names the file
  ("its file tests/dict/small.dict is not here — put the file back or change the scenario"; the verdict's
  reason is `file-unusable`). The other scenarios run.
- *The features digest* takes each file by its name in the folder and its bytes, in the order of the names,
  only when the key is written. No schema version changed, and an older build refuses the key as unknown.
- *What a run left.* With the key, a difference and a pass tell only of what a run made or changed (`touched`
  in `crates/harness-oracle/src/left.rs`, `told` in `confine.rs`). What is taken out is an entry that was
  there before and that every run compared holds as it was, its time included. Such an entry is no
  difference, so this changes words, and never a pass into a difference or back. Without the key the words
  are letter for letter what they were: an untouched input is still counted.
- *A way of running* (`Shape` in `crates/harness-core/src/inputs_check.rs`) carries the files, each by its
  path as the features file writes it and by the digest of its bytes. On many real inputs, every input of a
  way gets that way's files; an input that has the name of one of them gets `f` in front until its name is
  free (`Shape::run_name`). A scenario with files and no `input` makes no way there: without an input none
  did before either.
- *The report of that check has a third state* beside fresh and out of date (`State::OtherFiles`): the pieces
  are the report's, and a file it put beside the inputs holds other bytes now, was moved or cannot be read.
  `state()` reads those files again each time it is asked. A report without such a way is judged by the
  pieces alone, as before.
- *Shown.* The files stand after the typed line and never inside it, so the line can still be typed: `-c
  (with a/x.dict in its folder)`, and in the README `` `name --best sample_rand.bin` (output to a file; with
  `d/x.dict` in its folder) ``.

**Four reads before the gate, by three reviewers.** Each was a fresh Opus reviewer, read only, given the rule
and questions and not the builder's conclusions.
1. *The first read, of the four commits: no,* for one sentence. A scenario names a file that is missing. The
   check on real inputs then skips every run of that way and still lists the way, and the README said "this
   form of the command was run on real inputs". Mended: a way with a file that has no digest was not run
   (`Shape::was_run`), and the counts and lists of ways say so (`, 1 of them not run`; in the README's table
   `not run (6 skipped)`). The same read found a report that could be called current though a file had
   changed. Two scenarios were alike but for the folder of their file, the files had one name and the same
   bytes, they made one way, and the report kept one of the two paths. Since then two ways are one only when
   their files are written the same and hold the same bytes. Also mended: a refusal whose words were not true
   with `stdin`; the cockpit's Save dialog, which compared without reading the files (an older fault); one
   sentence in `docs/topics/features.md` that said too much; three missing tests.
2. *The second read, of the six mends: no,* for two sentences. The README's paragraph on watched runs said
   "Of the 12 runs that `harness inputs check` made", though a missing file had kept some of them from being
   made. "Made" became "counted", for every project, since the number is ways times inputs. And the Save
   dialog said "Only names changed: no check result is affected." when a file beside an input had only been
   moved, which the first mends had made untrue. Also mended: the forms in a record of watched runs are
   compared both ways round; a scenario's `stdin` is read before its `files`; the cockpit's Inputs card
   blames the C program for "no run could be compared" only when that is the reason of every skipped run.
3. *The third read, of the next six mends and one sentence of the session's: no,* for one sentence, and it
   was the session's own ruling. The Save dialog now promised that the check on real inputs "will be asked
   for again". That is false when the file was moved back, when it is at neither place, when the check was
   never run, and when the last check differed. The session took the reviewer's wording: "A scenario names
   another place for a file beside its input now, and a check on real inputs made with the old place does not
   cover the new one."
4. *The third reviewer again, on that one commit: yes,* nothing to fix.

Every read found the runs, the verdicts and the digests sound. All four false sentences were in what a person
is told, which is what the rule "review before the gate" is for. The gate ran only on the code the last read
had cleared.

**Tests.** From end to end, in `crates/harness-oracle/tests/files.rs`:
`the_judge_gives_both_programs_the_files_beside_the_input`,
`a_file_that_cannot_be_used_is_the_scenarios_own_skip`, `the_features_map_notes_what_runs_with_the_files` and
`real_inputs_are_run_with_the_files_too`; and in `tests/keep_cuts.rs`
`a_cut_is_checked_with_the_files_beside_an_input`.
- *harness-core,* `features.rs`: `a_scenario_may_put_more_files_beside_its_input`,
  `the_digest_covers_the_files_beside_an_input`,
  `a_scenario_not_run_for_a_file_beside_its_input_is_a_map_record`. `inputs_check.rs`:
  `the_files_beside_an_input_make_a_way_of_their_own`, `a_way_without_its_file_is_not_counted_as_run`,
  `an_input_never_takes_the_name_of_a_file_beside_it`,
  `a_report_goes_out_of_date_with_a_file_beside_the_inputs`, `a_file_that_lies_elsewhere_makes_another_way`.
  `reach.rs`: `the_files_beside_an_input_are_told_with_the_run`,
  `a_form_whose_file_is_missing_is_not_said_to_have_been_run`,
  `runs_a_missing_file_kept_from_being_made_are_not_said_to_be_made`. `watched.rs`:
  `a_record_of_other_files_beside_the_input_no_longer_holds`.
- *harness-oracle,* `confine.rs`: `a_scenario_run_starts_with_the_files_beside_its_input`,
  `what_a_run_makes_of_a_file_beside_its_input_is_told`. `left.rs`: `what_no_run_touched_is_not_told_of`.
  `inputs_check.rs`: `a_difference_does_not_count_the_files_no_run_touched`. `reach.rs`:
  `a_scenario_without_one_of_its_files_was_run_in_no_form`,
  `a_report_on_disk_is_older_than_a_changed_file_beside_the_inputs`.
- *harness-cli:* `a_scenario_not_run_names_the_file_beside_its_input`.
- *harness-tui:* `the_save_dialog_reads_the_files_the_scenarios_name`,
  `a_missing_file_beside_an_input_is_asked_about_without_its_path`,
  `a_proposed_scenarios_files_always_show`, `the_files_beside_an_input_are_shown_with_the_run`,
  `the_checks_name_the_file_a_scenario_could_not_run_for`,
  `no_run_compared_blames_the_c_program_only_for_its_own_skips`,
  `a_file_beside_the_inputs_makes_a_way_and_makes_it_old`, `a_way_whose_file_is_missing_is_not_shown_as_run`.

The builder reported breaking the code on purpose and seeing the right test fail in 26 trials in the first
round, in 16 in the second, and for each new test of the third. The test case the session added (a missing
path changed to another missing path) was run once and passed; it was not seen failing on purpose.

**The round's clock,** local time (UTC-8), on 2026-12-24 unless said, by the main session's account: the
builder started at 19:28 and reported its four commits at 20:41. The first review ran from about 20:44 to
20:49; its mends went to the builder at 20:50 and came back at 21:45. The second ran from about 21:46 to
21:50; its mends went out at 21:51 and came back at 22:37. The third ran from about 22:39 to 22:43; the
session's own mend is of 22:44, and the yes on it came within the minute. Gate from 22:44:46 to 23:28:22,
pushed at 23:28:36. The proof on zstd ran from 23:28:58 to 00:18:58 on 2026-12-25. From the builder's start to
the push it was four hours; from its first report, two hours and 47 minutes, most of it the builder running
every crate's tests after each round of mends.

**The gate.** `q54` on `1a89d8b4`, the commit the last read cleared, 22:44:46 to 23:28:22 on 2026-12-24, all
eight crates, clean, every line read, no test run twice: core 618, llm 490, oracle 859, cli 371, tui 1,024,
mcp 102, scan 160, detect 13. Pushed at 23:28:36; the three programs were copied to the trial's program folder
at 23:28:43 and compared byte for byte with the gate's. Before the gate a staged build had read the real zstd
run three times, once for each tip that went to a reviewer: `harness run --list` said "every piece is in Rust
and accepted", and no line of the status differed from the one after `q53`. Nothing there went out of date
because the key exists.

**On the finished zstd, with the gate's build,** by the main session's account of the logs
(`~/code/ruharness-test-downloads/zstd-logs/`, `features-save-128.log` to `status-134.log` and
`proof-q54.log`, in which every step ended with 0). All 46 pieces are in Rust. No model was asked.
- *Four new scenarios,* saved at 23:29 through the tool's own command. The features file now holds 48 in 12
  features, and 48 is the limit. The session wrote the four, the file says so, and the person decides which
  stay, as with the twelve of `q53`. Three are a new feature, `dictionary` ("Use and make a dictionary"):
  - `compress`: `-D http-dict-missing-symbols -c {input}` on the project's file
    `tests/golden-compression/http` (1,189 bytes), with
    `files = ["tests/golden-dictionaries/http-dict-missing-symbols"]` (1,000 bytes);
  - `train`: `--train -q -B2048 --maxdict=8192 zstd.h -o made.dict`, with `files = ["lib/zstd.h"]` (188,212
    bytes) and no input;
  - `train-legacy`: the same with `--train-legacy`.

  The fourth, `small-blocks` in the feature `tuning`, is `--target-compressed-block-size=1024 -c {input}` on
  the text sample, and needed no new key.
- *Tried first with another zstd:* the session tried the command forms with the zstd 1.5.7 installed on the
  Mac, on files of its own, never on the project's files and never with the trial's program. The three forms
  of training with `-q -B2048 --maxdict=8192`, on a text file of 208 KB, each ended with 0, printed nothing
  and made the same dictionary twice. On a short repeated sentence and on random bytes the older trainer
  fails ("Cannot create Dictionary from provided samples"), which is why the drafts train on zstd's own
  header.
- *The features map* (to 23:30:10) ran the 48 on the C. The four new ones end with exit 0 and give the same
  twice. They run 373, 376, 340 and 343 functions, and each training leaves one file.
- *The re-check of the pieces,* 23:30:22 to 23:58:39, asked for by the changed features file: "46 pieces
  re-checked on the program as it stands — all green". Of the four new checks, `dictionary/compress` reads
  "exit 0; stdout 427 bytes identical; stderr empty"; `train` and `train-legacy` each read "exit 0; stdout
  empty; stderr empty; 1 file identical"; `small-blocks` reads "exit 0; stdout 100 bytes identical; stderr
  empty". The one file is the dictionary the run made. The header it was trained on stood there before and
  was not touched, so it is not counted: the rule of the round, seen on a real program. The last check of
  the program's start is 7,200 runs (200 files in 36 forms), 919 ending with the same error on both sides.
- *`harness inputs check`,* 23:58:39 to 00:18:50: "29,520 runs (820 inputs, 36 ways): the Rust program and
  the C program agree on every one (7,078 ended with an error on both sides)". So 22,442 ended without an
  error on both sides. The 34 forms from before keep their 27,880 runs and their 7,078 same errors. The two
  new forms have 820 runs each, 1,640 in all, none ending with an error. The training scenarios have no input
  and make no form. No run differed, none was left out, and the report holds the dictionary's digest.

| The new form | Runs | Same error on both sides |
|---|---|---|
| `-D http-dict-missing-symbols -c FILE`, with the dictionary in its folder | 820 | 0 |
| `--target-compressed-block-size=1024 -c FILE` | 820 | 0 |

- *Watched after it:* 7,200 of the 29,520 runs, the first 200 files in the 36 forms. They were seen to run
  809 functions of the C, 133 of which no scenario ran. The 48 scenarios alone run 781 (the 44 ran 608).
  Together 914 of the 1,563 the tool could watch (771 before); 72 more could not be watched. The other 22,320
  runs were compared and not watched.
- *The pieces.* No scenario was seen to run a function in 7 pieces (13 before). Three of the 7 are reached by
  a watched run: `u_error_private_rs`, `u_huf_decompress_rs` and `u_zstd_preSplit_rs`. Four are reached by
  neither (nine before): `u_datagen_rs`, `u_lorem_rs`, `u_benchfn_rs` and `u_zstd_compress_8_rs`. Newly
  reached by a scenario: `u_divsufsort_rs`, `u_zstd_compress_superblock_rs`, `u_zdict_rs`, `u_fastcover_rs`,
  `u_dibio_rs`, `u_entropy_common_fse_decompress_rs`, and `u_cover_rs`, which the README of `q53` listed as
  not known. `u_xxhash_rs` has no function the tool could watch, as before.
- *`harness export`,* done at 00:18:57 on 2026-12-25: written out again. Its README lists the four runs as
  typed, the three with files followed by the likes of "(with `lib/zstd.h` in its folder)"; has the two new
  forms in its table; and says "The pieces' Rust and the files put beside the inputs are the same as when
  this check ran". Status: no line different from before the round.
- The main `README.md` was brought to these numbers by the session (`8eafc1ad`).

**What this shows, and what it does not.** Shown: five pieces that serve the training of dictionaries, and had
rested on their own test programs alone as far as we could tell, now have a run of the whole program behind
them. The dictionary the Rust trains is byte for byte the C's, on one file (zstd's own header, cut into blocks of 2 KiB) and in two
of the three ways of training: `--train`, which is the fast cover way, and `--train-legacy`. `--train-cover`
was not run. One file is not many. Compressing with a dictionary was compared with one dictionary of 1,000
bytes, on 820 files.

Not shown: decompressing with a dictionary, and `--patch-from`; neither was compared at all, since the file
holds its 48 scenarios and no place was left. Still never compared either: the names `zstdcat` and `unzstd`,
folders (`-r`), `--filelist`, `--output-dir-*`, the benchmark, `-q` as an option of its own, `-k`, `-M`,
`--adapt`, `--rsyncable`, `--single-thread`; zstd's own tests on the Rust program; signals; speed; any
computer but one Mac. The compressed inputs come from zstd 1.5.7 or lie in the project. Four pieces are
reached by no scenario and no watched run, and 649 of the 1,563 functions the tool could watch, about four in
ten, were seen to run in none of these runs. The scenarios were chosen by the session that did the work. No
person reviewed the Rust. Every answer came through the hand-off. Thirteen pieces give C's memory back by
hand.

**Known, and not mended.**
- Each file's bytes are held twice in memory. At the extreme limits (48 scenarios, each with 8 files of 8 MiB
  and no two the same) that is about 6 GiB, where it was about 0.4 GiB before.
- The files beside the inputs are read again each time the cockpit reads the project again (after a command,
  and every 2 seconds while one runs), each distinct file once.
- A pass in which both programs only deleted a file ends "; 0 files identical", as it always did when an
  input was deleted.
- "checked 2 ways; your features now describe 2 ways" can be read in the cockpit: true, odd to read, and
  older than the round. The card on more ways ends "to run every file each way" also while a file is missing.
- "Changed" is said of a file that was only moved.
- The progress lines of `harness inputs check` count runs that a missing file keeps from being made ("running
  6 inputs in 2 ways, 1 of them not run (12 runs, 4 at a time)…", "watched N of 12 runs"). The README and the
  summary say it rightly.
- With a wrong `args` and a wrong `stdin` in one scenario, the refusal of `stdin` now comes first.
- Two scenarios alike but for the folder of their file, and one path then edited to the other's: the Save
  dialog says "Only names changed", the Inputs row asks for nothing, and the record of watched runs no longer
  holds. The README says so.
- In one contrived case an old record of watched runs is told with the wrong reason ("a file … changed" for
  "the forms changed"). Whether it holds is decided rightly.
- An older build shows such a way without its files, and can call such a report current.
- Not tested: the Inputs card with a reason listed at 0 runs; the new sentence on a skip in
  `crates/harness-tui/src/explain.rs`; the Save dialog when a way disappears. No person looked at a cockpit
  screen with the new lines, and whether the longer ones fit at 80 columns only the gate's golden screens
  show.
- Still not to be said in a scenario: a round trip (decompress what a run before it compressed), the
  program's name (`zstdcat`, `unzstd`), a folder (`-r`).

**Revisit when** a project needs more than 8 files, or files over 8 MiB, beside an input; a person reports the
cockpit slow with large files there; the next thing zstd cannot be asked comes up.

## 2026-12-25 — The tool runs a project's own tests (gate `q55`)

**Seen.** Everything compared on zstd until now was chosen by the session that did the work: the scenarios,
the files, the ways of running. That was the critic's standing point of 2026-12-23. A project's own tests are
a witness nobody here chose. "Run the project's own tests on the Rust" was asked for on 2026-12-14 and stood
as "to design" since 2026-12-15. `harness build --to` handed a person the two programs, and
`docs/topics/own-tests.md` ended "The tool does not run your project's tests for you yet". The round was the
session's decision under the person's "keep going", not an order of theirs.

**The rule of the round,** in the first brief, and now at the top of `crates/harness-core/src/own_tests.rs`.
The tool runs the test command the person wrote, and nothing it made up: first with the program all in C, then
with a stand-in that does nothing but fail, then with the program as it stands (the pieces accepted in Rust,
the rest C). Each run is made in a fresh copy of the project, inside a confinement: no network; nothing of the
person's home readable but that copy and the program under test; nothing writable but that copy and the run's
own home and temporary folder; no terminal; every process of the run gone at its end. It says "passes" of the
program as it stands only when, in the same call, the command ended with 0 with the C, ended by itself and not
with 0 with the stand-in, and ended with 0 with the program as it stands ("by itself" came with the first
review, below). It asks no model and changes no verdict.

**Decided and built.** 27 commits by one Opus builder on `q55-own-tests` (`b60f0f6b..35d03b6c`), taken onto
`main` by cherry-pick (tip `f29864c4`); by the session's account the whole tree was proved equal to the tip the
last reviewer had cleared. From `b60f0f6b` to `f29864c4`: 27 files, 7,380 lines added and 113 removed, tests
and documents among them (under `crates`, 24 files, 6,997 added and 105 removed).
- *Two commands.* `harness own-tests init --tool T` writes a starter, all of it comments, and never over a file
  that is there. `harness own-tests run --tool T [--suite NAME]` runs the suites and shows each one's lines
  before its first run starts, since the file may have come with somebody else's project.
- *The person's file,* `<ledger>/own-tests/suites.toml`: at most 8 `[[suite]]` and 64 KiB. A suite has `name`
  and `run` (one line for `/bin/sh -c`, at most 4,096 bytes); if needed `first` (at most 8 lines run before
  it), `program` (the file name the program gets), `env` (at most 32 names, never `HOME` or `TMPDIR`) and
  `minutes` (1 to 240 for a whole run, 30 when not said). `{program}` stands for the program's path; a suite in
  which it stands nowhere is refused, and so is an unknown key. Every refusal says what to write instead.
- *What the runs come to* (`judge`): nine outcomes, and `passes` comes of one combination alone. Its test
  (`the_runs_come_to_a_pass_only_when_all_three_carry_it`) holds a table written by hand of every combination
  of the six ways a run can end. The next run is made only when it is worth it: the stand-in only when the C
  passed, the program as it stands only when the stand-in's command ended by itself and not with 0, and only
  with a piece in Rust.
- *Written:* `own-tests/report.json`, and the logs `own-tests/logs/<suite>/{c,stand-in,as-it-stands}.log` (over
  16 MiB, the first and last 8 MiB are kept). A run of one suite keeps the others' results.
- *The exit code:* 0 only when every suite run passes, 10 when there is a finding (passes with the C, not with
  the Rust), 1 otherwise.
- *Refused, with nothing run:* a library, which has no program to hand over (the page says how to link its
  tests), and a computer without `sandbox-exec`. No option runs the tests unconfined.
- *A small helper in C* (`crates/harness-oracle/src/own_tests/testrun.c`), which the tool compiles and runs
  outside the confinement. It starts each run inside it and, at the end, kills every process that is in the
  run's confinement, also one that left its group and its session. It finds them by three questions to macOS
  about each process number; it attaches to nothing. Before every run it asks macOS whether the profile would
  let a process take control of another, and runs nothing unless every answer is no. It asks and never tries.
- *The confinement* (`render_own_tests_profile` in `crates/harness-oracle/src/sandbox.rs`) is the tool's first
  that refuses by default (the session's ruling after the third review). An act is allowed only because a line
  that must work fails without it; 27 names have an allow. The 210 acts macOS 27.0.1 knows are a checked-in
  list (`crates/harness-oracle/src/own_tests/macos-27.0.1-acts.txt`), and a test holds every one of them
  against the profile (`own_tests_profile_rules_on_every_act_of_the_list`). One stated exception to "nothing
  writable outside": files named `/tmp/diff.XXXXXXXX`, which macOS's `diff` makes when it is given another
  command's output, as zstd's own script does.
- *What must work* is a test of its own, `crates/harness-cli/tests/fixtures/own-tests-needs.sh`: shell tools,
  `make`, `cc`, `c++`, a library loaded at run time, threads, processes, signals, locks, sanitizers, Python
  with its `multiprocessing`. *Three harmless tries of what must not* are in `own-tests-asks.c` beside it: to
  set another program's priority to the one it already has, to ask the disk for a file name nobody has, and to
  hold a lock on a system file for a moment.

**Two facts about how macOS reads such a profile,** found by the builder by harmless trial on macOS 27.0.1, and
written nowhere by Apple that we know. A rule on one act holds against every rule on a group of acts (a name
ending in `*`), whatever the order. And of rules on the same name, one that says of what (a path, a target)
holds against one that does not; the last wins only among those that say. The session and the fourth reviewer
each read the profile under this account and under the usual one, "the last match wins": no promised refusal
depends on which is true. Nobody here could check that macOS enforces each pinned rule beyond what the tests
try.

**Four reads before this gate, by four fresh reviewers.** Each was an Opus reviewer, read only, given the rule
and questions and not the builder's conclusions. A fifth read the count of pieces (the next entry).
1. *The first read: no,* four things. A false "passes" was possible: the time limit covered the `first` lines,
   the record forgot where the time ran out, and a stand-in run that ran out of time counted as "the tests
   noticed". A run could ask for control of a process of its own, which is the road to macOS's password dialog
   (a memory checker's symbol tool inside a test would take it). Old-style (System V) shared memory, mounting
   and access rules were open. So was starting a program from a folder the run may not read. Beside these, nine
   smaller things, sentences among them. Mended in two rounds: "passes" now needs a stand-in run that ended by
   itself; a stand-in out of time is an outcome of its own; every kind of control is refused, and asked about
   before each run.
2. *The second read: no,* one thing. The profile never named making a second name for a file (a hard link) or a
   clone of it, so a test might have reached a file of the home through a second name. The builder tried it on
   scratch files of its own: macOS itself refuses such a link and such a clone, also under the tool's plain run
   profile on `main`, so nothing could be read or changed that way. The session had told the person of a gap in
   the older confinements, and corrected that to them within the hour. The profile now says it itself.
3. *The third read: no,* two things. The list of refusals had forgotten three acts: cutting other programs off
   a terminal, changing other programs' priority, and asking a disk for file names (read in macOS's manual, not
   tried). And a run told to stop as it starts was not stopped. The session's ruling: three readers had each
   found a forgotten name, so the fence was turned around, to refuse by default. Two more mends came from the
   session's own reading and the builder's finds. A project file locked in Finder had made the command fail and
   left a folder behind. A lock may now be held only in the run's own folder. The list of 210 acts was checked
   in. And a run could learn whether a guessed file name exists, by the disk's other name
   (`/System/Volumes/Data/…`); now it gets the same answer whether the file is there or not, by that name and
   by a file's number too. Reading by those names was refused already.
4. *The fourth read, of all 27 commits: yes,* nothing to fix.

Each "no" named something that was then changed, and the first was about a false "passes". That is what the
rule "review before the gate" is for.

**What an honest test loses in this confinement.** The session's decision: these stay refused this round, and a
later round widens one at a time, each with a line that must work. The page names them: memory shared by name
(`shm_open`) and the old-style kind; memory that is written and then run as code; reading extended attributes
(`xattr`, `ditto`); locking a file as Finder does, and access rules (`chflags`, `chmod +a`), so Python's
`shutil.copy2` and `copytree` fail, while `shutil.copy` works; a local port, and a socket with a file name; the
user's name (`whoami` prints the number); `ps`, `pgrep` and `sudo`; a pretend terminal (`expect`, `script`);
opening an application, the clipboard, the keychain; a `git` command about the project, whose copy has no `.git`.
`docs/SCHEMAS.md` adds a process's own use of the computer when it asks through `proc_pid_rusage`.

**Tests.** 39 new ones, by the difference between the gates `q54` and `q55` crate by crate: core 14, oracle 15,
cli 10. Among them, beside those named above: `rust_that_does_as_the_c_passes_and_rust_that_differs_is_a_finding`,
`what_a_project_s_tests_ordinarily_need_works_in_a_run`,
`a_suite_reaches_nothing_of_the_computer_but_its_own_folders` and
`ctrl_c_ends_every_process_of_the_run_and_removes_its_folders` (cli);
`a_stand_in_run_that_had_not_ended_is_never_a_step_towards_a_pass`,
`a_run_told_to_stop_as_it_starts_does_not_run_on`,
`nothing_runs_when_one_process_could_take_control_of_another` and
`the_system_says_no_to_every_act_the_profile_refuses` (oracle).

**The clock,** local time (UTC-8), all on 2026-12-25, by the main session's account. The builder started at
00:34 and reported its first five commits at 02:32. The session's own first mend went out at 02:38 and was back
by 03:27. First review, no, at about 03:34; second mend back at 05:12, a small third one by 05:53. Second
review, no, at about 06:05; fourth mend back by 06:52. Third review, no, at about 07:06; the fence turned, the
fifth mend back at 09:03, the sixth at 10:04, the seventh at 11:00. Fourth review, 11:00 to 11:14, yes. Gate
11:14:04 to 11:59:01, pushed at 11:59. Eleven and a half hours from the builder's start to the push, most of it
the builder running every crate's tests after each mend.

**The gate.** `q55` on `f29864c4`, 11:14:04 to 11:59:01, all eight crates, clean, every line read, no test run
twice: core 632, llm 490, oracle 874, cli 381, tui 1,024, mcp 102, scan 160, detect 13. The three programs were
copied to the trial's program folder at 11:59:21 and compared byte for byte with the gate's. Before the gate a
staged build had read the real zstd run: `harness run --list` said "every piece is in Rust and accepted" (one
unit left out, set aside, no piece of the program), and `harness state status` was byte for byte the status
after `q54`.

**On the zstd trial,** all 46 pieces in Rust, no model asked, by the main session's account of the logs
(`~/code/ruharness-test-downloads/zstd-logs/`, `own-tests-init-135.log` to `status-139.log`).
- *The suites file* (`migration/tools/t-zstdcli/own-tests/suites.toml`) is a draft by the session, not by the
  person, and it says so. Its two suites are started as zstd's own `tests/Makefile` starts them (targets
  `test-zstd` and `test-cli-tests`), from the folder `tests/`. `play` is `./playTests.sh` with `ZSTD_BIN` set to
  the program and `DATAGEN_BIN=./datagen`. `cli` is `./cli-tests/run.py --zstd=<the program>
  --datagen=./datagen`. Both first run `make -C tests datagen`; each run may take 60 minutes.
- *Run twice in all,* by two builds, with the same outcome: with the `q55` build from 11:59:48 to 12:03:14, and
  with the `q55b` build (the next entry) from 14:46:44 to 14:50:09. Both ended with exit code 0. The times are
  those of the first run, then the second:

| Suite | With the C | With the stand-in | With the program as it stands | It says |
|---|---|---|---|---|
| `play` | ended with 0; 21.5 s, 21.7 s | ended with 1; 13.1 s, 13.1 s | ended with 0; 21.6 s, 21.6 s | PASSES |
| `cli` | ended with 0; 60.0 s, 1 min 00 s | ended with 1; 26.1 s, 25.9 s | ended with 0; 59.0 s, 58.0 s | PASSES |

- *What the logs hold,* both times. `play`'s C log and Rust log each have 4,599 lines and 55 sections and end
  with "Skipping large data tests" (zstd's script skips those unless asked). `cli`'s two logs each end "PASSED
  all 64 tests!". In the first run's logs the stand-in fails at the first use of the program. The only refusals
  by the confinement are two redirects to `/dev/full`, a device macOS does not have (lines 1033 and 1035 of
  `playTests.sh`): the same with the C and with the Rust, and the same outside any confinement on a Mac.
- *Where the first run's two `play` logs differ:* 221 lines, once the names of the runs' folders are made equal.
  183 are speeds a benchmark printed, 8 are `xcodebuild` noise, 6 are the timings of `dd`, and 24 are others:
  timestamps, percentages of progress, and one `tmp.tar : 31.11%` against `31.10%`, which the session takes for
  the archive's own file times and did not check.
- *The 55 sections by their titles,* as what ran and not as a claim about each case: simple tests, threads,
  recursive mode, file removal, several files, a named pipe, permissions and timestamps of files made, output
  folders, compression parameters, pass-through, frames joined, symbolic links, sparse files, dictionaries and
  the two dictionary builders, integrity, golden files, benchmark mode, compatibility with the gzip, xz and lz4
  formats, round trips, long distance matching, `--list`, trace, asyncio. The session did not check which of the
  format tests the script skipped for want of support in the build.
- *After each run* `harness state status` was byte for byte what it had been, and no scratch folder was left.
- *One wrong number:* the first run's lines said "(46 of 47 pieces in Rust)". That is the next entry.
- The main `README.md` and one line of `docs/AGENT-BRIEFING.md` were brought to this by the session
  (`b6846806`).

**A speed observation, the person's to decide on** (told to them at 12:07; no work was started). Inside
`playTests.sh` zstd's own built-in benchmark runs 11 times. By the speeds the program itself printed the C was
faster: compressing by a factor of 1.75 to 2.89 (middle 2.05, over 28 results), decompressing by 2.33 to 5.35
(middle 5.02, over 30 results). The results compared are the 30 that have the same name and the same two sizes
in both logs; the compressed sizes are identical in all 30. What that counts: very short runs (`-i0`) on 64 KB
samples, printed by the program under test and not measured by `harness perf`. Both programs were built
optimised (the C with `-O3`, the Rust with cargo's `--release`), and the whole suites took the same time. Speed
on zstd was never measured with `harness perf`.

**What this shows, and what it does not.** Shown: for the first time on zstd, something nobody in this project
chose was run against the Rust program. zstd's main test script in its default form and all 64 of its
command-line tests end with 0 with the Rust program, as with the C, and fail with a program that only fails.
- "Passes" counts the test command's exit code and nothing else: the tool does not read what the tests print.
  Two runs of each suite, on one Mac.
- Not run: zstd's large-data tests; its fuzzers and its other test programs (`fullbench`, `fuzzer`,
  `zstreamtest` and more), which test the library, and the trial does not migrate zstd as a library; `make check`
  as a whole.
- The stand-in shows only that the tests use the given program somewhere, not that each test does.
- No person reviewed the Rust or the suites file. Every answer came through the hand-off. Speed is open.

**Known, and not mended.**
- The older five confinements (the judge's, the map's, the run's, the measuring's, the scenario's) allow by
  default and name no rule on second names, clones or control of a process. macOS itself shuts the first two
  (tried). A program under test there could still ask for control of a process. That is the next round.
- A later macOS may know an act the checked-in list does not, and the tool would not notice (`docs/SCHEMAS.md`
  says so). The list and the shape of `diff`'s file name are macOS 27.0.1's.
- The lines of the profile that refuse by number (system calls, traps) are pinned as text and never tried. The
  fourth reviewer checked their names against the system's header.
- Named semaphores and files named `/tmp/diff.XXXXXXXX` reach other programs' too. The page and
  `docs/SCHEMAS.md` say so.
- A chain of processes written to escape the clean-up could in theory be missed. It would stay confined.
- With `--suite` the exit code speaks only of the suite that ran.
- Reviewers' points not taken: a small window between the build and the first copy; "ended with 143" when a
  test kills its own group; the tests build the helper in the person's real cache; no test for two copies that
  differ, for the refusal to run unconfined, or for the harness being killed outright; a trusted project that
  later pulls a new suites file is not asked about again.
- Nothing else reads the report yet: not `harness state status`, not the exported README, not the cockpit.
- The first compiler or `python3` of a run prints two `xcodebuild` lines into the log: noise.

**The builder's slips, told to the person.** In its first round it wrote one small file into `/tmp`, listed the
names in the tool's cache folder, and stopped three `sleep` processes of its own tests that it had found by a
search of the process list. Later it once filtered the process list by a command's name while looking for
leftovers, and once looked at its task's output with a wildcard that showed a piece of another agent's output.
No harm was found. Since then the briefs say: processes are never listed or searched by a command's text, for no
reason.

**Left on the person's disk by this round and the next entry's;** nothing was deleted, the person decides.
- In their temporary folder (`$TMPDIR`), counted by the session at 14:04: 136 entries, 229 MiB in all, whose
  names begin `ruharness-own-tests-`, `ruharness-oracle-own-tests-`, `harness-no-test-`,
  `harness-tui-bp-dialog`, `harness-tui-start-left-the-project-` or `harness-tui-in-card-stays-c`. One,
  `ruharness-own-tests-126552ec3e5468da`, holds a file locked with `chflags uchg`. Eleven small folders
  `ruharness-oracle-own-tests-…` and 28 folders `harness-no-test-…`, `harness-tui-in-card-stays-c…` and
  `harness-tui-start-left-the-project-…` come next, most of them kept by tests the builder made fail on purpose;
  eight of them hold 17 to 37 MiB each, nearly all of the 229 MiB, and some are older than the round. The other
  96 are `harness-tui-bp-dialog-<number>` and `harness-tui-bp-dialog-again-<number>`, all but two taking no
  room. They are old leftovers of two of the cockpit's own tests
  (`crates/harness-tui/src/view/tests/both_programs.rs`), the oldest of 2026-12-16. *Corrected the same day:*
  this entry first said those tests leave such a folder at every run. They do not: since 2026-12-18
  (`e0658d63`) a test that passes removes its folder, and the two gates of this day left none. Two of the 96
  are of this day (12:12 and 12:14), from runs in which the builder made tests fail on purpose; the others
  are from 2026-12-22 and before. The builder of the next round found it.
- The file `/tmp/ruharness-own-tests-probe` (2 bytes); one 4 KiB piece of System V shared memory (number
  131072); older versions of the helper in the tool's cache; the builder's branch `q55-own-tests`.
  The builder's build folder goes through `devtools/clean-builder-builds.sh`, under the standing yes.

**Revisit when** a real project's tests need one of the refused acts; a new macOS comes; a person's tests meet
the next thing they cannot do in the fence.

## 2026-12-25 — Every count of a program's pieces says the status' number (gate `q55b`)

**Seen.** The first run of zstd's own tests (the entry before) said "46 of 47 pieces in Rust" where `harness
state status` says "46 of 46", and its report held `"pieces": 47`. The 47th unit was set aside and is no piece
of the program. `own-tests` counted every unit of the plan, and so did `harness build --to`, on `main` since its
own round.

**What the list found.** The mend's first order was a list of every place that says how many pieces a program
has. It found more than the two counts. `harness inputs check` called the program "the Rust program" whenever
every counted piece was in Rust, also while a piece outside the count stayed C. And the cockpit's Inputs card
said "The Rust program" even at 3 of 30 pieces. The first of these is the tool's main proof sentence ("the Rust
program and the C program agree on every one"). The fault was older than this round. On zstd the sentence was
never false: there is no such piece there.

**The rules now.** Seven commits, `f29864c4..dfe093f0`, six by the builder and one line by the session: 30
files, 762 lines added and 164 removed.
- *One number.* Wherever a command says how many pieces the program as it stands has, the number is the one
  `harness state status` says. `build --to`, `own-tests` and `inputs check` count through
  `harness_core::inputs_check::plan_pieces`. The status and that count ask one function whether a piece stays C
  for lack of a test program (`stays_c_for_no_test` in `crates/harness-core/src/status.rs`).
- *"All N pieces in Rust"* is said only when no piece of the program stays C. While one outside the count does
  (one set aside that is still a piece, or one no test program can check), it is named beside the count: "(30 of
  30 pieces in Rust; 1 more stays C)". A new optional field `stay_c` says it in the `own-tests` report, in
  `inputs-check.json` and in the `build` and `own-tests` events; it is left out when 0.
- *"The Rust program"* is said by `inputs check` and by the Inputs card only when no piece stays C. Until then
  both say "the program as it stands (…) and the all-C program" (`compared_words` in
  `crates/harness-core/src/inputs_check.rs`).
- *No number made for a sentence decides anything:* which runs `own-tests` makes is read from the pieces of the
  program that was built.
- *The cockpit's finished line,* and its row with nothing left to do, count the pieces that stay C the same way,
  one set aside included while it is a piece.

**One read before the gate,** by a fifth fresh reviewer, of the seven commits: yes, nothing to fix.

**Tests.** Seven new (the difference between the gates `q55` and `q55b`):
`a_report_says_the_pieces_that_stay_c_outside_its_count` (core); `the_pieces_in_rust_are_counted_without_the_plan`
(oracle); `the_pieces_are_counted_as_the_status_counts_them`, once for `build --to` and once for `own-tests`, and
`every_count_of_the_pieces_follows_the_c_on_disk` (cli); `the_dialog_counts_the_pieces_as_the_status_does` and
`a_program_with_a_piece_in_c_is_not_called_the_rust_program` (cockpit).

**The clock,** 2026-12-25, by the main session's account: the mend went out at 12:07 and was back at 12:59; a
second one went out at 13:02 and was back at 13:56. The read ran from 13:57 to 14:00. Gate 14:01:06 to 14:46:21,
pushed at 14:46:31.

**The gate.** `q55b` on `dfe093f0`, the commit the read cleared, all eight crates, clean, all fourteen lines of
its log read, no test run twice: core 633, llm 490, oracle 875, cli 384, tui 1,026, mcp 102, scan 160, detect 13.
The three programs were copied to the trial's program folder at 14:46:37 and compared byte for byte with the
gate's. Before the gate a staged build had read the real zstd run, and `harness state status` was byte for byte
as before.

**On the zstd trial.** zstd's own two suites were run again with this build (14:46:44 to 14:50:09, the table in
the entry before). Every line now says "the program as it stands (all 46 pieces in Rust)", and the report holds
`"pieces": 46` and no `stay_c`. The status after it is byte for byte the one before.

**Known, and not mended.**
- The cockpit's Speed view heading "As it stands (44 of 45 pieces — 1 left out)" counts the accepted pieces that
  were measured, not the program's pieces.
- The count line of `harness state status` names a piece no test program can check, but not one set aside; that
  one has a line of its own above.
- A program whose start belongs to no piece can still be called "the Rust program", or "all N pieces", while its
  start is C: the rule speaks of pieces.
- The own-tests table of `docs/SCHEMAS.md` lacks one sentence: a report written before `q55b` keeps the old,
  larger `pieces` for a suite that is not run again.
- An `inputs-check.json` written before `q55b` has no `stay_c`, and reads as if no piece stayed C until the next
  `harness inputs check`.
- Not tested: the counts for a unit whose C other pieces hold.
- Left on purpose, for they count something else than the status does: the cockpit's start screen ("28 of 30 in
  Rust", every piece a cell) and its counts of the pieces "that can move" (the short title "name · 2/3 in Rust").

**Revisit when** the cockpit's three ways of counting pieces confuse a person.

## 2026-12-25 — A program under test runs in a confinement that refuses by default (gate `q56`)

**Seen.** Round `q55` turned the own-tests confinement to refuse by default. The five older ones (the judge's
test programs, the whole program in a scenario, the measured program, the tools, the project map's compiler)
allowed everything they did not refuse. Before any change the builder asked macOS about each, with
`sandbox_check`, never by trying. Each of the five allowed 183 of the 210 acts macOS 27.0.1 knows. Open in all
five: control of another process; every service of the system but those that open or start things (so the
clipboard's, the keychain's, the log's, the accounts'); the terminal; System V and POSIX shared memory; whether a
file that may not be read is there; reading `/var/folders`. Open in all but the map's: reading `/tmp` and
`/Users/Shared`. Open in run, tool and map: signals to other processes. The contents of the home folder and of the
project could not be read in the three that run a program under test; the tools and the map's compiler read the
project they compile, and the tools the folders of cargo and rustup. Nothing shows that any program used any of
it. The round was the session's decision under the person's "keep going", not an order of theirs.

**The rule of the round,** in the first brief: a program built from the project can do nothing to what lies
outside its run, and learn nothing of it but what `docs/SCHEMAS.md` says it can; what the profile does not name is
refused. Three bounds. No verdict, record or digest changes. Nothing that passes today fails: a program that does
what C and Rust programs ordinarily do behaves the same. And a lock is asked about, never tried: no test reaches
for the person's terminal, clipboard, files or another program's process.

**Decided and built.** One Opus builder in its own worktree, branch `q56-fences` from `b6846806`. 33 commits on
`main`, `98ee6b34..01a65a86`: 27 are the builder's, taken by cherry-pick, the code proved equal to its tip each
time by the session's account. Six are the session's: five of documents alone and one that adds a name to a rule
(no tool may ask the system for an administrator's right). 33 files, 3,355 lines added and 481 removed (under
`crates` 30 files, 2,833 added and 453 removed); no `Cargo` file, nothing in `harness-core` or `targets/`.
- *Seven profiles* (`crates/harness-oracle/src/sandbox.rs`; `docs/SCHEMAS.md`, "The confinements of what the
  harness runs"). The first three below are one text with few differences, made by one function
  (`render_program_fence`). In own tests one rule changed this round, on a program's own output (below).

| Profile | What runs in it | What it does not name is |
|---|---|---|
| run | a built test program of a piece; the whole program on the check's own samples; the program the project map builds to try it; `doctor`'s few lines | refused, since this round |
| scenario | the whole program in a feature's scenario, the features map, a watched run, `inputs check`, the check of a cut | refused, since this round |
| perf | the whole program while its speed is measured, and the launcher's second half that starts it | refused, since this round |
| own tests | a project's own test command, on a copy of the project | refused, since `q55` |
| tool | `cc`, `cargo`, `rustc`, `nm` and the other tools; of what they build only the build scripts of the crates the benchmark's scorer is made of | allowed |
| map | the C compiler while the project map is made | allowed |
| score | the program that scores a benchmark case; a profile of its own now, the old run text | allowed |

- *What must work* is a C program, `crates/harness-oracle/src/sandbox/works.c`: some forty things a C or Rust
  program ordinarily does, each checked by its result (but a line to the system log, of which there is none to
  see). Two tests hold its lines: with no confinement and in run and scenario
  (`what_a_program_ordinarily_does_works_under_every_run_profile`), and in perf
  (`what_a_program_ordinarily_does_works_in_a_measured_run`). An act is allowed only because one of these lines, or
  a test, fails without it.
- *What must not* is asked of macOS from outside, about a held program, in run, scenario and perf and in the three
  that allow by default (`the_system_says_no_to_every_act_a_program_may_not_do`). Its control is exact: with no
  confinement the same questions must be answered "yes", but for a named list of acts macOS keeps from every
  ordinary program.
- *The texts are pinned by tests,* all but the score profile's. The long list of acts refused by name is written
  out by hand in the own-tests profile's test alone; those of run, scenario and perf take it from the constant.
  Another test holds that each of the four profiles that refuse by default rules on every one of the 210 acts
  (`a_turned_profile_rules_on_every_act_of_the_list`).
- *The three that still allow by default* got plain refusals they lacked: signals outside the confinement; control
  of another process; the terminal; the clipboard's service; System V pieces; the camera and the microphone;
  `revoke` and `searchfs`; asking for an administrator's right, on which macOS may show its password dialog;
  changing this computer's accounts; the clone of any folder; and the clone of a file wherever reading it is
  refused by a folder's or a file's name.

**Found on the way, and mended in the same round,** each with a test.
- *A clone of a folder brings what is closed inside it.* macOS asks about the folder named, not about what is in
  it. The session saw it by hand on scratch folders of its own (19:49), then a test held it under the score profile
  (`a_clone_of_the_folder_above_brings_the_closed_one`): without the refusal a confined program clones the folder
  above a closed one and reads the closed file in the copy. Now no folder is cloned from outside a run's own
  folder, in any profile.
- *What `main` allowed until this round,* read from its text at `98ee6b34` and checked by two reviewers. Run,
  scenario and perf closed for reading only the home folder and the target root, not the folder above them, and had
  no rule on clones. So by their text a program under test could ask for a clone of the folder above the home
  folder into its run folder. Tool closed the home folder and opened the project in it again (cargo's two
  credentials files stayed closed), with no rule on clones; no program under test runs there. Map closed `/Users`,
  `/Volumes`, `/private/tmp` and `/private/var/tmp` whole, with no rule on clones, so by its text `/private` could
  be cloned. In short: by their text five confinements let a whole folder that lies above a closed one be cloned.
  The scorer ran in the run profile. Own tests allowed a clone only inside the run. (The session first told the
  person "four"; corrected to them at 22:58, on the tenth reviewer's reading.) Nobody tried a clone on a real
  folder of the person's, and nobody will: what macOS's own checks on each file would have done is not known.
  Nothing shows that any program did it.
- *The harness itself, which is not confined, followed a link a run left.* A run may write its own folder, the
  folder itself included. The look at what a run left (`crates/harness-oracle/src/left.rs`, older than this round)
  went into a link put in the folder's place: the builder's test saw it list and read a closed file before the
  change. Its reports give counts and sizes, never names. The same held for reading back a run's record (the
  boundary check's, the notes of the features map and of a watched run, the scorer's report). Now one question
  (`left::is_real_folder`) is asked before each, and a link is recorded as a link. And a run that shuts its own
  folder no longer passes for one that left nothing.
- *Rust's `std::fs::copy`* asks for a clone first and gives the error back where that is not permitted. In the
  first version of the new confinement a copy of a system file failed that had worked before. So a file, never a
  folder, may be cloned wherever it may be read.
- *A library* may be loaded from what a program may read of the closed folders (its own folder, a given input), as
  before the round. *Its own output by name* (`/dev/stdout`, `/dev/stderr`, `/dev/fd/N`, as `-o /dev/stdout` does)
  may be written, which run, scenario and perf refused on `main` too: writing data and no more.

**Ten reads by ten fresh reviewers.** Each was an Opus reviewer, read only, given the rule and the questions and
not the builder's conclusions.
1. *About 17:52, the first ten commits: no.* No hole in the rules. Untrue sentences on the new page: a forked child
   can outlive a run; what was tried; what can be learned was understated; the list of what the three leave open
   was not whole. And things a real program does that nobody had tried: Rust's copy, a socket pair, a named pipe.
2. *About 18:55, thirteen commits: no.* One hole, let into the new text by the first mend: a whole folder above a
   closed one could be cloned, while the page said a clone gives nothing that reading does not. The page also said
   that a library could be loaded from the run's folder, and the rule refused it.
3. *About 20:03, seventeen: no.* No way out of a run in the four turned profiles. In tool, map and score no line
   refused the clone of a closed file, and the page's reason why macOS refuses it by itself was contradicted by one
   of the tool's own tests. The session tried it by hand: macOS refused the clone when any one of reading the
   file's data, its metadata or its extended attributes was refused (why the own-tests profile differs is not
   known). It ruled that the three refuse it by a rule of their own. Sentences.
4. *About 20:34, twenty: no.* No hole in the rules of the seven profiles. Sentences; and it named the older gap in
   `left.rs`, which the session took into the round, and `-o /dev/stdout`.
5. *About 21:08, twenty-three: no.* No hole in the profiles. The reading back of a run's record went through a
   link, with no race needed; a run could hide what it left by shutting its folder; sentences. From this mend on
   every claim on the page that a test asks, tries or holds something names the test.
6. *About 21:39, twenty-five: a narrow no.* No hole, no weakened test, nothing an ordinary program does that would
   fail unsaid, and in its words nothing in the code to change. Seven sentences, among them the tool's words for a
   shut folder in the usual scenario, and a named pipe that a second process puts in a file's place, on which the
   harness would wait (inferred). The mend changed documents and comments only.
7. *About 21:49, twenty-seven: no,* three things. (a) The rule that lets a program write to its own output by name
   allowed every kind of writing (`file-write*`), where writing data is all that is needed. Such a name stands for
   whatever file is open under the number, and the reviewer feared a change of the mode, times or owner of a file
   outside the run that the program has open for reading. The session tried it by hand at 21:49 on scratch files of
   its own: macOS refused each such change under the wide rule and under a narrow one, and the file was unchanged.
   So it was no hole on macOS 27.0.1, and the rule was narrowed all the same (`file-write-data`) in all four
   confinements, with a line in `works.c` and one in the own-tests test. (b) The example
   `crates/harness-oracle/examples/cut_proof.rs`, older than the round, run by hand only and nowhere in the tool's
   own path, read and then emptied every entry a run left, following links. A program built from downloaded C could
   have left a link to a file outside its run, and the example would have emptied that file. The builder showed it
   on a scratch file of its own: the old code emptied it, the new leaves it whole. Nothing shows that it ever
   happened to a real file; whether the example was ever run on a program that leaves links is not known. Now it
   looks without following, empties plain files only, and reads the program's output through the handles it opened
   itself. (c) A comment that was not true.
8. *About 22:40, thirty-one: no,* for three sentences of the page; no hole, no weakened test, no code to change.
   (a) The refusals that rest on how macOS reads a profile are not two: the reviewer's script over the 210 names
   found `process-exec-update-label` too. A script of the session's own gave four acts refused by their own names
   and by nothing after, in groups the texts allow: `file-read-xattr`, `file-write-setugid`,
   `file-write-finderinfo`, `process-exec-update-label`. (b) A plain file or a pipe that a program puts in the
   place of its run's folder stays in the temporary folder: the harness removes with a call for folders and drops
   the error (the session tried the call alone at 22:42: "Not a directory", still there). (c) Two of the three
   pinned texts take the long list of refused acts from the constant itself. The session mended the page.
9. *About 22:50, thirty-two: a narrow no;* no hole, no weakened test, no code to change. One list was short by one:
   the harness reads a record back after a watched run too (`watched.rs`), by the same reading, which follows no
   link. The session mended the page and added two things readers had asked for twice: that what a person runs by
   hand out of the repository (`cut_proof.rs`, `devtools/project-map/closure.py`) compiles a project's C with a
   plain `cc` in no confinement, and the three allowances that rest on how macOS reads a profile.
10. *About 22:57, thirty-three (`98ee6b34..01a65a86`): yes,* "it can go to the gate as is". It read the clone rule
    shape by shape and found no way round, held the page's lists and tables against the code, and found no test
    weakened. (One test was removed with the switch it covered, a "no toolchain" mode of the tool profile that only
    tests used.) What it called worth knowing is among the debts below.

**Tests.** harness-oracle has ten more than at gate `q55b` (885 against 875), the other crates as many as then:
eleven new, one removed (above), one renamed. New beside those named above: `no_signal_goes_from_one_run_to_another`,
`a_link_in_the_place_of_a_run_s_folder_is_not_followed`, `a_run_that_shuts_its_folder_does_not_hide_what_it_left`,
`a_link_in_the_folder_s_own_place_is_recorded_and_never_followed`, `a_folder_that_was_shut_is_recorded_as_shut`,
`a_report_behind_a_link_is_no_report` and `what_a_run_left_is_emptied_and_no_link_is_followed`.

**Where the session was wrong.**
- One truth in its first brief was not one: a program's own arguments are not refused (macOS told a program its
  own). The page says what the rule says and what macOS answered.
- Its record of gate `q55` said two cockpit tests leave a folder at every run. They do not (fixed 2026-12-18). The
  builder found it; corrected the same day (`98ee6b34`).
- It told the person that the second reviewer's hole "came in with the first mend" and was "read from the rules,
  not tried". Both were too weak: it then tried it, and the older profiles on `main` had it too. Corrected to the
  person within the hour.
- It repeated a reviewer's sentence that the look's reports "name the files". They give counts and sizes. Corrected
  to the person.
- Its 14:04 count of leftovers in the temporary folder ("136 entries", gate `q55`'s entry) looked at a few name
  patterns only. The whole count is at the end of this entry.
- *It started a gate before a reviewer's yes, once, and it cost a gate.* After the sixth read ("nothing in the code
  to change") and a mend of sentences only, it started the gate at 21:43 on `d7d700dd` and had the seventh reviewer
  read at the same time. That is against its own rule that the gate runs only on code a reviewer has cleared, and
  it told the person so. The seventh reviewer then found what needed code. That gate ran to its end as information
  (the first run of the cli crate since the second mend) and carried no push; the gate that did is `q56b`. The rule
  stands as written.
- It told the person at about 20:33 that the cli crate's own-tests tests leave `harness-no-test-…` folders at
  every run, and called that a debt. Neither is so: another test file makes them, and only a run that fails or is
  stopped keeps one (the temporary folder, at the end of this entry). The writer of these records found it;
  corrected to the person on 2026-12-26.
- Its brief for these records said four more things the repository does not bear out, and the writer wrote what
  the code says: which of `/tmp`, `/var/folders` and `/Users/Shared` each older profile left open; that the tools
  and the map's compiler do read the project; that one rule of the own-tests profile changed in this round; and
  that no test pins the score profile's text whole.
- Its rule in one brief, "nothing is cloned but a folder the test itself made", was wider than meant, and the
  builder rightly left a test out until it had asked. Two tests clone the small system folder
  `/private/etc/pam.d` into their own temporary folder where they run with no confinement, as their control:
  accepted (public settings of the system, nothing of the person's).

**What a real program loses in the new confinement.** The session's decisions; the person may overrule them.
`docs/topics/judge.md` says each with the way on.
- In a closed folder a program is told "not permitted" for a name that is not there; in run it was "no such file"
  before. A program that goes on only after "no such file" stops, with the C and with the Rust alike. The whole
  program on the check's own samples and the project map's trial start in the project's top folder, which is
  closed: there every bare name is refused. A scenario, a test program and a speed measurement start in a fresh
  folder of their own, where a missing file is simply missing.
- Other disks (`/Volumes`) and the shared temporary folders (`/tmp`, `/var/tmp`, `/var/folders`) are closed for
  reading in run, scenario and perf since this round.
- Refused as well: the terminal, the clipboard, other programs, shared memory by name, and the special memory
  (`MAP_JIT`) in which some language runtimes write machine code.
- Two things go without an error: a line to the system log is lost, and a copy over a file that is there does not
  bring marks such as "hidden" or "locked", nor access rules.

**The clock,** local time (UTC-8), 2026-12-25, from `date` and the logs. The builder's first ten commits came back
at 17:38. The mends came back at 18:46, about 19:47 (with a small one more by 19:54), about 20:25, about 20:59,
about 21:30, about 21:42 (sentences) and about 21:58; the session's own two mends of the page were done by 22:43
and 22:51. The reads stand above with their times. Gate `q56b` ran from 22:57:37 to 23:46:12, pushed at 23:46; its
three programs were put in place for the trial at 23:46:37. The proof on zstd ran from 23:46:53 to 00:41:37 on
2026-12-26.

**Speed of the turned confinement,** the builder's measure, before the mends. 1,000 scenario runs through the
harness, three rounds each: 61.15, 61.56 and 61.74 ms a run before; 61.57, 61.48 and 61.70 ms after. `sandbox-exec`
alone with a tiny program: 6.52 to 6.74 ms before, 6.95 to 7.03 ms after. An empty program under perf counts about
8.80 million instructions, against 8.74 million before.

**The gate.** `q56b` on `01a65a86`, the commit the tenth reviewer cleared, all eight crates, 22:57:37 to 23:46:12,
clean: format, clippy and build exit 0; none failed; the guide check 1 pass line; the kickoff 149 lines. Passed:
core 633, llm 490, oracle 885, cli 384, tui 1,026, mcp 102, scan 160, detect 13. The earlier gate `q56` (21:43:04
to 22:31:42, on `d7d700dd`) was clean too, with 884 for oracle, and carried no push. Before the gate a staged build
of `01a65a86` read the real zstd run, as one had after each mend: `harness run --list` printed what it printed with
the `q55b` build ("every piece is in Rust and accepted"), and `harness state status` was byte for byte the status
after the last proof. By hand at 22:34, on scratch files, six ways a shell script writes to its own output
(`> /dev/stderr`, `>> /dev/stdout`, `tee /dev/stderr`, `> /dev/fd/3`, `>> /dev/fd/2`, `dd of=/dev/stdout`) gave
byte for byte the same under the wide rule and the narrowed one.

**On the zstd trial,** the real one of 2026-12-22, all 46 pieces in Rust, with the `q56b` build, one harness command
at a time, 23:46:53 to 00:41:37.
- *Each piece checked again.* `harness verify` for each of the 46, one after the other (23:46:54 to 00:17:40):
  each ended with 0 and "GREEN — status set to verified". So the test programs, the builds with the memory
  checkers, the judge's three samples and the 48 scenarios ran inside the new confinements and gave what they gave
  before. `harness verify --behind` then said "every piece in Rust is checked on the program as it stands —
  nothing to do".
- *`harness inputs check`* (00:17:41 to 00:37:54): 29,520 runs, 820 inputs in 36 ways. The Rust program and the C
  program agree on every one; 7,078 ended with an error on both sides. 7,200 of those runs were watched and seen to
  run 809 functions of the C, 133 of which no scenario ran; with the scenarios 914; four pieces by neither
  (`u-datagen`, `u-lorem`, `u-benchfn`, `u-zstd_compress-8`). All these numbers are those of gate `q54`.
- *`harness own-tests run`* (ended 00:41:29): both of zstd's own suites pass with the program as it stands, all 46
  pieces in Rust, with the narrowed rule on a program's own output. `play` (`./playTests.sh`) took 21.6 s, and 21.9
  s with the C; `cli` (`./cli-tests/run.py`) 1 min 04 s, the same with the C. Neither passes with the stand-in.
  "Passes" means that the command ended with 0.
- *`harness export`:* the judge's three samples identical; the Rust program written again, 45 pieces and its start
  (the 232 files of the earlier export removed first).
- *`harness state status`* after it is byte for byte the status after the last proof, but for the date of the
  export.
- The last sixteen scenarios and the suites file are the session's drafts, for the person to decide on, as before.

**What it shows, and what it does not.** On this one project nothing that passed before fails inside the new
confinements: 46 pieces, 48 scenarios, 29,520 runs, both of the project's own suites, the export. It does not show
that the confinements hold against a program that tries to get out. That rests on the tests that ask macOS about
each act, on the pinned texts and on ten reads, on macOS 27.0.1 on one computer. Not run in the proof: `harness
perf` (the gate's tests alone ran the perf profile), a project map of a new project (its trial program runs in the
run profile), the benchmark's scorer. Other projects may meet a refusal nobody has listed; the one the session
expects first is "not permitted" where a program was told "no such file" before.

**Known, and not mended.**
- *A second process of a test program is not ended when the program ends by itself* (run profile;
  `crates/harness-oracle/src/exec.rs`). It can go on using the processor, the memory and the disk, make the run's
  folder again after the harness removed it, and race the harness's look, its reading back and its clean-up,
  between seeing that a folder is one and going into it. The harness makes folders writable before it removes them;
  in that race a folder behind a link could get the permissions the program chose plus the owner's rights. All
  inferred, none tried. **The next round, `q57`, ends every process of a run before the harness looks at, reads
  from or cleans its folder.** Ending the group is not enough (`setsid` is not refused): it needs what the
  own-tests helper does.
- *Two more that go with `q57`.* A plain file or a pipe put in the place of a run's folder stays behind in the
  temporary folder. And the harness opens a file a run left without a time limit: between its look and its opening
  a second process could put a named pipe there, and the harness would wait (run and the scorer; inferred).
- *Tool, map and score still allow by default.* The page lists by name what they leave open; among it, a closed
  file's name is told to who guesses its number (`fsgetpath`; a name, not the contents). Turning them is a later
  round.
- *The door for the harness's own tests:* in run the folders named `ruharness-turns-…` beside the run's own may be
  read (tests use them to make a program wait). It is product code that exists for tests. The first reviewer's
  idea: switch it on by a variable in the harness's own environment.
- *What rests on how macOS 27.0.1 reads a profile* (a rule on one act holds against a later rule on a group). Four
  refusals (the eighth read, above): a line at the end of each text that refuses them once more, as two others have
  already, would make them hold under either reading; not done, since it would change the rules after the code was
  cleared. And three allowances: the one account service, a program's own faults in run, its own resource use.
  Read otherwise they would be refused, not opened, and the tests would show it.
- The own-tests confinement refuses Rust's copy of some system files (`/etc/hosts`): said on its page, not widened.
- A clone keeps a file's "locked" mark, and the harness then cannot remove that run's folder (seen); maybe the same
  for access rules that forbid deleting (inferred). A crash may leave a crash report in the person's Library
  folder, as for any program (nobody looked).
- The benchmark's scorer could not be run here: its new profile is held by the asking test and the clone test, not
  by a run of the real runner; and no test pins its text whole.
- Helpers of tests that walk folders and follow links (the builder's list, read and not tried): in
  `crates/harness-cli/tests`, `cut_files.rs`, `measure_again.rs`, `allow.rs`, `build.rs`, `memory_checker.rs` and
  the `copy_dir` helpers. They read or list, and change nothing. `devtools/php-trial/hashids/plant.php` reads and
  fills again one output file by name, inside its container's paths.
- Sentences of the page the tenth reviewer would tighten; the page went to the gate as it was cleared. The
  paragraph on what a person runs by hand names two tools and reads like the whole list
  (`devtools/scale-probe/probe.py` builds and runs its own made-up C with no confinement;
  `devtools/php-trial/hashids/checks.sh` runs a translated library in a Docker container). An older sentence leaves
  out that in scenario too questions about a process are limited to itself. The paragraph on what is newly closed
  does not name `/Users/Shared`, other accounts' home folders, or a cargo or rustup home outside the home folder
  (the table lists `/Users`). And of the terminal's devices, reading extended attributes and cloning are not refused
  by name in the three program profiles (no practical effect seen).
- Not a debt: `devtools/clean-builder-builds.sh` asks once whether a program runs out of a build folder, by the
  folder's full path (`pgrep -f`). The builder noticed it. It is one question and not a wait, and its only effect
  is to refuse a delete. Left as it is.

**The builder's slips, told to the person;** they are why the rules in the briefs were tightened.
- In the first round it stopped two of its own test runs part-way, listed names in the temporary folder, and
  committed the run profile before one test file had passed again. A scratch question about a second process ended
  its own held program in the perf profile.
- In the mends its trial script removed and made again its own scratch folder. It locked a few scratch files and
  took the marks off again. It wrote "own arguments are refused" unchecked and took it out. It asked macOS about
  paths that are not there and took "no" as proof (macOS says no to any program for such a path; found in the third
  mend, and the questions changed). The wrong reason for the clone was its own. By hand it cloned the small system
  folder before the rule was in, and opened three devices for writing with no confinement (nothing was written). It
  started several waits on one result file at once (all ended by themselves).
- In the fifth mend it cut the sentence on which lists of `works.c` run with the plain build alone, and the page
  then claimed too much (the sixth reviewer found it). In the seventh it added temporary tests to `sandbox.rs` for
  its hand trials and put the committed text back each time. Its first try at putting the old rule back changed
  nothing, so that run proved nothing. The second did: with the wide rule back four tests failed, the three pinned
  texts and the one that holds a rule on every act.

**Left on the person's disk;** the person decides. One thing was deleted in this round, the builder's build
folder (below); nothing else.
- *The temporary folder,* measured by the session at 20:32 by names, dates and sizes only, nothing opened. It holds
  266,280 entries; 265,843 are the tool's own tests' (`harness-…`, `ruharness…`): 263,366 of them empty folders,
  13,363 files in the rest, 588 MiB in all. Nearly all were made on 2026-12-18 or before (57,573 on 2026-12-15
  alone); since 2026-12-19 between 36 and 231 a day, 101 on 2026-12-25. So the fix of 2026-12-18 (a test that passes
  removes its folder) worked; macOS emptied the old folders and left the folders. The largest: eleven
  `harness-no-test-…` entries, 211.5 MiB, eight of them made on 2026-12-25; one `ruharness steer …` (133.7 MiB) and
  one `ruharness-chat-…` (102.1 MiB), both of 2026-12-22. The name `harness-no-test-…` is given by
  `crates/harness-cli/tests/stays_c.rs`, whose tests remove their folder when they pass and keep it when they
  fail (`Scratch`, `crates/harness-oracle/tests/common/mod.rs`). The eight are four folders and their four
  `.programs` folders, made between 12:13 and 13:11 on 2026-12-25 (listed again by name, date and size between
  00:47 and 00:49 on 2026-12-26). Those are the minutes of the two commits of that day that changed that test file (12:14
  and 13:11, the mends for gate `q55b`), and the three gates since (begun 14:01, 21:43 and 22:57) left none. So
  they are what runs that failed, or were stopped, kept while those tests were being written; no run that passes
  leaves one. The person was asked at about 20:33 whether to remove the empty ones with `rmdir` and to see
  a list of the rest. No answer yet; nothing is removed before it.
- *Of this round:* the builder's worktree and branch `q56-fences`, and those of these records; its build folder
  (12.7 GB) is gone: removed at 00:43 on 2026-12-26 through `devtools/clean-builder-builds.sh --delete`, under the
  standing yes, after the script's list showed that one folder and its code was proved equal to `main`; test folders of runs
  made to fail on purpose (`ruharness-oracle-…`, `ruharness-turns-…`) in the temporary folder; the session's scratch
  folders in its own worktree's `target/scratch/`.

**Revisit when** a real project's program needs one of the refused acts; a new macOS comes (the list of 210 acts,
the two facts about how a profile is read, what macOS refuses by itself); `q57` lands (then the races named above
are closed and the page's sentences on them go).

## 2026-12-26 — When a run has ended, nothing of it is alive (gate `q57`)

**Seen.** Gate `q56`'s entry, under "Known, and not mended": a test program's second process can outlive it. The
harness then looks at, reads from and removes the run's folder while that process may still write there. The
harness ended such a run at its time limit by a signal to the program's group, and a process that calls `setsid`
has left that group. Before any change the builder measured it, with a trial program of its own in a confinement
the trial made (run profile, a debug build): such a child outlived its program in 40 runs of 40. The round was the
session's decision under the person's "keep going", not an order of theirs.

**The rule of the round,** in the first brief: when a run has ended, no process of that run is alive before the
harness looks at, reads from, changes or removes anything that run could write. And what the harness then finds in
the place of the run's folder it removes without following it, whatever it is. Three bounds. No verdict, record or
digest changes for a program whose processes end with it. Nothing that passes today fails. And a process is ended
only in one of two cases: it is a member of the program's group, in a session the launcher made for this run, while
the launcher holds that group's ended leader and has not yet let its number go; or the system's own answers say
that it is in this run's confinement. Never by a name, a command's text or a place in a tree of processes; and no
signal ever goes to a number of 1 or less.

**Decided and built.** One Opus builder in its own worktree, branch `q57-run-end` from `0f7adf2f`. 29 commits on
`main`, `0f7adf2f..4285f567`: the first 25 are the builder's (to `8fc6c9a9`), taken by a fast-forward, so they are
the very commits that were reviewed; four are the session's, all in `docs/SCHEMAS.md`. The builder's 25: 45 files,
3,754 lines added and 496 removed (under `crates` 42 files, 3,614 added and 453 removed). Seven new source files:
`harness-core/src/signal_target.rs`, and in `harness-oracle/src/` `clear.rs`, `held.rs`, `held/tests.rs`,
`heldrun.c`, `run_end.c` and `send_signal.c`. No new crate in the tree: `libc`, which `harness-core` used already,
is now named by `harness-oracle` too, for the constants that open a file safely (one line in `Cargo.lock`). The
page is `docs/SCHEMAS.md`, "The confinements of what the harness runs"; for a person, `docs/topics/judge.md`,
"When a test program starts other programs".
- *What it covers.* Every run in the run profile: a piece's test program, the boundary check, the whole program on
  the judge's own samples (also in `export`), the program the project map builds to try it, and `doctor`'s trial
  program. And the score profile, the benchmark's scorer. *Not covered:* the compilers and other tools, the project
  map's compiler, and a run with no confinement at all, which keeps the old way. In a scenario and while speed is
  measured a program cannot make a second process at all. A project's own tests have had an end of their own since
  gate `q55`; it now shares its listing and its questions with the new one (`run_end.c`).
- *A launcher* (`heldrun.c`), a small C helper built on first use into the harness's cache, as the two older
  helpers are. It leads a session made for this one run, and the program leads a group in that session, and no
  session. The system tells it when the program makes a process. It holds the ended program, so that its number
  stays its own, until the run is over. *A run that never made a process:* nothing is searched and nothing else is
  signalled. *A run that made one:* the group is ended first. Then a **witness**, the launcher's own program started
  under this run's rules, must be recognised by the system's answers before anything is found by them. Then every
  process that answers as the run does is ended, until eight lists of the account's processes in a row hold none.
- *The questions.* Two empty folders are made for each run. A process is of the run when macOS says that it may not
  read the home folder, may not read the first of the two, and may read the second, which was made for this run;
  and, asked once more, that it still may not read the home folder. The refusals come first because a program may
  be putting itself into some other sandbox just then: it may read everything before and nothing after, and asked
  the other way round it could answer as the run does. The last question is there because the number of a process
  that ends meanwhile may be given to a new one.
- *Every doubt is an error and never a verdict.* A person can meet two beginnings. "no test program was run, for the
  small helper that runs test programs cannot be made ready: …" means that nothing was started. "running a test
  program: …" is followed by what went wrong; when it says "processes the program started may still be running",
  the run's folder is left as it is, and restarting the computer ends them.
- *Every signal* in the harness's four C helpers goes by one small function that refuses a number of 1 or less
  (`send_signal.c`), and a test looks through the four for any other `kill(`. Every signal the Rust sends through
  `/bin/kill` gets its number from `harness_core::signal_target::kill_args`, which refuses the same (two places that
  only ask whether a process is there, with signal 0, do not go through it). `kill` gives small numbers a meaning
  of their own: -1 is every process the person runs. Until this round the product's `kill_process_group` would have
  passed 0 or 1 on (read in the old code; nothing shows it ever did).
- *Removing what a run left* (`clear.rs`) looks without following a link: a folder goes with what it holds,
  anything else by its name alone, and the right to empty a closed folder is given to no folder behind a link. What
  could not be removed is told in one line at the command's end. *Opening what a run left* neither waits nor
  follows a link, and the opened file is asked whether it is the plain file that was seen.
- *A new requirement:* a piece's check now needs a compiler that belongs to the system, as own tests and `harness
  perf` already did. Where there is none, no test program is run; by the session's ruling there is no falling back
  to the old way.

**A fault on `main` since gate `q55`, found by the builder in this round and mended in it.** The search at the end of
a project's own tests goes through all processes of the person's account and ends those that answer as the run
does. It asked first "may it read inside the run's folder", and then the two refusals. A program of the person's
own that put itself into some sandbox of its own between the first question and the second would have answered as
the run does, and would have been killed. The window is the time between two questions (microseconds), and only
while a run of own tests was ending. Nothing shows that it happened to a program of the person's. It was seen once,
as one of the tool's own tests that reported signal 9 where it expected signal 1. The builder's trial, which only
asks and sends no signal, had children of its own (`/usr/bin/true`) take another confinement as they started: in
the old order 566 of 1,000 answered as the run does, in the new order 0 of 1,000. Mended by `5762b054` (the refusals
first) and `9d2906db` (the first one asked once more, last). From the finding until this gate the session ran no
own-tests command on the trial and no gate on the old code. The person was told at about 02:26. (The session's
notes said "since `q55b`"; the search and its order are in the code gate `q55` pushed, two gates of one day.)

**Three reads of the code by three fresh reviewers, then four of the page.** Each was an Opus reviewer, read only,
given the rule and questions and not the builder's conclusions. The session read each diff first and ruled on each
finding.
1. *About 02:36, `0f7adf2f..632c1827`, ten questions: no.* No way out found on this macOS, and the design held. Four
   places where the code said more than it knew. A run that made a process and ended at once was searched on
   answers nobody had seen work for that run, and outputs that did not end were dropped. The questions were not
   tied to one process. Three sentences were untrue. A wait that failed was read as "exited well". Mended
   (`90bcb596` to `0c4a1587`): the witness, for every run that made a process; outputs that have not ended ten
   seconds after the launcher said that all are gone are the error; the first refusal asked again, last; a failed
   wait is an error before anything is signalled; and a test that a process of a run cannot enter a second sandbox,
   on which all the answers rest. The builder then found the same wait fault in the two older helpers and mended
   both (`2475d0fa`, `38575018`).
2. *About 03:38, `0f7adf2f..4bedf1a9`, twelve questions: no, for one thing.* The program led a session of its own
   whose parent was in another session. In such a group macOS drops the signals that stop a program at a terminal
   (SIGTSTP, SIGTTIN, SIGTTOU), which used to stop it, so a verdict could change. The session's ruling: the launcher
   leads the new session, and the program only a group in it. The builder put the old way back for one run of the
   new tests and saw the fault: the program went on and ended with 0 where it should have stopped. Mended
   (`3775aba2` to `8fc6c9a9`), with six small things of that reviewer's.
3. *About 04:29, `0f7adf2f..8fc6c9a9`, thirteen questions: yes,* "it can go to the gate as is". It looked first for the
   two worst cases, ending a program of the person's and GREEN on a run that was not ended, and found neither. It
   named three sentences of the page that were no longer true, and things to mend that did not stop the gate
   (below, "for round `q57b`").
4. *The page after that.* The session corrected the three sentences (`456b2aab`), and four fresh readers in turn held
   them against the code. *No:* the acts allowed for the harness alone are four, not three, and a table row said
   "only" and left one folder out. Mended (`354d84de`). *No:* every added sentence was true, and six older ones beside
   them were short or made untrue. Mended in that reader's words (`71e95013`). *No:* one clause too wide. Mended
   (`4285f567`). *Yes,* about 04:42: "the changed passages are true as written". No test and no program reads that
   page.

**Tests.** harness-oracle has 34 more than at gate `q56b` (919 against 885), harness-core one more (634 against 633),
the other crates as many as then. Four of the 34 check nothing by themselves: they are the program that another
test starts. Most are in `held/tests.rs`; the page has a table of them. The main one is
`what_a_program_started_is_gone_when_its_run_has_ended`: ten ways of making a second process, in both profiles, each
shown gone by a pipe that every process of the run holds. The score profile's whole text is now held by a test too
(`the_score_profile_is_pinned`).

**Where the session was wrong.**
- It read each diff before each review and found none of the first reviewer's four places, and not the second
  reviewer's group. The reviews are what found them.
- It told the person at about 02:26 of a loss ("a program that asks for a group of its own is told no", built as
  `e875af1c`) and offered it for overruling. The loss came from the very arrangement the second reviewer faulted,
  and went away with the mend. Since `3775aba2` a program is told the same with and without the launcher
  (`setpgid(0, 0)` answers 0; `a_program_leads_a_group_and_no_session_as_it_did` holds it). The person was told at
  about 03:39 that it should go, and later that it had.
- Its three corrected sentences were wrong in turn. It wrote "three" without listing every allowance, against its
  own rule on sentences that count or say "all" or "only".
- It started the gate at 04:31:41 on `456b2aab`, the reviewed code and its own first commit to the page, before a
  reader had read that commit. The three later commits change the same page alone. So what was pushed is the gated
  commit and changes to one page that nothing reads: between `8fc6c9a9` and `4285f567` nothing differs in `crates`,
  the two `Cargo` files at the top or `docs/topics`.
- Its notes, and what it told the person at about 02:26, said the fault in the own-tests search was on `main` "since
  gate `q55b`". It was there since gate `q55`, pushed at 11:59 on 2026-12-25 (the helper at that gate's commit,
  `f29864c4`, asks "inside" first); the writer of these records found it. And its brief for these records called the
  piece of the three timed checks a zstd piece; it is zopfli's. The writer listed thirteen more places where it wrote
  something other than that brief said, each as it found it in the repository.

**What changes for a person.**
- A piece's check needs a compiler that belongs to the system: Xcode or the Command Line Tools, put there by
  Apple's installer. An Xcode a person unpacked themselves does not count as one; the tool then takes the Command
  Line Tools, if they are there.
- When the harness cannot be sure that a run's processes are gone, the check stops with an error, no GREEN and no
  RED, and the run's folder stays (above).
- A test program that starts another and ends without waiting for it: the other is ended at that moment.
  Before, it could go on.
- A test program's parent is now the launcher, and its session one that has no terminal. What it is told is as
  before, held by tests that make each run with the launcher and without: of its group and session, of the terminal
  ("Operation not permitted"), and what the stop signals do.

**Speed,** the builder's measure. What is counted is one run of a tiny program through the harness's runner in the run
profile; each number is the middle one of 100 runs, a debug build, one Mac. With no launcher 8.1 ms; with it and no
second process 9.6 ms; with a second process 94.4 ms; with one that left the group 102.7 ms. One of the hundred runs
with no second process took 143 ms; not looked into. Three whole checks of one piece of zopfli (`u-util`), on the
builder's scratch copy of that small project (the builder cannot reach the zstd trial): 7.27, 7.08 and 7.18 s before
the launcher; 7.23, 6.73 and 6.76 s after; the check's record files byte for byte the same.

**The clock,** local time (UTC-8), all 2026-12-26; the commits' times are git's, the gate's and the proof's come from
their own start and end files, the rest from the session's notes ("about"). The records of `q56` were pushed at 00:50.
The measuring part came back at about 01:09. The builder's first three commits 01:16 to 01:19, the launcher 01:49,
three older tests 02:19, two on the refused group 02:26. The mend after the first no 02:40 to 02:49, the two older
helpers 03:27 and 03:28, the mend after the second no 03:43 and 03:44. The session's four commits to the page 04:30,
04:33, 04:36 and 04:39. The reads stand above. Gate `q57` ran from 04:31:41 to 05:16:14; pushed at 05:16; its three
programs were put in place for the trial at 05:16:35. The proof on zstd ran from 05:16:42 to 06:06:35.

**The gate.** `q57` on `456b2aab`, all eight crates, 04:31:41 to 05:16:14, clean: format, clippy and build exit 0; none
failed; the guide check 1 pass line; the kickoff 149 lines; no test had to be run again alone. Passed: core 634, llm
490, oracle 919, cli 384, tui 1,026, mcp 102, scan 160, detect 13. Pushed as `4285f567`, which differs from the gated
commit in `docs/SCHEMAS.md` alone. The builder's own runs before it, at `8fc6c9a9` (not the gate): harness-oracle
whole, 919 passed, 2 ignored; nine of harness-cli's test files, 120 passed; the cockpit's `signals` tests, 8;
harness-mcp whole, 102; none failed.

**Before the gate, on the real trial,** reading only, at 04:31 with a staged build of `456b2aab`: `harness run --list`
printed what it printed with the `q56b` build ("every piece is in Rust and accepted"), and `harness state status` was
byte for byte the status after the last proof, with nothing on the error output of either.

**On the zstd trial,** the real one of 2026-12-22, all 46 pieces in Rust, with the `q57` gate's build, one harness
command at a time, 05:16:42 to 06:06:35.
- *Each piece checked again.* `harness verify` for each of the 46, one after the other (05:16:43 to 05:42:47): each
  ended with 0 and "GREEN — status set to verified". The log of the 46 checks (2,794 lines) is line for line that of
  the `q56` proof, but for the clock times and each check's "took" line. So each piece's test program now ran under
  the launcher and gave what it gave before. `harness verify --behind` then said "every piece in Rust is checked on
  the program as it stands — nothing to do".
- *`harness inputs check`* (05:42:48 to 06:03:05): 29,520 runs, 820 inputs in 36 ways. The Rust program and the C
  program agree on every one; 7,078 ended with an error on both sides. 7,200 of those runs were watched and seen to
  run 809 functions of the C, 133 of which no scenario ran; with the scenarios 914; four pieces by neither
  (`u-datagen`, `u-lorem`, `u-benchfn`, `u-zstd_compress-8`). All these numbers are those of gates `q54` and `q56`. These
  runs are in the scenario profile, which the launcher does not cover.
- *`harness own-tests run`* (ended 06:06:27), the first since the order of its questions was mended: both of zstd's own
  suites pass with the program as it stands. `play` (`./playTests.sh`) took 21.9 s, and 21.6 s with the C; `cli`
  (`./cli-tests/run.py`) 57.2 s, and 58.7 s with the C. Neither passes with the stand-in (13.0 s and 25.6 s). "Passes"
  means that the command ended with 0.
- *`harness export`:* the judge's three samples identical; the Rust program written again, 45 pieces and its start (the
  232 files of the earlier export removed first). Its log is the `q56` proof's byte for byte.
- *`harness state status`* before and after is byte for byte the status after the `q56` proof.
- The last sixteen scenarios and the suites file are the session's drafts, for the person to decide on, as before.

**What it shows, and what it does not.** On this one project nothing that passed before fails with the launcher
between the harness and each test program, and the project's own tests end as they did with the mended search: 46
pieces, 48 scenarios, 29,520 runs, both of the project's own suites, the export. It does not show that the new end
of a run holds against a program that tries to leave processes behind. zstd's test programs, as far as the session
knows, make no second process (the tool keeps no record of it), so there the launcher took the short way: nothing
searched, nothing signalled. That a second process is ended rests on the tests in `held/tests.rs` and on three
reads, on macOS 27.0.1 on one computer.

**Known, and not mended.**
- *For round `q57b`,* from the third reviewer:
  - At a stop signal the harness waits 25 seconds for live runs (`wait_for_live_runs`, `own_tests/run.rs`), but the
    launcher's own bounds add up to 37 seconds. Past 25 seconds the harness removes the two empty folders while the
    launcher may still be searching. Then no process answers as one of the run, and one that left the group could
    live on. No verdict comes of it: the harness is ending. It takes a very slow computer. Read and inferred, not
    seen.
  - Removing starts `/bin/chmod` once for every folder that its owner may not read (`clear.rs`), with no bound. A
    program that leaves very many such folders holds the harness up for minutes. Nothing wrong is removed.
  - No test writes out the run or the score text with the two lines on the empty folders.
  - Of a folder kept on purpose, because processes may still run, the command's last line says that it "could not
    be removed" and "you can remove it yourself". It should say to restart first.
  - The page does not say what happens when the harness and the launcher are both ended by SIGKILL: then nobody
    ends the run.
  - Three tests give their program eight seconds to start and do its first thing. A very busy computer could fail
    them, never pass them wrongly.
- *Two older places signal a group whose leader may already be gone* (`run_with_timeout_to` in `exec.rs`, after a run
  that ended by itself; `perf/launcher.rs`, when the speed helper ended without its record, where a comment says the
  number "is still reserved"). To hit another program the number would have to be given to a new group's leader
  within a moment. Found by the third reviewer, older than the round, and not in `q57b`: mending it needs the leader
  held until its group is ended, which the Rust side cannot do by itself (the launcher does it for a test program).
- *The own-tests helper and the speed helper* still start their program as the leader of a session whose parent is in
  another one. So a stop signal should be dropped there, as the second reviewer found for the launcher. Read, not
  tried; older than the round.
- *The compilers are not covered:* what they leave running can still outlive them. Ending it the same way was reckoned
  at about 1.2 to 1.4 seconds a check of a piece, 14 to 16 in 100 (the page gives the upper number). That is from
  the builder's measure of one list of the account's processes with the questions (5.2 ms, 414 processes) and its
  count on one check of a zopfli piece (22 tool programs, 10 runs in the run profile, 24 in the scenario profile, 8.3
  to 9.1 s). The person was told, and has not said whether they want it.
- *A chain of processes that each start the next and end faster than they are found* could be missed in theory; it
  stays confined. And a number could be given to a new process between the last answer and the signal. The page
  names both.
- The benchmark's real scorer was never run in the round: only a test program in its profile.
- After a SIGKILL of the harness the run's processes end, but its folder and that of the two empty folders stay in
  the temporary folder.
- On Linux `clear.rs` gives a closed folder's rights by its name, which follows a link, and that file's tests are not
  kept to macOS. The tool is macOS only by the person's word of 2026-12-24.
- Two older wordings of the page that readers noticed and nobody changed. By the text the extended attributes of
  the terminal's devices are not refused (inferred, not tried). And "beside its own in the temporary folder" is not
  exact for `doctor`, whose run folder lies in a folder of its own.
- The debts of gate `q56` stand, but for four that this round closed: the second process that outlives a test program;
  the plain file or pipe left in the place of a run's folder; the wait on a named pipe in a file's place; and the
  score profile's text, which no test held whole.

**A near-miss, told to the person.** At about 01:00, in the measuring part, a trial program of the builder's called
`kill(-1, SIGKILL)`, which means "end every process I may signal". It came after a `fork` that had failed, whose
answer, -1, the program had not checked. It ran inside the scenario confinement, which lets a program signal only
itself, so it ended itself. The builder, its shell and the session, all of the same account, went on: that is the
evidence that nothing else was hit (no list of the account's processes from before exists to prove it). Outside a
confinement it would have ended every program of the person's account. The person was told at about 01:09. Since then
every brief says: every signal in C goes by one function that refuses a number of 1 or less; the answer of every
`fork`, `vfork` and `posix_spawn` is checked before it is used; and a trial that sends a signal is first written into
the builder's notes with the numbers it may reach, and runs only inside a confinement the trial made, unless its one
target is a child whose number was checked the line before. The round's first commit (`ad59e21c`) is that guard in the
product.

**The builder's other slips, told to the person.**
- It ran `/bin/kill -KILL -- -99999999` 40 times, to time that program, before it stood in the notes. The number is
  above any process number, and each answer was "No such process". Questions with signal 0 were not written down
  first either.
- It ran one `gen-driver` by hand without the scratch adoption file (refused, wrote nothing), listed the harness's
  cache folder in the home folder once, which a builder may not read, and once listed more of the temporary folder
  than asked (names only).
- It ran the cockpit's `signals` tests before the program was built, and they kept six folders.
- Its commits four to six fail three tests that the seventh mends, the fourth alone has the old order of the
  questions, and one commit in the middle of a mend warns of an unused function. `main` holds them as they are.
- Its first line of rules for the witness did not work: three test runs left processes, which ended by their own
  60-second alarm.
- The agent's own permission check refused one trial that would have made a link to `/Users`. It was not run, and the
  design changed to the two empty folders.

**Left on the person's disk;** nothing was deleted in the round, and the person decides. Names and counts only; nothing
was opened.
- The builder's worktree with its build folder (about 10 GB) and its scratch folder (about 1.7 GB). The build folder is
  still there: the same builder goes on in it with round `q57b`, and it goes through
  `devtools/clean-builder-builds.sh` after that.
- In their temporary folder, from the builder's failing or stopped test runs: 20 folders `ruharness-oracle-held-…`,
  one `ruharness-oracle-perf-unkept-…`, six `harness-tui-e…` and two `harness-tui-signals-…`.
- New builds of the helpers in the harness's cache; the branches `q57-run-end` and `q57-records`, and their worktrees.
- The question of 2026-12-25 on the temporary folder (263,366 empty test folders, and 2,477 other entries of 588 MiB)
  is not answered yet; nothing is removed before it.

**Revisit when** a real project's test program is stopped by a signal or reads its terminal and a verdict differs; a new
macOS comes (the way rests on `sandbox_check`'s answers and on a process not being able to enter a second sandbox; a
test holds each); the person wants the compilers covered; a computer without the system's compiler has to check a
piece.

## 2026-12-26 — A run that may be alive keeps what it is known by, and a stop waits for it (gate `q57b`)

**Seen.** Six things gate `q57`'s entry lists: a stop waited 25 seconds where the launcher may take 37, then removed
the two empty folders by which a run's processes are known; one `/bin/chmod` was started for every closed folder; no
test held a run's whole text; a folder kept on purpose "could not be removed", said the last line; the page was silent
on harness and launcher both ended by SIGKILL; three tests leaned on eight seconds. The session's decision.

**The rule of the round:** while a run is live, or is not known to have ended, the harness removes neither its folder
nor that of its two empty folders; a stop waits at least as long as a helper that is not stuck may take; the programs
removal starts do not grow one for one with the closed folders. No verdict, record or digest changes, nothing that
passes fails, and no line that sends a signal or picks its target changes.

**Decided and built.** The same Opus builder, branch `q57b`: sixteen commits, `4285f567..ad75eb7f`, on `main` as
`af722a9f..257b7cdc`. 15 files, 1,127 lines added, 266 removed; no new crate, no `unsafe`.
- *One place for live runs* (`live_runs.rs`, new), of test programs and own tests: the count, the folders nothing may
  remove, the bounds. A helper has 45 seconds to end a run, the harness 15 more to take over: a stop waits 60 at most,
  not 25. A test reads the helpers' own bounds out of their C (37 and 40 seconds) and fails when they outgrow it.
- *A project's own tests:* nothing kept their run's two folders when it was not known to have ended (found by the
  builder). Now they stay; at a stop their helper gets 45 seconds (it had 15); the run is live while the harness waits
  for its output, 10 seconds (it was 30, no reason given). By reasoning, not measured: only a computer that stalls for
  ten seconds now gets an error, never a wrong pass.
- *Removal* (`clear.rs`): the closed folders of a level that cannot be opened share a start of `/bin/chmod`, up to 128
  KiB of names. The builder's measure, 2,000 such folders, three times each: before 1.78 to 1.81 s, after 0.24 to
  0.25.
- *What a person reads:* "a folder was left as it is, for processes of a program that ran there may still be running.
  Restarting the computer ends them; then you can remove it yourself: …"; and once, after two seconds of a stop,
  "harness: stopping: what was running is being ended, with everything it started. This may take a minute."
- *Tests:* 14 new, one for a run's whole text. The three now wait for the program's word, not eight seconds.

**A finding by asking, no rule changed.** macOS answers (`sandbox_check`, never tried) that a program under test may
read the extended attributes of `/dev/tty` and `/dev/console` in run, scenario and perf; other terminal devices were
not asked about. The session sees no harm in it: a judgement, not a test.

**The reads,** by fresh Opus agents, read only; no gate before both had said yes. First reviewer
(`4285f567..cd65edc9`): yes, "it can go to the gate as is"; the main thing it named: own tests stopped counting as
live before their output ended, so a stop just then removed their folders. That and four smaller things are the last
six commits. Second reviewer, on those: yes, with two sentences of `docs/SCHEMAS.md` to mend. The session mended them
while the gate ran, and five readers in turn held its words against the code: no to `434d7053`, `50f92b65`,
`709c92e7`, `20f3cfd6`, yes to `e85bdb23`. The first of them found the heaviest thing under "Known".

**Where the session was wrong.** Its brief lacked four things it asked for after reading the diff. Its own sentences
on the page were refused four times; the first said "Nothing behind such a link is removed" with no list of the paths
beside it, against the kickoff's rule. It wanted `--` between `chmod`'s right and the names, where macOS takes it for
a name (a test now holds it before the right). Its line at a stop promised "a minute at most"; the removal after the
wait has no bound. It ran the older `q57` program on the real trial (below) against the kickoff's "Never an older
one", and thought of that afterwards; nothing came of it. It told the person at about 07:42 that a compile step's
leftover could be "a build script, for example", and corrected that overstatement at about 07:59.

**What changes for a person.** A slow stop can take a minute, not 25 seconds, and says so; mostly it is a moment, as
before. The own-tests error "their output did not end" comes after 10 seconds, not 30. Also new: the two lines above.

**The gate.** `q57b` on `257b7cdc`, the code both reviewers cleared, all eight crates, 07:33:51 to 08:18:22, clean, no
test run again alone: core 634, llm 490, oracle 932, cli 385, tui 1,026, mcp 102, scan 160, detect 13 passed. Pushed
at 08:18:49 as `5bf3ed55`, with five commits to `docs/SCHEMAS.md` and one to `README.md` on top.

**On the zstd trial,** the gate's build, 08:19:11 to 09:12:29: all 46 pieces GREEN; 29,520 runs (820 inputs in 36
ways) the same in Rust and C, 7,078 with an error on both sides; both of its own suites end with 0 with the Rust
(`play` 21.4 s, with the C 21.7; `cli` 65 s, 62), not with the stand-in; `export` and the status as after the `q57`
proof. The 46 checks took 29 min 21 s, there 26 min 4 s, nearly all of it in the step "features" (27.0 s a piece
against 22.9; `q56`: 28.1). On one piece, a fresh `q57` build and the new one, four times each in turn, took 26.4 to
26.9 s and 26.6 to 27.1 for that step (`q57` at 05:16: 23.0 s). So on that piece the two are equally fast, and the
difference was the computer's state; it measures nothing more. *Not shown:* the round's own work: no run was slow to
end, no stop was sent, no folder kept or shut. That rests on the tests and two reads, on one computer (macOS 27.0.1).

**Known, and not mended.**
- *The harness removes by a folder's full path, and only the path's last name is guarded against a link.* The
  heaviest, older than `q57`; read, not tried; nothing shows it happened. A process still alive (a compiler's, or of a
  run with no confinement) could put a link in the place of a folder above: what has the same name behind it would be
  removed, a folder with all it holds, or get its owner's rights. Two removals fit: `bd` in a piece's build folder,
  and the folders of an own-tests run. It takes a program written to do it. By reading, foreign code runs beside the
  compilers in the build of the benchmark's scorer (`bench.rs`), from crates the person fetched; a piece can bring no
  build script and no dependency (`unit_crate.rs`). The session wrote "in one place" here first, and the builder, at
  the start of round `q58` the same morning, found a second: that check does not refuse a piece whose manifest calls
  it a procedural macro, and the build of the whole program names every piece as a dependency
  (`harness-core/src/program.rs`), so the compiler would load such a piece and run its code. Tried by the builder
  with crates of its own, plain cargo and no harness; through the harness, read only. The harness writes a piece's
  manifest itself, so it takes one changed by hand or a plan from elsewhere. Ruling: round `q58` ends all that the
  scorer's build started and refuses such a manifest. The group of every other tool run, forgotten today when the
  tool ends by itself, could be ended cheaply: a later round, not `q58`. Every compiler in full (1.2 to 1.4 s a
  check, reckoned) stays the person's question. Handles alone would not do, for the harness also writes by path.
- Two comments in `clear.rs` promise too much while a process is alive (left: `main` is the reviewed code). After a
  stop of own tests the old last line says `killed 0 live process group(s)`; it never counted them. Their error on the
  output does not say that processes may still run; the line on the folders does.
- No test holds that the second search and the wait for the output share one ten seconds, that own tests waiting for
  output are in a stop's count, the new last line through a whole command, or a stop longer than two seconds.
- After a stop the run's thread sleeps five seconds past the longest wait, as before: a longer removal could be cut
  off. Own tests start their helper without the lock test programs have; if it is killed from outside just before its
  command is confined, the run counts as ended (inferred, older).
- The two devices above, and gate `q57`'s: the two older group signals, the two helpers' session, the compilers.

**The builder's slips.** It expected "no" for the two devices: one failed test, two folders left. Its second commit
has a line clippy refuses, mended in the fourth. It wrote "nothing else" on the page unchecked, gave `chmod` names
without looking at `--`, kept own tests' folders only half-way (the first reviewer's find), and said the cockpit shows
the line on a folder only after a failure; it does after exit 0 too.

**Left on the person's disk;** nothing was deleted: the builder's worktree (build folder 10.6 GB, scratch 524 KB; it
goes on there); in the temporary folder two `ruharness-oracle-run-asks-…` and 11 older `ruharness-oracle-own-tests-…`;
`ruharness-bin-q57` (61 MB), `ruharness-bin-next`; the session's `target/scratch/q57-compare` (921 MB); helper builds;
branches, worktrees. The question on the temporary folder is open.

**Revisit when** a person cannot explain a long stop or a kept folder, or the round on the confinements opens.

## 2026-12-26 — What the build of a benchmark's scorer starts is ended with it, and no piece is a procedural macro (gate `q58`)

**Seen.** The first item under "Known" in gate `q57b`'s entry. Foreign code runs beside the compilers in the build of
the benchmark's scorer (`bench.rs`): build scripts and procedural macros of crates the person fetched. What that build
started was not ended with it (by reading). And the builder of this round found a second place before it wrote a line:
the check of a piece's crate did not refuse a manifest that calls the piece a procedural macro, and the build of the
whole program names every piece as a dependency, so the compiler would have loaded such a piece and run its code. The
builder tried that with crates of its own, plain cargo and no harness; through the harness it was only read. Nothing
shows that either was ever used: the harness writes a piece's manifest itself. The round was the session's decision
under the person's "keep going", not an order of theirs.

**The rule of the round:** what the build of a benchmark's scorer starts is ended with it, and what that build leaves
on disk cannot lead the harness, or a later start, outside the folders the build was given; a piece's manifest cannot
make the compiler load the piece as code. For every other start in the tool or the map confinement the page says, from
a list, whose code runs there. No verdict, record or digest changes, nothing that passes fails, and no product `.c`
file changes, so no line that sends a signal does.

**Decided and built.** An Opus builder in a worktree of its own, branch `q58` from `93b9f432`: eleven commits,
`93b9f432..27ac41fb`, on `main` as they are. 11 files, 1,589 lines added, 256 removed; of these under `crates` 9
files, 1,408 added, 211 removed. 13 test markers more, none removed; no new file, no new crate, no `unsafe`.
- *A piece that calls itself a procedural macro is refused before cargo sees it* (`manifest_problem`,
  `proc_macro_key`, `unit_crate.rs`): `proc-macro` and `proc_macro` under `[lib]`, and the word `proc-macro` in the
  list of crate kinds, also beside others in one entry with commas between them. The check was already made on every
  piece before each cargo that takes one in. For the whole program
  `a_piece_made_a_procedural_macro_is_never_given_to_cargo` (`tests/program_main.rs`) holds it.
- *What a scorer's build leaves in the place of its folders is not followed* (`bench.rs`): its cargo home is made anew
  for each build, and a link there goes by its name alone. A target folder that is a link, or no folder, is an error
  before anything is started, which says to remove it. A built runner that a link leads out of its folder is not
  started, and the error says which folder to remove.
- *The build is a run* (`bench.rs`, `held.rs`, `exec.rs`, `sandbox.rs`): both builds of the scorer (the second is for
  the memory checker) go through the launcher that ends every process of a run. Their confinement is new, the eighth:
  the tools' rules with five things other. It may write one temporary folder of the build's own in the place of the
  shared ones; may start no program that runs as another user or group by its mark; may not mount or unmount; may give
  no second name to a file outside the folders it may write; and may not list the home folder itself. When it cannot
  be said that all has ended, it is an error, what was built is not used by that command, and the error says to
  restart the computer before the command is run again.
- *A temporary folder that a run may write is an error, before anything is removed* (`marks_lie_outside`,
  `lies_outside`, `held.rs`; asked in `Scorer::prepare`, in `build_scorer`, and for every fenced run in
  `Fence::around`). The marks by which a run's processes are known, and a build's own temporary folder, are made in
  the person's temporary folder: inside a folder the build may write, the build could take a mark away; inside one the
  harness empties, the harness would take the person's folder away. The words: "the benchmark's scorer was not built:
  the temporary folder … lies in …, which the run may write or the harness empties for it. Set TMPDIR to a folder
  outside …, then run this again".
- *The page* (`docs/SCHEMAS.md`, "Whose code runs where a tool is started") has a table of the places that start a
  tool: the tools, the confinement, what could bring other code there and what keeps it out.

**The reads,** by fresh Opus agents, read only; no gate before a yes. The first reviewer read the first four commits
and said no, for five small things, none a redesign: the build could reach its own marks where the person's temporary
folder lies inside a folder it may write; the error on a runner behind a link gave no way out; a paragraph of the page
did not hold for the table's last rows, and `nm` was missing from one row; "what was built is not used" was true of
that command only; "what it may write" read as the whole list. The session added four: second names for files refused
outside the build's three folders, if the real build still passed (it did); a list of crate kinds with a comma in one
entry; older comments; two gaps in the tests. Seven commits mended these. The second reviewer said yes, and named four
sentences of the pages that said too much or too little.

**The pages after the gate.** The session changed those four in a commit of its own, words only (`35cee43d`). The
helpers' compiler lies in folders that belong to the system and that an administrator's account may also write (the
page had said that only the system may); the table's row for the whole program names every command that builds it; the
test that asks the system about second names is named where it is; the judge's page gives the third beginning of an
error of the scorer's build. A narrow fresh reader held each against the code and said yes. Its closer words are
`44604d9d`, which it confirmed, among them that the check of the compiler goes by owner and mode and does not look at
access lists. Under `crates` and in the `Cargo` files both commits are the gated code.

**Where the session was wrong.** The facts file it had a read-only agent write before the round was wrong in three
places: "no procedural macros can come in"; a second map runner and two starts with no confinement were missed; "every
existing test of the scorer's build passes unchanged", where there was no such test. The builder found all three
before it built on them.

**What changes for a person.** Only with the benchmark, a manifest changed by hand or from elsewhere, or a temporary
folder in an unusual place: the errors above. The scorer's build cannot write the shared temporary folders any more.

**The gate, and what was not clean in it.** `q58` on `27ac41fb`, the code the second reviewer cleared, all eight
crates, 11:07:53 to 11:53:08: format, clippy and build exit 0; seven crates clean: core 634, llm 490, cli 385, tui
1,026, mcp 102, scan 160, detect 13 passed. **One line was not clean:** `harness-oracle: exit 101; not-ok results 1;
FAILED lines 1; passed 944`. The test that failed is
`perf::launcher::tests::stale_launchers_go_but_never_one_in_use`, with "removed once free" (`perf/launcher.rs:3501`):
a folder it expects to be removed once its lock is let go was still there. The round does not change that file. The
session ran the test alone five times on the same commit, and each passed; then the oracle crate alone through the
gate script (tag `q58o`), same commit, 11:54:18 to 12:08:10: clean, 945 passed (932 at gate `q57b`: the 13 new ones).
So every test has passed on `27ac41fb`, but not in one run. The gate `q58` was not clean in one line, and the round
was pushed on the strength of the second run of that crate and the seven clean lines of the first: at 12:11:27 as
`35cee43d`, and `44604d9d` at 12:12:36.

**On the zstd trial,** the gate's build, 12:27:13 to 13:24:43, one command at a time, each exit 0: all 46 pieces GREEN;
`verify --behind` had nothing to do; 29,520 runs (820 inputs in 36 ways) the same in Rust and C, 7,078 with an error on
both sides, and the lines on the 7,200 watched runs as before; both of its own suites (`play`, `cli`) pass with the
program as it stands; `export` ends as after gate `q57b`; the status before and after is byte for byte the one after
that proof. The 46 checks took 1,772.3 s, of which the step "features" 1,259.2 (there 1,753.4 and 1,243.4): the same
within what one morning's runs differ by, and no more is claimed. *What it shows:* nothing changed there for a piece, a
verdict or a report. *Not shown:* anything of the scorer, which zstd does not use.

**On the real scorer,** by the harness itself in a fresh copy of `targets/tractor` with the crates the person fetched
(`harness bench score --adopt`, one case each). From nothing built, with `update_md5_lib`: exit 0 after 182.19 s; again
with everything built, 1.86 s. That case prints "unscorable — C 0/0 Rust 0/0", as before the round, so it times the
build and scores nothing. Two more printed what they printed before the round: `crc16_lib` "strict-pass — C 3/3 Rust
3/3"; `decorrelate_lib` two vectors "unmarked-ub (bounds-safety-trap) — excused", and "unscorable — C 0/0 Rust 0/0".
The builder's own times for the build: 190.3 s before the round, 184.7 after it, 201.8 after the mend with another
builder at work; one run each, so the differences say nothing. *What it shows:* the real build passes inside its
confinement, and these three cases come out as before. *Not shown:* that the confinement holds against code that means
harm. That rests on the round's tests and the two reviews, on one computer.

**Known, and not mended.**
- *The gate's failed test is an open fault of the test,* older than the round, and is not called a timing matter: gate
  `q52`'s entry ruled so, for its message is not about time. It failed in gate `q34` and in a builder's run in round
  `q52`; `docs/reviews/2026-10-07-perf-fix2-check.md` has it with the same words, and the old kickoff in
  `docs/history/` names 2026-10-30 and 2026-12-08. The session's reading, an inference from the source and not tried
  (that review of October has the same as "the likely cause"): the test lets go of a lock on a file, and `remove_stale`
  asks for it without waiting; if another test's thread is starting a program at that instant, the new program holds a
  copy of the open file for a moment, and the folder stays. In the product an old helper's folder would then stay until
  the next time, no more. The mend is of the test (ask again for a short while), in the next round that touches
  `harness-oracle`, which is not `q59`.
- What the tools' rules leave open (the person's settings through the system, services, named semaphores) is open to
  the fetched code in the scorer's build too. For the round on the confinements.
- A runner's link that leads nowhere gives the system's bare error with the path, not the words that say which folder
  to remove; nothing is started (read by the reviewer). If `.bench` itself is a link, the error on the runner would
  blame a link inside the target folder (inferred; in the confinement such a build should fail first).
- A temporary folder reached through a link inside a folder of `.bench` is not refused. The harness looks up the real
  place anew each time, so at most the link is lost when that folder is emptied (inferred by the reviewer).
- With the line that refuses second names taken out, macOS refused the builder's one try by itself. The line is held by
  the question to the system and the pinned text; whether there is a case where it matters is not known. Of the build's
  three folders both tests of second names cover only the temporary one; the rule names all three.
- No test holds that the memory checker's runner goes through the same check as the first.
- The page's row for the speed builds says "every piece's crate: `check_unit_crate`", and the row for `harness export`'s
  trial build "each piece's crate is checked"; neither was held against the code for the last piece's own crate, as the
  row above them now was.
- Comments that are out of date, left because no `.c` file was to change and the code was cleared as it stood: the head
  of `heldrun.c` names two uses of the helper; the one above `PLAIN_REFUSALS` (`sandbox.rs`) names three profiles where
  there are four; the one above `built_helper` (`perf/launcher.rs`) says the helpers' compiler is one "only the system
  may change". Some comment lines and one line of an error's text are longer than the rest.
- The person's own `~/.cargo/config.toml` is read by cargo in every start of it, as before; the page says so.
- Not in the round, open since gate `q57b`'s entry: every other tool run's group ended cheaply, the two older group
  signals, the two helpers' session, a removal by handles, and a launcher before every compiler (the person's question).

**The builder's slips.** One trial (the launcher and the line on the home folder taken out) was not written into its
notes first, and left confined test processes of its own running until their 60-second alarm; it sent no signal by
hand. `--adopt` on its scratch copies of the suite made the harness delete one build folder inside each copy. It
removed one empty scratch folder of its own with `rmdir`, and ran plain `cargo` by hand for crates it wrote. In the
mend one more trial ran before it was noted.

**Left on the person's disk;** nothing was deleted in the round, and the person decides: the builder's worktree
(its build folder 19.0 GB, of which 7.8 GB are its scratch with three copies of the suite and what they built; the
build folder goes through `devtools/clean-builder-builds.sh` under the standing yes, the rest is asked) and branch
`q58`; the session's copy of the suite for the proof, `target/scratch/q58-proof/132049` (2.5 GB); the records writer's
worktree and branch `q58-records`; `ruharness-bin-next` (the same build as `ruharness-bin`); in the temporary folder
ten folders that tests of the round kept or left: `ruharness-oracle-perf-stale-25800-167` (the gate's failed test),
three `ruharness-oracle-held-touches-…`, two `ruharness-oracle-bench-stand-in-…`, `ruharness-oracle-held-home-…`,
`ruharness-oracle-bench-in-the-way-…`, `ruharness-oracle-bench-fence-…` and `ruharness-marks-2b798dc04ef78b02`. The
question on the temporary folder is open.

**Revisit when** the round on the confinements opens, or a round next touches `harness-oracle` (the test, the comments).

## 2026-12-26 — The status says what the two checks of the whole program last found, and no more (gate `q59`)

**Seen.** Two checks look at the whole program: `harness inputs check` (its report is `inputs-check.json`) and
`harness own-tests run` (`own-tests/report.json`). `harness state status`, the overview a person looks at, said
nothing of either. Both reports travel with a copied project, and neither was on the list of what "came with" a
project adopted from elsewhere, so each read as made on this computer. And `harness run`, at its end, passed over the
check on real inputs for a report that said all agrees with the same Rust, wherever that report was made. The round
began as the kickoff's item to show the last result of the project's own tests in the status, the README and the
cockpit. A read-only agent gathered facts for it before a line was written, and found that neither report was on the
adoption list and that the status had no line on real inputs either; so the round took the status and both reports
first. It was the session's decision under the person's "keep going", not an order of theirs.

**The rule of the round,** as it stands at the end: `state status` says, from the tool's own records alone, what the
check on real inputs and each suite of the project's own tests last found, on which day, how much of that program was
Rust, and what the status can see to be different now; it says or implies nothing the record does not hold; and no
report, missing, damaged or newer, makes the command fail or changes its exit status. `harness run` passes over the
check on real inputs only for a report made on this computer. `own-tests run` keeps no earlier result that is not
known to have been made on this computer, nor, in a run of every suite, one whose suite is gone from `suites.toml`,
and says so with what the result was.

**Decided and built.** One Opus builder in a worktree of its own, branch `q59` from `93b9f432`. On `main` the round is
twenty commits, `4a573636..c3e6040b`, taken one by one onto `main`, which had moved by round `q58`; no conflict. 19
files, 4,577 lines added, 130 removed; 2,645 of the added lines are the two test files of the status lines. Nothing
under `harness-tui`, `harness-mcp` or `harness-oracle`, nor in the `Cargo` files; no `unsafe`, no new crate.
- *"Made here?" has three answers* (`report_made` and `Made`, `adopt.rs`): made here; came with this project, said
  only when the adoption's list has the report with the digest the file still has; not known to have been made on this
  computer, which is anything else that cannot be told. A report, unlike a verdict, says when it ran, so in an adopted
  project one that is not on the list goes by its time; in a project made here every report counts as made here. The
  list now takes in the two reports, and a mark on the adoption entry (`reports_listed`) says that they were looked
  for. A list an older harness made has no word on them, so none of them is said to have come along. `inputs check`
  and `own-tests run` note, when they write, that their report was made here; `state status` asks and writes nothing
  down (the test `the_status_leaves_the_adoption_file_alone`).
- *The lines* (`status/whole_checks.rs`, 369 lines): one on real inputs; one for each suite of `suites.toml`, in its
  order; then one for each result of a suite no longer in the file. Each is there only when its report is. The two
  forms, as the page has them, and what is said of a suite's result, as the code's own table has it:

```
real inputs: <result> (<day> UTC[; <how much was Rust>])[, <pieces>]; <what is different>[: <command>]
own tests: <suite>: <what is said of it>[: <command>]
```

| The result of a suite | What is said |
|---|---|
| made elsewhere | that, and nothing it found |
| as it was: the pieces' Rust and the suite are the same now | the outcome, now |
| a finding, and something is different now | the outcome, then; what is different |
| any other, and something is different now | no outcome; its day; what is different |
| any other of a suite that is gone, nothing else different | no outcome; its day |
| the file cannot be read, the pieces' Rust the same now | the outcome, then |

  Real inputs follow the same rule: an old result that is no finding says no outcome. Some of the page's examples,
  which a test holds to the lines the code prints:

```
real inputs: 5,784 runs: 5,784 files, 3 of them the judge's own samples, in 1 form, all agree (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since
real inputs: its last result (2026-12-20 UTC) is from before the Rust of 2 pieces changed: harness inputs check
real inputs: a report came with this project: harness inputs check
own tests: cli: passes without the Rust of u-b (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since
own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 9 pieces in Rust); since then the plan's order changed: harness own-tests run --suite cli
own tests: cli: gone from suites.toml; its last result is of 2026-12-20 UTC: harness own-tests run
```

  What the status cannot see, and does not say, is listed on the page (`docs/SCHEMAS.md`, "What the status says of the
  two checks of the whole program"): a change to the C alone, to the tests or to the inputs, among others. "The same
  since" is said of the pieces' Rust and of nothing else.
- *`harness run`:* a report that agrees and is up to date, but came with the project or is not known to have been made
  here, does not stand for the check; the line says that it is made again, and why. A report in which no run could be
  compared is still passed over when it was made here, and the program is still written, but the lines say "on many
  real inputs, no run could be compared" where they said "every check agrees".
- *`own-tests run`* takes such results out of the report with the first result it writes; a run without `--suite` also
  takes out the result of a suite that is gone from the file. It says so of each with what the result was, but for the
  suite whose new result was just told: "own-tests: cli: its earlier result (it did not pass with the Rust, 2026-12-20
  UTC) came with this project, so it is not kept". The logs stay.
- *The guard* (`status/whole_checks/tests/claims.rs`, 1,500 lines): two tables of every phrase these lines may use,
  each with what has to be so for it, its tense too, and a check that each line is full: the day, how many pieces were
  in Rust, the accepted ones that were not, what is different, the outcome where it is told, the command. 38,880 lines
  on own tests and 184,800 on real inputs are held to it: every way one result can end, every way the pieces and the
  suite's text can have become others, every place it can be from, and a report that does not count the pieces. The
  files beside the inputs are held in seven mixtures, not in every one; the numbers, the names and the forms of the
  command are examples; a time that is no time, and several suites together, are held by tests by hand alone. Every
  line the page quotes is held to those the code prints. The builder put faults into the code one at a time to see the
  guard catch them: 8 in the second mend (it caught 7, and the eighth after a check was added), 11 in the third, 13 in
  the fourth, all caught. That is from its reports; the session did not repeat it.

**Six readings before the gate, five of them a no.** This is the part a later session should learn from. Each reader
was a fresh Opus agent, read only, given the rule and questions and not the builder's conclusions. The ranges are on
the builder's branch.
- *The first* (`93b9f432..d0ff714c`) found the core sound and four faults in the words. "Not made on this computer"
  was said as a fact of a copy made on the same computer. "An older Rust" was said when only the plan's order had
  changed, and of a mixed group. A suite gone from `suites.toml` led the status for good, with no way out. The page's
  "at most 100 columns" was not so.
- *The second* (`d0ff714c..c336cd30`): "did not pass with older Rust" where a piece had only come into Rust or left
  it; a line on real inputs of more than 100 columns that neither the page nor the tests knew; two rows of the page's
  table untrue to the code; "without that of some pieces" of a mixed group. The session then asked for the guard as
  well as the mends.
- *The third* (`c336cd30..739c1eb5`) found the guard real, and every word true but one in over thirty lines it worked
  out by hand, and still said no. A new short form, added by the mend, fitted before the fuller ones were tried, so
  that with `--tool` an old difference was printed with no day and no cause ("… differed when last run"). "The program
  did not link, without the Rust of u-b" could be the opposite of what happened. "Ran" was said of a suite whose
  command never started. A test of truth cannot see that a fuller line was passed over.
- **Then the session changed the design** (13:53). All three noes had faults that came of the code that fitted several
  results and a command into 100 columns, a limit the session itself had set in its first brief. The limit went, and
  with it the fitting, the grouping of suites and "N not shown": one full line for real inputs, one line for each
  suite, and a guard that asks of each line that it is full as well as true. `whole_checks.rs` went from 798 lines to
  355 (369 on `main`, after the two mends below).
- *The fourth* (`739c1eb5..269ca8ca`): "The simplification works. On own tests I found no line that says something
  untrue", and four smaller things. A file that could not be used when the check ran and can be now was said to have
  "changed or gone". A line named only the accepted pieces whose C was used, so with 1 of 10 pieces accepted it read
  as if the program were all Rust. The result of a gone suite that was no finding had no command. One remark stayed in
  the present tense in an out-of-date line. The session added one rule for both checks: an old result that is no
  finding says no outcome.
- *The fifth* (`269ca8ca..760d9a7d`) found every line true and full but for one word: "since then only the plan's
  order changed". The order is worked out of the C, and a change of the C the status does not see, so "only" claimed
  what it cannot know.
- *The sixth,* a narrow one, read the mend of that word, one commit (`760d9a7d..a1deb21d`), and said yes.

**Where the session was wrong.** The limit of 100 columns was its own, in the first brief, and it took three reviews
to see that the limit, and not the wording, was the fault. Its brief for the simpler lines said that a line names "the
pieces whose C was in the program", which the code never did: it names the accepted pieces whose C was used. It
expected a conflict in `docs/SCHEMAS.md` when the commits were taken onto `main`, and there was none. And it expected
the two commands to write the adoption file on the zstd trial, which they do not do for a project made here (below).

**What changes for a person.** `harness state status` has new lines whenever one of the two reports is there; a
project with several suites gets a line for each. After a project is copied to another computer and adopted, the two
checks are not taken as made there: the status says so, `harness run` makes the check on real inputs again, and
`own-tests run` does not keep the results that came along. A suite taken out of `suites.toml` loses its last result at
the next run of every suite (the line, the command's help and the page say so). `harness run` no longer says "every
check agrees" where no run on real inputs could be compared. The exported README's text is byte for byte what it was
(two reviewers went through the cases one by one).

**The gate** was clean in one run: `q59` on `c3e6040b`, the code the last reader cleared, all eight crates, 15:09:49
to 15:54:40, every line read by the session. Format, clippy and build exit 0; every crate exit 0 with no failed test:
core 664, llm 490, oracle 945, cli 389, tui 1,026, mcp 102, scan 160, detect 13 passed. Against gate `q58` core went
from 634 to 664 and cli from 385 to 389; the others are the same. The test that failed once in gate `q58`,
`stale_launchers_go_but_never_one_in_use`, passed this time. Nothing was changed for it, and it stays an open fault:
one pass shows nothing about a fault that comes once in a while. Pushed at 15:54:54. Three times before the gate the
session read the real trial with a build of the round that was not landed yet, reading only (`state status` and `run
--list`), the last time with the build of `c3e6040b`; `run --list` was each time byte for byte what the build of gate
`q58` printed.

**On the zstd trial,** the gate's build, 15:55:17 to 16:19:14, one command at a time, each exit 0. The round changes
nothing of the judge, so the 46 pieces were NOT checked again one by one; the last time was with the build of gate
`q58`.
- `state status`: what the build of gate `q58` printed, and three new lines. `verify --behind` had nothing to do.
- `inputs check` (15:55:19 to 16:15:32): 29,520 runs (820 inputs in 36 ways) the same in Rust and C, 7,078 with an
  error on both sides; every line but the progress lines as with the build of gate `q58`, those on the 7,200 watched
  runs among them.
- `own-tests run` (16:15:33 to 16:18:57): `play` passes (21.6 s with the program as it stands, 21.9 s all in C; with
  the stand-in it ended with 1 after 13.0 s), and `cli` passes (58.4 s; 1 min 00 s; 1 after 26.0 s).
- `export` (16:19:05): 45 pieces and the program's start, its last three lines as before.
- `harness run` (16:19:13), the whole-plan command on the finished trial, asked no model. It said "run: every piece is
  in Rust, and the check on many real inputs agrees already", then "run: every check agrees — now the program is
  written", and wrote the program again.
- The three lines of the status at the end, held against the two reports by reading them:

```
status: real inputs: 29,520 runs: 820 files, 3 of them the judge's own samples, in 36 forms, all agree; run with -l (standard input from a pipe), every input gave the same output: the program does not seem to read its input that way (2026-12-26 UTC; 46 of 46 pieces in Rust); the pieces' Rust is the same since
status: own tests: play: passes (2026-12-27 UTC; 46 of 46 pieces in Rust); the pieces' Rust is the same since
status: own tests: cli: passes (2026-12-27 UTC; 46 of 46 pieces in Rust); the pieces' Rust is the same since
```

  The day is UTC's: the two suites ran from 16:15 on 2026-12-26 by this computer's clock, which was 00:15 on
  2026-12-27 in UTC. The lines say "UTC", and a person may still stumble on it.
- The adoption file did not change (the same checksum at five points of the proof). The trial's entry says that the
  project was made here, and of such a project every report counts as made here, with nothing to note.

*What it shows:* the lines say what the two reports hold, on a real program where all is as it was; and `harness run`
passes over the check for a report made here that agrees. *Not shown on the trial, by tests only:* a report that came
with a project, and its being taken off the list when the command writes it anew; an old result; a gone suite; a
finding. That `harness run` makes the check again for a report from elsewhere is held by a test of that decision and
its line (`a_report_that_came_with_the_project_does_not_stand_for_the_check`, `harness-cli/src/run.rs`); no test runs
the whole command there.

**Known, and not mended.**
- The exported README and the cockpit do not ask "made here?" yet, and neither says what the project's own tests
  found: rounds `q60` (README) and `q61` (cockpit). With them: the README gives a tick and "all agree" to a report
  with no run at all (`readme_real_inputs`, `harness-core/src/export.rs`; whether the command can write such a report
  is not established). Its section on reach, and the cockpit's Inputs view, say "changed" of a file to stand beside
  the inputs that could not be used and can be now. And both say that the pieces' Rust changed where only the plan's
  order did.
- `harness run` writes the program where no run on real inputs could be compared, and says so; the cockpit's run of
  the plan, in the same case, does not write it. Which is right is the person's to say. Neither looks at what the
  project's own tests found.
- A status reads the files beside the inputs twice, once for the report's state and once for what became of each.
- A report on real inputs written between 2026-12-19 and 2026-12-25 may not hold that a piece stayed C, so "N of N
  pieces in Rust" can stand there with no word of it (the page says so).
- Three small things the last reader left, none of which makes a line untrue: a sentence of the page on a ready
  result; a sentence of the topic page (`docs/topics/own-tests.md`) on a result while `suites.toml` cannot be read;
  one refusal that the guard's own test lacks.
- The older words "on another computer", said of a written program that came with a project
  (`harness-core/src/status.rs`, `harness-cli/src/export.rs`), make the kind of claim that the first reader refused
  here. They were not looked at in this round.

**The builder's slips.** Commits made in the same command as a failing test run: four in the first round, one in the
second mend, mended by the next commit. It ran the `harness` program from the session's worktree once, which builders
are told not to; its shell stood in the session's worktree once and changed nothing. Expected texts worked out by hand
were wrong three times, the code right each time. A search that failed on a shell pattern was not repeated, so one
change broke a test file until the next run. The message of the fourth mend's commit said that each file beside the
inputs is read once in a status, and it is twice: the session corrected the message when it took the commit
(`8827683e` on `main`). It deleted nothing by hand, attached to nothing and sent no signal.

**Left on the person's disk.** One thing was deleted in the round, under the standing yes: the build folder of the
builder (`agent-a32cb7df3b18845e2`), 5.4 GB, through `devtools/clean-builder-builds.sh`, after the push and the proof.
Left, and the person decides: that worktree itself and branch `q59`; the records writer's worktree and branch
`q59-records`; `ruharness-bin-next` (the session's staged build of the same commit); in the temporary folder 22
folders that failed or stopped test runs of the builder left, their names beginning `harness-cli-run-came-`,
`ruharness-adopt-reports-`, `ruharness-status-whole-` and `harness-cli-adopt-status-reads-`; and, from round `q58`,
six empty folders that the script could not remove in that builder's worktree. The question on the temporary folder is
open.

**Revisit when** the exported README (`q60`) or the cockpit (`q61`) is given the words of these lines; or when a line
of the status on either check is changed: the guard's two tables are changed with it, never after.

## 2026-12-26 — The exported README says of the two checks what the status says, and `harness run` what it looked at (gate `q60`)

**Seen.** Round `q59` gave `harness state status` a line on the check on many real inputs and one for each suite of
the project's own tests, held by a guard to what the tool's records hold. The README that `harness export` writes,
which a stranger reads, was left behind. It had no word on the project's own tests. Its row on real inputs gave a tick
and "all agree" to a report that came with a project from another computer, to one with no run at all, and to one
whose record leaves open that an accepted piece's C was in the compared program. It said "not run since the last
change" of any older report, and told in its section what that report had held ("It held N runs; in the M that could
be compared the two programs gave the same result"), which the status does not tell of an old result that is no
finding. And `harness run` said "every check agrees" before it wrote the program, whatever the project's own tests had
found: seen on the zstd trial in the proof of `q59`, where nothing had been found.

**The rule of the round,** as it stands at the end: the exported README says of each check of the whole program (the
one on many real inputs, and each suite of the project's own tests) what `state status` would say of it at the moment
of the export. Its words come from the same function, and it never tells an outcome the status would not tell. It
gives a tick only to a result that was made on this computer; whose pieces' Rust is the same now, and with it the
suite's text in `suites.toml` or the files beside the inputs; that found nothing; that compared or ran something; and
whose record does not say or leave open that an accepted piece's C was in the program. A finding of the project's own
tests is counted where the README's last word and the last line of `harness export` count what the checks found, in
words of its own. `harness run`, before it writes the program, says what it looked at and no more. What the commands
do does not change: words only.

**Decided and built.** One Opus builder in a worktree of its own, branch `q60` from `c3e6040b`, in two phases: edits
and a gentle `cargo check` while the proof of `q59` ran on the trial, tests only after it. On `main` the round is nine
commits, `81ec9531..d1de56ce`, taken one by one onto `main`, which had moved by the records of `q59`; no conflict. 19
files, 1,939 lines added, 524 removed. Nothing under `harness-tui`, `harness-mcp` or `harness-llm`, nor in the `Cargo`
files; no `unsafe`, no new crate.
- *One vocabulary* (`status/whole_checks.rs`). What the status says of a check is now worked out in parts (`Said`: the
  suite, what is said, the program that was compared, the accepted pieces whose C was or may have been in it, the
  command or path, and what the result is worth, `Worth`). The status's line and the README's words are both made of
  them. The status's lines did not change: the expected lines of its tests are untouched.
- *The table* (`export.rs`). One row for the check on real inputs, and one for each line the status has on own tests,
  without the command or path a line ends with; one row without a tick where there is no report. On real inputs that
  count today the row is the result alone, with a piece marked as C; the day and how much was Rust stand in the
  section below. The line above the table says whose day it is ("As the tool's records stood on … UTC, when this file
  was written."), and the first row that the program's start is not in its count, for a row on own tests counts it.
  Some rows, as the test `the_rows_on_own_tests_are_the_statuss_lines` has them:

```
| ✓ | The project's own tests, suite `play` | passes (2026-12-12 UTC; 3 of 3 pieces in Rust); the pieces' Rust is the same since |
|   | The project's own tests, suite `part` | passes without the Rust of u-caller (2026-12-12 UTC; 2 of 3 pieces in Rust); the pieces' Rust is the same since |
|   | The project's own tests, suite `old` | its last result (2026-12-12 UTC) is from before 1 piece came into Rust |
|   | The project's own tests, suite `came` | its result came with this project |
```

- *The section on how far the checks reach* (`reach.rs`). Of a report on real inputs from elsewhere it says that
  "Nothing of it is counted here", and which folder and which computer "this project" and "this computer" are; of an
  older one, that its result "does not count for the program as it stands"; of one with no run, that. A new paragraph
  on the project's own tests names each suite with the status's words, and says what a pass means and does not: the
  tool ran only the commands in that file, does not read what the tests print, and the file need not name every test
  the project has. Where the README says that only the judge's three samples were run, it now names other records
  in whose runs the program may have run too: a check on real inputs that is not counted, the speed measure, the
  project's own tests.
- *What the checks found.* A suite that passed with the C and did not pass with the Rust, in a result made here, is
  counted (`Found::OwnTests`), with a sentence of its own in the README's last word, which adds that a test that does
  not end the same way every time can bring it about too, and with its own part in the last line of `harness export`. A
  difference in a report on real inputs from elsewhere is no longer counted. A program that did not link is not
  counted among the differences, as before.
- *`harness run`.* The line before the program is written was "run: every check agrees — now the program is written"
  and is now "run: the check on many real inputs agrees — now the program is written". After "agrees" comes ", without
  the Rust of …" or ", perhaps without the Rust of …" where the report marks an accepted piece as C, and "; 1 suite of
  the project's own tests passed with the C and did not pass with the Rust" where their report holds such a finding
  made here. The line that passes over the check ("…agrees already") names a marked piece too. `run` still writes the
  program in each of these cases.
- *The guard* (`status/whole_checks/tests/claims.rs`) has a rule for the tick on each check, held over the same cases
  as the lines, 38,880 on own tests and 184,800 on real inputs; 8 and 400 of them get a tick. Each row's text is held
  to the line's. The section's paragraphs, the README's last word, the last line of `export` and the words of `run`
  the guard does not hold: tests written by hand do (`reach.rs` and `export.rs` of `harness-core`, `run.rs` of
  `harness-cli`, and the tests of `harness-oracle`).
- *In `harness-oracle`:* the test `perf::launcher::tests::stale_launchers_go_but_never_one_in_use`, which has failed
  now and then since October and was called an open fault at gate `q58`, now asks again for up to 2 seconds, because
  a child that another test is just starting may hold a copy of the lock. Its half "never one in use" is as strict as
  before. The mend is in the test, not in the product. Comments were made true in `heldrun.c`, `run_end.c`,
  `own_tests/run.rs`, `perf/launcher.rs` and `sandbox.rs`. The two C texts are part of what names the cache folder of
  the two helpers made from them, so each of these is built once more.

**The readings.** Four fresh Opus agents, read only: two on the round before the gate, two on the session's own commit on
the pages. There was no "no" on the builder's code in this round, and one on a sentence of the session's own.
- *The first,* given the rule and questions and not the builder's conclusions, read the whole round (to `b2c9a4ab` on
  the builder's branch) and said yes: no state in which the README gives an unearned tick or tells an outcome the
  status would not tell, and the status's lines the same arm by arm. It walked seventeen states by hand. It left six
  things that did not stop the gate, and the session had five mended before it all the same, since each was a sentence
  untrue or loose in some state: "only the judge's three samples were run" with no hedge beside a report from elsewhere
  (new by this round); two totals of pieces in one table with no word why; the last line of `harness export` without
  the marked piece; two sentences of the topic page too wide; three inexact wordings.
- *The second* read that mend alone (`b2c9a4ab..c287d5d6`) and said yes.
- *The third* read the commit on the pages and said no; *the fourth* read its new wording and said yes (below, (4)).

**Where the session was wrong.** (1) A ruling of its own on the builder's texts kept "every check agrees" for the case
where nothing is found. The builder named the hole in its report: `run` looks there neither at the speed measure's
differences nor at a check that saw the Rust vary. The session's own rule is that a sentence with "every" is written
only beside every record that could contradict it; the words went in a mend. (2) It had seen, before the builder's
tests, that "only the judge's three samples were run" needs a hedge beside an older report or one from elsewhere, and
left it out of the brief for the second phase; the first reader found it. (3) Its brief for the records of `q59` was
loose in nine places, which that writer corrected from the repository. (4) Its own commit on the pages (`c3f53cda`)
brought the repository's `README.md` up to date. The row on `state status` first said that the status tells what a
check found, its day and how much was Rust of every report but an old one that found nothing; of a report from
elsewhere it tells none of these. The third reader refused it. The row now says "as a rule", of which results the
status says less, and where the page is.

**What changes for a person.** Every exported README has the new line above the table, "the program's start not
counted" in the first row, and at least one row on the project's own tests, also where there is no report of them ("no
report of them is here"); where the report on real inputs counts, its paragraph gives the day and how many pieces were
in Rust. A report on real inputs that came from elsewhere, made no run, or leaves open that an accepted piece's C was
in the program has no tick any more. `harness run` no longer says "every check agrees". The last line of `harness
export` tells of a suite that did not pass with the Rust.

**The gate** was clean in one run: `q60` on `d1de56ce`, the code the two readers cleared, all eight crates, 18:59:50
to 19:44:14, every line read by the session. Format, clippy and build exit 0; every crate exit 0 with no failed test:
core 670, llm 490, oracle 945, cli 389, tui 1,026, mcp 102, scan 160, detect 13 passed. Against gate `q59` core went
from 664 to 670; the others are the same. The mended launcher test passed, as it had unmended in gate `q59`. Pushed at
19:44:27. `c3f53cda` was pushed at 19:48:28 with no gate: it changes `README.md` and one word of `docs/SCHEMAS.md`, no
code, and the one test that reads that page reads another section of it. Before the gate the session read the real
trial with a build of `d1de56ce` that was not landed yet, reading only: `state status` and `run --list` were byte for
byte what the build of gate `q59` printed.

**On the zstd trial,** the gate's build, 19:44:31 to 20:08:28, one command at a time, each exit 0. The round changes
words and nothing of the judge, so the 46 pieces were NOT checked again one by one; the last time was with the build of
gate `q58`.
- `state status`: byte for byte what the build of gate `q59` printed last. `verify --behind` had nothing to do.
- `export` (19:44:40): 45 pieces and the program's start, its last lines as before. The session compared the README
  line by line with the one the build of gate `q59` had written. It differs in these places and no other: the line
  above the table; the first row; two new rows, one a suite, each with a tick; the day and "46 of 46 pieces in Rust" in
  the paragraph on real inputs; the new paragraph on own tests; and, of the four pieces that no scenario and no watched
  run reached, that what any run of the project's own tests ran is not known either. One of the new rows:

```
| ✓ | The project's own tests, suite `play` | passes (2026-12-27 UTC; 46 of 46 pieces in Rust); the pieces' Rust is the same since |
```

- `inputs check` (19:44:40 to 20:04:52): 29,520 runs (820 inputs in 36 ways) the same in Rust and C, 7,078 with an
  error on both sides; every line but the progress lines as with the build of gate `q59`.
- `own-tests run` (20:04:53 to 20:08:19): `play` passes (21.9 s with the program as it stands, 21.0 s all in C; with
  the stand-in it ended with 1 after 13.1 s), and `cli` passes (1 min 00 s; 1 min 00 s; 1 after 26.6 s).
- `harness run` (20:08:27), the whole-plan command on the finished trial, asked no model. It said "run: every piece is
  in Rust, and the check on many real inputs agrees already", then "run: the check on many real inputs agrees — now the
  program is written", and wrote the program again. That README differs from the one of 19:44 only in the day of the
  check on real inputs, in two places: the check had run again, after midnight in UTC. The status at the end was as at
  the start but for that day.
- The adoption file did not change (the same checksum at four points).

*What it shows:* on a real program where both checks are as they were and found nothing, the README carries the status's
words with a tick for each, and `run` says what it looked at. *Not shown on the trial, by tests only:* a row without a
tick; a finding of own tests and its sentences; a report from elsewhere; a piece marked as C; an older report; the
words of `run` with a finding. And, as the README itself now says of any such file, the file of suites need not name
every test: on this trial it is the session's draft, two commands (zstd's main test script in its default form, and its
64 command-line tests), and the person has not said yet whether it stays.

**Known, and not mended.**
- `harness run` still passes over the check on real inputs for an up-to-date report made here that marks an accepted
  piece's C in the compared program: a report from before 2026-12-24 that is still up to date, or a plan in which no
  piece holds `main`. It says so now. To make the check again there changes what the command does: a later round.
- Between the end of the check and the line before the program is written a piece's Rust could change, and the line
  would still say "agrees". The old line had the same gap.
- Whether `harness run` and the cockpit's run of the plan should stop before the program is written when the check on
  real inputs compared nothing, or the project's own tests have a finding, is the person's to decide (told 2026-12-26).
- The cockpit says nothing of what the project's own tests found, and does not ask where a report on real inputs was
  made: round `q61`.
- A report on real inputs that does not hold the plan's count of pieces can still get a tick; the page says so.
- "This project" and "this computer" are explained in the README's section, not beside the table.
- In the hedge beside "only the judge's three samples were run", a record on real inputs that cannot be read is not
  named, and in one mixture the sentence names the real inputs twice, both times truly. The last line of `harness
  export` with the definite ", without the Rust of …" has no test of its own.
- Two wordings the last reader left in `README.md`: "Once there is a report" could be read as one report for both
  checks, and "finding" means a hazard detector's elsewhere on that page.
- The mended launcher test could hide a product that needs a second call to remove a freed folder. The reviewer named
  it and did not think it likely.
- The older words "on another computer" (`harness-core/src/status.rs`, `harness-cli/src/export.rs`) speak of the
  export's own record and were left as they are, after the builder read them.

**The builder's slips.** Its first check that the second commit builds on its own reused the first commit's build and
proved nothing; it noticed and repeated it. It ran programs by hand while the memory-checker tests of `harness-cli`
were going; nothing failed. In the last mend it first read a log left from an earlier run, and noticed before using it;
and it moved one sentence of `docs/SCHEMAS.md` after its long run had started, saying that no test reads that page,
though `the_page_quotes_lines_that_are_printed` does (the gate ran it on the round's final text). Its tests ran on each
mend's final state, not at each commit. It deleted nothing, attached to nothing and sent no signal.

**Left on the person's disk.** One thing of this round was deleted, under the standing yes: the build folder of the
builder (`agent-a0e1e3d41e0bdd28f`), 8.3 GB, through `devtools/clean-builder-builds.sh`, after the push, the gate and the
proof; the script left nothing behind. Left, and the person decides: that worktree itself and branch `q60`; the
worktree and branch of the writer of the `q59` records (`agent-a89500875722d567d`, `q59-records`) and of this round's
(`agent-ac33f2be834b4e20e`, `q60-records`); `ruharness-bin-next` (the session's staged build); in the trial's log
folder three copies of the README, made to compare. What the builder's test runs left in the temporary folder was not
counted this round. The question on the temporary folder is open.

**Revisit when** the cockpit (`q61`) is given these words; when the person answers whether `run` should stop; or when a
line of the status on either check is changed: the guard's tables and the README's rows change with it, never after.
