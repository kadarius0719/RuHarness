# What every document is for

**Current** means it says what the program is today and is kept so. **History** means it was
written before the thing was built and is kept for the reasoning; its first lines say when it was
built and where the truth lives now. A new document gets a row here, or it is not finished.

| Document | Kind | What it is for |
|---|---|---|
| **People using RuHarness** | | |
| [../README.md](../README.md) | current | The front door: where to go, then the command reference for developers |
| [../LICENSE-MIT](../LICENSE-MIT), [../LICENSE-APACHE](../LICENSE-APACHE) | current | The two licences RuHarness is offered under: whoever uses it chooses either |
| [STATUS.md](STATUS.md) | current | What has been run and what never was: every real program tried, how far it got, what proves it, and what the numbers do not say (zstd, 150 C files, since 2026-12-19) |
| [FIRST-HOUR.md](FIRST-HOUR.md) | current | From nothing to one piece of liblzg in Rust, proven by the judge, then broken on purpose |
| [topics/](topics/) | current | Short pages, one per part: [cockpit](topics/cockpit.md) (one page; the rest in [cockpit-reference](topics/cockpit-reference.md)), [drivers](topics/drivers.md), [features](topics/features.md), [judge](topics/judge.md), [map](topics/map.md), [models](topics/models.md) (with [without Claude Code](topics/models.md#without-claude-code)), [own tests](topics/own-tests.md), [speed](topics/speed.md) |
| [TUTORIAL.md](TUTORIAL.md) | current | The ideas, in order, with a friendly reference appendix |
| [TESTING-GUIDE.md](TESTING-GUIDE.md) | current | Every feature tried by hand on liblzg, step by step (13 parts) |
| [SCALE-RUN-LZ4.md](SCALE-RUN-LZ4.md) | current | The person's testing script for the first larger project: what to do, what to see, what it means, where to stop |
| [lz4-features.toml](lz4-features.toml) | current | The lz4 run's features file: 28 scenarios of the real `lz4` program (15 that print, 13 that write files, list a file or force sparse output), proven on a copy (DECISIONS 2026-11-25 and 2026-11-29); saved into the project with `harness features save` |
| **Developers** | | |
| [SCHEMAS.md](SCHEMAS.md) | current | The contract: every ledger file, every command, every refusal the code cites |
| [FEATURES-DESIGN.md](FEATURES-DESIGN.md) | current | Features and scenarios; governs with SCHEMAS |
| [FEATURES-PROBE-REDESIGN.md](FEATURES-PROBE-REDESIGN.md) | current | The compiler-guided probe; replaces FEATURES-DESIGN §5.3–§5.4 |
| [PERF-DESIGN.md](PERF-DESIGN.md) | current | Speed (`harness perf`); governs with SCHEMAS; its Linux text is a plan |
| [SPEED-BUDGET-DESIGN.md](SPEED-BUDGET-DESIGN.md) | current | What the harness does when the Rust is slower than the C: a budget, accept, make it faster (built 2026-11-30 to 2026-12-02, its "As built" sections); keeping the earlier figure in the row and "back to C" are not built |
| [PHP-TRIAL-VERDICT.md](PHP-TRIAL-VERDICT.md) | current | The PHP trial's verdict (2026-12-03): what moving one PHP library to Rust proved, what reading a larger one showed, where it pays, what a PHP product would be, and why not now; nothing of it is in the harness |
| [RUN-THE-PLAN-DESIGN.md](RUN-THE-PLAN-DESIGN.md) | design, being built | "Run the plan" (2026-12-08): every pending piece in one go from one dialog; what a run may do, how one piece goes through the chat today, the mechanism, the build order |
| [PROJECT-MAP-DESIGN.md](PROJECT-MAP-DESIGN.md) | current | The project map; §8 holds what is open, the fuller C–Rust boundary among it |
| [BEYOND-LEAVES-DESIGN.md](BEYOND-LEAVES-DESIGN.md) | current | A piece that calls other pieces moves: the callees linked as the program stands; from the 2026-10-21 spike |
| [HEADER-FUNCTIONS-DESIGN.md](HEADER-FUNCTIONS-DESIGN.md) | current | Helpers written `static` in headers: seen by the scan, never a piece, translated as part of each piece that uses them (the lz4 run, 2026-10-30) |
| [RUN-LOG-DESIGN.md](RUN-LOG-DESIGN.md) | current | The cockpit's run log: a file that keeps the evening (`migration/build/cockpit.log`), the Log view on `L`, the chat's heartbeat, Details' plain pause (designed, reviewed and built 2026-11-07) |
| [MCP-DESIGN.md](MCP-DESIGN.md) | current | harness-mcp's full tool contract |
| [CHAT-PANE-DESIGN.md](CHAT-PANE-DESIGN.md) | current | The cockpit's chat: its command line, its acts, the requester label |
| [COCKPIT-WRAPPER-DESIGN.md](COCKPIT-WRAPPER-DESIGN.md) | current | The cockpit's screen, menu and armed dialogs |
| [../devtools/README.md](../devtools/README.md) | current | Scripts for testing RuHarness itself: the cockpit driver, the map spike, the guide's gates |
| [../devtools/screens/README.md](../devtools/screens/README.md) | current | The picture maker: the README's pictures in [img/](img/), drawn from the cockpit's real screen, and the one command that makes them again |
| **Sessions** (in reading order) | | |
| [../CLAUDE.md](../CLAUDE.md) | current | What a session reads first, and the rules never skipped |
| [AGENT-BRIEFING.md](AGENT-BRIEFING.md) | current | The mission, the architecture, the engineering standards |
| [NEXT-SESSION.md](NEXT-SESSION.md) | current | Where things stand, the work in order, what waits on the person, the open items: one page, at most 150 lines |
| [../DECISIONS.md](../DECISIONS.md) | current | The engineering log, newest last: what was decided and why |
| [IDEAS.md](IDEAS.md) | current | Ideas and known gaps sorted out of the old kickoff (2026-12-16): not a plan, not read at the start; a session picks from it only when the kickoff says so |
| **History** | | |
| [TUI-DESIGN.md](TUI-DESIGN.md) | history | The first cockpit; §2 and §4 still describe its engine |
| [M4-DESIGN.md](M4-DESIGN.md) | history | The TRACTOR benchmark and driver generation; reference: SCHEMAS "M4 additions" |
| [ORACLE-HARDENING.md](ORACLE-HARDENING.md) | history | The sanitized C pass and the boundary check; reference: SCHEMAS |
| [CLI-HARDENING.md](CLI-HARDENING.md) | history | The writer lock, `promote`, cancellation, `--json`; reference: SCHEMAS |
| [REPLAY-DESIGN.md](REPLAY-DESIGN.md) | history | Evidence-first replay; read its §R and §C first |
| [PROJECT-MAP-INVESTIGATION.md](PROJECT-MAP-INVESTIGATION.md) | history | The spike behind the map, with its measurements |
| [reviews/](reviews/) | history | Review and check records, one file each, dated; never edited |
| [history/](history/) | history | The kickoff as it stood from 2026-10-21 to 2026-12-16 (2,634 lines), kept whole; not read at the start of a session, searched by keyword; and [BRIEFING-NOT-BUILT.md](history/BRIEFING-NOT-BUILT.md), the briefing's designs that were never built, moved out word for word (2026-12-16) |
