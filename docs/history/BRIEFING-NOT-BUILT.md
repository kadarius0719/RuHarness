# The briefing's parts that were never built, or are long done

Moved out of `docs/AGENT-BRIEFING.md` on 2026-12-16, word for word, so that a session reading the
briefing reads the program that exists. Nothing here is a plan. Each part keeps the section
number it had; the briefing keeps the heading and one line saying what was built instead.

## From section 5: the milestone plan as first written, with its status of 2026-10-21

Status on 2026-10-21: M0 to M4 are done (M0, M1 and M2 on 2026-09-17, M3 on 2026-09-19, M4 on 2026-09-23). Before M5, by the person's decision of 2026-10-20, come two pieces of engineering the milestones never named and a large program needs: past the leaf cap (a piece that calls another piece can move; docs/PROJECT-MAP-DESIGN.md §8) and the last stage, "the program works" (the program built with its Rust in place, its own tests and the person's features run on it) — docs/NEXT-SESSION.md items 2 and 3. Built since M4, outside this list: the review cockpit (`harness-tui`, a friendly wrapper with a file tree and the mouse), the chat inside the cockpit, `harness-mcp` (the harness's tools for an agent), the person's features (scenarios checked on every verify), the C-against-Rust speed measurements, the project map (a whole C project's programs, accepted as tools), and the cockpit's guided path (2026-10-18 to 2026-10-21: the whole journey from map to accepted Rust runs from the screen, with the chat doing the model work and proposing the features). DECISIONS.md's index has each one; the README's status table is the short version.

- **M0 — end-to-end thread (do this first, keep it embarrassingly small):** one real C library (Zopfli or smaller), one leaf function, one binary: extract call graph → pick leaf → LLM produces Rust + `extern "C"` shim → link → differential test passes. No abstractions yet; this thread *is* the harness in embryo.
- **M1 — ledger + fact schema:** generalize M0's ad-hoc state into `facts.jsonl` and `plan.toml` (first planned as `facts.db` and `plan.yaml`); multi-unit ordering; promote to the workspace layout of §10.1. **Includes the state-backend research spike (§14.1), completed before the schemas are frozen.**
- **M2 — observer:** gotcha detectors + LLM triage pass.
- **M3 — provider adapter #2:** prove agnosticism by running the same unit migration through a second model/provider with zero code changes outside the adapter and config.
- **M4 — benchmark:** run against the TRACTOR public test corpus; record scores; scores become the regression suite for harness changes.
- **M5 — extension proof:** implement one detector as an *external* plugin (§13.3) and document the process in `EXTENDING.md` (not written yet: it is this milestone's deliverable).
- **M6+ — Phase 2 spike:** second language frontend; planner plans around feature seams; oracle = golden tests at an API boundary.

## From section 9: the first actions of the first session

(When this brief was written, step 1 read "If it doesn't exist, you are at M0", and step 2 proposed M0's target, leaf function and oracle command. M0 is long done.)

## Section 13.3: subprocess plugins (not built)

**(Not built:** M5 builds the first one, an external detector.)
For users who won't recompile: external executables speaking a small JSON protocol over stdin/stdout (versioned envelope: `{schema_version, kind, payload}`). Phase 1 supports external **detectors** and **oracle checks**; frontends later. Plugins are declared in `harness.toml` with an explicit path (no auto-discovery from `$PATH`), run under the same sandbox rules as §12.2, and their output is validated against the schema before ingestion. **Do not use dynamic library loading (`dlopen`/`cdylib`)** — Rust has no stable ABI, and the crash/security surface isn't worth it; subprocess isolation is safer and language-agnostic.

## Section 14.1: the research spike on state storage (done in M1, 2026-09-17)

Before freezing the ledger schemas, survey the **current** landscape of state-persistence approaches — do not rely on training-data memory of these tools; check their present status — and record a comparison in `DECISIONS.md`. Cover at minimum:
- **Embedded stores:** SQLite (the baseline), `redb`, the current maintenance status of `sled`; and the honest question of when a plain JSONL append-log beats a database for this workload.
- **Git-native state:** ledger as ordinary committed files vs. git notes/refs; how ledger state behaves across branches, rebases, and merges; worktrees as the sandbox-build mechanism.
- **Content-addressed artifact storage:** hash-keyed unit inputs/outputs for dedup, caching, and cheap GC.
- **Agent-runtime conventions:** how Claude Code and comparable runtimes expect project state/context to be exposed (project context files, the `AGENTS.md` convention, MCP resources), so the harness cooperates with them rather than fighting them.

Deliverable: chosen defaults plus rejected alternatives with reasons, in `DECISIONS.md`. Constraints: the spike cannot introduce dependencies outside §11 without the standard justification, and SQLite + flat files remain the default unless the spike demonstrates a compelling, recorded win.

## Section 14.2: storage profiles (not built)

**Not built:** storage profiles, `[state] profile` and `harness state gc` below do not exist; `harness state` has one command, `status` (staleness of facts, plan and verdicts). The design stands for when disk use calls for it.

Define a **minimum resumable set** that every profile always keeps: `facts.jsonl`, `plan.toml`, per-unit status + interface contracts, `DECISIONS.md`, and the latest oracle verdict per unit. Storage profiles govern evidence retention *above* that floor; no configuration may drop below it, because cold-resume (§2.2) is non-negotiable.

Configured in `harness.toml`:

```toml
[state]
profile = "standard"        # minimal | standard | archival
transcripts = "failures"    # none | failures | all
replay_traces = false        # record/replay of LLM calls (§13.2)
compress_artifacts = true    # zstd on retained artifacts
size_budget_mb = 500         # warn (never silently delete) when exceeded
```

- **minimal** (constrained disk): the resumable set only; transcripts kept for failed/blocked units only; intermediates GC'd when a unit verifies; artifacts compressed.
- **standard** (default): minimal + final artifacts per unit and full failure evidence.
- **archival** (abundant disk): everything — full transcripts, record/replay traces of every LLM call, every attempt content-addressed. Note in docs that this doubles as an evaluation/fine-tuning dataset later, which is often worth the disk.

Provide two subcommands: `harness state status` (disk usage broken down by category, budget check; as built it reports staleness instead) and `harness state gc` (**not built**) (prune to the active profile's policy; refuses to touch the resumable set; dry-run by default).

## Section 16.3: budgets (not built)

**Not built:** the `[budget]` section and `harness usage` below do not exist yet (a carry-forward since M3 in DECISIONS).
```toml
[budget]
per_unit_tokens = 200_000     # placeholder — calibrate from real runs
daily_tokens   = 2_000_000    # placeholder
warn_at        = 0.8
on_exhausted   = "checkpoint" # checkpoint | ask | downshift
```
- Token usage of every LLM call is recorded in the unit record; `harness usage` reports spend by stage, tier, and unit.
- On exhaustion: checkpoint to the ledger and exit cleanly (fully resumable), pause and ask, or downshift all routing one tier — whichever is configured, never a silent behavior change.
- Track **frontier tokens per verified unit** as a first-class metric alongside TRACTOR scores. It should fall over time as detectors, prompts, and tiering improve; if it rises, something regressed.
