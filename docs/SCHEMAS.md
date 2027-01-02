# RuHarness ledger schemas — v1 (normative)

These are public contracts (§13.4): versioned, changed only deliberately. This document
is the normative spec; code implements it. Reviewed by an adversarial design panel
2026-09-17 (spike + review recorded in DECISIONS.md).

## Global rules

- **Versioning.** Every machine surface carries `schema_version` (integer). Additive,
  optional changes never bump it; a bump means breaking. A reader meeting a *newer*
  version refuses with a message naming the needed harness version. A reader meeting
  an *older* version: `facts.jsonl` → regenerate via `harness scan` (rescan IS the
  migration); `plan.toml` and verdicts → an explicit migration command producing a
  reviewable diff (to be shipped with the first v2). `plan.toml` 2 (2026-12-21) needs none:
  a plan holding a part of a cut file is written as 2 and any other as 1, nothing else
  differs, and every harness since reads both. It is there to be refused: a harness from
  before the cuts takes the parts for files that are gone, and its `plan` would set their
  pieces aside, accepted ones too.
- **Unknown-field policy.** Readers of all ledger files ignore unknown fields (no
  `deny_unknown_fields`); writers must preserve them. `plan.toml` is therefore never
  round-tripped through typed structs for mutation — it is edited surgically with
  `toml_edit` (preserves unknown fields, comments, formatting).
- **Enums.** `facts.jsonl` enums and record kinds are *open*: readers skip records
  with unknown `k` and pass through unknown enum strings. `plan.toml` enums are
  *closed*: growing `status` is a breaking change (skipping a status you don't
  understand is behavior-bearing).
- **Canonical serialization.** Deterministic byte output: fixed field order (struct
  order as specified here), per-kind sort keys (below), final tiebreak = full
  canonical-line byte order, one record per line, `\n` line endings, trailing
  newline, no wall-clock timestamps in any committed canonical file. A change to
  canonical bytes for identical input is a `schema_version` bump. Enforced by a
  golden byte-for-byte fixture test in `harness-core`.
- **Hashes.** `blake3:<64-hex>` of file bytes. **File-set hash**: for the sorted list
  of (repo-relative path, per-file hash) pairs, hash the concatenation of
  `<path>\0<hex-of-file-hash>\n`; render as `blake3:<64-hex>`. Never key anything by
  commit SHA.
- **Symbol identity.** `name` is the frontend's canonical unique identifier. C
  frontend: the linkage name for external symbols; `<repo-relative-file>::<name>`
  for internal (static) symbols. Refs carry the canonical id when `resolved`, the
  raw source name otherwise.
- **The hand-off envelope.** Under the `external` provider every command that asks a model
  (`gen-driver`, `migrate`, `observe`, `project ask`) writes `<key>.request.json` and stops
  awaiting `<key>.response.json` beside it. That response file always holds this envelope,
  with the model's reply — exactly the text the command's own contract asks for (a driver, two
  Rust files, a JSON array, …) — as the JSON string `text`:

  ```json
  {"text": <the reply>, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"}
  ```

  The token counts are 0 for an answer written by hand (an attempt records them as unknown);
  `stop_reason` is `end_turn` for a whole reply. With `jq`, from a reply saved in
  `answer.txt`: `jq -Rs '{text: ., input_tokens: 0, output_tokens: 0, stop_reason:
  "end_turn"}' answer.txt > "$RESP"`. A response file that is not the envelope (the bare
  reply, a missing field, not JSON) is refused in one sentence naming the file: "the response
  file must hold the envelope {…}: write the model's reply as its "text"", followed by what
  the reader stumbled on. Every awaiting line names the envelope, and so does the request file
  itself since 2026-12-22, for whoever is given that file alone: its first field,
  `how_to_answer`, says where the reply goes, the envelope, and that no limit holds. It is a note
  beside the request, not a part of it: readers take `model`, `system`, `user` and `max_tokens`
  (written in a hand-off's file as `max_tokens_if_called_directly` since 2026-12-23, read under
  either name: a writer had taken it for a limit of its own),
  so the key is the same with and without it, and a model the harness calls itself is never sent
  it (nor has the trace of such a call the field). The model's name is part of
  the request's key: name who answers with `--model` on the run that writes the request,
  never after (a later `--model` writes a new request).

  **There is no reply limit here** (2026-12-22). `max_tokens_if_called_directly` in the
  hand-off's request file is what a direct call would be given; nothing stops a handed-off answer at that number, and the awaiting line
  says so ("the harness sets no limit on the reply's length here: the request's
  `max_tokens_if_called_directly` is only for a model the harness calls itself"). A count written into `output_tokens` is recorded nowhere
  and never makes the answer cut short, however large. What still ends such a try as cut short:
  a `stop_reason` that says so, and text that stops inside a code block. Nor is a small
  `input_tokens` taken for a sign that a server dropped a part of the question. Whether a limit
  is real, and a size a measurement, is asked in one place,
  `harness_core::config::harness_calls_the_model`: for every provider the harness calls itself,
  never for `external`, `human` and `replay`. (A file is read up to 16 MiB; `--answer` and the
  chat file at most 512 KiB.) A try that an earlier harness ended as `truncated` for its count
  replays as it was recorded.

  **After an answer that was cut short, the try's own command with `--retry` asks the question
  again** (2026-12-22), and touches this piece alone. The cut answer is put aside: when the try
  ends, its questions and answers are copied into a folder of its own, `traces/<attempt-id>/`,
  where the try can still be read and replayed; `--retry` then moves
  `traces/<key>.response.json` there too (moved, never deleted), and the same question, in the
  same request file, waits for another answer, as the next sample (`<base>.r<N>`). The question
  of a repair too: the sample starts with what the ended one saw fail (`varied.json`), and asks in
  those words unless the files fail in another way by then. A response
  file that holds another answer by then (the whole one, written over it) stays and is judged.
  So is the answer of a try an earlier harness cut off for its count: it is whole, so it stays
  where it is and `--retry` has it judged, whatever the question's words are by now, while the
  piece's C is the same: a model is asked only if the judge says no to it. No setting is part of
  this: `max_tokens` is in every piece's request, so another number would leave every other waiting question and kept answer
  behind. A triage or a `project ask` call makes no try and has no `--retry`: there the whole
  reply goes into the same response file and the same command reads it.

## facts.jsonl (committed, canonical; scanner-output-only)

Written only by `harness scan` (full regeneration, byte-identical on no-op).
Non-scanner facts (detector findings, agent annotations) will live in separate files
when their writers land (M2) — the reserved record kinds `annotation`, and symbol
kinds `type|macro`, ref kinds `type_use|global_read|global_write` are prose
reservations, not shipped variants. The symbol kind `global` is written since 2026-12-08
(below).

Line 1 (frozen version-detection preamble — `k`, `schema`, `schema_version` will
never move or rename):

```json
{"k":"header","schema":"ruharness-facts","schema_version":1,"frontend":"c-tree-sitter"}
```

Records (sorted by the per-kind keys, kinds in this order: `file`, `symbol`, `ref`):

```json
{"k":"file","path":"src/zopfli/katajainen.c","hash":"blake3:...","includes":["src/zopfli/katajainen.h"]}
{"k":"symbol","name":"ZopfliLengthLimitedCodeLengths","kind":"function","file":"src/zopfli/katajainen.c","visibility":"public","signature":"int ZopfliLengthLimitedCodeLengths(const size_t* frequencies, int n, int maxbits, unsigned* bitlengths)","span":[172,262]}
{"k":"ref","from":"ZopfliLengthLimitedCodeLengths","file":"src/zopfli/katajainen.c","to":"src/zopfli/katajainen.c::BoundaryPM","refkind":"call","resolved":true}
```

- `file.includes`: project-local includes only, resolved repo-relative, sorted. Sort
  key: (path).
- `symbol.visibility`: `public` (reachable outside its defining file/module) |
  `internal`. Each frontend documents its mapping (C: extern/static). Sort key:
  (file, name).
- `ref`: sort key (file, from, to, refkind). `resolved:false` targets keep the raw
  name (libc/externals).
- Known gap (recorded): calls through function pointers are invisible to the C
  frontend (M2 detector material).
- Two C shapes read since 2026-12-19 (the zstd run; the record kinds and fields are
  unchanged, and every committed target's facts come out byte for byte as before): a
  definition the parser never closed — its body holds an `#if` and an `#else` that each open
  a brace, so a parser reading both never ends it and leaves the head in a parse error — is a
  `function` record when its head is whole (its return type, a name that is no keyword, a
  parameter list) and its body closes when only the first branch of every `#if` group is
  read; `span` runs to that closing brace, and the probe never puts a note in it. A macro
  call written at file scope on the line above a head (`HUF_DGEN(fn)`, then `size_t f(…)`)
  is no part of the head: `signature` and `span` start at the head's own first word when a
  line break follows the call and that word is a type or storage keyword or a `…_t` name
  (a macro that is the return type, `CJSON_PUBLIC(int) f(…)`, stays in it).
- `symbol.kind`: `function`, or `global` (2026-12-08, the cmark run: `buffer.c`'s
  `cmark_strbuf__initbuf`, used by seven other files through a header macro). A `global`
  record is a file-scope variable DEFINITION with external linkage in a `.c` file:
  `visibility` is always `public`, `name` its plain name, `signature` its C declaration
  without the initialiser, whitespace collapsed (`unsigned char cmark_strbuf__initbuf[1]`,
  `cmark_mem DEFAULT_MEM_ALLOCATOR`), `span` the declaration's lines. Not recorded: a
  `static` one (or one whose head starts with a macro the project defines as `static`), an
  `extern T x;` with no initialiser (a declaration), a prototype, a typedef, anything a
  header defines, a declaration under a parse error, and `MACRO(name);` (it parses as
  `T (x);`). `int a, b;` is two records; a function-pointer variable (`void (*hook)(int);`)
  is one; the same name under several `#if` branches is one (the first). A global is never
  a call's target (`resolved` stays false for a call through a function-pointer variable).
  Every reader of the symbols that means functions filters to `kind = "function"`: the
  planner's pieces and dependencies, the detectors, the risk score, the features map and
  its probe, the cockpit's pairs and lists, the import rule of the capabilities check.

## plan.toml (committed; multi-writer, reconciled — never regenerated)

```toml
schema_version = 1        # 2 when a unit has `cut_from`: what an older harness refuses
target = "zopfli"

[[unit]]
id = "u001-katajainen"
status = "pending"        # pending | in-progress | verified | merged | blocked
files = ["src/zopfli/katajainen.c"]
source_hash = "blake3:..."  # file-set hash of files + transitive project includes
symbols = ["ZopfliLengthLimitedCodeLengths"]   # canonical ids of owned public symbols
interface = ["int ZopfliLengthLimitedCodeLengths(const size_t*, int, int, unsigned*)"]
                          # informational display strings in source-language syntax;
                          # the authoritative contract is units/<id>/contract.md + the oracle
not_built = ["LZ4HC_hexOut"]  # present only when non-empty: in the source but not compiled
                          # in this build (the project map says so), left out of symbols
build_only = ["LZ4_XXH32"]    # present only when non-empty: functions the build defines that
                          # the scan does not know and no prefix explains; nothing was left
                          # out of symbols
link_names = { XXH32 = "LZ4_XXH32" }  # present only when non-empty: the functions this build
                          # compiles under a prefixed name, source name to built name (the
                          # renamed ones only); both sides C names, else the plan is refused
variables = ["cmark_strbuf__initbuf"]  # present only when non-empty: the exported variables
                          # the unit's files define (C names, else the plan is refused); its
                          # Rust must export each
variable_interface = ["unsigned char cmark_strbuf__initbuf[1]"]  # with `variables` only:
                          # each one's C declaration, same order; a bare name when the scan
                          # did not find it (the build defines it through a macro)
depends_on = []           # unit ids
needs = ["u-cmark"]       # present only when non-empty: other units that define a symbol
                          # the unit's compiled files need and `depends_on` does not reach
                          # (linked, never called, never ordered; may form cycles)
uses_variables = ["DEFAULT_MEM_ALLOCATOR"]  # present only when non-empty: variables other
                          # units own that the unit's compiled files need
uses_functions = ["_scan_at"]  # present only when non-empty: functions other units define
                          # that the unit's compiled files need and the scan does not see it
                          # call (named through a macro, or as a function pointer)
                          # — or that it calls in a piece of its cut call circle that moves
                          # after it (`cut_with`)
built_calls = ["calloc", "pthread_create"]  # present only when non-empty: C library names
                          # of a capability class, the memory list or what src/sys.rs stands
                          # for that the unit's compiled files call and the scan does not see
                          # (a call through a macro)
allowed = ["environment"]  # (or "signals") present only when non-empty: what the person allowed this unit's
                          # Rust to do beyond what follows from its C ("What the person
                          # allows", below); written only by `harness allow`, kept by every
                          # re-plan
cut_with = ["u-cover", "u-zdict"]  # present only when non-empty: the other pieces of the call
                          # circle this unit was cut from ("A call circle that is too large",
                          # below); unit ids, for the reader: it orders and links nothing
cut_from = "lib/compress/zstd_compress.c"  # present only when the unit's C is one part of a
                          # file the harness cut ("A C file that is too large", below)
test_strategy = "..."
done_criteria = "..."

[unit.oracle]
kind = "c-abi-differential"
# All other keys in this table are owned and validated by the OracleStrategy the
# `kind` names. For c-abi-differential:
driver = "migration/units/u001-katajainen/driver.c"
rust_crate = "katajainen_rs"        # dir name relative to units/<id>/
replaces = ["src/zopfli/katajainen.c"]
```

- **Block order is advisory.** The CLI topologically re-derives execution order from
  `depends_on` (unit-id tiebreak) on every load, and hard-fails on a reference to a
  missing unit or a cycle.
- **`harness plan` is reconciliation keyed by unit id** (Cargo.lock-style, via
  toml_edit): existing units keep `status`, human/agent-added fields, and comments;
  the planner updates its derived fields (`files`, `symbols`, `depends_on`,
  `source_hash`), appends new units as `pending`, and marks units whose files
  vanished `blocked` (with a comment) rather than deleting them. It never touches
  `status` otherwise. One table is removed: a `pending` unit whose call circle is cut apart
  (below). A new piece takes an existing unit's id only when it has that very id or holds
  every file of that unit; so when a unit is split because its files no longer call each other
  in a circle, it is set aside: `blocked`, with the comment `planner: its files are other
  pieces now` in place of `planner: files no longer present in facts`, and its files get new
  units. The change line says which: `unit u-a-b: set aside (blocked). Its files no longer
  call each other in a circle, so each is now a piece of its own: u-a, u-b. The work done on
  it as one piece stays in its folder and no longer counts` (or `Its files are now part of
  <id>`, or `Some of its files are no longer among the
  program's files; the others are now in <ids>`).
  Either comment marks the block as the planner's to lift: a unit computed again is `pending`
  again, with a change line; a `blocked` without one is a person's and stays.
  A `blocked` unit is no piece of the program when none of its `files` is C of its own any more
  (2026-12-22; `harness_core::program::no_piece`, the one question every reader asks): each file
  has either left the program (it is not among the facts' files; it may be on disk still) or is
  held by a unit that is not `blocked`, in its `files` or as its `cut_from` (a circle that came
  apart, a file cut into parts). It is not counted, it does not hold back the piece holding `main`
  (`program::still_c`), it stops no export and is not in one, no permission is asked for it (`plan`,
  `allow` and the status lines name none), and where it is named it is said why: `its file is no
  longer among the program's files`, or `its C now belongs to other pieces: u-a and u-b` (at most
  five named), or both: `one of its files is no longer among the program's files, and the rest now
  belongs to another piece: u-a`.
  Its status line is `status: u-parent-race [blocked] its file is no longer among the program's
  files, so it is no piece of the program plan=… verdict=…`; the `unit` event has those first words
  as `no_piece`, omitted for every piece, and harness-mcp's status gives the whole sentence as
  `no_piece`. A line under it, `status:   <how it comes back>`, is the event's and harness-mcp's
  `way_on` (fenced there: it can name files; `program::way_back`, read from the disk and `harness.toml`): put its C back, then `scan`
  and `plan`; or, for a file that is there, that the program's file list (`files`) or folder
  (`source_dir`) leaves it out, and what puts it back in. No command puts one file into a list
  `project accept` wrote from the project map: `project map` and `project accept <id>` make it anew,
  and for a file that defines the same functions as one that was kept, `project accept <id> --keep
  <set>=<file>` keeps it instead. For a unit whose C other pieces hold: what is left to do is
  done there, its work stays in its folder, and it comes back by itself if its files are one piece
  again.
  Every command that can make a unit `verified`, ask a model about it or give it a yes is refused
  on such a unit with that and the way back (`program::no_piece_refusal`, exit 1): `verify`,
  `migrate`, `gen-driver` (`--measure-again` too), `promote`, `override`, and `allow`
  (`--take-back` is not); so is every act of the cockpit and of its chat on it, but setting a
  waiting try aside and taking an accepted speed back.
- **What finishes the program asks on today's scan and today's plan (2026-12-22, the plan
  2026-12-23).** Which units are pieces is read from the facts and the plan, so C that came in since
  would be left out with nobody told, and a piece whose C left would still count. `verify`, `migrate`,
  `promote` and `override` of the piece holding `main`, its judge, `export`, `inputs check` and
  `build --to` once that piece is accepted, and `run` (when it starts, `--list` too, and before it
  says what is left) ask first (`program::is_todays`), exit 1, kind `stale`:
  - the scan: refused while a file of the program was edited, added or removed since, or a cut
    file's parts are out of date: `facts.jsonl is stale: 1 file has changed since the scan (edited,
    added or removed); run `harness scan`, then `harness plan`, first`;
  - the plan: worked out in memory as `harness plan` does (`planner::plan_in_memory`, the one way of
    planning; nothing is built or written), and refused when a piece would be added, set aside,
    brought back or given other files. The first difference is named, a file no piece holds before
    any other: `plan.toml is stale: src/new.c is in the program and no piece holds it (and 1 more);
    run `harness plan` first`, or `src/old.c is no longer among the program's files, and u-old still
    counts`.

  When the project map is behind for a unit that would change, the refusal is of the map
  (`program::map_behind`), and names it first: `migration/map/project-map.json is stale: it could not
  be read (<why>), and without it the harness cannot tell what to make of u-xxhash; run `harness project
  map`, then `harness project accept t-zstd`, then `harness plan --tool t-zstd`, first` (`it is not
  there`, for a program whose file list the map made, or a unit whose C is what it was when the plan
  was made; `it was made before xxhash.c changed`, when that file's size is another; `project accept`
  only where the map made the file list; accepting does not remember an earlier `--keep`, so the
  command says each pick of the person's again, from the `picks` of the tool's `harness.toml`: ` --keep
  '<set>=src/a.c'`, and after the command what the new map's `<set>` is a choice between).
  `harness plan` refuses the same way, `… again. Nothing was
  planned`, when it would set aside a unit that is `verified` or `merged` and whose files are still
  the program's (2026-12-23; before, it did so with a line on standard error); a unit with no
  accepted Rust is set aside, its change line saying this of the map.

  What `plan` keeps of a person's hand is no difference: a status (their own `blocked`), notes,
  comments, the order, what is allowed; nor is a hash, a signature or a call it would write anew (an
  edited piece is out of date by its own check), nor a file that makes no piece (variables or private
  functions alone). A hand edit `plan` would undo (another `files`, a `[[unit]]` deleted, one it set
  aside made `pending`) cannot be told from an old plan and is refused as one. Not found here: that
  `plan` would only now cut a file one piece holds already (a limit lowered since), which is known
  only by building it; its C is held either way. The check of any other piece does not read the whole
  program.
- **A set-aside unit that is a piece still.** A `blocked` unit one of whose files is still in the
  program and held by no such unit, whoever set it aside, holds the piece with `main` back as any
  piece still C. When the plan set it aside itself (one of its two comments stands there) because no
  function other files can call is left in its files, no command can move it and nothing lifts that but
  a change of the C, so it is said why it stands still (`program::stands_still`): `status: u-x
  [blocked] src/x.c stays in the program, but no function other files can call is left in it, so no
  piece can be made of it plan=…`, the event's and harness-mcp's `stands_still`, with `way_on` what a
  person can do: move what the program still needs of it into a C file that has a piece, take it out
  of the program (where `project accept` wrote the file list, `project map` and `project accept
  <id>` do that), then `scan` and `plan`; or give it a function other files call. `plan`'s change
  line (`unit u-x: set aside (blocked): <why>; <what to do>`), `run`'s line for it, the `moves last`
  refusals of `migrate`, `verify` and `export`, and the cockpit's card say the same.
- **A C file that is too large (2026-12-21).** `harness plan` cuts a listed C file above
  `[plan] cut_files_above_bytes` of `harness.toml` (default 110,000 bytes; `0` = never; 1 to
  9,999 is refused when the file is read) into C files that are together the same program,
  each holding at most `[plan] cut_part_bytes` of the file's own functions (default 40,000; a
  larger function is a part by itself; under 2,000 is refused). The parts are written by the
  harness to `<ledger>/cut/<file>/<stem>-<n>.c`, each saying in its first line what it was
  made from; the person's source is never written. From then on the target's listed files are
  the parts in the file's place (`cut::apply`, when the target is opened: `harness.toml` keeps
  the file), so facts, plan, questions and builds read them as any C file. The file itself
  stays in `facts.jsonl` with its hash, no symbols, and is one of the files each part is made
  from: an edit of it puts them out of date. Each part is a unit of its own, `u-<stem>-<n>`,
  with `cut_from`; the parts are ordered and related as the files of a cut call circle are
  (below): a call to a part that moves later is in `needs`, never in `depends_on`.
  **A cut is taken only when it passes** (`harness_oracle::keep_cuts`, in the sandbox, with the
  file's own arguments): every part compiles with no warning the file does not give; together
  they give other files the file's names, plus the private ones other parts name, each once
  and known to no other file; no private variable that can change is in two parts; and the
  whole program, all in C, built with the parts gives the same result as with the file on
  every run made of the scenarios and of the inputs of `harness inputs check`. No scenario is
  started 120 s after the first, and no run on an input file 120 s after the first of those;
  a run already started goes on to its own time limit. At least one run must have ended with
  exit status 0: runs on which both programs only complain show nothing of the C that was
  cut, and how many ended with an error is on record and in the plan's line, with what was
  not run and why. A file that fails, or that the cutter refuses, stays one unit, every plan
  says why in one line, and it is tried again when what it is made from changes or with
  `--cut-again`. **What could not be checked is no failure**: a time-out, a fault of the
  computer's, no sandbox, a features file that cannot be read, a program that does not build
  or never ends well. Nothing is recorded, the plan goes on, says why in one line, and the
  next one tries again. **Never cut**: a file whose unit holds `main`, has a status other than
  `pending`, a test program, an attempt or records that cannot be read, and every file of a
  folder target (it lists none). A cut that exists stays, whatever the settings say later. It
  is made again when the file, a header it reads, its arguments or the harness's own rules for
  cutting change and nobody worked on a part; once someone did, the parts stay as they are,
  and when the file changed every build and question refuses them until it is as it was or
  `harness plan --cut-again <file>` cuts it as it is now. A new cut that fails, also one that
  was asked for, never takes the place of parts someone worked on. Verdicts made with the file
  whole stand: a unit whose only recorded difference is that file, linked as C and with the
  digest it had when it was cut, is not out of date (a test program's recorded check neither:
  `harness_core::test_program::check` holds both to it), as long as the file on disk still has
  that digest: an edit of the file, or of a header it reads, puts the unit out of date, before
  the next plan and after it. A record that is lost while someone worked on a part: the file is
  cut again whatever the limit, and when the parts that were worked on would not come back,
  nothing is planned and the refusal says to put the folder back, or to delete the `cut_from`
  line of those units, which gives them up. A part that is one no longer (the file is one
  unit again, or was cut into fewer) is `blocked` like every unit the planner no longer
  computes, and loses its `cut_from`: the plan is version 1 again when none is left.
- **A call circle that is too large (2026-12-21).** Files that call each other in a circle are
  one unit while their sizes on disk add up to at most `[plan] cut_cycles_above_bytes` of
  `harness.toml` (default 100,000 bytes; `0` = never cut; 1 to 9,999 is refused when the file
  is read). A larger circle is cut (`planner::compute_units_in`): each file is a unit of its
  own, with the ordinary id of its file. It stays whole all the same when one existing unit
  that is not `pending` holds two or more of its files (someone worked on it as one piece),
  when a file of it cannot be sized, or when it holds the program's `main` (that piece is
  never linked into another's test, so a file cut from it could not be tested). The files are
  put in an order, one at a time: of those not yet placed, the one that calls the fewest
  distinct functions of the others not yet placed, the smaller path (byte order) on a tie. A
  call to a file placed before is in `depends_on` as ever, so `depends_on` never forms a
  circle; a call to a file placed after puts that file's unit in `needs` and the function in
  `uses_functions`, map or no map (a unit the map holds then gets both from its compiled files,
  as below). Every unit of the circle names the others in `cut_with`. **A circle the plan
  already holds in two units or more stays apart, whatever the limit** (raised, or `0`), as
  does one the C closes through units that were apart: making it one would lose all of them
  but one (a circle that holds `main` is the exception: it is one unit all the same, and the
  units it takes the files of are set aside). The limit so decides only for a circle the plan never held, or holds as one unit.
  An existing unit of two or more of its files then stays one unit of the cut circle when
  someone worked on it, or when the limit would not cut the circle. Every plan that keeps a
  circle apart against the limit says so: `units u-a, u-b: kept apart. Their files call each
  other in a circle and would be one piece under the present limit, but the plan already holds
  them apart; delete those units from plan.toml to plan them as one`. A unit set aside when the
  circle was gone stays aside when it comes back, the line names it, and deleting the units
  its files became makes it `pending` again. The change lines of a cut, once
  for each circle when it is cut: `units <ids>: cut apart. Their files call each other in a
  circle and hold 119,746 bytes together, more than one question can carry (the limit is
  100,000; [plan] cut_cycles_above_bytes in harness.toml changes it)`, then, for a `pending`
  unit of two or more of those files, `unit <id>: replaced by <ids> (cut apart)`: its table is
  removed from the plan (a unit no longer planned that names it in `depends_on` or `needs` is
  given the new ids), its folder under `units/` is left as it is, and nothing reads that folder
  as a unit. A unit no longer in a cut circle: `unit <id>: no longer one of a call circle cut
  apart`. A verified unit that was checked with a merged unit now cut reads out of date (`a
  piece it is checked with changed`): its verdict names the old unit; `harness verify --behind`
  checks it again.
- **Writer model:** planner owns membership/derived fields; `harness verify` owns
  `status`; humans/LLM own everything else (annotations, strategy text).
- **What the build said (2026-11-19, 2026-11-27).** With a project map, `harness plan`
  compares each unit's planned functions with what its compiled files define
  (`planner::keep_built`). Names the build lacks and no unknown names: they go to
  `not_built` (change line `unit <id>: left out <names> — in the source, not compiled in
  this build`; back: `unit <id>: no longer leaves out <names>`). Unknown names: when exactly
  one prefix explains them all — every source name is built as itself or as prefix + itself
  (then never another of the unit's source names), at least one is renamed, and every
  unknown name is prefix + a renamed source name — the rename goes to `link_names`
  (`unit <id>: this build puts LZ4_ in front of its 19 function names (XXH32 is built as
  LZ4_XXH32) — recorded`; a partial one reads `… in front of 3 of its 5 function names …`;
  gone: `unit <id>: the build no longer renames its functions`). Otherwise the names go to
  `build_only` (`unit <id>: the build's function names differ from the source's (<n> the
  scan does not know) — nothing left out`). `symbols` and `interface` always keep the
  source's names: everything keyed to the facts reads them. Every place a name meets the
  linker, a compiled object or the names a model writes its `extern` and `#[no_mangle]`
  from asks `Unit::link_name` / `Unit::link_symbols` ("Renamed functions" under "What the
  Rust may call").
- **Functions a header defines and the build compiles into one C file (2026-12-19).** zstd's
  `xxhash.c` is three lines: it defines `XXH_IMPLEMENTATION` and includes `xxhash.h`, where
  the definitions are (and `-DXXH_NAMESPACE=ZSTD_` renames them `ZSTD_XXH32`…). The scan
  records them under the header, which no compile builds on its own, so no piece held them.
  With a project map, before the units are cut, `planner::header_functions` gives such a
  function to the C file whose object defines it: a public function the scan found in a header
  of the file's include closure, when the object defines its name, or, for the names the
  file's own functions and those do not explain, when exactly one prefix puts it there and the
  whole object is then explained as `harness scan`'s check reads it ("What the scan missed").
  A header function two C files would take is nobody's. The plan then reads the facts with
  each such function (and the calls it makes) under that C file
  (`planner::placing_header_functions`): the file is cut into a piece holding them, with their
  header signatures as `interface` and the rename in `link_names` as above, and the pieces
  calling them depend on it. `facts.jsonl` itself is not changed: the definition stays the
  header's record.
- **Exported variables (2026-12-08).** `symbols` and `interface` are functions only. A
  unit's `variables` / `variable_interface` are written and reconciled with them: the
  scan's `global` records in the unit's files; with a project map whose record holds
  every file of the unit, the build names them (`planner::keep_built_variables`) — the
  non-function symbols (`data`, `read-only`, `bss`, `common`) its compiled files define,
  the scan's order first and then the names only the build has, sorted, each with the
  scan's declaration or, for a name the scan did not find, the bare name. Every exported
  variable is listed and required, used elsewhere or not. Both keys are written only when
  the unit has a variable, so a plan without any keeps its bytes; a change of the names
  has its line (`unit <id>: owns the exported variable(s) <names> — its Rust must export
  them too`; gone: `unit <id>: no longer owns exported variables (<names> before)`). A
  file that defines variables and no function cuts no piece, and a variable makes no
  dependency. `Unit::link_exports` is the functions (as the link names them) then the
  variables. The Rust request's `[ABI CONTRACT]` and the test program's carry a
  `variables` block after the symbols for such a unit only (every other unit's request
  keeps its bytes): the Rust request prescribes one form,
  `#[allow(non_upper_case_globals)] #[no_mangle] pub static mut NAME: CType = INITIAL;`
  in `src/ffi.rs` beside the exported functions (`harness_llm::EXPORTED_STATIC_FORM`,
  compiled with the harness's own `src/lib.rs` in harness-oracle's
  `tests/shared_variable.rs`), the address taken with `&raw const` / `&raw mut`, never a
  private copy; the test program's says it may use them as the program's own code does.
  `harness_unit` (MCP) lists their declarations as `unit.variables`. Known limit: nothing
  checks that the Rust static has the C variable's size or layout.
- **What a unit needs that another defines (2026-12-09).** `depends_on` is calls only; with
  a project map, `harness plan` also reads each compiled file's `needed_symbols`
  (`planner::keep_needed`, after `keep_built_variables`). For a unit whose files are all in
  the map's record (compiled `ok`, size on disk unchanged), with N the names its files need
  — weak references left out — that none of its own files defines: `needs` is every other
  unit one of whose files defines a name of N (a function or a variable; each such unit
  when two define it, as the program's own link takes both) that `depends_on`, followed
  through every unit's `depends_on`, does not already reach — never the unit itself, never
  the unit holding `main` (a name only that unit defines records nothing), never for a
  name no unit defines (libc's); `uses_variables` is the names of N that are in another
  unit's `variables`, reached through `depends_on` or not, never the `main` unit's;
  `uses_functions` (2026-12-09, later) is the names of N that the map says a file of
  another unit defines as a function — never the `main` unit's — and that the request for
  its Rust would not otherwise list: either not the link name (`link_names`) of a function
  in the `symbols` of a unit `depends_on`, followed through, reaches (cmark's `blocks.c`
  calls `_scan_at` only through the macros of `scanners.h`), or one that is but that the
  facts show no file of its include closure calling (2026-12-19: zstd's `dibio.c` calls
  u-timefn's `UTIL_getTime` only inside the macro `DISPLAYUPDATE`; the compress piece names
  33 block compressors only in a table of function pointers). The map's names are link
  names, the compiled objects' spelling, which is also how the callable and called names
  are compared. The request for the Rust lists them after the calls the scan saw, never one
  twice; the check reads the same field. All three
  sorted; a unit with a file the map does not hold, or a project with no map, gets none, but
  for the calls inside a cut circle, which the planner records from the scan ("A call circle
  that is too large", above; a renamed function by its built name when the map knows it).
  Each key is written only when non-empty, so a plan without them keeps its bytes; a
  re-plan renames `needs` with the ids it adopts. `needs` orders nothing and merges
  nothing (cmark's `node.c` reads `cmark.c`'s `DEFAULT_MEM_ALLOCATOR`, `cmark.c` calls
  `node.c`: still two pieces, `u-node` needs `u-cmark`). On load, a `needs` id must name a
  unit of the plan (else: unit `<id>` needs unknown unit `<x>`) and be a clean segment, each
  `uses_variables` and `uses_functions` entry a C name. What every build of the judge links, and what freshness
  fingerprints, is `harness_core::deps::transitive`: the unit's `depends_on` and `needs`,
  each member's own followed in turn, in execution order, never the unit itself nor the
  `main` unit (what calls back into the unit is answered by the unit, as in the program).
  What the unit's Rust may name is `deps::nameable`, one answer that the source rule, the
  import rule and the request for the Rust all read: as functions, the symbols of the
  `depends_on` closure (`deps::symbols`, by link name) and its `uses_functions`; as
  variables, its `uses_variables`. Any other function of a piece reached only through
  `needs` is refused by the import rule: `calls <name>, which belongs to a piece it does not
  depend on` ("What the Rust may call" below). `driver-build`'s
  passing detail reads `… and <n> C file(s) of the pieces it calls or needs` when a piece
  is linked through `needs`.
- **What the compiled C calls in C's library that the scan does not see** (`built_calls`,
  2026-12-19; `planner::keep_built_calls`, run after `keep_needed`): for a unit whose files
  are all in the map's record, the names its files need that are in a capability class, the
  memory list or, *since 2026-12-21*, the list of what `src/sys.rs` stands for
  (`grants::granted_name`: `grants::CLASSES`, `grants::MEMORY_FNS`, `grants::LIBRARY_NAMES`
  with the names a compiled file has for `errno`, `__error` on Apple's systems and
  `__errno_location` on glibc and musl; a `$…` variant suffix stripped), that no file of the map defines (the project's own `open` is
  not the library's), and that the facts do not show one of its files calling (an
  unresolved ref of the scan's own facts, not the ones the plan moved for functions a
  header defines). zstd's `pool.c` starts threads and takes memory only through
  `ZSTD_pthread_create` and `ZSTD_customCalloc`, which the scan does not follow: its
  `built_calls` are `calloc free pthread_create`; zopfli's `ZOPFLI_APPEND_DATA` macro gives
  four pieces `malloc`/`realloc`. A call the compiler made counts too (it turns a `malloc`
  the code then zeroes into `calloc`: zopfli's `u-blocksplitter-deflate-squeeze`). Sorted; none for a unit with a file the
  map does not hold, or a project with no map; written only when non-empty, so a plan
  without it keeps its bytes; a change gets a line ("unit <id>: its compiled C calls …,
  which the scan does not see — what its Rust may use counts them"). On load each entry
  must be a C name. The grants read it together with the facts (`grants::unit_classes`,
  `class_calls`, `memory_calls`: a union, so no piece loses a grant), so the judge's
  `capabilities` check, the refusal before any question (`cannot_move_refusal`: a piece
  whose compiled C reads the environment waits for the person's yes even when the scan never
  saw it) and
  the requests read one list. No freshness rule reads `built_calls`: a verdict and a test
  program are bound to digests of sources, crates and tools, so a plan made again whose
  `built_calls` grew leaves a verified unit verified and fresh.

## cut/cuts.json (`ruharness-cuts` v1, committed, written by `harness plan`)

The record of every cut file, beside the parts. Absent until a file is cut or refused.

```json
{
  "schema": "ruharness-cuts", "schema_version": 1,
  "files": [{
    "file": "lib/compress/zstd_compress.c", "bytes": 370532,
    "piece": "u-zstd_compress", "whole": "blake3:…",
    "rules": 2, "part_bytes": 40000,
    "made_from": { "file": "blake3:…", "headers": { "lib/zstd.h": "blake3:…" },
                   "arguments": "blake3:…" },
    "parts": [{ "path": "migration/cut/lib/compress/zstd_compress.c/zstd_compress-1.c",
      "digest": "blake3:…", "functions": ["…"], "own": [[312, 40111]], "repeated": ["…"],
      "shared": ["…"], "uses": ["…"], "defines": ["…"], "variables": [], "needs": ["…"] }],
    "checked": { "at": "…", "names_before": 176, "names_after": 230,
      "functions_shared": 54, "variables_shared": 0, "renamed": { "step": "a__step" },
      "runs": 1212, "both_error": 300,
      "scenarios": 12, "scenarios_all": 12, "scenarios_left": 0, "scenarios_unreadable": 0,
      "inputs": 150, "inputs_left": 0, "inputs_unreadable": 0, "inputs_too_large": 0,
      "ways": 8, "ways_left": 0, "skipped": 0 }
  }],
  "refused": [{ "file": "…", "made_from": { }, "part_bytes": 40000, "rules": 2, "why": "…" }]
}
```

- `piece` and `whole` are the unit that held the file whole and its C digest at the cut
  (empty when the plan had none): what a verdict made before the cut names. Kept by a later
  cut only when nothing in `made_from` changed.
- `rules` is the number of the harness's own rules for cutting (`cut::RULES`), beside
  `made_from` and no part of it: when it grows, a file once refused is tried again and a cut
  nobody worked on is made again; parts someone worked on stay. 2 since 2026-12-22: the
  declaration of a function or a variable of another part keeps the comment above it. A refusal whose `made_from`,
  `part_bytes` and `rules` are the same today is repeated and not tried again.
- `renamed`: the private names another file of the program has too, with the name each has in
  the build. The first lines of a part define the one as the other; the facts, the plan, the
  planted bugs and the features map hold the built name, so its unit's `symbols` do too.
- `own` is the byte ranges of a part that are its own functions and variables; what lies
  outside them is repeated from other parts. Bugs are planted in `own` only.
- `shared` and `uses`: the names that were private to the file and that a part defines for,
  or takes from, another. `defines`, `variables`, `needs`: what its object says.
- `runs` counts comparisons that gave the same result, and `both_error` those of them where
  both programs ended with an error. `scenarios_left` and `inputs_left`: not run, for time;
  `scenarios_unreadable`, `scenarios_without_a_file` (one of the scenario's `files` cannot be
  read; since 2026-12-24, absent when 0), `inputs_unreadable` and `inputs_too_large`: not run
  because of the file; `ways_left`: the ways to run the program past those the check takes; `skipped`:
  runs the original itself does not repeat, crashes on or does not finish.

## Verdicts (committed evidence: units/<id>/oracle-latest.json, oracle-last-green.json)

A verdict is bound to what was tested — digests, not timestamps:

```json
{
  "schema": "ruharness-verdict",
  "schema_version": 1,
  "unit": "u001-katajainen",
  "green": true,
  "inputs": {
    "unit_source": "blake3:...",      // file-set hash: unit files + transitive includes
    "driver": "blake3:...",           // per-file hash
    "rust_crate": "blake3:...",       // file-set hash over a CLOSED list: Cargo.toml,
                                      // Cargo.lock (when present), and every non-dotfile
                                      // under src/ of the unit crate — nothing else in
                                      // the crate dir affects this digest, so unit
                                      // crates keep all compiled code under src/
    "replaces": ["src/zopfli/katajainen.c"],
    "toolchain": ["rustc 1.94.1 ...", "Apple clang ..."]
  },
  "checks": [ {"name": "differential-driver", "passed": true, "detail": "183832 bytes identical"} ]
}
```

- `harness verify` recomputes digests from the tree it actually tested and writes
  them atomically with the result. On green it also writes `oracle-last-green.json`
  and sets plan `status = "verified"`. On red it writes the red verdict, demotes
  `status` `verified → in-progress`, and leaves `oracle-last-green.json` intact.
- **`"c_asked_first": true`** (since 2026-12-22, at the end of the record; absent, never `false`,
  in an older one): this judge asks the C before it blames the Rust for a failure with the memory
  checker on ("The builds with the memory checker", below), so such a failure is the Rust's. Every
  verdict of a piece judged by a test program carries it, `attempt-verdict.json` too; the piece
  holding `main` has no such checks and never does.
- `verify` refuses to run (exit 1) when the unit's plan `source_hash` no longer
  matches the working tree — re-plan first.
- Verdict files are authoritative over the plan `status` field; `harness state
  status` flags contradictions in both directions: a done-claiming status
  (`verified`/`merged`) without fresh green evidence, and fresh green evidence
  the status never absorbed. `verify` never auto-demotes a `merged` unit — a red
  on merged is surfaced loudly for a human.
- `oracle-latest.md` is a human rendering of the same record (no timestamps); run
  logs with wall-clock time live in the gitignored build dir.

## harness.toml (committed, per-target root)

The folder form (`schema_version = 1`). A mapped tool's `harness.toml` lives at
`migration/tools/<id>/` and may use the file-list form (`schema_version = 2`): see "Mapped
tools" at the end; the file is read version first.

```toml
schema_version = 1

[target]
name = "zopfli"
source_dir = "src/zopfli"

[oracle]
# core-owned; the c-abi-differential kind needs all three of these tools
allowlist = ["cc", "cargo", "rustc"]
# all other keys are owned by the oracle kind, e.g.:
extra_link_args = ["-lm"]
```

(`[state]` profiles from the briefing §14.2 are design-recorded, implementation
deferred until artifact-writing code exists.)

## CLI contract

Subcommands, flags, and exit codes are append-only stable within a major version.
Human stdout is NOT a contract — machine consumers read the ledger files.

- `harness scan [--target DIR]` — regenerate facts.jsonl. Its walk of `source_dir` (harness-core's
  confined walk, shared with the cockpit's tree and the features mirror) descends real folders
  only: a folder whose name starts with a dot is skipped at any depth; a file reached through a
  link inside `source_dir` is scanned once, under its path with no link in it; a link out of
  `source_dir`, a dangling link, a link into a skipped folder and a FIFO or device are never
  read. A folder it cannot read fails the scan. A tool in the file-list form has no
  `source_dir`: its scan reads the listed files (see "Every reader reads the file-list form",
  under "harness.toml, file-list form").
- `harness allow [<UNIT> [environment|signals]] [--yes|--take-back] [--target DIR] [--tool ID]` — what
  a piece's Rust may do only with the person's yes ("What the person allows"); without
  `--yes` it only shows.
- `harness plan [--target DIR]` — reconcile plan.toml against facts. Refuses
  (exit 1) when facts.jsonl is stale vs the tree — run `harness scan` first — and
  validates the reconciled plan (order, deps, ids) *before* writing it to disk.
- `harness verify <UNIT> [--target DIR]` — run the unit's oracle; write verdict;
  update status. A crash or build failure of the migration candidate is a red
  verdict (evidence), not a harness error.
- `harness verify --behind [--target DIR]` — `verify` on every piece in Rust whose check is
  not yet made on the program as it stands, in plan order: a piece whose Rust is accepted
  (verified or merged, its crate present) and either its features coverage is behind (what
  `state status` prints as `features=behind(…)`) for reasons other than `skipped` alone (a skip
  comes back on the next verify, so a re-check would never clear it), or its verdict, green or
  red, is out of date only for reasons a re-check clears with no model
  (`harness_core::status::UnitReport::only_a_recheck_is_due`: `source` once planned again,
  `driver`, `exports`, `configuration`, `dependencies`, `single-run`, `memory-checker`, `file-paths`,
  `not-judged`; a replaced test program
  since 2026-12-21; never `rust-crate`, which is the person's to settle). The second needs no
  features file, so `--behind` works in a project without one. Each piece's verify is exactly
  `harness verify <UNIT>`, preceded by `verify: <unit> (1 of 3)` and `verify: taken because its
  test program was replaced since it was last checked` (every reason, in the status line's
  words; `your features are not all checked on it as the program stands` names the program's cut
  files when `program` is among the reasons, since a verdict from before 2026-12-21 is behind
  once after a cut). Parts of a cut file that are out of date are refused before the first
  piece. At the first piece that does not end GREEN it stops, with that
  verify's own exit code (or its error), after `verify: stopped at <unit> — 2 pieces not
  re-checked` (`— it was the last piece to re-check` when none is left); all green ends with
  `verify: 3 pieces re-checked on the program as it stands — all green` (`1 piece … — green`),
  exit 0. A piece re-checked whose test program's own check does not count is followed by
  `verify: u-a still needs this: its test program is out of date: <why>; <what to do>`. A piece
  that would not be checked at all (its Rust does what waits for the person's
  yes, or its test program looks at none of the signals it was allowed: "What the person allows")
  is passed over and the others are checked; at the end `verify: passed over: <why, with its
  command>` for each. Such a line also says when the piece's C changed since it was planned, with
  `harness scan` and `harness plan`. A piece in Rust no re-check alone helps is never taken, and
  is named after them: `verify: 1 piece in Rust needs something else first:`, then
  `verify:   u-b — <why, and the command>` (its Rust was edited, its test program is gone or its
  check does not count). The last line, with pieces passed over: `verify: 1 piece not checked:
  each line above says what it waits for` (`… not checked on the program as it stands: …` when no
  other was behind). While any piece is passed over, left, or still needs something, the command
  exits 1, whatever the others did (a piece that did not end GREEN gives its own exit): such a run
  is never a clean one. Nothing to re-check: `verify: every piece in Rust is checked on the
  program as it stands — nothing to do`, exit 0; or, when only such pieces are left, `verify: no
  piece in Rust is waiting for a re-check alone` and their lines, exit 1. `harness run` and
  `harness build` read the same list: they name `harness verify --behind` for the pieces it would
  check, and, after `1 piece in Rust cannot be checked again yet:`, each one it would pass over
  with its own command. UNIT and `--behind` together, or neither (nor `--made-elsewhere`), is a
  usage error (exit 2). With `--json` the stream is each verify's usual events, one after the other
  (their `check` and `verdict` events carry `unit`), between one header and one result;
  the lines above are `message` events.
- `harness verify --made-elsewhere [--target DIR]` — `verify` on every piece whose verdict was
  made elsewhere (written before the person adopted the folder: what `state status` marks
  `made-elsewhere`, below under "Made elsewhere"), in plan order. Each piece's verify is exactly
  `harness verify <UNIT>`, preceded by `verify: <unit> (1 of 3)`. Unlike `--behind`, a piece
  that does not end GREEN does not stop the others: a red verdict is recorded as usual, and a
  verify that cannot run (a stale plan, say) is said as `verify: <unit> could not be checked:
  <why>` and counted as failed. It ends with one line: `verify: 18 pieces checked on this
  computer` (`1 piece …`), exit 0; or `verify: 17 of 18 pieces checked on this computer; u-x
  failed: `harness verify u-x` shows why` (several: `u-x, u-y and u-z failed: `harness verify
  <unit>` on each shows why`), with the first failing piece's own exit code (1 for one that
  could not run). Nothing made elsewhere: `verify: every check here was made in
  this folder on this computer: there is nothing to re-check`, exit 0. With a UNIT, or with `--behind`, it is a
  usage error (exit 2) that says what to type. With `--json` the stream is as `--behind`'s:
  each verify's usual events (their `check` and `verdict` events carry `unit`), the lines above
  as `message` events, between one header and one result; a verify that cannot run gives no
  `error` event (the run goes on), only its `message`.
- `harness inputs check [--target DIR]` — the all-C program and the program as it stands on
  many inputs, in every way it is run; writes `<ledger>/inputs-check.json`, changes no status
  or verdict; exit 10 when a run differs. See "Many real inputs" below.
- `harness own-tests init | run [--suite NAME] [--target DIR]` — the project's own test
  commands, as the person wrote them in `<ledger>/own-tests/suites.toml`, run with the all-C
  program, with a stand-in that only fails and with the program as it stands, each time in a
  fresh copy of the project and confined; writes `<ledger>/own-tests/report.json` and
  `logs/`, changes no status or verdict; exit 10 when a suite passes with the C and not as the
  program stands. See "`<ledger>/own-tests/`" below.
- `harness build --to DIR [--target DIR]` — the all-C program and the program as it stands,
  built as `inputs check` builds them, and each Rust piece's static library, written into a
  folder outside the project; compiles and links only, changes no status or verdict. See
  "`harness build --to`" below.
- `harness doctor` — a check-up of this computer; no target, no lock, nothing written; exit 1
  when something a migration needs is missing. See "`harness doctor`" at the end.
- `harness state status [--target DIR]` — the staleness detector: recomputes file
  hashes vs facts.jsonl, unit `source_hash` vs tree, verdict input digests vs tree;
  prints per-unit fresh/verified-but-stale/contradiction. A line on the last check on real
  inputs and one for each suite of the project's own tests: "What the status says of the two checks of
  the whole program".
- `--tool ID` beside `--target` on each of these (and every other subcommand that opens a
  target): the mapped tool `migration/tools/<ID>/` to open — see "Finding a target: `--target`
  and `--tool`". Without it, a project whose only target is one mapped tool opens that tool,
  and `state status` then starts "status: reading tool <id>, the project's only mapped tool
  (its ledger is migration/tools/<id>)".

Exit codes: `0` ok/green · `1` harness error (including stale-plan refusal) ·
`2` usage error (clap's own) · `10` oracle red. Pinned by integration test. On
SIGINT/SIGTERM/SIGHUP the harness kills every live sandboxed process group and then
terminates BY that signal (`code() == None`; shells report 130/143/129) — see "CLI
hardening" below.

## facts.db (never built)

Planned at M1 as a derived SQLite export of the facts for query consumers. It was never built:
no consumer has needed it (the detectors and harness-mcp read `facts.jsonl` and the other
ledger files directly), and no SQLite crate is in the workspace. `facts.jsonl` is the contract.

## Writer model (all observer surfaces)

| File | Writer | Regenerated? |
|---|---|---|
| `migration/observer/findings.jsonl` | `harness detect` only | Yes — pure function of (tree, detector suite) |
| `migration/observer/annotations.jsonl` | humans/oracle via append | Never — human-owned evidence |
| `migration/observer/triage.jsonl` | `harness observe` only | On re-triage |
| `migration/observer/reviews.jsonl` | humans via `harness review` | Never |
| `migration/observer/observations.md` | render step of `observe` | Always — never hand-edited |
| `migration/observer/traces/` (gitignored) | adapters | May contain source (§12.3) |

## findings.jsonl

Header: `{"k":"header","schema":"ruharness-findings","schema_version":1,"detector_suite":"c-treesitter-v1","facts_hash":"blake3:..."}`
(`facts_hash` = file-set hash over the facts file records; `detect` refuses when facts
are stale vs the tree, like `plan`.)

Finding records, sort key (file, id):
```json
{"k":"finding","id":"f-<16hex>","detector":"macros","category":"macro-statement-body",
 "severity":"high","blocker":false,"human_mandatory":false,
 "file":"src/zopfli/util.h","file_hash":"blake3:...","span":[135,144],"occurrence":0,
 "message":"function-like macro with statement body and embedded allocation",
 "evidence":"#define ZOPFLI_APPEND_DATA(...)"}
```
- **`id` is content-keyed, not position-keyed**: `f-` + first 16 hex of
  blake3(`detector` ‖ NUL ‖ `category` ‖ NUL ‖ `file` ‖ NUL ‖ blake3-hex of the exact
  spanned source bytes ‖ NUL ‖ `occurrence`), where `occurrence` is the 0-based index
  among findings in the same file with identical (detector, category, spanned-bytes).
  Line shifts from unrelated edits and message rewording do NOT change ids; `span` is
  display data (1-based, end-inclusive, for every detector group).
- **Identity bytes per detector group.** "Spanned source bytes" means the flagged
  node's exact byte range for tree-driven groups (`macros`, `layout`, `fn-pointer`,
  `global`, `variadic`). Groups derived from the fact graph rather than a syntax
  node key on canonical identifiers instead: `nonlocal`/`concurrency` hash
  `callee ‖ NUL ‖ caller-canonical-id`, `alloc` hashes the function's canonical
  symbol id. Either way the id is independent of line position and message text.
- `file_hash` = the file's content hash at detect time. `observe` refuses (exit 1)
  when any finding's `file_hash` mismatches the current tree — run `harness detect`.
- `category` is an **open** enum, but behavior travels on the record: `blocker` and
  `human_mandatory` are set by the detector; readers obey the flags, never a
  category list (unknown categories are therefore fail-safe).
- No plan-derived fields: unit attribution happens at observe/render time via
  plan.toml + the facts include-closure. There are no unit-risk records here.

## annotations.jsonl (human/oracle findings the detectors cannot produce)

Same record shape as findings with `detector` = `"human"` or `"oracle"`, ids keyed the
same way. Appended, never regenerated; exempt from LLM triage (implicitly confirmed);
consumed by risk scoring (e.g. `ub-reliance`) and rendering. M0's two oracle-found
hazards (comparator UB, `maxbits ≤ 15`) are the founding entries.

## Risk score (computed at render time — never committed as records)

Deterministic pure function of (findings + annotations + facts + plan), v1: capped
weighted sum with **fixed absolute normalization caps** (documented in DECISIONS.md;
score churn from re-normalization is forbidden). Signals: pointer-density proxy 25%,
size×coupling 30%, UB/impl-defined (annotations + bitfield/union findings) 20%,
macro+global 15%, alloc 10%. Any finding with `blocker:true` pins the unit score to
≥90. A `dismiss` verdict removes a finding's weight **only after** a human
`uphold-dismiss` review exists; until then scores are computed with the finding
counted (asymmetric authority).

## triage.jsonl

Header: `{"k":"header","schema":"ruharness-triage","schema_version":1}` — no
provider/model/usage here (they are run metadata, recorded in the gitignored traces;
canonical bytes must not depend on which adapter ran).

Verdict records, sort key (finding): one verdict per finding (shared-header findings
are triaged once and joined into every affected unit at render time):
```json
{"k":"verdict","finding":"f-...","content_hash":"blake3:...","verdict":"confirm",
 "confidence":"high","rationale":"...","evidence":["src/zopfli/lz77.c:120-133"]}
```
- `content_hash` is **computed by the harness** (the model's echo is validated for
  pairing, then discarded): blake3 over `system_prompt_hash` ‖ NUL ‖ sorted batch
  finding-id list (comma-joined) ‖ NUL ‖ the finding's canonical JSONL line ‖ NUL ‖
  the exact slice bytes sent. It binds the verdict to the batch and slice actually
  serialized; it is a mispairing/staleness detector, not a proof of model behavior.
- `verdict`: `confirm | dismiss | uncertain` (closed). `confidence`:
  `high | medium | low` (closed).
- Verdicts whose finding id no longer exists in findings.jsonl render as
  **stale — re-triage**, never silently dropped.

## reviews.jsonl (human-owned)

Appended by `harness review <finding-id> (--uphold-dismiss | --reinstate) [--note ..]`:
```json
{"k":"review","finding":"f-...","action":"uphold-dismiss","note":"..."}
```
Discharges human-mandatory flags and unlocks score exclusion for dismissals.

## Triage call contract (injection posture, §12.1)

- One call per batch; batches group findings by owning unit (file-owner via plan;
  files owned by no unit form the `shared` batch), ≤10 findings per call, split
  preserving canonical order. Order within a call: sort by
  blake3(batch-key ‖ finding-id) — RNG-free; a recorded tradeoff: deterministic
  replay over position-bias mitigation.
- The prompt's trusted region contains ONLY harness-generated text: role, taxonomy,
  adjudication criteria, zero-authority policy, output schema, and per-finding
  metadata limited to id/category/severity/span/content_hash (never `message` or
  `evidence`, which embed source text).
- Source slices (span ±10 lines, ≤120 lines) are JSON-string-encoded with `<`
  escaped as the JSON escape `\u003c` (backslash-u-003c), wrapped in nonce delimiters
  `<c_source_<12hex> id="f-..." trust="untrusted">` where the nonce is the first
  12 hex of the request's content hash — deterministic for replay, not forgeable
  from inside a slice.
- Responses are validated: exactly the requested finding ids, closed-enum fields,
  content-hash echo match; rationale must be single-line (control characters
  rejected, ≤2000 chars) and every evidence entry must match `file:start-end`;
  one retry with the error appended (live), hard error (replay/external). A
  trace pair is recorded only after validation succeeds, under the ORIGINAL
  request's key (so a live run that needed its retry still replays). Trace files
  are keyed by the first 8 hex of blake3 over the canonical JSON of the
  `CompletionRequest`: `<8hex>.{request,response}.json` — any change to the
  request (findings, slices, prompt text) yields a new key, so stale traces never
  match. Findings are validated before prompt assembly (id `^f-[0-9a-f]{16}$`,
  category/severity `^[a-z0-9-]+$`, clean relative file path) so the trusted
  region can only ever carry harness-shaped text. The live provider's
  `api_key_env` must start with `ANTHROPIC_` — the target's `harness.toml` is
  hostile input and must not be able to name an unrelated secret.

## observations.md (rendered)

Deterministic render (no timestamps): units ranked by risk score; per unit: score +
signal breakdown, findings affecting it (via include closure) with verdicts,
unresolved human-mandatory items, stale verdicts, ordering implications; standing
caveats (categories the detector suite cannot cover: pointer arithmetic, type
punning, aliasing, indirect-call resolution — libclang-frontend material). Render
fails (exit 1) unless every current finding has a verdict or is an annotation —
stage-2 done-criterion, enforced.

## CLI additions

- `harness detect [--target DIR]` — regenerate findings.jsonl (refuses on stale facts).
- `harness observe [--target DIR]` — triage + render (refuses on stale findings;
  in `external` provider mode with missing responses: writes request files, exit 1
  with "awaiting N response(s)").
- `harness review <FINDING> (--uphold-dismiss|--reinstate) [--note S] [--target DIR]`.
- `harness sync-runtime [--target DIR] [--tool ID] [--check]` — managed AGENTS.md block
  (§14.3), one per target ("Mapped tools" below); `--check` exits 1 when regeneration would
  change the block.

## harness.toml [llm]

```toml
[llm]
provider = "external"        # external | anthropic | replay
model = "claude-sonnet-5"    # Tier-2 default for observer triage (briefing §16)
max_tokens = 8192
api_key_env = "ANTHROPIC_API_KEY"
```

---

# M3 additions: executor + provider profiles (v1)

Reviewed by a 3-lens adversarial design panel 2026-09-19 (security lens verdict was
"flawed": three blockers — link-arg injection, plan-field path traversal, symbol
shadowing forging green — all fixed below).

## Trust boundaries

- **A ledger made elsewhere is not trusted until the person adopts it** on this computer
  (below, "Adoption of a ledger made elsewhere"): every command that opens a ledger — the
  CLI, the cockpit's read model, harness-mcp — refuses one whose root is not listed in the
  per-computer adoption file with the token the project holds; harness-mcp never adopts.
- **Target-owned files are hostile input**: `harness.toml`, `plan.toml`, all C source,
  and the differential driver. Consequences, all enforced in code:
  - Plan `id` and `[unit.oracle] rust_crate` must be single clean path segments
    (`^[A-Za-z0-9][A-Za-z0-9._-]*$`); `files`, `driver`, `replaces` must be clean
    relative paths (no `..`, not rooted, no control characters). Validated at plan
    load; every write/copy destination is additionally checked to be inside
    `migration/units/<id>/` after canonicalization.
  - `[oracle] extra_link_args` accepts ONLY `-l<name>` (`^-l[A-Za-z0-9_+.-]+$`).
  - Provider endpoints and credentials never come from the target. `harness.toml`
    names a **provider profile** and a model string; profiles live in USER-level
    config (`$RUHARNESS_PROVIDERS`, else `~/.config/ruharness/providers.toml`). The CLI
    never loads a target-local `.env`; the model string is only ever placed in the
    request body, never in a URL or header.
- **Model output is untrusted code.** The harness owns the candidate's `Cargo.toml`
  (no dependencies, no build script, `panic = "abort"`, empty `[workspace]`, a Rust library
  only, `crate-type = ["rlib"]`: the judge asks cargo for the static library C links, `cargo rustc
  --crate-type staticlib`, so the program crate builds none of the pieces it takes; a piece
  written before 2026-12-18 keeps its `["staticlib", "rlib"]` and is built with `cargo build` as
  before, its crate never rewritten, so an older project keeps those extra copies until its
  pieces are written again; a replay of an attempt recorded then is judged on that manifest) and
  `src/lib.rs`:
  ```rust
  #![deny(unsafe_code)]
  #[forbid(unsafe_code)] mod logic;
  #[allow(unsafe_code)] mod ffi;
  ```
  so the compiler confines `unsafe` to `ffi.rs`. The model emits exactly
  `src/logic.rs` and `src/ffi.rs` (allowlist lookup, never path sanitization).
  Security boundaries are: the compiler-enforced lint structure, the **symbol-set
  check**, and the sandbox. The textual deny-scan is *quality feedback only*. *Since
  2026-12-16* it lets `std::process::abort` through for every piece (the system prompt's
  one exception to its ban on `std::process`: where the C calls `abort()`), written as a
  path, a `use` of it or a group of nothing but it — for a try whose first request carried
  that exception; a try asked before it is screened again as it was. A C function that is
  static in the unit and handed out by address may be a private `unsafe extern "C" fn` of
  `ffi.rs` without `#[no_mangle]` (the system prompt says so); no screen rule refuses it.
- **A piece with the file grant** (its C opens files: the `fs` class of
  `harness_core::grants`, the one list the prompt, the deny-scan and `capabilities`
  read; DECISIONS 2026-11-28) has one file more and one `lib.rs` line more, both
  harness-owned and the same text in every such piece (`harness_llm::SYS_RS`,
  `CANDIDATE_LIB_RS_WITH_SYS`): `src/sys.rs`, safe functions over C's own library for
  what the C around the piece shares (stdout, stdin, moving within stdout as `fseek`
  does, `exit`, the processor clock, `strerror`), and `#[allow(unsafe_code)] mod sys;`.
  The module exports nothing (no `#[no_mangle]`), so the symbol-set check is unchanged;
  its imports are C library names of no capability class except `clock` (`time`,
  granted only when the C calls it). The
  file is written with the candidate, hashed with it (`candidate_digest` and the
  `rust_crate` digest cover every file under `src/`), promoted with it. A reply holding
  a `src/sys.rs` block or a `mod sys` of its own is refused by the deny-scan. The
  harness owns `src/sys.rs`, so the harness writes it, and nothing is refused because a
  crate holds an older harness-written copy: every new try and every hand edit gets the
  current text; the judge builds an accepted crate's own copy as it is and never compares
  it with the current text; a replay of a recorded attempt is judged on the copy in that
  attempt's candidate when its digest is one of the texts the harness wrote before
  (`PAST_SYS_RS_DIGESTS`, to which each outgoing text's digest is added when the module
  changes), else on the current text (an edited copy is never built; the replay then
  diverges). The `[FILES]` prompt tells the model to answer blocked, naming the C call,
  when the C does something to stdout or stdin the module has no function for. A piece
  without the grant keeps the four files and the three-line `lib.rs` above, byte for
  byte. A piece whose C uses a class the rules cannot grant (`process`, `net`, `env` but
  for `getenv`, `signal` but for `signal` and `raise`, `dl`, `syscall`) is refused by `migrate` and `gen-driver` before any request
  (`grants::cannot_move_refusal`: "<unit> stays in C for now: its C … — nothing else is
  affected").
- **What the person allows** (2026-12-21; `harness_core::allowed`; additive): two things follow
  not from the C alone but from a yes, because the checks see only part of them: reading the
  program's environment (`getenv`, `environment`) and handling signals (`signal` and `raise`,
  `signals`: the next item). `harness allow [<UNIT> [environment|signals]] [--target] [--tool]`
  shows which pieces need one, or for one piece what the yes means, with the variables its
  text names (a `getenv` of a quoted text, or of a macro that is one, in the unit's files or
  the project's files they include), and records nothing; `--yes` records the yes on this
  computer (a `[[yes]]` of the adoption file, `adopt::say_yes`) and writes the unit's
  `allowed = ["environment"]` into the plan, then names the piece's next command; `--take-back`
  takes both out. **A yes counts only where it was said** (`allowed::standing`): a plan that holds
  the key without this computer's record (an adopted folder, a pulled change, a second checkout)
  is refused as one with no yes is, with "the plan says this was allowed, but no yes of yours is
  recorded on this computer"; `--adopt` names each such piece that is not set aside ("adopt:
  <unit>: the plan says … It asks you again: `harness allow …`", signals' after "no test ever sends a
  signal; "), the cockpit's dialog too. A yes
  is one piece's: a piece replaced by the parts of its file, or by the pieces of a call circle,
  takes it along (`plan`: "unit <unit>: the yes it had (signals) was for its C as one piece and went
  with it. A piece cut out of it whose C does that stays in C until you allow it too"). **A part's
  yes is for the text the part had** (2026-12-22; `cut::text_of_parts`, the `[[yes]]`'s `text`): a
  cut made again can move other functions into the part, and nobody was asked about those. It counts
  only while the part's text is the one it was said for; a new cut that leaves the text alone keeps
  it, wherever in the file its lines now stand (a header it includes is not its text, and an edit of
  one changes no yes, as for any other piece). When the text is another, `harness plan`
  takes the yes out of the plan and out of this computer's record and prints "unit <unit>: the yes
  it had (signals) was for its C as it was then, and its C is another now that its file was cut
  again. It stays in C until you allow it too" (accepted Rust: "Its Rust stays in use, and while it
  does that too it is not checked again until you allow it"; nothing of it is written again). Before that plan is made
  the refusals say "you allowed this for its C as it was then, before
  its file was cut again, and that yes does not cover its C as it is now". A part's yes from before
  2026-12-22 has no text and counts no more: "… was recorded before the harness kept which C a yes
  to a part of a file was for, so you are asked once more". A piece whose files are none of the
  target's any more asks nothing and is allowed nothing (`allowed::needed`). Where something no yes covers keeps the
  piece in C (`grants::held_whatever_is_allowed`: another call of a refused class, or
  `boundary = true`), `harness allow` says that first, records nothing and exits 1 with `--yes`.
  A piece already in Rust (`verified`, `merged`) is never said to stay in C: one whose C handles
  signals and that nobody was asked about is changed as before, its line saying that nothing of
  its signals was compared; `verify` of a piece whose Rust does something that waits for a yes,
  whose test program is from before its signals were allowed, or whose test program a person wrote
  and never names `ruharness_signal_record` once they are, is refused before anything runs
  and its verdict and status stay (`allowed::stops_a_check`; the refusal says which, and what to
  do: a program written by hand is never replaced by `gen-driver`, so the call is written in by
  hand). Accepted Rust stays in use whatever is allowed now: the crate of the piece holding `main`
  keeps its `src/sys.rs` in `build`, `inputs check` and `export`, and none of its files is written
  again for lack of a yes; a crate that is not the accepted one and holds that file without a yes is
  refused, naming the yes, before anything is written. What is asked of such a crate is what its own
  Rust calls, one permission at a time (`worth_knowing::needs_a_yes`), never which functions the file
  holds: a yes to the environment is none to signals. Where its C does not do that either, no yes
  would help, and the judge's verdict is red with the one check `capabilities` ("its Rust … (`set_signal`
  at ffi.rs:12), and its C does not: …"), the crate not built; `verify` asks the accepted crate that
  too, and writes nothing of it. For the piece holding `main` this reads the Rust's text and nothing
  reads the compiled program after it, so it errs on the side of asking: the names count and not the
  calls (`env_var`, `set_signal`; `raise` through `sys` or another name for it; `use crate::sys::*`
  is both), in every file but the harness's own (`main.rs` is one: it is written again before
  every build). `link_name`, a `path` attribute or `include!` in that Rust is red the same way, since each
  can hide what it does from this reading. A try whose Rust does what waits for a yes is not accepted, by
  `promote` (`--replace` too) or by `migrate`: "try <attempt> of <unit> was not accepted, and nothing
  changed: its Rust …", exit 1; the cockpit greys its Accept or Go back with that reason. Only that key of
  that unit changes: no map, scan or plan is made again, no verdict and no other unit moves.
  Refused: a word that is no permission, a permission the unit's C does not need. A word the
  harness does not know in `allowed` refuses the plan. It is no act of the chat nor of the
  agent server. Without the yes `migrate`, `gen-driver` and `harness run` leave the piece out
  before any request ("<unit> stays in C until you allow what its C does: it reads the
  program's environment (getenv). `harness allow <unit> environment …` shows what that means
  and what the checks see of it — nothing else is affected"). With it `capabilities` lets the
  piece's Rust import `getenv` and no other name of the class, `src/sys.rs` serves it
  (`env_var(&CStr) -> Option<CString>`, a copy), and `std::env` stays refused in a reply.
  `state status` prints one line under a unit that needs one, `status:   <what waits, or what
  was allowed and what is compared of it>`; its `unit` event and `UnitReport` carry the lines
  as `permissions` (absent when none). `project accept` and `plan` say it too.
- **Signals, once allowed** (2026-12-21; additive). `raise` moved from the class `process` to
  `signal`, which is one of the classes the rules cannot grant but for those two names;
  `sigaction`, the masks, `sigwait`, `alarm`, `setitimer` and the rest of the class stay refused
  ("changes how signals reach it (…)"), as `kill` and `_exit` do in `process`. With the yes the
  piece's `src/sys.rs` serves `signal` (`SignalAction`, `set_signal`), `raise`, and, beside one of
  them only, `backtrace` and `backtrace_symbols` (`stack_lines`), which nothing ever refused. A
  unit whose entry has `boundary = true` is refused while it has it: that check handles signals
  itself.
  **No run is ever sent a signal.** In every build of such a unit's TEST program, C-linked and
  Rust-linked, and in no other build, the file the harness always links (`stdout_by_line`) also
  holds a stand-in (`crates/harness-oracle/src/signals/ruharness_signals.c`) that defines `signal`
  and `raise`: it installs and sends nothing and writes each call down. The test program may call
  three functions of it (`driver_calls::DRIVER_SIGNAL_CALLS`), which it declares itself:
  `const char *ruharness_signal_record(void)` (the calls since it was last asked, one line each:
  `signal 2 handler 1`, `signal 2 default`, `signal 13 ignore`, `signal 9 refused`, `raise 6`, at
  most 16 KiB, then `and more`), `int ruharness_signal_arrives(int)` (calls the handler set for a
  signal; 0 where none is) and `void ruharness_signal_arrives_when_set(int)` (calls the next one as
  it is set). `driver-shape` refuses one that never names the first. The stand-in defines `exit`
  too: from a handler it called, it prints `the handler ended the program with exit status N` on
  stdout and ends the run with 0. `sanitizers-rust` runs both sides once more with
  `RUHARNESS_SIGNALS=off` (nothing written down, no handler called) when the Rust did not match
  under the checker, ended well and without a report there, and the C linked in prints otherwise
  under the checker than plainly; when those two match, that is a pass. It says so in its detail,
  after `asan+ubsan clean with the Rust linked; `: "the C handles signals differently when built
  with the memory checker, so what the Rust does with them was not compared in this check; it ran
  there all the same, and no memory fault was reported"
  (`worth_knowing::NOT_COMPARED_UNDER_THE_CHECKER`), and the note under worth knowing says it.
  When those two differ as well, the difference is another one (a size the checker makes larger,
  say): the first two runs are judged, and the red is theirs, in the words of any other piece. The
  request has `[DRIVER
  SIGNALS]`; the validation's and the verdict's `inputs.toolchain` hold `signals: calls written
  down, none sent`. A validation without it is out of date once the unit's signals are allowed
  (`grants::CheckedUnder`), as one from before the stream allowance is: `migrate` refuses it, the
  cockpit reads it out of date, and `state status` adds `test-program=out-of-date(made before
  signals were compared; <the command that asks for a new one>)` (the report's `test_program_before_signals`, omitted when false). The
  piece holding `main` has no test program: nothing of its signals is
  compared, and its card, its status line and its request say so. A Rust that calls `set_signal`
  or `sys::raise` is worth knowing (`Kind::HandlesSignals`, never revised), in the export's README
  too.
- **What a piece's C calls in C's library** (2026-12-21): its Rust may reach too, through
  safe items of the same `src/sys.rs` (`harness_llm::SYS_RS`, its text since then in
  `crates/harness-llm/src/harness_files/sys.rs`, compiled and run for real by
  `crates/harness-oracle/tests/library_piece.rs`). Beside the nine items the file grant
  always had (`grants::FILE_GRANT_ITEMS`), the module holds `Stream` (a C `FILE *` that
  crosses the piece's C interface, held by its address: made in `ffi.rs` with the one
  `pub unsafe fn`, `Stream::from_raw`, as often as C passes the pointer, given back with
  `as_raw`; neither `Copy` nor `Clone`, every method takes `&self` but `close`, which takes
  the stream, so safe code cannot use one it closed; `read`, `read_byte`,
  `write`, `flush`, `seek`, `position`, `at_end`, `failed`, `clear_error`, `descriptor`,
  `set_buffering`, `close`, `is_standard_input`/`_output`/`_error`), `SeekFrom`,
  `Buffering`, `standard_input`/`_output`/`_error`, `open_stream`, `stream_on_descriptor`,
  `is_terminal`, `errno`, `set_errno`, `set_file_times`, `now_seconds`, `print_error` and,
  on Apple's systems only, `system_number`. `grants::LIBRARY_NAMES` lists the C names they
  stand for, each with its items: `fopen fdopen fclose fread fgetc getc fwrite fflush fseek
  fseeko ftell ftello feof ferror clearerr fileno setvbuf getchar isatty utime time clock
  sysctlbyname errno strerror perror exit getenv signal raise
  backtrace backtrace_symbols`. `grants::library_calls` = the names the unit
  uses (its files' unresolved refs and its plan's `built_calls`), in that order; none when
  other sections serve them all: a stream-reading function the scan sees called is
  `[STREAMS]`'s; an `fwrite` it sees called is `[STDOUT]`'s for a unit without the file
  grant; with the grant, `fopen` and the nine items are `[FILES]`'s. An `fwrite` only
  `built_calls` shows is mostly the compiler's own (it makes one of an `fprintf` or `fputs`
  of a constant text), so it is never the reason for the section and is named only beside
  another call that works on a stream. `grants::sys_module` =
  the file grant or any such name: that unit's new candidate gets `src/sys.rs` and the `mod
  sys;` line; the piece holding `main` only for a name a permission covers
  (`grants::program_library_calls`: the rest it asks of std). Its request gets a pinned `[C LIBRARY]`
  section after `[STREAMS]`, before `[TABLES]`: the names, how `crate::sys` reaches them,
  exactly the items that stand for them (read from the module's text; with the file grant,
  only those `[FILES]` does not list, whose text is unchanged; with any item on a stream,
  also `Stream`, `from_raw`, `as_raw` and the three standard streams, since C compares
  streams with `stdin` without a call), the rules, and the answer blocked naming the call
  when C's library is asked for something no section covers. A unit without such a name
  keeps its request and its crate byte for byte. A reply holding a `src/sys.rs` block or a
  `mod sys` of its own is refused, as with the file grant; `ffi.rs` may declare only what
  it could before. The judge needed nothing new: the names are in no capability class, but
  for `fopen` and `fdopen` (`fs`) and `time` and `clock` (`time`), which stay refused unless
  the piece's C calls one of that class. **Attempts recorded before the section stay as they
  are**, as for the memory grant below: a replay for a unit without the file grant builds
  the module only when the recorded first request holds `[C LIBRARY]`, and a hand edit on a
  crate without the `mod sys;` line (or, with no `lib.rs`, on a crate in use that holds no
  `src/sys.rs`) is judged without it.
- **A piece with the memory grant** (version 2 of the grants, DECISIONS 2026-12-15, "The
  memory module, proved by hand": its C takes memory from C's allocator or gives memory
  back to it — `grants::memory_calls`, the unit's files' unresolved refs and its plan's
  `built_calls`, a `$…` suffix stripped, of `malloc calloc realloc free strdup strndup` in that order;
  `grants::memory_grant` = any; no capability class of the judge, so `capabilities` never
  refuses them; never the piece holding `main`) has one file more and one `lib.rs` line
  more, both harness-owned and the same text in every such piece: `src/cmem.rs`
  (`harness_llm::CMEM_PATH`, text `harness_llm::CMEM_RS`, kept in
  `crates/harness-llm/src/harness_files/cmem.rs` and compiled and exercised by
  `crates/harness-llm/tests/cmem_module.rs`): C's `malloc`, `calloc`, `realloc` and `free`
  declared once, and safe items over them (`AllocFn`, `FreeFn`, `Allocator`, `Block`,
  `place`, `CText`, `Released`, `finish`, `release_text`) for memory that crosses the
  piece's C interface; and `#[allow(unsafe_code)] mod cmem;` (`CMEM_LIB_LINE`), after
  `mod sys;` when both grants hold, before `mod tables;`. `unsafe` is then allowed in
  three places of such a crate: `ffi.rs`, `sys.rs` when it has one, and `cmem.rs`;
  `logic.rs` still forbids it, but it decides which blocks a call gives back (it lists
  them in a `cmem::Released` that `ffi.rs` hands to `cmem::finish`), and the one
  `cmem::release_text` is a safe function that releases — the compiler cannot check
  those choices. The module exports nothing and imports only C's allocator, so the
  symbol-set check is unchanged. The file is written, hashed and promoted with the
  candidate like `src/sys.rs`. The request gets a pinned `[MEMORY]` section after
  `[STDOUT]`/`[FILES]`, before `[STREAMS]`: the calls found, the module's public items
  (`harness_llm::cmem_items`, read from its text), who releases what, and the rules of the
  frozen system prompt it lifts for this unit (a wrapper may call `cmem::finish` around
  its call into `crate::logic` and convert a C string with `CText::from_raw`; a `pub
  fn` of `logic.rs` may return `(value, cmem::Released)`). A reply holding a
  `src/cmem.rs` or `src/lib.rs` block, or a `mod cmem` of its own, is refused by the
  screen. **Attempts recorded before the grant stay as they are**: an attempt's shape is
  decided once, by its first request — a new attempt (a first translation, and a steer
  or revision whatever its seed holds) of a granted unit gets the module; a repair turn
  keeps its attempt's shape; a replay builds the module only when the recorded first
  request holds `[MEMORY]`, on the copy in that attempt's candidate when its digest is
  one the harness wrote before (`PAST_CMEM_RS_DIGESTS`; since 2026-12-16 it holds the
  first text's), else the current text — so an attempt recorded before the grant
  replays, verifies and promotes with its four files and three-line `lib.rs`, byte for
  byte (its first request is reported as drifted: HEAD would ask with `[MEMORY]`). A
  hand edit keeps the shape of the crate it was made on: a `lib.rs` without the `mod
  cmem;` line is judged without the module, and an edit with no `lib.rs` (the cockpit's
  holds only its two files) keeps the shape of the piece's crate in use — without the
  module when that crate is there and holds no `src/cmem.rs`. What is worth knowing of a piece's Rust is
  never read from the harness's own modules (`worth_knowing::HARNESS_MODULES`: `src/sys.rs`
  and `src/cmem.rs`, whose `into_raw` hands a block over with `mem::forget` by design). A
  piece without the grant gets byte for byte the requests and crate files it got before.
- *Since 2026-12-16 (the memory module's second version):* `src/cmem.rs` keeps every item
  of the first text and adds `C_MALLOC` and `C_FREE` (C's own `malloc` and `free` by
  address, for a table of allocation functions the C fills with them), `unsafe fn
  resize_raw(block, len)` (C's `realloc` on a pointer the C side hands in, for a wrapper in
  `ffi.rs` such as cmark's `xrealloc`), and `CText::len`, `CText::eq_bytes`,
  `CText::read_into` (a C string read without a new `Vec` each time). A `Released` keeps
  its first 4 blocks in place (a list of one block takes no memory) and the rest in pieces
  of 510 addresses, each dropped once `finish` has given its blocks back, so a long list
  never doubles one buffer (cJSON: a document of 200,000 items listed 1.4 million blocks).
  `[MEMORY]` gains three rule lines (a wrapper that hands its caller's pointer straight to
  `realloc` calls `cmem::resize_raw` beside its call into `crate::logic`, and a table of
  C's own functions holds `cmem::C_MALLOC` / `cmem::C_FREE`; reading C strings without a
  copy; C's allocator only through `cmem`, never `std::alloc`, `core::alloc` or
  `alloc::alloc`), and the lifted rules now let a wrapper call `cmem::resize_raw` too
  (fixture `migrate-translate-memory.txt`). The screen refuses, for a try asked with
  `[MEMORY]`, a `src/logic.rs` or `src/ffi.rs` whose code (not a comment or a string)
  names the path `std::alloc`, `core::alloc` or `alloc::alloc` (whitespace around `::`
  allowed), one hit per file: "<file>: `std::alloc` — this unit reaches C's allocator
  through crate::cmem only (cmem::resize_raw for a pointer the caller hands in to be
  resized, cmem::Released for one to be freed)" (`emission::rust_allocator_hits`). A
  grouped import counts as the path it stands for: in a `use` from `std`, `core` or `alloc`,
  a group item named exactly `alloc` (`use std::{ffi::c_void, alloc::{Layout, System}};`
  is `std::alloc`); a path reached through a renamed import (`use std as s;`) is out of
  its reach. A unit without the grant is not screened for it. **The screen is decided by
  the try's first request**, as the module is: only a try whose first request carried the
  rule line "- Reach C's allocator through cmem only: …" (`RUST_ALLOCATOR_RULE`, on a line
  of its own) is screened, live and on replay; a try recorded under the first `[MEMORY]`
  section replays, verifies and promotes exactly as it was recorded, whatever its reply
  uses (its first request is reported as drifted). A hand edit has no request and is
  screened. The
  first text's digest is kept in `PAST_CMEM_RS_DIGESTS` (an attempt recorded with it is
  replayed on it), and `harness_llm::is_harness_cmem_rs` counts either text as the
  harness's own: a hand edit holding the first text is not noted as an edited copy.
- *Since 2026-12-22:* **the Rust question says what holds for functions the caller hands
  over** (words only: no check, no file of the crate and no version changed). In the system
  prompt: a function pointer the C is handed is an `Option<unsafe extern "C" fn(...)>` with a
  `pub type` name in `src/ffi.rs`, which `src/logic.rs` writes by that name (the screen
  refuses the word `unsafe` anywhere in that file, a string and a longer name included, and
  the prompt now says so); only `src/ffi.rs` calls it, through a closure or a safe function
  handed to the logic. In `[MEMORY]`: the rule of one `cmem::Allocator` for the whole process
  is for an allocator whose two functions that take and give back a block take what `malloc` and
  `free` take and no more (a third beside them, its `realloc`, changes nothing); every other
  allocator of the caller's (those two take an address of the caller's as well, as zstd's
  `customAlloc(opaque, size)`, or a count and a size, or a file and a line), handed over with
  each object or installed for the whole process, is not served by `cmem`, so
  its types are mirrored and called in `src/ffi.rs`, and the order of the releases and the
  paths without memory are written by hand; and
  `cmem::Block` and `cmem::place` are lined up as C's `malloc` lines a block up and no more,
  with the lines to use for more (`harness_llm::ALIGNED_BLOCK_FORM`). Rust written that way is
  built, screened and judged in harness-oracle's `tests/caller_functions.rs`. Every request's
  text, so its key, changed (every `migrate-…` prompt fixture).
- **A piece whose C has constant tables the harness carries** (2026-12-11) has one
  more harness-owned file, `src/tables.rs` (`harness_llm::TABLES_PATH`), and one more
  last `lib.rs` line, `#[forbid(unsafe_code)] mod tables;` (after `mod sys;` when both).
  The file is `harness_scan::tables_rs` of the tables, "format 1" (named in its first
  line): a header, `#![allow(dead_code)]`, then per table a doc line
  ``/// C: `static const <type> <name>[N]` (<file>:<line>)`` and
  `pub(crate) static <NAME>: [<rust type>; N] = [ … ];`, 12 values a line, printed from
  the parsed values (`0x` and upper-case hex digits when the C wrote hex, else decimal;
  `-N` when negative). The rule is `harness_scan::tables` (one place), over exactly the
  files the request shows (the unit's include closure); a table is carried only when
  every one of these holds, else it stays in the request as before:
  - its file parses with no error; the definition is a direct child of the file (not in
    a preprocessor block or a function);
  - its specifiers are exactly `static`, `const` and one type of the map (`unsigned
    char`/`uint8_t` → `u8`, `signed char`/`int8_t` → `i8`, `char` → `u8` only when every
    value is 0..=127, `unsigned short`/`uint16_t` → `u16`, `short`/`int16_t` → `i16`,
    `unsigned int`/`unsigned`/`uint32_t` → `u32`, `int`/`int32_t` → `i32`, `unsigned long
    long`/`uint64_t` → `u64`, `long long`/`int64_t` → `i64`; never `long`, `unsigned
    long`, `size_t`);
  - one one-dimensional array of a plain name, its size absent or a number equal to the
    count; a flat list of decimal, hex or octal integer literals (optional `u`/`l`
    suffixes), each optionally negated, comments allowed; every value in the Rust type's
    range; at least 512 values (`CARRIED_TABLE_MIN_VALUES`);
  - across the files: its upper-cased name unique among the candidates; no `#define` or
    `#undef` of its name, `static`, `const` or a word of its type; no `typedef` of a word
    of its type.

  The migrate request then shows the file's `[C SOURCE]` with the table's body replaced
  by ` /* N values not shown */ ` (`= { /* 2125 values not shown */ };`), and a pinned
  `[TABLES]` section after `[STDOUT]`/`[FILES]`/`[STREAMS]`/`[C LIBRARY]`: one line per table
  (`- crate::tables::<NAME>: [<ty>; N] (C: <declaration>, <file>) begins <first 6
  values>`) and the rule that the answer is still exactly `src/logic.rs` and
  `src/ffi.rs`. The test-program request shows the same elided `[C SOURCE]` and no
  `[TABLES]`. `unit_source` and the delimiter nonce stay over the raw bytes. A
  `src/tables.rs` block in an answer is ignored like any other path. The mutation step
  plants no mutant inside a carried table. A hand edit may hold a `tables.rs` equal to
  today's text (any other is refused) and either `lib.rs`. A piece without a carried
  table gets byte for byte the requests and crate files it got before.
- **A request too large to read** (2026-12-19, the zstd run: 8 of its 20 questions were
  626 to 859 KB, mostly headers the piece's build does not compile, and comments). The
  `[C SOURCE]` of both stages (test program and Rust, every turn) is built by
  `harness_llm::slim`. When its files hold at most `SLIM_ABOVE_BYTES` (200,000) bytes of
  their own text, nothing changes, byte for byte, and nothing is compiled. Above it, the
  files that are not the piece's own (`files` of its plan entry), its headers, are
  shortened in three levels, each only when the one before was not enough:
  1. *What this build compiles.* The compiler's directive pass over each of the piece's C
     files (`harness_oracle::directive_pass`: `cc -E -fdirectives-only -C` with the file's
     own flags and folders, in the sandbox, under `migration/build/<unit>/as-built/`) prints
     each file as the build reads it, with line markers. An `#if` branch nothing was
     printed from (inside branches something was) becomes one line `/* (N lines this build
     does not compile) */` (`1 line` for one); a header the build never reads becomes one
     such line; a stretch of nothing but blank lines, `#include`s and the `#if` lines around
     them is left as it is (an `#include` of a header already read prints nothing, compiled
     or not); the `#if`, `#else` and `#endif` lines of compiled branches stay. With several C files a branch stays when any of them
     compiles it. When the compiler refuses the pass, or its output does not name the
     piece's own C files, this step is skipped. Enough when the files are then at most the
     threshold.
  2. *Comments on what the piece names.* Comments in headers are left out (a line that
     held only comments goes, unless a backslash continues onto it; runs of blank lines
     become one), except those of a top-level item that declares a name the piece's own
     files use (outside their comments and strings) or one of its `symbols`. An item is a
     `#define` (its continued lines included), code up to its `;` at the top level, or a
     function up to its closing brace; its name is looked for in its head, or after the
     closing brace of its body (`typedef struct { … } NAME_t;`), never inside the body;
     parameters and initial values are not its name; `extern "C" {` is not an item. Its
     comments are those directly above it (ending on the line before, each starting its
     own line) and every one on its lines, the inside of its body included. The names grow
     by reach, until nothing is added: a type named in the fields of a kept struct or union,
     or as the target of a kept typedef (a name followed by a name or `*` there, keywords
     aside), is kept too, in any header (a function's parameters reach nothing). The
     comments of the piece's own functions' declarations (level 3) are kept too.
  3. *Comments on the piece's own functions only*, when the first request with level 2
     would be refused as too large to read (below): only those directly above or on the
     lines of a declaration of one of its `symbols` stay. Decided once from the first
     request, so every turn of the attempt, and every later run, asks the same.

  The section's first line then says, in plain words, which were done, and, whenever a
  header was shortened, that line numbers in compiler messages are those of the real files,
  not of this shortened text ("The headers are shortened (this piece's own files are shown
  whole): each stretch this build does not compile is replaced by a marker line; comments
  are kept only where they document something this piece's own files name. Line numbers
  …"). The piece's own files, and a header holding a table the harness carries, are never
  shortened. `unit_source` and the delimiter nonce stay over the raw bytes; the shortened
  text is a pure function of the files and the compiler's output.
  **Still too large**: when the provider's profile declares no `context_tokens`
  (`external`, the built-in `anthropic`, `replay`), a request estimated at more than
  `DEFAULT_MAX_QUESTION_TOKENS` (180,000) tokens, at three bytes a token as the context
  preflight estimates, is refused before anything is written (a repair turn's request
  closes its attempt, as the preflight does), in one sentence: "`<unit>` is too large to
  ask a model about: its question is about N tokens (N KB), more than the 180,000 a model
  can be asked to read; its largest files are … — split its C into smaller files and plan
  again, or write its Rust by hand (`harness override`)." (`harness_llm::is_too_large`).
  `gen-driver` and `migrate` then remove the trace folders they made; `harness run` says
  the piece was not moved, with that sentence. A profile that declares its window keeps
  the preflight below.
- **The build and the machine** (2026-12-19, the zstd run: seven writers asked whether
  `ZSTD_MULTITHREAD` was on, whether asserts were, and for which machine). Both requests
  (the test program's and the Rust's, every turn) carry `[BUILD AND MACHINE]` right before
  `[C SOURCE]` (`harness_llm::build_words`): the configuration's flags that change what the
  C means, in order (`-D`, `-U`, `-std=`, `-pthread`, the `-f` flags, `-include`; never a
  folder), or "no -D or -U settings of its own" for a folder target; whether `NDEBUG` ends
  up defined (the last `-D`/`-U` of it), so whether the `assert()` of `<assert.h>` checks,
  after the sentence that comes first since 2026-12-22: where the C or a header of its own
  defines `assert` itself, only that definition counts, and it may check nothing (zstd's does
  at its usual debug level). Those two sentences are for a request made without asking the
  compiler; with its answer (next entry) the request says what the compiled C holds instead; that the optimisation
  level is the harness's own (the build's `-O` named as not used) with `-ffp-contract=off`;
  and the machine: the project map's `toolchain.target` without its system's version
  (`arm64-apple-darwin27.0.0` reads `arm64-apple-darwin`,
  `harness_core::ledger::map_compiler_target`), else the harness's own processor and
  system, with the pointer size and byte order the harness is built for. Every request's text, so its key, changed once with it: an attempt
  waiting for an answer to the older text is asked again under a new id (the old question
  and its traces stay where they are), and a replay finds no attempt recorded before under
  the new key; no verdict and no validated test program goes out of date (neither reads
  the request).
- **What the request says a piece's C does comes from the build** (2026-12-21, the zstd run:
  a piece whose functions are all switched off was told that its C opens files). The facts and
  the plan read the source, every branch of every `#if`; they decide what a piece is allowed,
  as before, and nothing here changes a grant. What its Rust request *tells* comes from
  `harness_oracle::in_build` (`harness_core::in_build::InBuild`), which asks the C compiler, in
  the sandbox, under `migration/build/<unit>/in-build/` (made fresh), for each C file of the
  piece: `cc -E -dD` with exactly the file's own flags and folders, whose text
  `harness_scan::in_build` reads (the functions defined and declared, the macros and files of
  the project, the `static` and `inline` functions of headers that the piece's code reaches);
  then that text compiled twice and the undefined symbols of each object read: at `-O0
  -fno-builtin`, whose names are those the C itself uses (an optimiser makes an `fwrite` of an
  `fprintf`), and at the judge's own level, which drops a name that stands only in code the
  build proves is never reached. C's output functions and allocator, which an optimiser may
  exchange or take out, count from the first object alone. Nothing is linked or run. Section by
  section (`crates/harness-llm/src/uses.rs`):
  - `[FILES]`, `[MEMORY]`, `[THREADS]`: there exactly when the grant is held, as before. They name
    the calls the build makes; when it makes none, the section says so in one line, with the
    names the source has, and tells the writer to write nothing for them. The harness's module
    is in the crate all the same, so a grant's shape of crate does not change. (`[FILES]` keeps
    its rules on standard output, input and error when the C still uses C's streams.)
  - `[STDOUT]`, `[STREAMS]`: the calls the build makes, and only for a piece the facts already
    allowed them (what `ffi.rs` may declare is unchanged); left out when it makes none.
  - `[C LIBRARY]`: the names the build uses (`grants::library_calls_in_build`), with an output
    function reached only through a macro (zstd's `DISPLAY`) when nothing else says how to do
    it. A new attempt has the module exactly when its request has the section or the file grant.
  - `[STDERR]`: new; for a piece without `[FILES]` and `[STDOUT]` whose C writes to C's standard
    error through a macro: byte for byte. `[STDOUT]` and `[FILES]` say how to write there too,
    and since 2026-12-23 all three in the same words: `std::io::stderr()` with the write's
    result left alone; `eprint!` only for text that is always UTF-8 where a write cannot fail
    (it ends the program there); C's own stream (`sys::standard_error`) to hand on, to compare,
    or to write to where the C chose it among several.
  - `[NO PERMISSION]`: new; the calls of a refused class, or of the allocator, that the build
    makes and neither the facts nor the plan know, with the answer blocked naming them.
  - `[FUNCTIONS OF OTHER PIECES YOU MAY CALL]`: those the compiled files take from elsewhere; left
    out when there is none (it used to list all of them then). One the scan saw no call of stays
    in the section on what the C *uses* of other pieces, whose names were always the build's.
  - `[HELPERS WRITTEN IN HEADERS]`: the functions of headers the compiled text reaches (through a
    macro too, `ZSTD_isError` for `ERR_isError`), without one that only an `if (0)` calls. A
    head is the source's, or this build's when it has another variant (other parameters).
  - `[ABI CONTRACT]`: the "not compiled in this build" list leaves out what the build compiles as
    the file's own `static` or `inline` function and what is a macro; a signature is this
    build's variant. The plan's `not_built` is unchanged.
  - `[HAZARDS]`, `[TABLES]`: all told as before; one in lines, or a file, this build does not
    compile says so.

  Where the two readings agree the request is byte for byte what it was. When the compiler
  refuses the piece's C, the lists are the source's, as before, and `[BUILD AND MACHINE]` says
  that they are; a compiler that could not be run at all stops the step before a model is
  asked. **Old records stay as they are**: no
  verdict and no attempt goes out of date; a replay builds the crate the recorded first request
  tells of; a piece waiting for an answer to an older text is asked again under a new id.
- **The test-program request follows the build too** (2026-12-21). `gen-driver` asks the same
  `harness_oracle::in_build` before its first question, and the two requests of a piece read
  the one answer through the same code (`uses.rs`, `migrate::unit_in_build`), so neither can
  state a fact the other denies. What a test program is allowed (`grants::driver_grant`, the
  memory grant) and what the `driver-shape` check takes are unchanged. Section by section:
  - `[ABI CONTRACT]`: the "not compiled in this build" list and the signatures are the ones the
    Rust request shows (the symbols and variables come from the plan, as before).
  - `[DRIVER FILES]`: there with the file grant, as before. When the build opens no file it says
    so in one line with the names the source has; its rules stay only while the C still uses
    C's streams (it may be handed one, which the driver then opens on a file of its own).
  - `[DRIVER STREAMS]`: there with the stream allowance, as before. When the build reads no
    stream it says so, and that the `driver-shape` check, which goes by the facts, still wants
    one stream made with `fmemopen`.
  - `[DRIVER MEMORY]`: the calls of C's allocator the build makes, one reached through a macro
    too; one line when it makes none.
  - `[DRIVER SIGNALS]`: only for a unit the person allowed to handle signals ("Signals, once
    allowed"); one line, and what the `driver-shape` check still asks, when the build has none.
  - `[DRIVER LIMITS]`: new; the calls only the compiler saw, which no grant covers (the ones the
    Rust request has under `[NO PERMISSION]`, and the stream reads of a unit without the
    stream allowance or the file grant): no rule of the contract is lifted for them.
  - `[LINKED VARIABLES]`: from the plan's `uses_variables`, which were always read from the
    compiled files.
  - `[BUILD AND MACHINE]`: says that the lists come from the source when the compiler refused,
    or when `cc` is not on the `[oracle]` allowlist (the question is put all the same, as before;
    the judge refuses the setting in its own words).
    Since 2026-12-23 it also says:
    - whether `assert` checks (both requests): the function a failed `assert` of `<assert.h>`
      calls (`harness_core::in_build::ASSERT_FAILS`: `__assert_rtn` on macOS, `__assert_fail`
      with glibc and musl, the BSDs' and Android's) is among the undefined symbols of the
      compiled piece, or is not. Where it is, the functions whose preprocessed text names it
      are listed (at most 12), and a failed check writes C's own message to the error stream and ends the
      program as `abort()` does. So a header's `assert` that does nothing and a later
      `#include <assert.h>` that turns the real one on are both told right. On a system whose C
      library is not known, a piece with none of these names keeps the older sentences.
    - values from outside the project (the Rust's request only): the macros without arguments
      that the piece's own text uses, itself or through a macro of the project's files, and that
      the computer's headers or the compiler define (`_POSIX_VERSION`, `EINTR`), one line each,
      `- <name> = <value>`, with every macro in the value put in. Left out: one that changes
      within the piece's code, and one whose text is no value (it names a function, a variable or
      a struct); the request says that a macro not listed is one whose value could not be told. At
      most 60, by name; a value over 100 characters is not shown; the number left out is said,
      and then only "any other macro not listed" is said to have no value that could be told.
    - `__FILE__`, for every file of the project whose own text uses it and whose code, as built
      here, holds it (both requests): a C file of the piece, and any header or `.c` file it
      includes. The value is as read from the build, never worked out from the file's path: the C
      is preprocessed twice, the second time with `__FILE__` defined as a mark, and where the
      second text has the mark the first has the value. So generated C under a `#line 12
      "parser.y"` has `parser.y`, a header has the name the C asked for it by (as the compiler
      spells it), and a part of a cut file its original's. A file with several values names them
      all and says that it is not one name. (Where the mark cannot be put in, as in C that
      includes itself by `__FILE__`, the value is looked for as a string that is the file's own
      name; one that is not found, in the C file or in a header it includes, is said to be
      unread.) A `#line` of the C's own that names a full path outside the project is shown as
      the C has it.
      Where a value is the full path on the judge's machine (the builds do not take the folder
      away, or a compiler took the flag and did nothing with it), the Rust's request says so,
      never which path, and that the Rust writes the path from the root and says so in its notes;
      the test program's says to leave out every call that makes the unit print a message holding
      `__FILE__`, and to say so.
    - a memory checker the C asks about (the test program's request only): the lines of the
      piece's own files that name `__SANITIZE_ADDRESS__`, `address_sanitizer`,
      `memory_sanitizer` or `undefined_behavior_sanitizer`, or a macro the project defines by one
      of them (in its words, or under an `#if` that asks one), at most 10 as `file:line (name)`;
      and that the test program prints nothing that differs with the checker. It is a search of
      the text, every branch of every `#if`, and the request calls it one.

  A repair question shows the same sections, the repair of a test program whose result varied
  (`note_by = "varies"`) too. Where the source and the build agree the request differs only in
  what `[BUILD AND MACHINE]` says. A test program validated or accepted before is not asked again and nothing of its record changes;
  a unit still waiting for an answer to an older text is asked again under a new id.
- **A piece whose C locks** (2026-12-21, the zstd run: five writers each worked out alone what
  stands for a `pthread_mutex_t`, and one left what its locks held behind at every use). The
  Rust request gains a `[LOCKS]` section after `[THREADS]` when this build's C calls a lock or
  condition-variable function of C's library (`grants::LOCK_FNS`, POSIX's and C11's; by the
  compiler's answer, or by the facts when it was not asked or refused). It names them and says:
  that none can be called, and which lock of `std::sync` stands for which; where the Rust lock
  may live (an ordinary one when the lock is the unit's alone; in the bytes of the C lock, with
  its `layout::check!` line, when it sits in a struct others see; one static lock for all when
  the unit does not make it); that a lock in C memory is made once and dropped once by hand, in
  `src/ffi.rs`, and never copied or moved; how to see that code outside the unit takes the same
  lock, and that the answer is then `<blocked>` naming it; and what order between threads
  stays (what is finished before another thread is let go on, for a unit with `[MEMORY]` also
  that a `cmem::Released` gives back only after the call). A unit whose C calls none of them and
  has a struct with such a lock (`[LAYOUTS]` lists its type) gets a short `[LOCKS]`: leave the
  bytes alone, and keep the struct in one place. No rule of the reply screen or the judge
  changed; the forms are compiled and judged in harness-oracle's `tests/locks.rs`. Every other
  unit's request is byte for byte what it was; fixtures `migrate-translate-locks-*.txt`.
- **The C compiler's sizes and offsets** (2026-12-21, the zstd run: five writers worked a
  struct's layout out by hand, or took a lock's size from memory, and nothing compared what
  they wrote with the C). Before a piece's Rust is asked for, `harness_oracle::layouts` asks
  the C compiler, in the sandbox, under `migration/build/<unit>/layouts/` (made fresh), for
  each of the piece's C files: `cc -E` with exactly the file's own flags and folders;
  `harness_scan::layouts` reads that text, chooses the types and appends one constant a
  number (`sizeof`, `_Alignof`, `__builtin_offsetof`); `cc -S -O0` of it, and the values are
  read from the assembly. Nothing is linked and nothing runs. A line the compiler refuses
  (a type nobody may use, a field misread) is left out and the rest asked again; what was
  left out is named in the section. When the compiler refuses the C file itself, `migrate`
  says so in one line and asks without the section; a compiler that could not be run at all
  stops the step before a model is asked.
  - *Which types*: those the piece's own code names, those held by value in a type listed
    with its fields, those a function or variable that code uses is declared to hold, take
    or give by value, and those behind a pointer field when that code names both the field
    and one of the type's (`ctx->next->rep`). The piece's own code is its `.c` files and
    the functions of the project's headers its Rust writes too: the `static` and `inline`
    ones it calls, through every call, and any that is neither. A type is listed with its
    fields when that code names one of them, or when it is the project's own and has at most
    `LARGE_FIELDS` (24) fields; otherwise by size and alignment alone. One of the computer's
    own types the C only points to (`FILE *`) is not listed. Fields of a member with no name
    are the outer type's own, as C reaches them; a type with no name that is a field's is
    `<Outer>__<field>`; a bit-field is listed as one, with no offset. Two of the piece's
    files that give one name different layouts: the name is left out.
  - *The request*: `[LAYOUTS]` (`harness_llm::layouts::section`), right before
    `[BUILD AND MACHINE]`, on every turn: `- <type> (struct <tag>; also <alias>): size N,
    alignment N`, then `    <field>: at N, size N` in the C's order; the sizes of the
    fields' other named types; the rule below. When a listed name holds the letters `env`,
    which a piece that starts threads may write nowhere, one more line says what such a
    piece does: the field goes in its place under a name of the Rust's own beginning with
    `_`, left out of the check, whose other fields and size still hold it in place; a type
    with such a name cannot be compared and is `not_listed!`. A piece whose C uses no such
    type gets the request and crate it got before, byte for byte, and so do test-program
    requests and the piece holding `main`.
  - *The crate* has one more harness-owned file, `src/layout.rs`
    (`harness_llm::layouts::LAYOUT_PATH`: `crates/harness-llm/src/harness_files/layout.rs`,
    then the numbers), and one more last `lib.rs` line, `#[forbid(unsafe_code)] mod layout;`
    (`LAYOUT_LIB_LINE`). Its macros are worked out while the crate is compiled and leave
    nothing in it: `check!(Rust as C { field, rust_field: c_field })` (or `check!(C { … })`
    for a type with the C's name) compares the size, the alignment and each named field's
    offset and size; `check!(Rust as prefix of C { … })`, for a type that stops early,
    compares the fields and asks only that it be no longer and no more strictly aligned
    than the C's; `not_listed!(Rust)` says a type stands for none of the listed ones and
    checks nothing. The file builds on the workspace's `rust-version` (1.90): of what it
    uses, `&mut` inside a `const fn` is the newest (Rust 1.83), then `offset_of!` of a
    nested path (1.82) and of a struct's or union's field (1.77). A field's size comes from
    a closure that assigns it, which is safe for a union's field (one in `ManuallyDrop`
    since 1.50); `&raw const` of one is safe only since 1.92. A difference is a `rust-build`
    failure, "layout: the C compiler has field `dictID` of `ZSTD_DCtx` at byte 30200; your
    `DCtx.dict_id` is at byte 30192", which the repair turn shows under `[EVIDENCE]`.
  - *The reply's screen* (`emission::layout_hits`), only for a reply asked with the section:
    every `#[repr(C)]` struct or union in `logic.rs` and `ffi.rs` has one of those lines in
    the same file, whatever its name (of 131 such types in zstd's accepted Rust nearly all
    have a Rust name of their own), and the line names every field the type declares but
    those whose name begins with `_`; `not_listed!` is refused for a type with a listed
    name. A reply holding a `src/layout.rs` or `src/lib.rs` block, or a `mod layout` of its
    own, is refused too. That a type marked `not_listed!` really stands for none is not
    checked, and a `prefix` type must only be used through a pointer to a value the C made:
    the section says so, nothing checks it.
  - *Attempts and crates recorded before* have neither the file nor the line, are never
    asked for either and stay as they are. An attempt asked with the section is judged again
    on its own recorded `src/layout.rs` when that is a text the harness wrote
    (`is_harness_module`; an outgoing head's digest is kept in `PAST_HEAD_DIGESTS`),
    whatever the compiler says today. A hand edit gets the file and the rule, unless it was
    made on a crate without them.
- **Symbol-set check** (oracle check `symbol-set`, applies to every verification):
  the candidate staticlib's defined external symbols that are not Rust-mangled, minus
  a baseline captured from an empty harness-owned crate built with the same
  toolchain, must equal the unit's `symbols` exactly (as the link names them: a function
  in the plan's `link_names` by its built name) plus its `variables` (2026-12-08). A
  candidate exporting `printf`, `malloc`, or any other extra global — an exported static
  that is not one of the unit's variables included — cannot go green; a missing variable
  is named as missing (`staticlib exports differ from the unit's symbols — missing:
  cmark_strbuf__initbuf`). From the candidate's nm type letter, a variable exported as
  code (`T`) or a function exported as data (`D` `B` `R` `C` `G` `V`) is red too
  (`exported as a function, but the C defines a variable: …` / `exported as data, but the
  C defines a function: …`; `S`, Mach-O's other sections, says neither). Green reads `<n>
  exported symbol(s) match the unit's symbols exactly`, with ` (<f> function(s), <v>
  variable(s))` after it only for a unit with variables. The same check rejects
  **pre-main constructors**: symbols placed in `__mod_init_func` / `__mod_term_func` /
  `__init_offsets` (macOS) or `.init_array` / `.fini_array` / `.ctors` / `.dtors`
  (Linux, when `objdump` is allowlisted and available) beyond the baseline's count —
  a static initializer could otherwise print forged output and exit before `main`.
- **Sandbox** (`sandbox-exec` on macOS) wraps every build AND every run of target- or
  model-derived code: network denied; reads under the user's home denied except the
  target root, the Rust toolchain dirs and the harness's work folder (metadata only on
  the folders above them — no ancestor's `rust-toolchain.toml` is readable); writes
  confined to the unit's build/attempt dirs and temp, and no profile may write the work
  folder, perf's launcher cache, or a folder between the work folder and the home
  folder. **Every tool child (`cc`, `cargo`, `rustc`, `nm`) starts in the work folder**
  `~/Library/Caches/ruharness/work/` (`~/.cache/ruharness/work/` elsewhere; made at each
  run, refused when it is or passes through a link or lies in a temporary folder), with
  `--manifest-path` and every path absolute, so a project's `.cargo/config.toml` and
  `rust-toolchain.toml` (read from the working folder upward) are never read; a built
  program keeps the working folder its run asks for. All oracle child processes get a
  scrubbed environment (`PATH`, `HOME`, `TMPDIR`, `CARGO_HOME`, `RUSTUP_HOME` copied;
  a tool child also gets `SOURCE_DATE_EPOCH=0`, `RUSTUP_TOOLCHAIN` pinned to the
  harness's own — the parent's value when set, else `stable` — and
  `RUSTUP_AUTO_INSTALL=0`, so a toolchain that is not installed is refused in one
  sentence and never downloaded). A child's `PATH` keeps only absolute entries outside
  the project root (a relative or empty entry, or one under the root, would run the
  project's own `cc`; nothing left gives `/usr/bin:/bin`). **Before any cargo run on a
  unit crate** (verify, the boundary check, perf, the benchmark build) the crate folder
  may hold only `Cargo.toml`, an optional `Cargo.lock`, `src/*.rs` and the harness-made
  `target/` (a real folder; `.DS_Store` ignored), and its manifest no `build` key but
  `build = false`, no `package.links` or `package.workspace`, no `[dependencies]`,
  `[dev-dependencies]`, `[build-dependencies]`, `[patch]` or `[target.*]`, no library that
  is a procedural macro (since 2026-12-26; the compiler loads such a crate as code when it
  builds one that uses it, as the program crate uses every piece's), and an empty
  `[workspace]` if any; anything else refuses the unit by name (perf leaves the unit out
  as a crate that does not build). The build of the program crate asks this of every piece
  it takes in, before cargo starts. The project map's compiler runs under the **map
  profile**: reads of `/Users`, `/Volumes`, `/private/tmp` and the home folder denied
  except the project root, the map's fresh folder and the work folder;
  `/private/var/folders` stays readable; the cargo and rustup homes denied wherever they
  are; writes only to the fresh folder, which is its `TMPDIR`. Every child has a
  wall-clock timeout (`[oracle] timeout_secs`, default 120, from 1 to 604 800 — a week; a
  value outside that is refused at load; expiry = failed
  check). The mode applied is recorded in the verdict (`inputs.toolchain` gains
  `sandbox: <mode>`). A built program runs in a profile of its own, which refuses what it
  does not allow ("The confinements of what the harness runs", below). A timeout kills a tool's
  whole process group, and of a test program, the scorer's runner or the scorer's build every process it
  started, also one that left the group (the same section). Where
  no sandbox exists (`sandbox: none`), EVERY command that builds or runs target- or
  model-derived code — `verify` and `migrate`, with any provider (an `external`
  candidate and the target's own driver run just the same) — refuses unless
  `--allow-unsandboxed` is passed.
- **What the oracle does NOT prove:** the `sanitizers` check instruments the C
  baseline and driver only. Stable Rust has no ASan, so the candidate's `ffi.rs` shim
  is not sanitizer-verified; its safety rests on the compiler-enforced shim structure
  plus the differential checks. (Nightly `-Zsanitizer` is recorded future work.) For a
  candidate with `src/cmem.rs`, `sanitizers-rust` runs the Rust-linked test program
  under ASan, whose allocator sees every `malloc`/`free` the Rust makes; the Rust's own
  memory stays unwatched.
- **Target-configured LLM spend is bounded:** `max_repairs ≤ 10` and
  `max_tokens ≤ 65536` are enforced at config load — a hostile `harness.toml` cannot
  turn one command into an unbounded stream of billable calls.

## Provider profiles (user-level, never target-owned)

```toml
[providers.ollama-anthropic]
kind = "anthropic"                 # anthropic | openai-compat
base_url = "http://127.0.0.1:11434"
# api_key_env = "ANTHROPIC_API_KEY" # optional; omitted = no auth header
context_tokens = 32768              # optional; enables truncation preflight
timeout_secs = 600
```
Built-ins needing no file: `external`, `replay`, `anthropic` (api.anthropic.com,
`ANTHROPIC_API_KEY`). `openai-compat` adds `max_tokens_field = "max_tokens" |
"max_completion_tokens"`. Adapters never send sampling parameters. When
`context_tokens` is set: preflight refuses (harness error, no attempt record) if
`prompt_bytes/3 + max_tokens > context_tokens`; after each call the harness made itself (since
2026-12-22 never for a hand-off's answer, whose sizes are what its writer put there), reported
`input_tokens < prompt_bytes/6` is a harness error "prompt truncated by server" —
never recorded as a model outcome. When it is not set, a migrate or test-program request
estimated above 180,000 tokens (`prompt_bytes/3`) is asked with its headers' comments
shortened further when that is possible, and otherwise refused in plain words ("A request
too large to read", under Trust boundaries).

`CompletionResponse.stop_reason` stays the raw provider string (trace format
unchanged from M2); the normalized kind is derived: `end_turn|stop` → EndTurn,
`max_tokens|length|model_context_window_exceeded` → MaxTokens,
`refusal|content_filter` → Refusal, else Other.

## harness.toml additions

```toml
[llm.migrate]            # optional stage override (§13.2 per-stage routing)
provider = "ollama-anthropic"
model = "llama3.2-1b-32k"
max_tokens = 8192
max_repairs = 3          # 1 translate + up to 3 stateless repair turns
```
(`api_key_env` from M2 is removed from target config; ignored if present.)

## Attempts ledger: migration/units/<id>/attempts/<attempt-id>/

Committed evidence per attempt (source only; `attempts/**/target/` is gitignored):
`attempt.json` + `candidate/src/{logic.rs,ffi.rs}` (the last candidate written) +
`attempt-verdict.json` (last oracle verdict, when one ran).

```json
{"schema":"ruharness-attempt","schema_version":1,
 "id":"a-<12hex>","unit":"u001-katajainen",
 "provider":"ollama-anthropic","provider_kind":"anthropic","model":"llama3.2-1b-32k",
 "prompt_digest":"blake3:...",
 "unit_source":"blake3:...","driver":"blake3:...","toolchain":["rustc ...","sandbox: sandbox-exec"],
 "outcome":"red",
 "turns":[{"kind":"translate","result":"build","request_key":"8hex",
           "response_hash":"blake3:...","input_tokens":9120,"output_tokens":1400}],
 "candidate_digest":"blake3:...","promoted":false}
```
- `id` = `a-` + 12 hex of blake3(unit ‖ NUL ‖ unit_source ‖ NUL ‖ driver ‖ NUL ‖
  provider_kind ‖ NUL ‖ model ‖ NUL ‖ translate request_key) — content-derived, never
  a counter; re-running the same attempt (the normal path in `external` mode, where
  the process exits awaiting each response) resumes the same directory.
- `prompt_digest` = blake3(system ‖ NUL ‖ user) of the FIRST turn — the translate turn,
  or the steer turn of a seeded attempt (empty for a human attempt). Equal digests
  across attempts prove the same question was posed to different providers.
- Additive, optional (omitted when absent): `seeded_from` + `steer_note` +
  `seed_verdict` (a steer attempt: its seed, the reviewer's note, and blake3 of the
  seed's `attempt-verdict.json` bytes its first turn was rendered from — so the turn
  renders from the ledger alone, and a seed verdict modified afterwards is an
  integrity error; the three are recorded together or not at all), `note` (a human
  attempt's note). `Turn.kind` gains `steer` (the first turn of a seeded attempt) and
  `human` (the one turn of a hand edit). **The ledger defines no order over a unit's
  attempts** (content ids, no timestamps): every seed is named explicitly.
- **The requester label** (docs/CHAT-PANE-DESIGN.md §4, 2026-09-27): additive, optional
  `requester` — closed set `chat`: the act that created the attempt was asked for by a
  chat agent (the cockpit's chat, harness-mcp's acts) and its model turns may be answered
  there. A record carrying it is written with `schema_version: 2` (an older build refuses
  it — `SchemaTooNew` — rather than rewriting it without the label or scoring it); a record
  without it stays version 1, byte-identical. Readers accept both and refuse a record whose
  label is not `chat` or whose version does not match its label. The id of a labelled
  attempt mixes the label in: blake3(… ‖ request_key ‖ NUL ‖ `requester:chat`); unlabelled
  ids are unchanged. A labelled attempt's `external` hand-offs live in
  `migration/units/<u>/traces/chat/` (its live samples in `traces/chat/<id>/`), never the
  flat `traces/` — the request key alone would collide with a blind attempt of the same
  model. Samples inherit the label. Authorship: an unseeded labelled attempt is `chat`
  (a seeded one stays steered or human); provenance buckets pipeline, steered, chat, human;
  the benchmark reports a verified crate of chat provenance as a PROBLEM and replays chat
  attempts (reported `(chat)`). `blind` (harness-core): unseeded, `external`, no label —
  only the audited protocol answers or retries it.
- `harness migrate … --requester=chat` records the label; `--answer=FILE
  --answer-key=KEY [--answer-bytes=N]` (`external` and `--requester=chat` only; FILE `-` is
  stdin, as harness-mcp passes it — then N is required and a read of another length refused,
  so a writer killed midway never has a prefix filed; a terminal is refused) files the answer
  as the response to the pending request KEY:
  refused up front — typed `answer-refused` (exit 1), before the
  run writes anything of its own and without creating a directory (only an interrupted
  promotion is recovered first, as by every migrate) — unless the answer is UTF-8, at most
  512 KiB, not empty (a FILE read as the regular file looked at, never a link or a FIFO), the
  provider is `external`, the traces dir exists, and the
  attempt the run will resume (the base in progress; with `--retry`, the latest sample,
  n ≥ 2, in progress) is labelled (its model is the run's through the id), `KEY.request.json` exists there
  (re-serializing to KEY, naming that model; while the run's first request — the one the id
  was derived from — has no response, KEY is that request) and `KEY.response.json` does not;
  the adapter writes it (a new file, never over one; counts 0) only when the attempt asks for
  exactly KEY; a run that
  finishes or waits on another request without asking for it ends `answer-unused` (exit 1)
  after its own events (the `awaiting` event naming the request it now waits on); any
  other failure keeps its own kind.
- A human attempt whose judge wrote no `candidate/` (a deny-scan red) keeps its two
  files verbatim in `attempts/<id>/edit/src/{logic.rs,ffi.rs}` — so every human
  attempt holds what its `response_hash` hashes (in `candidate/src/` otherwise).
- `attempt.json` is rewritten atomically after EVERY turn (`outcome: "in-progress"`
  until the trajectory ends), so a crash leaves an accurate record.
- `outcome` (closed): `in-progress | green | red | blocked | truncated | format`;
  reserved for later milestones without a schema bump: `budget`, `thrash`.
  Turn `result` (closed): `green | format | check | build | oracle | crash-timeout |
  truncated | blocked`.
- Token fields are nullable: `null` = unknown (external hand-off, or a provider that
  reports no usage) — never `0`.
- `candidate_digest` = crate-content hash: the closed file list with paths relative
  to the crate dir, so it is location-independent and matches after promotion.
- **Finished attempts are immutable.** For a LIVE provider, re-running an attempt
  whose record is finished refuses unless `--retry` is passed; `--retry` records a
  NEW sample `a-<12hex>.r<N>` (N = 2, 3, …) in its own directory. Live traces are
  recorded per sample under `traces/<attempt-id>/`, so samples never overwrite each
  other. (`external` resumes are deterministic re-derivations of the same record.)
  For `external` (trace-backed), `--retry` (post-M4) first re-verifies the LATEST
  sample of the base id: if it reproduces it is returned and nothing is recorded; if
  it does not (the oracle or toolchain changed) a new sample `<base>.r<N>` is
  recorded, its requests answered by the recorded response files wherever the
  request key recurs and handed off where it does not. A sample that ended `truncated` is not
  re-verified first: its answer is put aside and its question asked again as a new sample
  (since 2026-12-22; the hand-off's section above). `bench check --replay`
  replays only the latest `external` sample of a base; earlier ones are reported
  `skipped (superseded by sample …)`. Without `--retry`, a finished `external`
  attempt that no longer reproduces is an error naming the flag.
- **Verification is evidence-first** (post-M4; docs/REPLAY-DESIGN.md, §R
  authoritative). `provider = "replay"` VERIFIES the attempt pinned with `--attempt`,
  else the one whose first-turn `request_key` is the one HEAD would send (none →
  refused, listing the unit's finished attempts). A re-run of a finished trace-backed
  attempt verifies it the same way. Verification never uses a provider adapter:
  1. **Integrity** (else an error, never a divergence): ≥ 1 turn; bound to the
     current `unit_source`/`driver`; the id re-derives from the recorded fields and
     turn-1 key; per turn, `<key>.request.json`/`.response.json` (the sample's own
     trace dir when it has one, else the root; `key` = 8 lowercase hex; regular files
     only, ≤ 16 MiB) — the request re-serializes to its key, names the record's
     model, turn 1 matches `prompt_digest`; the reply hashes to `response_hash`.
  2. **Strict tier:** the trajectory is driven on the RECORDED replies with HEAD's
     parser and judge in a scratch dir (budget = the recorded turn count); per-turn
     `result`, turn count, `candidate_digest` and `outcome` must match. A repair turn
     whose HEAD-rendered request differs from the recorded one ONLY inside
     `[EVIDENCE]` is a strict failure too (the judge's evidence changed); a difference
     anywhere else is a template or input change — drift, reported. Under `--provider
     replay` a strict failure is the typed error `Diverged` ("does not reproduce …");
     a re-run of a finished trace-backed attempt that diverges is a harness error that
     names `--retry`.
  3. **Conformance:** a turn is `drifted` when HEAD would render its request
     differently; reported as `prompt: conformant | drifted (turns …)`.
  It writes nothing to the attempts ledger and sends nothing. Every HEAD-rendered
  repair request is also checked to quote no scrub-list machine path in
  `[EVIDENCE]` (a harness error; nothing is sent).
- **`superseded.jsonl`** (`units/<id>/`, hand-written, append-only by convention;
  `{"schema":"ruharness-superseded","schema_version":1,"attempt","stage":
  "migrate"|"driver","reason","superseded_by","loosening"?}`, one object per line,
  the latest line per `(stage, attempt)` wins). `bench check --replay` requires, per
  entry: the attempt exists, is intact and DIVERGES (strict tier); its candidate is
  not what the benchmark scores (the unit crate / the promoted driver); its successor
  is finished, reproduces, has the same `unit_source` and `driver`, and is green if
  the superseded attempt was; the divergence is a TIGHTENING (recorded green, replayed
  not green) unless the entry says `"loosening": true` (listed as LOOSENING). An entry
  whose attempt was legitimately skipped (bound to superseded inputs, or a redundant
  `.rN` sample) is reported as no longer applying, not a problem. Any other failure is
  a problem; an entry never excuses an integrity failure. The reader refuses symlinks,
  files over 1 MiB, non-segment ids, and reasons outside 1..=400 bytes. Attempt
  records whose id is not their directory name are refused everywhere.
- **Prompt fixtures:** `crates/harness-llm/tests/prompt-fixtures/*.txt` hold HEAD's
  rendered requests per prompt branch; `cargo test` compares byte for byte
  (`RUHARNESS_UPDATE_PROMPT_FIXTURES=1` rewrites). A prompt edit lands with its
  fixture diff. The attempt-id DERIVATION is frozen for unlabelled attempts (a
  `requester` is mixed in, below); prompt BYTES are locked, not frozen.
- The `prompt truncated by server` (for a call the harness made itself) and context-preflight
  checks apply to every stage (`observe` and `migrate`); a rejected call leaves no replayable
  trace.

## Emission contract (translate and repair turns)

For each file: the path alone on a line, a column-0 ` ```rust ` fence, the ENTIRE
file, a closing fence; then a final line `RUHARNESS_END_OF_OUTPUT`. Exactly
`src/logic.rs` and `src/ffi.rs` are accepted (exact allowlist match; last duplicate
wins). Under `external` the whole reply is the `text` of the hand-off envelope (Global
rules). For a C call the request offers no way to make (`mmap`), the Rust does the same with
what is offered where nothing outside the unit can tell, and says so in its notes; where that
cannot be, the answer is blocked and names the call (said once, in the system text, since
2026-12-23). `<blocked>reason</blocked>` instead of code = outcome `blocked`; `migrate` and
`gen-driver` then print the reason in full (`harness_core::status::attempt_blocked_reason`,
at most 1,200 characters) and one line on what to do next (2026-12-19). Truncation
(stop kind MaxTokens; `output_tokens >= max_tokens - 8`, where the reply limit was real: never
under `external`, see "The hand-off envelope"; or EOF inside a block) →
nothing is written, outcome `truncated`. Leading `<think>…</think>` spans are
stripped.

*Since 2026-12-23:* **the writer's notes** (`harness_core::writer_notes`; both stages, repairs
too). After the last file's closing fence and before the final line the reply may hold a line
`RUHARNESS_NOTES` and under it at most 8 notes, one a line, each starting with `- `, at most 300
characters: what the request did not say and the writer had to guess, and, where the request let
it do something another way, what it did instead. The section is optional: a reply
without it is read as before, and nothing in it makes a reply accepted or refused.
- **Reading it.** The section runs from that line (outside any fence) to the final line, or to a
  file that comes after it all the same, or to the end. It is set aside before anything else is
  read: a path, a fence, `<blocked>` or the final line's word inside a note is part of the note
  (a `<blocked>` there counts when the reply holds no file). A file the reply gave before that
  line is not taken a second time after it: a snippet under its name is a piece of it, quoted. A reply that stops inside it has no
  final line, so it is cut short by the rules above.
- **Keeping it.** The attempt record gains the additive, optional **`writer_notes`**:
  `[{"turn": 1, "words": "…"}]`, omitted when empty. `turn` counts from 1. Each is one line, every
  control, direction and invisible character `?`, every run of blanks one blank, cut at 300
  characters (`…`); more than 8 of one answer, the example's own words and "none" are left out. A
  repair's notes **join** the earlier ones: the files it hands back may still hold what an earlier
  answer guessed. No question shows them, so it asks for what holds of the answer given. The whole
  reply stands in the traces.
- **Using it.** Never an input of an id or a digest, never quoted in a request, never read by a
  check, a count, a verdict or a rule on what is current. The try is found by the digest of the
  Rust (of the test program) in use, a try begun from another one adds what was said of that one,
  and Rust changed by hand is nobody's: nothing is said of it. Said of an answer another one has
  replaced since, a note reads `… said of an earlier answer: …`.
- **Showing it.** `<cmd>: worth knowing: The writer of this Rust said: <note>` (`The writer of its
  test program said: …`), then `What a writer said is its own word: no check looked at it.`: after
  a green `verify`, a green `migrate` (accepted or not) and `promote`; `gen-driver` says those of
  the test program it accepted or recorded. The cockpit's View says how many there are, its card
  (`i`) quotes them, and the finished program's View names the pieces (never counted among those
  with something worth knowing). harness-mcp: `writers_said` on the unit, each fenced as untrusted.
  The exported README quotes each as code under its piece's entry in Worth knowing. `state status`
  says nothing of them, as it says nothing of what is worth knowing.

## Promotion protocol

On green, when promotion is due (see "CLI hardening": `--promote` > `--no-promote` >
`[llm.migrate] promote_on_green` > default; never from a replay run), or on
`harness promote`, and only when its Rust does nothing that waits for the person's yes ("What the
person allows"; asked first, nothing moves otherwise): (1) the final attempt record is written first; (2) the candidate's
closed file list is staged into the marker `units/<id>/.promote-<attempt>/`, whose
digest must equal the record's `candidate_digest`; (3) two renames: `<crate>` →
`.<crate>.prev` (when a crate exists), staged → `<crate>` — the marker stays; (4) the
normal `verify` runs IN PLACE — red, or an ERROR, ⇒ the crate is removed, `.prev`
renamed back, the marker removed, status/verdicts untouched; (5) green ⇒ the tail, every
step idempotent, in this order: `oracle-latest.json` → `oracle-last-green.json` →
`oracle-latest.md` → plan status `verified` → attempt `promoted: true` → `.prev`
removed → the marker removed LAST. Recovery (`recover_promotion`, run by every writing
command right after the writer lock) resolves every marker by EVIDENCE: the crate on
disk is the attempt's candidate (digest) or not — if not, the old crate is untouched or
moved aside, so `.prev` is restored when the crate is absent and the marker dropped; if
so, the committed verdict is green and bound to it (finish the tail) or it is not (roll
back as in (4)). A bare `.<crate>.prev` with no marker (the pre-marker protocol) is
resolved the same way. A promoted attempt is bound to the CURRENT `unit_source` and
`driver` digests; `harness promote` refuses otherwise (stale). Once a promotion is
complete (by `harness promote`, by a green `migrate`, or finished by recovery), the
build folder `candidate/target/` of EVERY attempt of that unit — under `attempts/` and
set aside under `dropped/`, the promoted one's included — is deleted, and one line says
how many (`promote: removed the build folders of this piece's 3 tries (sources and
records stay)`; nothing when none was there). Sources, requests, answers and records
stay; no digest covers `target/`; the unit crate's own `target/` and anything of
another unit are never touched; a link is deleted itself, never followed. A deletion
that fails is said in one line and never fails the promotion.

## CLI additions

- `harness migrate <UNIT> [--target DIR] [--provider P] [--model M] [--promote]
  [--retry] [--attempt ID] [--allow-unsandboxed]` — exit 0 green · 10 red/blocked/truncated/format · 1 harness
  error (incl. awaiting external responses, stale refusals, truncated-by-server).
- `harness verify` gains `--allow-unsandboxed` (see Trust boundaries).
- `harness state status` prints a per-unit attempts summary, and says on the human line what a
  done-claiming status without fresh green evidence needs (the report's `contradiction` is true
  for all of them, as ever). Merely out of date (2026-12-21): `verdict=green (out of date: its
  test program was replaced since it was last checked)  << `harness verify u-dibio --tool t`
  checks it again`, and, when the C changed since the plan, `plan=out-of-date … << its C changed
  since the plan was made: `harness scan …`, then `harness plan …`, then `harness verify …``.
  A piece whose C is a part of a cut file never edited its C: while the part is out of date
  (for the parts of its own file) its line ends `<< its C is a part of <file>, and that file
  changed since it was cut: `, `…, and a header that file reads, or a setting it is compiled
  with, changed since it was cut: ` or `…, and a part of that file is missing or was changed: `,
  each with what helps, and no re-check is offered for it. That is `harness plan`; once work on
  the parts exists and the file itself changed, the file as it was or `harness plan --cut-again
  <file>`; and once work exists and only what surrounds the file changed, `harness plan` again,
  which takes the parts when they come out the same, after `harness scan` while the scan is out
  of date. The report holds it as `part_out_of_date` (`why`, `way_out`, `kept`: `harness plan`
  alone never mends it, `scan_first`: the way out begins with the scan, omitted when false;
  omitted when the parts are the file's); `harness run`, `verify --behind` and the cockpit say
  the same. `harness run --list` lists all the same, that refusal as its first line. `harness
  plan` says what became of the cut files before it stops at a scan that is out of date.
  Records that truly disagree: `<< CONTRADICTION: status and verdict evidence disagree: `, what
  they say (a red or missing verdict under a done status, a green one the plan never took up,
  Rust that is not the Rust that was checked, a test program that is gone), and what to do.

---

# M4 additions: driver generation, benchmark suites (v1)

Reviewed by a 4-lens adversarial design panel 2026-09-23 (security and measurement
validity: "flawed"; architecture and feasibility: sound/feasible with fixes). The
reviewed design and its twelve resolutions are in docs/M4-DESIGN.md (§R is
authoritative); this section is the contract as implemented.

## harness.toml additions (all optional; additive)

```toml
[target]
include_dirs = ["test_case/include"]  # clean relative paths INSIDE source_dir; searched
                                      # after the including file's own dir

[oracle]                              # since 2026-12-22
memory_checker_defines = ["NAME", "OTHER=1"]  # given as -D to the builds with the memory
                                      # checker, and to no other ("The builds with the memory
                                      # checker", below)
full_file_paths = true                # since 2026-12-23, default false: __FILE__ is the full
                                      # path of each file in every build ("The full path in
                                      # __FILE__", below)

[oracle.whole_program]                # OPT-IN (was implicit and zopfli-specific before M4)
args = ["-c"]                         # flags only: ^-{1,2}[A-Za-z0-9][A-Za-z0-9-]*$, <= 4;
                                      # the harness appends the sample path
[llm.driver]                          # stage override, same keys + clamps as [llm.migrate]
provider = "external"
model = "claude-sonnet-5"

[driver]
max_mutants = 24                      # range 16..=64 (clamped from BELOW too)
min_kill_ratio = 0.6                  # range 0.5..=1.0 (recorded as permille)

[plan]                                # since 2026-12-21
cut_files_above_bytes = 110000        # a C file above this is cut into parts, each a piece
                                      # of its own; 0 = never; 1 to 9,999 is refused
                                      # (docs/SCHEMAS.md, "A C file that is too large")
cut_part_bytes = 40000                # how many bytes of its own functions a part holds;
                                      # under 2,000 is refused
cut_cycles_above_bytes = 100000       # files that call each other in a circle are one piece
                                      # up to this many bytes together, else one piece each;
                                      # 0 = never cut; 1 to 9999 is refused ("A call circle
                                      # that is too large", under plan.toml)
```
Without `[oracle.whole_program]` the verdict carries one `whole-program` check,
passed, detail `not configured for this target` (migration note: zopfli gained
`args = ["-c"]`; its verdict is unchanged). The verdict keeps those bytes, but a check that
did not run is never a PASS on the screen: `verify`, `promote` and `export` print it as
`[SKIP] whole-program — not run: not configured for this target (<way out>)`. The way out
(`harness_core::program::whole_program_way_out`) is, for a mapped tool of a project with a map,
the command: ``turn it on by saying how the program is run: `harness project accept <id>
--run-with=<flags>`, or `--run-with=""` when it takes only the file``; for a target set up by
hand (no map), `add [oracle.whole_program] args = [...] to harness.toml` (a hand-made tool's
file under `migration/tools/<id>/`, in the two refusals below). The same way out ends the
real-inputs check's refusal and migrate's refusal of the piece holding `main`. The `check`
event keeps `passed: true`.

### The full path in `__FILE__` (2026-12-23)

- **`[oracle] full_file_paths`**: `true` or `false` (anything else is refused when the file is
  read); without it, `false`. `true` leaves the project's folder in `__FILE__` in every build, as
  before 2026-12-23: the way on for C that counts on it (it finds itself by that name in a way
  the harness did not see, or skips as many letters of it as its build says the folder has). Both
  questions then say the full-path sentences. A copy the harness compiles still has its
  original's name.
- While it is on, `inputs.toolchain` of a verdict and of a test program's validation holds
  `__FILE__: the full path of each file`, and the `program` digest holds the setting. While it is
  off nothing is recorded: a record made before, or with the setting off, keeps its bytes.
- A change of it is a change of the judge's settings. Every verdict is stale with the reason
  `file-paths` ("`__FILE__` is given to the C another way than when it was checked
  (full_file_paths)"), a re-check settles it with no model (`verify --behind`), and a piece in
  Rust stays in Rust. The test program of a piece not in Rust is to be measured again
  (`gen-driver <unit> --measure-again`, or a run does it). The features map and speed measures are
  behind. An unanswered question whose words change is asked again.
- Cutting a file into parts does not look at the setting: a cut and its check are made with
  `__FILE__` as the path from the root, and with the setting on the parts of a cut file still name
  their file by that path, as their `#line` gives it. C that needs its full path is not to be cut:
  raise `[plan] cut_files_above_bytes` over that file's size (it holds for the whole project; `0`
  cuts none) before it is cut, since a cut that exists stays. `plan` says so in one line when it
  cuts a file that uses `__FILE__`, itself or in a header, while the setting is on.
- A test program whose output holds the project's folder is refused, with the setting on or off
  (`determinism`, "driver-validation.json" below). A piece in Rust keeps the record it has.
- `project accept` leaves the setting as it is.

### The builds with the memory checker (2026-12-22)

C can know that it is built with AddressSanitizer and do something else then: zstd adds 128
spare bytes on each side of its working memory's blocks and marks them off-limits. The checks
`sanitizers` and `sanitizers-rust` then judge a C that is not the one the Rust replaces.

- **`[oracle] memory_checker_defines`**: a list of at most 32 entries, each `NAME` or
  `NAME=<whole number>` (a C identifier; the number decimal, with a sign if wanted, or `0x…`) of
  at most 200 characters. Anything else is refused when the file is read, with what is allowed:
  no compiler option and no renaming of a function gets through it. Refused too, each with its
  reason: `NDEBUG` (it would turn the C's own assertions off in these builds alone) and any name
  that begins with an underscore (the compiler's and the C library's, the checker's own among
  them). The same name with two values is refused. A name the project's C `#define`s itself, or
  its flags give already, is taken, and `harness plan` says so in a line. They are given as `-D` to every build made with the sanitizers (the C, the
  test program, the pieces linked as C; for `sanitizers` and `sanitizers-rust`, at a test
  program's acceptance and at judging) and to no other build. `project accept` leaves the
  setting as it is; `--adopt` names it among what a project came with.
- **What the records keep.** A verdict's `inputs.toolchain` gains `memory checker: built with
  NAME, OTHER=1` when any are given, and nothing otherwise (so an earlier verdict's bytes and
  freshness stand). A `driver-validation.json` always gains `memory checker: prints compared
  with the plain build`, followed by `, built with NAME, …` when any are given.
- **Out of date.** `state status` adds `memory-checker` to the stale inputs of a verdict made
  under other switches than the configuration gives now (never the piece holding `main`, which
  has no test program). It needs no model: `harness verify <UNIT>`, or `verify --behind`, which
  takes such pieces; one line after the units names them with the command. A test program's
  record without the first entry, or made under other switches, does not count for a piece that
  is not in Rust (`test-program=out-of-date(…)`), and `gen-driver <UNIT> --measure-again` makes
  it again; for a piece whose Rust is in use it goes on counting. For a piece
  still C, `run`, the cockpit's plan run and the chat's `harness_gen_driver` make that measure
  themselves, and ask a model for a new one only when it did not pass. Such a measure
  that ends red because the C prints something else with the checker on says so in the reason,
  with the switch the C offers and its line, and counts only for the switches it was made with:
  once they change, it is measured again.
- **What `harness plan` says.** It reads every piece's own C files and the project's own headers
  they include for the checker's names (`__asan_`, `__msan_`, `__lsan_`, `__tsan_`,
  `__sanitizer_`, `__SANITIZE_…__`, `__has_feature(address_sanitizer)` and its like,
  `#include <sanitizer/…>`, `ASAN_POISON_MEMORY_REGION` and its pair) and for names the project
  itself defines where the checker is on, and says once per target where they are, which pieces
  read such C, the switch the C seems to offer, the line to add and what it may cost. A switch is
  a name asked not to be defined (`!defined(NAME)`) on the very `#if` line that asks for the
  checker, and that line is always shown beside it, to be read first: a name there can also be a
  platform's (`… && !defined(WIN32)`), which is no such switch. When there is none, a name asked
  so by an `#if` around such a line is shown with that line of C and no line to add: it may be
  something else, such as the name of a platform. Nothing is stored, and the setting is never
  written.

**When a check with the memory checker fails at judging**, and every other check passed, the C is
asked before the Rust is blamed. Two answers are no verdict (`Error::NotJudged`: exit 1,
`oracle-latest.json` untouched, no model asked):

- the C side fails, or prints otherwise than in the plain build, and does not with every other
  piece linked as its C too (one more build, made only then): the Rust of another piece has a part
  in it. **That piece is looked for** ("The search", below). The ways on are `verify <that
  piece>`, and a new try over the one its Rust came from (`migrate … --from … --steer …
  --provider … --model …`);
- it does with every piece as C: the test program prints what such a build changes, or something
  changed since it was accepted, or it does not happen on every run. The way on is `gen-driver
  <UNIT> --measure-again`; for a test program written by hand (no `driver-validation.json` and no
  `driver-attempts/`), which no command measures or replaces, to edit it; for one the harness
  wrote whose record is gone, to put that file back
  (`harness_core::test_program::record_gone`, which every command says it with).

**The search.** Each piece that run linked as Rust is linked alone as Rust, every other one as
its C, and run, in the plan's order (the C is compiled once for all of them, in a folder of the
search's own that goes with it, however it ends). A piece found earlier in the same `verify
--behind` is tried first, and one that does it again ends the search (`which was found earlier in
this run too`). No new one is started after 120 seconds, so the last may pass that by one run's
time limit. It says only what it saw:

| said | only when |
|---|---|
| a piece is named (`The only one linked as Rust is …`, `It is …`, `Each of …`) | its program did it on two runs, and the one with every piece as C was clean on two |
| `It does not happen on every run`, and no piece is named | one of those second runs, or of the failed program itself, did otherwise |
| `None of them does it alone, so it takes several together` | every one was tried |
| `N of the M pieces linked as Rust were tried`, and why the others were not | no time was left; or that piece's run was stopped at the time limit, or did not do the same twice (a stopped run counts only when the failure was one) |
| `Whether it also does with every other piece as its C is not known`, and why | that program could not be built, was stopped at the time limit, or did not do the same twice; nothing is said of whose doing it is |
| `… probably does something wrong with memory, which only the checker shows, or the C uses more of a block than that Rust gave it; the lines above say which function did it` | the checker itself reported a fault in memory in that piece's run, and either no C of the pieces in it names the checker, or that C offers at least one switch and every one it offers is given |
| `Two things can be behind it`, with the switches and their lines of C | the C of a piece in the run names the checker, and not every switch it offers is given, or it offers none |
| `The checker reported no fault in memory there: … the cause is not known` (`With …'s Rust alone …` when each was tried; of several pieces, which had such a report and that the others had none) | the program ended otherwise, or printed something else, with no such report |

A fault in memory is what AddressSanitizer reports as one, and of UndefinedBehaviorSanitizer's
reports those of a read or a write through a null pointer or outside an object.

`Error::NotJudged` names the pieces (`pieces`) for whoever shows it.

What `sanitizers-rust` says of the piece's own Rust in the same check is passed on with either,
unless its words are about the test program; the refusal then no longer says that nothing is said
against the Rust.

Only when the C side is clean and prints the same is the failure the Rust's. A
`use-after-poison` then reads `memory was used that the C itself marks as off-limits when it is
built with the memory checker (…); the C does that in <file> (line N)` when this piece reads such
C, with a `[FAILURE CLASS]` explanation of its own (fixture `migrate-repair-marked-by-the-c.txt`).

**When the C does not end** (2026-12-22). A run with the C that is cut off (stopped at the time
limit, or not started) is nothing to hold a Rust to, with the memory checker or without: a good Rust
would differ from it, and one that was cut off too would match. It is made once more: the one run of
a piece without threads, the first of the twenty of one with threads, the run that `sanitizers-rust`
compares with, and, of the whole program, the run of the C program on each sample. A run of the Rust
is made once more too, so that it does not matter which of two a busy moment hits: the first of the
plain runs, and the run on each sample. In a piece without threads, a Rust that is cut off in both
plain runs is red as any Rust that does not end, at once. On a sample, cut off both times where the C
program ended, it is red with a detail that begins `candidate run failed: it was cut off both times,
where the C program ended, and a busy machine does that too. `
(`harness_core::verdict::RUST_CUT_OFF_LEAD_IN`), and is taken as every Rust whose runs were only cut
off: held against it the second time in a row (`rust-found-to-vary.jsonl`). `export`, which runs the
same samples, then says that a program did not end, not that it is unlike the C. A run that printed
another line before it was stopped is not of this kind: what had arrived must be how the other run
begins, else the difference is a result at once, with the line.

What is left is a failed check whose detail begins `C-side run failed: it was cut off, which a busy
machine does too and which says nothing of the Rust. ` (`harness_core::verdict::Check::cut_off`),
whether no run of the C ended or only some were cut off and the others gave one result. In the plain
runs it ends the check there; with the memory checker, or on a sample of the whole program, the
other checks are still made. **The one rule** (`Verdict::only_cut_off`): it is no verdict when at
least one check that failed says that of the C and every other that failed says only that runs were
cut off too (a result that varies for that alone, or the words above of a sample). As soon as another
check says something, the verdict is red for that, whatever was cut off beside it, and the checks that say nothing are left out of it. A run of the Rust that is cut off,
with none of the C, is what the judge found, not this. One that is cut off beside the C is not noted
as a first time either (`rust-not-ended/`, below): when the C did not end, nothing was learned about
the Rust, so nothing is held against it.

No verdict is `Error::NotJudged`, for every command that judges
(`harness_core::did_not_end::no_verdict`): `the Rust of `<UNIT>` could not be judged: a run of its
test program with the C itself did not end in time or could not be started. A busy machine does that
too, …`. It says that the same command judges it again, names `gen-driver <UNIT> --measure-again`,
which settles whether it is the test program, and, when the Rust of other pieces was linked, that
this Rust is the suspect if that measure passes, since it uses the C of every piece. Of the whole
program it says so of `a run of the whole program`, and names `timeout_secs` and the arguments in
`[oracle.whole_program]` instead. `pieces` stays empty: nothing was found of them. What follows about
a kept answer and a re-check holds for these too. Not of this kind, as before: the boundary check of
a unit that opted in (a C run that is cut off there fails that check), and a run of the C on a
feature's scenario or on a real input, which is passed over and said.

**The answer is kept.** `migrate` leaves the attempt `in-progress` without the turn, and writes
`attempts/<id>/not-judged.json`: `{"why": "<the words said>", "answer"?: {"request": "<key>",
"response_hash": "…"}, "withdrawn"?: [{"request": "<key>", "turn": {…}}], "step"?: <n>, "ended_with_c_alone"?: true}`
(`step`: its place in the order of the piece's records, "attempt record" below; `ended_with_c_alone`:
the measure that `why` names was made since and passed, which is said with `why` from then on). The next `migrate`
judges the same answer again, whatever its question would say today: it goes on with the question
as it was recorded (`<key>.request.json`) and its answer, the way a replay does, so new words in
the harness, another setting or another piece in Rust ask nothing anew. It is looked for before
any new question is made (`harness_core::waiting::kept_for`): a try of the same C, provider,
model, requester and note, whose recorded questions and answers can all be read, hand-off or live
(a live one's are in the attempt's own traces). A model is asked only if the judge says no, for a
repair, and every place that speaks of it says so in the same words
(`harness_core::waiting::KEPT_ASKS_ONLY`: `asks a model only if the judge says no to it`). An
answer given for another test program is judged by the one in place, in a new attempt of that test
program. `--retry` judges a kept answer first too, and so does `harness run`, which passes
`--retry` as soon as a piece has a finished attempt. **Once the answer is judged, green or red**,
the file moves to the attempt's `withdrawn/not-judged.json` (`not-judged-2.json`, … when there is
one), and so does the file of any other attempt of the piece that waited with the same `answer`;
nothing asks for it from there. **An answer another attempt took over** (2026-12-22; it was given for
another test program) is put away the same way in the attempt it was given to, with `why` saying
which attempt took it: at once when that one judged it, and, when that one finished before it came
to it (the first answer already passed), then. A run cut short while it judged left no file: one is
written straight into `withdrawn/`. So no later command judges it again, with a connected model
either. Two things are known and left as they are: when the harness is killed between storing the
judged turn and writing that file, the next `--retry` with a connected model judges the answer once
more; and an answer put away because the first one already passed was never judged, and stays put
away when the attempt that passed is dropped.

**The same for an answer that was only never judged** (2026-12-22): before a new first question is
put, `migrate` and `gen-driver` also go on with a try of the same C and asker that stopped between
an answer and its verdict (a hand-off answered under older words; a live answer whose judging was
cut short), and with one an earlier harness ended as `truncated` for a count, when its answer is
whole to today's reading and no other try had it judged. Where two such answers wait, both are
judged before a repair is asked for, and one repair is asked: of the try that is further along (the
one with more judged turns; of two with as many, the one whose question is out already, else the one
judged last). A try left for the other is closed with the turns it has (`red`) only when it is not
the one further along and its own question is not out: so what its repairs brought is not begun
again, and an answer somebody is writing for it is still read. When its question is out the command
ends waiting for that one, and later commands do too, in the words it was put in. Two limits are
known. The try with more judged turns is gone back to only within the command that judged the
answers, or while its question is out. And when the words of that question would be others today, a
second question can be put beside the one that is out; an answer to the older one is still found. `gen-driver` judges an
answer to the question for a stronger test program too when it would put the ordinary question
today; the other way round it does not, so that an answer that was to be a first test program
never takes the place of the one in use.

**A question nobody answered** (2026-12-22) stays where it is when another try takes its place. It no
longer counts as waiting, in any reading, once another try for that C was accepted since; and a
first question whose words changed does not either once another try for the same C was asked for in
the same way after it (by the same provider and model, with the same requester and note): an answer
to it is still judged. Of two records without a `step` only an accepted one is known to have taken
its place, and not that of a question to change what is in use. In a project where only some records
have a `step` (every one made before 2026-12-22, until a command writes the first), an accepted
attempt can so make a question read as left unanswered that was in truth asked after it: it reads
right from the next command on that writes a record of that question. `state status` then says `left
unanswered` or `replaced` in place of `in-progress` (`left unfinished` for a try cut short before it
asked), and a line for the try: `its question was replaced by a newer one; an answer to it would
still be judged`, or `its question was left unanswered: another try was accepted, and nothing waits
for it`; `run --list` says it for a piece that is not in Rust, and the cockpit on the try. A try at
the test program is named only when it was replaced. The `unit` event
carries them as `tries_left [{attempt, words}]`.

`withdrawn` is for a repair of the Rust that an earlier harness asked for after such a failure: when
the attempt's `attempt-verdict.json` lacks `c_asked_first`, failed at these two checks alone and
says the C alone failed or printed otherwise, and the question is unanswered, `migrate`
(and only there: every verdict made since says `c_asked_first`) moves it to
`attempts/<id>/withdrawn/<key>.request.json`, takes the turn out of the record (it is kept in
`withdrawn`), says so, and goes on. A question asked again after that stays, and one whose taking
back was cut short is finished by the next `migrate`. Nothing is deleted.

Two things follow, and are meant: while a kept answer waits that the command would take (its own
try, the same provider and model, the same note or none), `--retry` judges that one and
buys no fresh one, and in every other case it asks anew; and a try whose result an older harness
recorded as varying keeps that verdict, without `c_asked_first`, so its question can be taken
back once and is asked again after a full judging.

**Only for its own C** (2026-12-22): a kept answer counts while the attempt's `unit_source` is the
piece's C as it is now. Once that changed, no command or screen says that it waits, the next
`migrate` asks anew, and how that ends is what is shown; the attempt stays where it is, and
`harness drop-try` sets it aside.

**Until a later try has finished** (2026-12-22): once a later try for the same C ended, green, red
or otherwise (a later sample of the same question, or an attempt whose `step` is higher than the
answer's; where neither has one, only an attempt that was accepted), the piece reads as that try left
it, in `run` and on every screen, and no longer as kept; while the piece is not in Rust, `state
status` adds one line, `its answer was never judged, and a later try has finished since: …`, with the
command that judges it. The same holds once another try had that answer judged, and when the
question or the answer cannot be read any more. The file stays: `migrate`, asked for the same way,
still judges that answer before it asks a model anew, since nobody ever judged it.

`harness run` says the refusal whole, leaves the piece out as not moved and goes on with the next.
Run again, it measures the piece's test program first when that is due (a switch was set), then
judges the answer.
**Its own answers only** (2026-12-22): a run asks with no label, no note, and the provider and
model it was given (else the configured ones), so it finds only what was kept so. A kept answer
that the cockpit's chat asked for (its traces are in `traces/chat/`), that began from an earlier
try with a note, or that another provider or model gave, is left out with that reason and the
command that judges it, after `gen-driver <UNIT> --measure-again` when its test program comes
first: `its Rust is kept, not judged yet; a run goes on with its own tries only, and this one was
asked for in the cockpit's chat: `harness migrate <UNIT> --requester=chat …` judges it, and asks
a model only if the judge says no to it; or `harness drop-try <UNIT> --attempt=<id>` sets it aside,
and the run asks a model anew`. One that began from an earlier try whose test program is another one
by now is judged by no command (that try would have to be judged first): there every place names
`drop-try` alone. The words of the refusal name `harness run` only when a run would take the
piece and judge that answer.
After three in a row whose answer is new to this run it stops (`run-end`'s `stopped`:
`not-judged-in-a-row`) and says what they
are: where the C did not end, that this machine is too busy or too slow or `[oracle] timeout_secs`
too short, since every further answer would be paid for and judged no better; the same, of the Rust,
where a run of that did not end for the first time and the C ended; else that the set-up
is not at fault; and the command for the piece that would have come next. An answer that was there
before the run came to its piece (kept, or counted by a try and kept again when `migrate` takes
back a wrong question for its repair) cost nothing now: judged again in vain, it neither counts nor ends
the row, so pieces that can never be judged keep no run from the later ones. They do not count
towards the three that stop it for that. A measure of a test program that could not be made asks no
model, and counts for neither. `run --list` and `state status` say that the answer is kept, and the
command that judges it (with `--retry` for a second or later sample); the
report's attempt summary carries that command as `kept` (the `drop-try` one where no command judges
it). The cockpit's state of such a piece is
`Rust kept, not judged yet`, and harness-mcp's `harness_status` and `harness_unit` give
`kept_not_judged {attempt, means, why}`.

Once a measure of the test program passed since (`gen-driver <UNIT> --measure-again`, on the C and
the text the try was made for), a kept answer whose `why` says that the C did not end gets
`"ended_with_c_alone": true`. When it ends so again with the Rust of other pieces linked, the words
no longer speak of a busy machine: that Rust is named as the suspect.

**A re-check of Rust in use that ends so** is stored beside the verdict, which stays:
`units/<id>/oracle-not-judged.json`, `{"unit", "when", "switches"?, "pieces"?: [<unit>], "why",
"verdict": "<the hash of oracle-latest.json>", "cut_off"?: {"unit_source", "driver"?, "dependencies"?,
"whole_program"?, "limit_secs"?, "again"?, "ended_with_c_alone"?, "on_the_list"?}}`. While it is there, and is of that verdict,
`state status` adds `not-judged` to the stale inputs and shows `[verified; not judged since]`
with what to do; the report carries it as `not_judged`. The piece does not count as current
anywhere: `run --list`, `build` and the cockpit name it as one that needs attention (never as
`done · re-check due`, since a re-check alone may not help), and harness-mcp gives `not_judged
{when, pieces_with_a_part_in_it, means, do}`. `export` goes ahead when nothing else about it is
out of date, says it, and writes it into the README under Worth knowing; otherwise it refuses,
with what stands in the way. `verify --behind` takes such a piece again, goes on with the others
after one, names it at the end and exits 1. The next verdict on the piece moves the file to
`units/<id>/withdrawn/`; one made by an older harness ends it too, by its hash.

`cut_off` is there when runs of the C were cut off, with the files of that check. `again`: the check
before it ended so too, on the same files, and a run was given no more time than then (`limit_secs`:
after a person raised it, as the tool advises, it is a first time again; with nothing but C
linked, a measure that passed in
between takes the first away, as in `driver-not-measured.json`). `ended_with_c_alone`: a measure of
the test program passed since the first. `on_the_list`: seen for the second time, with nothing but C
linked and beside runs that ended, it is certain of the test program and went to
`found-to-vary.jsonl` (`seen_twice`). What `verify`, `state status` and the end of `verify --behind`
say follows from these: the first time that a busy machine does it too, with the measure for when it
happens again; the second time that it did, and the measure, or that the test program must be mended
when it is on the list; after a measure that passed, that the Rust of the linked pieces is the
suspect, by name; of the whole program, `timeout_secs`.

## Oracle checks added to every `verify` (c-abi-differential)

Order: `symbol-set` → `capabilities` → `driver-shape` → `differential-driver` →
`whole-program:*` → `sanitizers` → `sanitizers-rust` (only for a candidate crate holding
`src/cmem.rs` as a regular file) → `boundary` (opted-in units only, and only when
everything before it passed — see "The boundary check"). A red `symbol-set`,
`capabilities` or `driver-shape` ends the run (nothing is linked or run).

- **Every C compile passes `-ffp-contract=off`** (Apple clang on arm64 fuses
  multiply-add even at -O0; the reference Linux build and Rust do not);
  `inputs.toolchain` gains `cflags: -ffp-contract=off`.
- **`__FILE__` is the file's path from the project's root** (since 2026-12-23) in every build of
  the project's C that is run, compared or measured (`verify`, a test program's checks, the
  whole program's builds, the features map, `inputs check`, `export`, `build`, `perf`): each
  compile gets `-fmacro-prefix-map=<root>/=` after its other arguments. It was the full path on
  this computer, which no other computer repeats. A copy the harness
  compiles (a planted bug's file, a header's folder, the features map's mirror) gets a second
  one after it, its own folder as the original's; the copy's folder is the longer of the two and
  comes last, so a compiler that takes the longest match and one that takes the last agree. A
  part of a cut file has its original's name from its `#line`.
  The builds stay as they were, full paths and all, where the compiler does not know the flag
  (gcc before 8, clang before 10; asked once, `cc -fmacro-prefix-map=… -E -x c /dev/null`; when
  the compiler ends with an error the same line is asked without the flag, and when that fails too
  the command stops with the compiler's own words; one stopped from outside is asked once more,
  and then the command stops too), where the project's path holds `=` (the flag's own separator),
  where the C includes a file by `__FILE__` or `__BASE_FILE__` (by the name, or by a macro of the
  C or of the configuration's `-D` flags that is written with it, through as many macros as there
  are), which finds a file by a full path only, and where the project asks for it:
  `[oracle] full_file_paths = true` (below). It is one decision for the whole project, never one
  file at a time. The questions then say so.
  A compile of the project's own C that the compiler refuses while the folder is taken away says
  the compiler's words first, then one line that names `full_file_paths` as something to try; only
  where the project's text uses `__FILE__` or `__BASE_FILE__`, or includes a file by a macro.
  Which of two such flags counts is proved for Apple clang only (the longest match); that gcc
  takes the last one given is from memory of its sources, and not proved.
  No record names the flag and none went out of date with it: a verdict, a test program's
  validation, a features map and a speed measure rest on the files' contents, the settings
  (`full_file_paths` is one) and the tools' versions.
- **`capabilities`**: undefined symbols of the candidate crate's OWN archive members
  may not reach the classes `fs env process net os thread time dl syscall mem signal` (std paths
  by legacy mangling; libc names incl. process control: `kill ptrace sigaction
  signal raise getppid _exit …`) unless the C unit's own unresolved calls use that class (or
  its plan's `built_calls`, *since 2026-12-19*);
  no `asm!`/`global_asm!`/`naked_asm!` anywhere in `src/`. `std::thread::local` is
  exempt (`thread_local!`), and *since 2026-12-16* so is exactly `std::process::abort`, for
  every piece: it ends the process, which any Rust already does by panicking under
  `panic = "abort"`; whether it aborts where the C does is the differential check's
  business. No candidate member found → fails closed. Starting a thread through std reads
  `RUST_MIN_STACK` (`std::env::_var_os`) unless the builder has a stack size, and whether
  that read stays in the candidate's own member depends on the optimizer: a sized
  `Builder::new().stack_size(N).spawn(…)` in one helper called from two places keeps it
  (std's generic thread start is not inlined, so the size is not seen; zstd's `u-pool`,
  2026-12-19). **The thread rule** (*since 2026-12-19*, `capabilities::thread_rule_breach`):
  for a piece granted `thread`, that one name (legacy `_ZN3std3env7_var_os17h…E` or v0
  `…_3std3env7__var_os`, no other name of the `env` class) is excused when `src/logic.rs`
  and `src/ffi.rs`, every byte, comments and strings included, hold: (1) not the three
  letters `env` anywhere, not even inside a longer word; (2) no identifier `link_name`,
  `asm`, `global_asm`, `naked_asm` (a symbol named in a string, escapes and all); (3) no
  identifier `include`, `include_str`, `include_bytes`, and every `mod` opens a module
  written in place (`mod name {`), so no code comes from another file and a `path`
  attribute has nothing to act on; (4) every identifier `stack_size` a method call
  (`.stack_size(`); (5) every identifier beginning with `spawn` a method call standing right
  after `.stack_size(…)` (balanced round brackets, white space between the tokens, no
  comment or quote inside). Then every thread start has a size and std's read never runs;
  the passing detail ends `; std's read of RUST_MIN_STACK when a thread starts is excused:
  every thread start has a stack size`. A file that cannot be read fails closed. When the
  read is in the object and a condition fails, the detail leads with that condition, its
  file and line, and the way out (`line 21 of src/logic.rs holds the letters `env`: a piece
  that starts threads may not write them anywhere in its Rust, not in a name, a comment or
  a string; `, `line N of src/ffi.rs starts a thread another way than
  `.stack_size(N).spawn(…)` written as one chain: start every thread with
  std::thread::Builder::new().stack_size(N).spawn(…), and name nothing of your own
  beginning with `spawn`; `, …), the mangled names after it. Without the `thread` grant
  nothing is excused. A piece granted `thread` is told all this before it writes (the
  request's `[THREADS]` section: the calls that start threads, the sized chain with N the
  C's size or 2 MiB, what plain spawn would use, and what the two files may not hold).
- **`driver-shape`** (the driver is target-owned or model-written): compiled alone,
  its object defines exactly `main`; its undefined symbols ⊆ unit symbols ∪ the unit's
  exported variables (2026-12-08: the test program may use them as the program's own code
  does; the source lint's callee-only rule is for the functions) ∪ a fixed
  libc allowlist (stdout/stderr printing, pure mem*/str*, malloc family, abs/div,
  libm, ctype, errno, compiler-emitted fortify/stack-protector names — fortify only
  as `__<allowed>_chk`); no weak references; plus a tree-sitter source lint (no asm,
  attributes, pragmas, `__` identifiers, function-like macros, `##`, digraphs,
  `#include` beyond the unit's headers and a fixed system set (a quoted one holding `..` only
  when, taken from a folder the driver searches and resolved without leaving the project, it
  is exactly one of the unit's headers, as its C spells `"../common/x.h"`; a folder reached
  through a link is not used for this, 2026-12-19; a refusal names the accepted spelling when
  one header has that file name), unit symbols only as
  callees or prototypes, no `%p`, no `uintptr_t`/`intptr_t`). A unit with the file grant
  may also leave `fopen fclose fread fseek ftell rewind fgetc getc fgets feof ferror
  clearerr remove rename` undefined. A unit with the stream allowance (2026-12-10: its C
  reads a stream it is handed, and it has no file grant) may also leave `fmemopen fclose
  ftell` and the eight stream-reading functions (`fread fgetc getc fgets ungetc feof ferror
  clearerr`) undefined — no `fopen`, `tmpfile`, `fdopen`, `freopen`, `open_memstream`,
  `fseek`, `rewind` or `stdin` — and must call `fmemopen`; a test program that does not is
  refused: `the unit reads a stream it is handed, and this test program never makes one: it
  must make its input streams in memory with fmemopen`. Its test-program request gains a
  `[DRIVER STREAMS]` section directly after `[C SOURCE]` (where a file unit's
  `[DRIVER FILES]` stands; fixture `driver-generate-streams.txt`); every other unit's request
  is byte for byte what it was. A refusal names the standard streams as C writes them
  (`stdin`, never macOS's `__stdinp`; each once, 2026-12-19), and the contract says
  beforehand that a test program names only `stdout` and `stderr`. *Since 2026-12-21* the
  names are one list, `harness_core::driver_calls`, read by this check and written out in
  the test-program contract (what the check accepts did not change): the contract says that
  a function or a variable of another piece is refused even though it is linked, that an
  argument only such a function could make cannot be made by calling it, and gives every C
  library name by kind. Accepted and not told: `exit` and `abort` (the contract asks the test
  program to return from `main`) and the names only the compiler writes.
- **`sanitizers`** (the C side): passes when the run ends well. *Since 2026-12-21* a failed
  one says what the sanitizer said: `sanitizer reported errors:`, then up to eight lines of
  the report's own (the kind of fault, the access, the block or variable, a runtime error's
  file and line), addresses as `<address>` and a thread other than the first as `T<n>`, so
  the words are the same on every run, and for each stack one line `in f, called from g`
  (a Rust function as Rust writes it, `u_hash_rs::logic::start`). The
  run has `ASAN_OPTIONS=symbolize=0` and `UBSAN_OPTIONS=symbolize=0` (no symbolizer is ever
  started); the function names are the harness's own reading of the program's symbol table
  (`nm`). A run that ends badly with no report says so: `with the sanitizers on the program
  ended with exit status N, and no sanitizer said why; the last line on its error stream:
  …`. Whether the check passes did not change. *Since 2026-12-22* it also fails, at a test
  program's acceptance (never at judging, where a piece in Rust keeps its verdict), when the
  run does not print or end as the plain `-O2` run did: `built with the memory checker, the C
  does not do what it does without it: stdout at line N, after "…"`, then a line `plain: "…"`
  and a line `with the memory checker: "…"`; a pass reads `asan+ubsan clean, and prints the same
  as without them`. For a unit allowed signals, a difference that goes away with the stand-in
  for signals silent is accepted and said.
- **`sanitizers-rust`** (a candidate crate holding the harness's memory module
  `src/cmem.rs`, which gives memory back through C's own allocator; every other
  verdict is byte for byte what it was): the test program built with the `sanitizers`
  flags and linked with the Rust exactly as `differential-driver`'s Rust side, run as
  that side is, with `ASAN_OPTIONS=symbolize=0:detect_leaks=0` and
  `UBSAN_OPTIONS=symbolize=0`. It is held to a reference made in the same step: the
  `sanitizers` check's C-linked build, run once more with those same options. Passes
  (`asan+ubsan clean with the Rust linked`, and what was not compared of a unit's signals: "Signals,
  once allowed") when no sanitizer reported and the run ends
  as the reference ended and prints the same bytes. Not the plain Rust-linked run: a C
  project can know it is built with AddressSanitizer (zstd's headers do; its work areas
  grow by guard bytes), so a size the test program prints from a piece still in C can
  differ between the two builds, and no Rust could pass. Otherwise red: the Rust-linked
  run ended otherwise (`with the memory checker on, the test program linked with the Rust
  exited 1, where linked with the C it exited 0: …`), or printed otherwise (`with the
  memory checker on, the test program printed differently linked with the Rust than
  linked with the C: ` and the differential's words), or the reference did not build
  (`the test program linked with the C did not build with the memory checker on, so the
  run linked with the Rust has nothing to be held to`). When the C-linked test program
  itself prints (or ends) differently under the checker than in `differential-driver`'s
  plain run, a red detail says so after its own words: `; the C itself prints differently
  with the memory checker on (stdout at line 1: the plain run printed "…", the checked run
  "…"), so part of this may come from how the C is built, not from the Rust`. And when
  the Rust-linked runs print the same with the checker as without, as the plain C does,
  the difference goes away with the piece's C: it comes from the piece's own C, which no
  Rust can match, and the detail is instead `the test program prints something that
  depends on how the C is built: …`, ending that the test program is what must change.
  That case is red too; nothing is excused. A report fails it with the fault in plain words first — `a block was given
  back twice`, `memory was used after it was given back`, `a block was given back that
  C's allocator never handed out`, `memory was read or written outside its block`, else
  `the memory checker stopped the run` — then ` (` and the report's first lines (no
  process id, no stack frames) `)`. A failed sanitized build is `sanitizer build failed:
  …`, as for `sanitizers`. Migrate's repair turn reads a report as evidence against the
  Rust (its own `[FAILURE CLASS]` explanation, fixture `migrate-repair-sanitizers-rust.txt`).
- **Run confinement** for every run of a built binary: a fresh per-run `TMPDIR` (the only place
  where it may write files; beside it `/dev/null` and its own output by the names of `/dev`), no
  reads under the home dir, the target root or the shared temporary folders except the binary and
  listed inputs, `exec` of nothing but itself, and since 2026-12-25 nothing else of macOS that is
  not named ("The confinements of what the harness runs", below).

**Observable output = stdout AND stderr** (post-M4 oracle fix, 2026-09-23). A built binary's
run that exits 0 is compared on both streams by `differential-driver` and every
`whole-program:*` check (verdict and driver-validation `inputs.toolchain` gain a final
`observable: stdout+stderr` entry; a record without it was judged on stdout only); C and Rust sides are written to `build/<unit>/drv_{c,rs}.out`
(stdout) and `drv_{c,rs}.err` (stderr). When both stderrs are empty and equal the
detail is the stdout-only form (`N bytes identical` / `outputs differ (lens a vs b,
first diff at byte i) at line …`); equal non-empty stderr appends ` (stderr: M bytes
identical)`; a stderr difference reads `stdout identical (N bytes); stderr differs (lens
…, first diff at byte …) at line …` or appends `; stderr differs (…) at line …` to a
stdout difference. Each differing stream says its lines (since 2026-12-19; before, the
byte position alone): `at line 87, after "…" and "…": the C side printed "…", the Rust
side "…"` — the number of the first differing line, up to 2 lines before it (the same on
both sides), and that line from each side, each at most 120 characters (a longer line is
shown from 24 bytes before its first difference, `…` at a cut end), `"` and `\` escaped,
tab and carriage return as `\t` `\r`, every other byte outside space to `~` as `\xNN`; a
side whose output ends before that line printed `nothing (its output ends before it)`,
and a line that differs only in its line end is marked `(no line end)`. The same words
end `whole-program:*`, `boundary` and `sanitizers-rust` output differences. A feature
scenario's detail does not carry them: it never quotes the program's bytes (the person's
own uses; docs/FEATURES-DESIGN.md §6.2). A recorded attempt whose repair evidence held
the older words no longer replays exactly (its evidence drifted). Repair evidence quotes stderr line
diffs after stdout's under `differential driver stderr, …`. Before any comparison,
every occurrence of the run's own fresh `TMPDIR` path in either stream reads `$TMPDIR`
(harness-injected per-run state, different for every compared run). Validation details
(`determinism`, `opt-levels`) label the stream: none (stdout only, the pre-fix
wording), ` on stderr`, or ` on stdout and stderr` (lens/first diff of stdout). Since
2026-12-22 they show the lines too, after the byte numbers: `the -O0 build prints something
else than -O2 (lens 12 vs 12, first diff at byte 10) at line 2, after "x = 1": the -O0 build
printed "y = 2", the -O2 build "y = 3" — undefined or unspecified behavior?`. A driver attempt
recorded with the older words still replays: its question is said to have drifted.
Migration note: before
this, only stdout was compared — M4's `014_pow_subfunction` (reports on stderr)
verified while wrong.

## The boundary check (design B, post-M4; docs/ORACLE-HARDENING.md §B, §B.R)

Opt-in per unit: `[unit.oracle] boundary = true` (kind-owned; a non-boolean is a plan
error). Every `verify` of an opted-in unit runs a ninth check, **`boundary`**, LAST and
only when every earlier check passed (recorded red turns keep their evidence). A unit that
does not opt in gets no `boundary` entry and no toolchain entry — its verdicts stay
byte-identical. When the unit opts in, `inputs.toolchain` gains `boundary:
sancov+guard-pages rt=<8 hex>` (blake3 of the harness-owned runtime, its headers, the
probe and the wrapper template), placed before `observable`, whether or not the check ran.

- **What it proves (§B.2):** for every call the unit's validated `driver.c` makes, the
  Rust touches only the driver objects the C touches during the same call, and within
  each only the elements inside the C's window (element = `sizeof *p` of the parameter;
  1 byte for `void *`/incomplete pointees). Objects are located by AddressSanitizer in
  the measure build (stack, heap, global; anything else passes through unshadowed and is
  counted); each object a call receives is copied into a fresh guarded shadow per call;
  pointers into shadows are relocated back on exit. Windows are the C's traced
  in-call hulls (unit compiled at `-O1` with sancov; `-O0` fallback), widened to the
  whole object when a learned untraced access falls outside (widened objects are named).
- **Details (closed shapes):** green — `Rust stays inside the C's footprint: <n> call(s),
  <m> guarded object(s) (<u> untouched by the C, <p> partially touched, <w> widened), <a>
  argument(s) unshadowed; tail and head layouts clean[; note: in call <k> the C reads the
  driver's stack through a pointer field (unchecked)]`; red (the candidate's, class
  `oracle`) — `in call <n> of <sym>, the Rust touched the object passed as `<param>` (<c> x
  <e> bytes) the C does not touch it in that call | below the C's window (elements [lo,
  hi)) | above the C's window (…)[ widened]; <tail|head> layout. …` (a widened window reads
  `[window widened to the whole object by an access the measurement did not trace]`), or
  `in call <n>, the Rust touched the object passed as `<param>` to call <m> of <sym>, which
  no longer exists: a pointer retained across calls (<layout> layout)`, or `the guard was
  tampered with (signal | handler | exception-port | canary | protection): …`, or `the Rust
  changed the driver's control flow (call <n> | arg <n>:<p>): …`, or `the guard record was
  altered (…)`; a different output — the standard `outputs differ …`; a crash elsewhere —
  `candidate run failed: …` (class `crash-timeout`), including `candidate run failed: the
  Rust ended the process inside call <n> of <sym>, which the C never does (…)` and
  `candidate run failed: the guard runtime stopped the run (<reason>; …)`; C side —
  `boundary driver invalid (C side): <harness reason>` (never candidate evidence: `migrate`
  turns it into a harness error exactly as a red `driver-shape`; `verify` demotes; `bench
  check` reports a PROBLEM). C-side reasons include an interface line that does not parse
  or names a type the unit's headers do not declare, a unit with no data-pointer
  parameter, a driver that does not run clean under its own measured windows, unit sources
  that disable instrumentation, and runtime limits (65 536 calls, 16 objects per call, 16
  MiB per object). A green detail names every widened object (`; widened (object-level
  only): call <n>: <sym>.<param>, …`, at most 6). The migrate judge applies the boundary
  explanation only to the fault and retained-pointer shapes; every other red keeps its
  class's explanation.
- **Fail-closed integrity (§B.R-1):** after every call the runtime verifies signal
  accounting (`ru_nsignals`), its own handler, the Mach exception ports, a canary page, and
  that every reservation's closed pages are still `PROT_NONE` and unaliased; a candidate
  that alters fault delivery or the guarded pages is red. A process that ends inside a unit
  call, or a run that makes fewer calls than the C, is red (the candidate's). `capabilities` gains the classes `mem`
  (mapping/protection) and `signal` (dispositions, exception ports, raw Mach messaging,
  thread creation, the traps); an opted-in unit's candidate is never granted either, and
  no candidate may reference `ruharness_*` or `__sanitizer_cov_*`.
- **Not proven (§B.9):** slice creation without access; memory reached only through a
  pointer field of an object (the driver-stack note above is the partial detector);
  unshadowed arguments and widened objects are object-level only. The unit's C is the
  reference by construction (a hostile unit can weaken its own check, never cause a false
  red). macOS + clang only until the Linux sandbox.
- **CLI:** `harness bench boundary --suite DIR [--case NAME]… [--allow-unsandboxed]` —
  calibration: the check alone on every verified unit, written nowhere; prints per case
  `GREEN | RED | VACUOUS | N/A | skipped` with the detail — VACUOUS is a passing check
  that guarded nothing (every data-pointer argument NULL, unshadowed or widened; not
  counted as green) — then one line per (symbol, parameter) with calls / untouched /
  partial / full / widened / unshadowed / null and a "no power" flag when the C never
  leaves the object untouched or partly touched, then totals; exit 1 only on harness
  errors. Nothing new is written to any ledger: the check is a function of `driver.c`,
  the unit source, the crate and the harness (`rt=`).

## Driver generation: `harness gen-driver <UNIT>`

Same trajectory engine as `migrate` (generate turn + ≤ `max_repairs` stateless
repairs; external/replay/live semantics; `--retry` samples; replay verification).

- **Attempts**: `units/<id>/driver-attempts/<d-id>/{attempt.json, candidate/driver.c,
  validation.json}`; traces/hand-offs in `units/<id>/driver-traces/`.
  `attempt.json` = the M3 attempt schema plus `"stage": "driver"` (optional field,
  omitted for migrate — pre-M4 records stay byte-identical); `driver` = `""`.
  Id: `d-` + 12 hex of blake3(`driver` ‖ NUL ‖ unit ‖ NUL ‖ unit_source ‖ NUL ‖
  provider_kind ‖ NUL ‖ model ‖ NUL ‖ generate request_key). Migrate ids are frozen
  (golden test). `Turn.kind` is OPEN, display-only: `translate | generate | repair`.
- *Since 2026-12-09:* attempt record: additive, optional **`linked`** — for a driver attempt,
  the ids of every other piece its test program is linked with (`deps::transitive` of the
  plan when the record is first written: `depends_on` and `needs`, each followed through, in
  the plan's execution order; a resumed attempt keeps the list it was first written with).
  Omitted when empty (a piece linked alone); never written by a migrate attempt; a record
  without it reads as an empty list. Not an input of the id. It binds a `blocked` answer to
  what was linked ("Pieces no test program can check", below).
- *Since 2026-12-09:* attempt record: additive, optional **`driver_rules`** — for a driver
  attempt, the version of the rules its test programs were checked by
  (`harness_core::driver::DRIVER_RULES`, raised whenever a change to those rules could turn a
  refusal into an acceptance: 1 before the field existed; 2 since a table entry is changed by
  flipping every bit; 3 since a unit handed a stream may make one in memory, 2026-12-10; 4
  since a quoted include may climb with `..` to one of the piece's own headers, 2026-12-19;
  5 since a function the main draw of planted bugs left uncaught is drawn on in its own
  places, 2026-12-19; 6 since a planted bug the person ruled out is not counted when it is
  missed, 2026-12-21; 7 since bugs are planted in all the code of a file the parser gave up on,
  2026-12-21),
  recorded when the record is first written (a resumed attempt keeps
  it). Omitted when 0; never written by a migrate attempt; a record without it reads as 0.
  Not an input of the id. A `blocked` answer given after a refused turn binds only under
  these same rules ("Pieces no test program can check", below).
- *Since 2026-12-22:* attempt record (both stages): additive, optional **`step`**, **`began`** and
  **`awaiting`**. `step` is the order in which the piece's records were last written: one more than
  the highest `step` in its `attempts/*/attempt.json`, `driver-attempts/*/attempt.json` and
  `attempts/*/not-judged.json` when this one was, so also when a try is accepted (`promoted`).
  `began` is what `step` was when the record was first written. `awaiting` is the key of the
  question the try waits on, written when a hand-off stopped there and gone once the try goes on.
  Omitted when 0 or absent; a record without them (an earlier harness's) says nothing of the kind.
  Not inputs of the id. **What came after what is read from these numbers, never from a file's
  time**, which a copy, a restored backup or a new checkout changes: which try is the newest, whether
  a later one finished, which one a command goes on with, which question it waits on. Between
  records without a number, what they say of themselves decides: for the newest, the one made for
  today's inputs, then the higher `driver_rules`, then one that began from another try, then the
  later sample, then the larger id. A file's time only orders or shows where nothing follows from
  it (how long a question has been open, the age of a try).
- *Since 2026-12-09:* **the request names the variables of other pieces.** For a unit whose
  plan entry has `uses_variables`, the generate request and every repair request gain a
  `[LINKED VARIABLES]` section after `[C SOURCE]` (and `[DRIVER FILES]`): one line per
  name, `- NAME, which piece <id> defines` (the unit whose `variables` holds it; `another
  piece` when none does), then a fixed paragraph: the driver is linked with those pieces'
  original C, so the variables exist with their real values; it must neither define nor name
  them (a header macro that expands to one cannot be used either). Every other unit's request
  is byte for byte what it was (fixture `driver-generate-linked-variables.txt`).
- *Since 2026-12-15:* **the request asks memory to cross the interface.** For a unit with the
  memory grant (`grants::memory_grant`: its C calls `malloc`, `calloc`, `realloc`, `free`,
  `strdup` or `strndup`; never the piece holding `main`, which gets no test program), the
  generate request and every repair request gain a `[DRIVER MEMORY]` section after
  `[C SOURCE]` and after `[DRIVER FILES]` or `[DRIVER STREAMS]` where the unit has one
  (before `[LINKED VARIABLES]`). It names the calls found (`grants::memory_calls`, the
  harness's order) and says the test program, linked with the Rust, is also run under
  AddressSanitizer (`sanitizers-rust`), so it must release all the unit hands out in every way
  the header allows, hand in blocks of its own `malloc`, overwrite its copy of what the unit
  copies, go on using the unit after releasing, and, where the caller can install the
  allocator, run cases with two static counting functions of its own and print both counts.
  Every other unit's request is byte for byte what it was (fixture
  `driver-generate-memory.txt`). *Since 2026-12-16:* the counting release function also
  counts its calls with a null pointer, and further cases make the installed allocation
  function return NULL at its Nth call (for several N, never a call whose result the unit's
  source does not check), printing what the unit returns and the counts, so the unit's
  out-of-memory paths run (cJSON, 2026-12-15: a Rust that skipped a `free(NULL)` the C makes
  on such a path passed a test program whose allocator never failed).
- *Since 2026-12-16:* **the contract is sent once.** The test-program contract is in the
  system prompt only, which every turn sends whole; the user message no longer repeats it
  as a `[DRIVER CONTRACT]` section (about 3,000 characters a request), so the sections a
  unit may gain (`[DRIVER FILES]`, `[DRIVER STREAMS]`, `[DRIVER MEMORY]`, `[LINKED
  VARIABLES]`) follow `[C SOURCE]`. The contract also gained one line: a symbol listed
  under `[ABI CONTRACT]` that none of the unit's headers declares is declared in the test
  program itself, once, as a plain declaration without `static`. The `driver-shape` check
  already accepted exactly that (the object leaves the symbol undefined, a unit symbol; the
  lint lets a unit symbol be prototyped), and refuses as before a definition of it or a
  declaration of a name outside the contract that the program uses.
- *Since 2026-12-21:* **the contract says what a refusal used to teach** (every
  `driver-…` prompt fixture changed; a test-program question asked anew, or still waiting for
  its answer, has a new key; no validated test program goes out of date, and
  `DRIVER_RULES` is the same, since no rule of a check changed). Beside the names above it now
  states: that stdout and stderr are each captured and compared on their own, and that the
  way to test a piece's messages is to call it so that it prints them, with one line of the
  test program's own written to stderr right before the call to name the case (never an
  assignment to `stderr` or a redirection: a piece in Rust writes to the error stream, not
  through C's variable); the project's settings and the warnings the test program is
  compiled with (`harness_core::driver::DRIVER_STRICT_FLAGS`); how to print a buffer (whole
  up to 256 bytes; longer: length, first 32 bytes, a 64-bit checksum) within the 256 KiB of
  stdout; and how to wait for a piece's threads (through the piece, or a loop on a `static
  _Atomic int`, which the source lint accepts; `_Atomic(int)` it does not).
- *Since 2026-12-09:* **the check before the first question** (`harness_oracle::test_link`,
  never on a resume, a replay or a re-check) links the unit as its driver will be linked,
  with an empty `main`, in `migration/build/<unit>/test-link/` (made fresh). When that fails,
  no model is asked, no attempt is written, nothing is left in the unit's folder, and the
  command ends with exit 1 and an `error` event of kind `harness`, its message one sentence:
  `` `<id>` cannot be tested yet: its C needs `NAME`, which nothing its test links defines
  (its own files and the pieces it calls or needs) `` (up to three names, then "and N
  more"); when the linker names nothing, `` `<id>` cannot be tested yet: its C does not link
  with the pieces it calls or needs — <its first line> ``; when a C file does not compile,
  `` `<id>` cannot be tested yet: its C does not compile as its test builds it — <the
  compiler's first error line> ``. A quoted line has machine paths scrubbed, is cut at 300
  characters (`…`), and shows control characters as `?`. A check that cannot run at all says
  nothing and the flow goes on.
- **Emission**: the path `driver.c` alone on a line, a ```c fence (```C or an
  untagged fence with the path label tolerated), the entire file, closing fence,
  final line `RUHARNESS_END_OF_OUTPUT` (before it the writer's notes, if any: "Emission
  contract"); or `<blocked>reason</blocked>`. Under
  `external` the reply is written as the `text` of the hand-off envelope (Global rules).
- **The screen**: before each candidate's validation, "gen-driver: checking the driver
  against the original C (it is built and run several times; this can take a minute) …";
  after the check where a promoted driver now lives kept the record of the check just
  made, "gen-driver: checked where it now lives: same file, same inputs, same output as
  the check just made"; before the full in-place re-validation of a promoted driver,
  "gen-driver: checking it once more where it now lives …".
- *Since 2026-12-22:* the contract says that the driver is run linked with the C built with
  the sanitizers too, must run clean there and print the same as in the plain build, and so may
  not print what such a build changes. A driver refused for it gets an explanation of its own
  (fixture `driver-repair-checked-differs.txt`). The system prompt changed, so a driver question
  an earlier harness left unanswered is asked anew.
- *Since 2026-12-22:* the contract also says that a type only a `.c` file of the piece defines
  may be written again in the test program, exactly as it stands there, for an object the test
  program makes or whose fields it prints; that an object the piece makes for its own functions
  is not looked into, because the Rust may lay it out in another way; and that the bans hold
  inside such a type. Where the piece is a part of a cut file, the words that introduce the part
  (`harness_core::cut::words`, in both questions) say that the other parts may read the file's
  types too, so any object of one that leaves the part's functions, or is handed to them, is laid
  out as the C has it, and a test program may fill and print it.
  No check changed: the source lint always accepted it
  (`driver_contract.rs`). `[DRIVER MEMORY]` gains a line for an allocator whose functions take
  an address of the caller's, however it is installed: the test program hands over the address
  of a variable of its own and prints how often that address came back and how often another
  did. Every `driver-…` prompt fixture changed.
- **Turn results** from the first failed validation check: `driver-build` → `build`;
  `driver-shape`/`symbols-called` → `check`; `determinism`/`opt-levels`/
  `sanitizers`/`mutation` → `oracle`; a timed-out run → `crash-timeout`.
- **Prompt confinement**: every source file put in any prompt (both stages) must
  resolve inside `source_dir`.

### driver-validation.json (`ruharness-driver-validation`, v1)

```json
{"schema":"ruharness-driver-validation","schema_version":1,"unit":"u-lib","green":true,
 "inputs":{"unit_source":"blake3:…","driver":"blake3:…","toolchain":["rustc …","Apple clang …","sandbox: sandbox-exec","cflags: -ffp-contract=off","planted bugs: drawn on, #if code included","observable: stdout+stderr"]},
 "policy":{"max_mutants":24,"min_kill_permille":600},
 "checks":[{"name":"driver-build","passed":true,"detail":"…"}, …],
 "mutation":{"sites":36,"sampled":24,"compiled":22,"equivalent":2,"killed":20,"survivors":[{"file":"…","line":5,"function":"rev16","operator":"literal","key":"3fa9…","start":118,"was":"8","replacement":"9"}]}}
```
**A missed bug is kept whole** (2026-12-21): each entry of `survivors` gains `key` (its
`Mutant::order_key`, blake3 of file, start offset, operator and replacement, 64 lowercase hex:
what a person names it by), `start` (the byte offset of the changed text), `was` (what the C
said there) and `replacement`. `was` and `replacement` hold only what the operator class can
hold (an operator's characters, a number, a type's words), exactly what the refusal's words may
show, and nothing else of the C; they are left out when empty. The four are optional: a record
without them was measured before the changes were kept and stays exactly as good
(`MutationStats::changes_kept` tells). An entry of `drawn_on` gains `missed`, the same objects
for the bugs its own draw missed, left out when empty.
**Bugs ruled out** (2026-12-21, "ruled-out.jsonl" below), each list left out when empty:
`mutation.ruled_out`, the main draw's bugs that were missed and are not counted because the
person ruled them out (a missed bug's object plus `reason`); a `drawn_on` entry's `ruled_out`,
the same for its own draw; `mutation.ruled_out_but_caught`, the bugs of every draw that the
person ruled out and this test program catches, which count as caught.
`planted bugs: drawn on, #if code included` (2026-12-19, before the `observable:` entry):
the record's planted bugs were drawn until enough changed the compiled code and planted in
`#if` code too. A record without it was measured the old way; it stays exactly as fresh as
it was (freshness never reads the toolchain), the cockpit's card says what its count is
(`DriverValidation::measured_the_old_way`), and `harness gen-driver <UNIT>
--measure-again` measures it again when the user asks.
Checks, in order, stopping at the first failure: `driver-build` (strict `-Werror=`
set on the driver's own TU), `driver-shape`, `symbols-called`, `determinism` (3 runs,
byte-identical stdout AND stderr, exit 0, stdout 1 B–256 KiB, each run within
`harness_core::driver::MAX_DRIVER_RUN_SECS` = 3 s, a third of the 10 s a mutant's run is
given; since 2026-12-19 the contract states the limit, read from that constant; since 2026-12-23
neither stream may hold the project's folder, whoever printed it: `what the test program prints
holds the project's folder on this computer, on stderr at line 1: "<target>/src/a.c: 10"…`. Such
an output depends on where the project sits, though the C passes against itself; a path to the
folder spelled through a link, in a `-D` flag for example, is not found), `opt-levels` (-O0 ==
-O2, both streams), `sanitizers`, `mutation` (a mutant is killed when EITHER stream
differs from the pinned run, or it fails/times out).

**Mutation adequacy.** Sites: every operator site in function bodies of the unit's
`.c` files (inside the branches of `#if` groups too, since 2026-12-19; never a directive,
a group's condition or a `#define`; inside what the parser could not read too, since
2026-12-21: a function whose head stands in each branch of an `#if` opens two braces for the
one that closes, and the parser then put the whole rest of the file, or all of it, in one
parse error, where nothing was planted. Whose body the code left loose there lies in is told
by a reader without a grammar, `harness_core::c_code`) — `arith relational logical bitwise
shift literal literal-zero not-delete cast-delete signedness string-literal` — plus
`table-element`: an integer literal that is an entry of an initializer list, at file
scope or in a function's own table, with every bit of its value flipped (`0` → `255`,
`128` → `127`; since 2026-12-09, it was `n+1` and file scope only: a table is read
through masks as often as by value, and `n+1` changes a bit such code may never read).
A function's table entry gets that one mutant, not `literal` and `literal-zero`. Sampling (no RNG): each unit symbol
first gets up to `ceil((max/2)/|symbols|)` of its own body's mutants in
blake3-key order, the rest of the budget fills from all mutants. **Trivial Compiler
Equivalence**: a mutant whose `-c` object is byte-identical to the original file's is
`equivalent` — discarded, never counted. A mutant's copy is compiled with
its folder named as the original's in `__FILE__` ("Oracle checks added to every `verify`"), so a file that names `__FILE__` (zstd's `fileio_asyncio.c`) is compared as
the original is. **Drawing on** (2026-12-19): the sample of `max_mutants` is the first
round of a draw (`harness_core::driver::draw_order`: rounds of the same sampling over
what earlier rounds left); mutants are built in that order until `max_mutants` of them
count (compiled, not equivalent), or the draw runs out, or `max_mutants × 4` have been
built (`DRAW_BUDGET_FACTOR`); only those that count are linked and run. `sampled` is then
the number tried (it may exceed `max_mutants`); what is tried does not depend on how many
are built at a time. Gate over the counted (compiled,
non-equivalent) mutants n: n ≥ 10 → killed ≥ ratio·n; 1 ≤ n < 10 → killed ≥ n − 1;
every unit symbol with ≥ 2 counted mutants in its own body has ≥ 1 kill. 0 sites or
all equivalent → passes, `not measured: …`. Sites but nothing compiles → harness error.
**C the harness cannot read** (2026-12-21) is a harness error too, never a pass and never a
failed check a model would be asked to mend: the reader without a grammar names the lines of
function bodies that hold something to change (`harness_core::c_code::plantable_lines`), and
of those this build compiles, at least half must have a place in each `.c` file
(`harness_core::driver::unread_code`): `the harness could not read src/a.c: it found a place to
plant a bug on 0 of the 221 lines of its code that hold one (line 157 has one it missed); this
is a fault of the harness, not of the test program, whose strength cannot be measured until it
is mended`. The check before a model is asked says it first, so no model is paid
(`TestLink::CannotBeMeasured`). C with nothing to change in what the build compiles passes as
before, and its record says that both readings agree: `mutation.nothing_to_plant: true`
(additive, omitted otherwise).
**Code in a header** (2026-12-21, `harness-oracle`'s `own_headers`): a piece's functions need
not be in its `.c` file (zstd's xxhash.c only includes xxhash.h). `cc -E` of each `.c` file says
which functions it compiles out of the project's headers and in which form
(`harness_scan::header_code`). A header is the piece's own when the piece compiles one of its
functions neither `static` nor `inline` (the form the rest of the program calls; another piece
can own the same header, by names pasted together from macros or by weak functions), or when no
other C file of the facts includes it. In such a header, the places in the functions the build
compiles and the piece's code reaches (its `static inline` helpers included, other pieces' or
not) count as those of its `.c` files do: in `sites`, in the draw, in `survivors` (whose `file`
is then the header), and for the rule on C the harness cannot read. Every other header is shared and gets no bug.
When the piece is a part of a cut file, the file it was cut from and that file's other parts are
not "another C file": the header stays the file's, and each of its functions is one part's, the
part that compiles it in the exported form, else the first by number whose code reaches it. So
the parts' `sites` add up to those of the file whole. **The header is
never changed where it is:** each such mutant has a folder `dv/mut-N/copy/` with the `.c` file
and every project file it includes, each at its own place, the header changed; the `.c` file is
compiled there, that folder's copies of its include folders searched first, and only this
piece's test program is linked with it. A header reached through a link is laid out at both
paths. Before the first one, the copy must compile with nothing changed (its object is what an
unchanged one is compared with) and must not compile with an `#error` in the header. A header
that does not pass is left out: `mutation.headers_left_out`, a list of
`{"file":"src/a.h","why":"a copy of src/a.c with the files it includes does not compile (…)"}`
(additive, omitted when empty), and the check's line says `; no bug was planted in its code in
src/a.h (<why>), so nothing is known of how well that code is tested`. A header the
place-finder cannot read (a place on fewer than half of the lines that hold one, asked of each
header alone) is left out the same way, its `why` starting `the harness could not read it: `; a
`.c` file it cannot read still stops the measure. Only a piece left with no place at all stops
it for its headers, with a harness error; the check before a model is asked tries the same
copies (`places_for_bugs`) and says it first, so no model is paid
(`TestLink::CannotBeMeasured`). A test program measured again (`measure_again`:
`--measure-again`, `--rule-out`, `--take-back`) meets the same fault. It is recorded only where
that hides nothing (`harness_core::test_program::may_be_settled`): the piece is in Rust, its
record does not count today, and neither that record nor the newest measure
(`driver-measure.json`) is red or planted a bug. Then its other checks are made, its `mutation`
check passes with those words as its detail, and `mutation.could_not_be_measured` holds them
(additive, omitted otherwise). In every other case the command stops with the harness error and
both files stay as they are; a piece still C is refused before anything runs, in the words
`--promote` refuses it with. Such a record is a note, never a pass
(`harness_core::test_program::Unmeasured::is_a_note`). While the piece is in Rust it asks for no
other measure and lets `verify`, `run`, `build` and `export` go on; no other Rust is made or
accepted on it: `migrate` (with or without a steer), `promote` and `override` refuse with its
words, the cockpit greys the same acts (and of a piece whose test program is out of date, which
the commands refuse too: `UnitReport::judges_no_new_rust` is the one rule), and `bench` reads the test program as `not-measured`, so
the piece is `stale-verified`. Of a piece that is C again it does not count. A measure made since
on the same inputs rules over it: one that passes takes its place, and after one that does not
(`driver-measure.json` red) the test program is out of date, with `not_passed_since`. A command
that stops before measuring says how to go on: of a piece in Rust whose record does not count,
`harness verify` and `harness export --to <folder>`; of one that is C again with Rust in its folder, to put
the earlier Rust back or mend it and `harness verify` it. `state
status` shows `test-program=not-measured(<why>; <the command that tries again>)`, `run`, `build`
and `export` name the piece with those words, harness-mcp's `harness_status` and `harness_unit`
carry them as its `driver_not_measured` (beside `driver`, which stays "validated"; fenced,
absent for every other piece; one whose check does not count has `driver_out_of_date`, fenced,
and `driver_needs`, what comes first), and `run` and `verify --behind` end as if nothing
were due. The cockpit lists the piece as one that needs attention, and nothing waits for it. A
check that counts and left a header out (`headers_left_out`) is said in the same places, as
`test-program=measured-in-part(…)`, and not listed. Both are the report's
`test_program_unmeasured`: `{"why":…,"way_out":…,"in_part":false}`, omitted when absent. Every measure says that headers were looked in:
`mutation.headers_read: true` (additive; until 2026-12-22 written only when no place was found).
**Drawing on in a function** (2026-12-19): a unit symbol the main draw left with ≥ 2
counted and no kill (`harness_core::driver::uncaught_functions`) is drawn on in its own
remaining places before the rule refuses it: `compiled_first` over its places alone (the
same fixed order), built, compared and run as the others, `jobs` at a time in rounds of
`jobs`, until one is killed (the function is covered), its places run out, or
`FUNCTION_DRAW_BUDGET` (16) have been tried; what a round tried past the kill is left out,
so the record does not depend on `jobs`. Each function's tries are in `dv/mut-N/` after the
main draw's. zstd's u-fse_compress (the run of 2026-12-19) was refused for ever because the
only two bugs the draw put in the wrapper `FSE_writeNCount` cannot be caught by any test.
Every count above (`sampled`, `compiled`, `killed`, `survivors`, the ratio) is still the main
draw's; the extra tries are the optional `mutation.drawn_on` list, left out when empty, one
entry per function where something more was tried, in the order of the unit's symbols:
`{"function":"FSE_writeNCount","places":5,"tried":3,"equivalent":2,"compiled":1,"killed":0}`
(`places`: the function's places in all; the rest count its extra tries alone). A function
covered this way adds one clause to the detail, `; caught one in <f> after trying <n> more
of its places`; one still not covered says how far the draw looked in it, its main and
extra tries together: `; no planted bug was caught in: FSE_writeNCount (all 5 of its places
tried: 2 compiled to the same code as the original, 3 missed)`, or `(18 of its 41 places
tried: 1 did not build, 17 missed)` when the budget stopped it, and the missed list names its
missed bugs (both draws') first. A record made before this has no `drawn_on` and stays
exactly as good: a green one had every function covered by the main draw, so today's draw
gives it the same result.
The check's detail, in words: `caught 4 of 6 planted bugs — 181 places a bug could go,
96 tried: 88 compiled to the same code as the original (thrown out), 2 did not build, 6
counted; the rule asks at least 5 (all but one, as fewer than 10 counted)`. A failed check
then says what each missed bug was, sorted by file and line, at most 8 then `; and N more`
(`Mutant::change_words`, from the span's original text, which only shows what its operator
class can hold — an operator's characters, a number, a type's words — else the class
alone): `; missed: line 100 in g: `<` made `<=`; line 214 in f: the number 8 made 9`, the
file named when there are several. The repair request quotes the line, so the next test
program can aim at them.
Bugs in `#if` code: a bug in a branch this build drops compiles to the original's code and
is thrown out by the compare, which stays the judge. To spend fewer builds on them, the
compiler's directive pass (`cc -E -fdirectives-only -C`, as `directive_pass`) says which
lines of each `.c` file this build compiles; bugs on the other lines are drawn after all
the rest (`compiled_first`), and only when those ran out before `max_mutants` counted.
After the `promoted` line, one line says the test program's strength: `gen-driver: planted
bugs: <the check's detail>`, or, when the record has 0 sites, `gen-driver: no bug could be
planted in <unit>'s C, so this test program's strength was not measured`. After a refusal,
the same `planted bugs:` line follows the list of failed checks, without its `; missed: …`
part, and under it every missed bug is on a line of its own (`gen-driver: missed (10):`, then
`  1. 03a0e117  line 214 in f: the number 8 made 9`), rendered from the stored bugs by the same
function as `--missed`'s list, without the lines of C. The stored detail keeps the short form, at most 8: it is
also quoted to a model within 1,024 bytes.

**Bugs the person ruled out** (2026-12-21). A bug can change the code and nothing any test
could observe; the tool cannot tell and does not guess. A bug ruled out on today's C is still
planted, built and run. Not built, or the same code as the original: as without the decision.
Caught: it counts as caught, and the detail adds `; you ruled out line 220 in f, but this test
program catches it`. Missed: its outcome is `RuledOut`, not counted, so the draw goes on in its
fixed order until `max_mutants` count or the budget is spent; the rule for every function and
its own draw leave it out the same way, and it is never drawn again. The pass rule is the same
over what counts. The detail always says the number: `caught 15 of 24 planted bugs; 3 more were
ruled out by you as changing nothing a test can see — 279 places a bug could go, 31 tried: 4
compiled to the same code as the original (thrown out), 3 ruled out by you, 24 counted; the
rule asks at least 15 (600 in 1000, without the 3 you ruled out)`; a function's own draw says
its own (`(18 of its 41 places tried: 1 ruled out by you, 17 missed)`). When every bug that
changed the code was ruled out, the check is refused: `no planted bug is left to count: 2 were
ruled out by you as changing nothing a test can see, and no other changed the code, so nothing
shows that this test program can catch a bug (…); take one back, or ask for a stronger test
program`. (`not measured: …` stays a pass for the two cases it always named.)
With no decision on file, every record and every line is what it was.

**One answer on whether a test program's check counts** (2026-12-21,
`harness_core::test_program::check`): `state status`, `run` and its `--list`, `migrate`,
`promote`, `bench`, `gen-driver` and the cockpit all ask it, so none calls a check current that
another calls out of date. A check of the harness's does not count when its record is gone or
cannot be read, is not green, was made without the stream rules for a unit that has them now, is
of other C, of another test program than the one in place, or of other linked pieces than the
plan gives today (each named: `the pieces it is linked with changed since it was checked: u-c,
u-b`), or when it rests on what no longer stands (below). `state status` then adds
`test-program=out-of-date(<why>; <what to do>)` with the command that clears it: `gen-driver
<unit> --measure-again` (no model), or `--promote` when the test program itself must change.
`migrate` refuses with the same words. What comes first is one answer too
(`Leaning::comes_first`), and it is the one the words name: where the way out names
`--measure-again`, the measure (of other C, another test program or other linked pieces than the
record's, a record that cannot be read, a decision taken back); once a measure of the same inputs
did not pass, a new test program. Of a piece still C `harness run` does it; it leaves the piece
out as needing attention only when what helps is the person's to do (a switch its C offers), or
when a green try waits that a new test program would throw away. A piece in Rust it leaves out.
When the new test program is the one in place, byte for byte, its new check is recorded in place
of the one that did not count (`gen-driver`, with or without `--promote`), and nothing is said to
be replaced. Nothing is said while the C changed since the plan: that comes first.

A record that is not green speaks of the files it was made on, too. When the C, the test program
or the linked pieces are others today, the words are `<what was found>, and <what changed>;
measure it again: …`, and the measure comes first (`it did not print the same on every run, and it
was checked on other C than the piece has now`); a pass is recorded in its place. Of the same files
its answer is a new test program. A check made with the memory checker is of its switches too: when
the `sanitizers` check is what did not pass and `memory_checker_defines` was changed since, the
measure comes first. In every other check the switches change nothing.

**What varied once varies for good** (2026-12-22). A test program found not to print the same on
every run is known to vary on the files it was found on: the same C, the same `driver.c` and the
same linked pieces, in whatever order a plan lists them (a file cut apart without a change is the
same). `harness_core::test_program::known_to_vary` is the one place that says so. It asks the
record, the newest measure and the list of all such findings (`found-to-vary.jsonl`, below), so an
edit that is undone brings the finding back, whatever was measured in between and whether that
passed. Of these files one check that passes proves nothing: the test program does not count,
whatever its record says; `--measure-again` measures nothing, says so, names the three and exits
10, with both records as they were; and a try whose answer is a text that varied before, the one in
place or an earlier one, keeps that finding as its result, so the next turn asks for a repair told
what varied. The way on is a new test program (`gen-driver <unit> --promote`), or a mended one:
once any of the three is another, the measure is offered again. Any change of their bytes makes
them others, a comment too. `gen-driver <unit> --promote` asks for a repair told what varied when a try
made the text in place; of a text a person edited it asks for a new test program, and the commands say
that this question says nothing of the edit. When a finished try it goes back to varies, and so does the
repair of that one, the command goes on to a repair of the last. A finding made on runs built with the memory checker is of those builds:
with other `memory_checker_defines` it is measured again.

**A record rests on the decisions it was made with** (`harness_core::ruled_out::leaning`). The
bugs a record left out are the ones in its `ruled_out` lists (the main draw's and each
function's own); it counts only while every one of those keys is still ruled out: the key's last
line is a `rule-out`, with `source` the record's own `inputs.unit_source`. One the test program
caught (`ruled_out_but_caught`) took nothing out of the count, so taking it back changes
nothing. When one no longer stands (or the decisions cannot be read), the test program is out of
date, as if it had not been checked: `migrate` and `promote` refuse, `harness run` and the
cockpit read it as out of date, `bench` as `stale`, and `state status` adds
`test-program=out-of-date(its measure rests on a planted bug you ruled out and then took back
(line 243 in f: the number 21 made 22); <what to do>)` (the report's `test_program_leaning`:
`why`, `way_out`, `not_passed_since`; omitted otherwise). What to do: `--measure-again`, or,
when `driver-measure.json` holds a red measure of the same inputs (`not_passed_since`), a
stronger test program. For a piece still C `harness run` makes the measure itself, or asks for
that stronger one; it leaves the piece out as needing attention first when its Rust is accepted,
or when a green try waits and only a stronger one would do. Ruled out again, the record counts again with no new measure: the
same bugs of the same C are left out, so a measure would find the same. A record that left no
bug out never reads the decisions.
**A record that planted nothing** (2026-12-21) is held to the same question: with `sites` 0 and
no `nothing_to_plant`, it was made before the harness asked twice, and it stops counting when a
`.c` file of the piece has a line to change by the reader without a grammar. The words are `its
strength was never measured: an earlier harness could not read lib/dictBuilder/cover.c and
planted no bug in it`, and the way out is `--measure-again`, which asks no model. Every other
record made before stays exactly as good as it was, those of a file only part of which was read
included (`sites` is then what was found).
The same for code in a header: with `sites` 0, no `headers_read` and no `could_not_be_measured`, a record stops counting when
the facts find a function of the piece in a header it includes and in none of its files, on lines
that hold something to change: `its strength was never measured: its code is in
lib/common/xxhash.h, and an earlier harness planted bugs in .c files only`, with the same way
out.

### driver-measure.json (2026-12-21)

`units/<id>/driver-measure.json`: the newest measure of the test program in place, green or
red, in the shape of `driver-validation.json` (its `inputs` say whether it still describes the
piece's C, test program and callees: `DriverValidation::is_fresh`). Written by every measure of
the program in place: a promotion (a first one too) and `--measure-again`, `--rule-out`,
`--take-back`. `driver-validation.json` stays the record that counts, by the same rule as ever:
a green measure replaces it, a red one leaves it. Only `--missed`, `--rule-out` and
`--take-back` read a measure from it, when it is fresh (else from the record); and the words of
a record that rests on a decision taken back look whether it is red.

### driver-not-measured.json (2026-12-22)

`units/<id>/driver-not-measured.json`: the note that some runs of a measure of the test program in
place did not end within the time limit, or could not be started. A busy machine does that to a
program with nothing wrong, so once it says nothing certain. It is made by the measures of the text
in place (`--measure-again`, `--rule-out`, `--take-back`, and `run` when it measures) when the check
that did not pass has such runs and nothing else is wrong with it: every other run ended well, and
all of those gave the same, which is also what the build without the checker or with optimisation
gave. One that gave something else is a result at once, said as that difference, and so is one that
had printed another line before it was stopped. A compiler stopped at
the same limit while it built the program for a check is such a case too. Then the command ends with `Error::CannotMeasure` (exit 1) and stores
nothing else: `driver-validation.json`, `driver-measure.json` and `found-to-vary.jsonl` stay as they
are. When the note is there already, of the same files, and a run is given no more time than then, the
measure is the result it is: stored as any other, and a finding of varying goes on the list with
`seen_twice`. A measure that passes moves
the note to `withdrawn/`, and with it the first time: a test program that hangs once in very many
runs may never be seen to twice in a row, and counts (known and accepted, 2026-12-22). A run ended by a signal, or that printed too much, is a result at once; so
is every run of a text a model has just handed over, and of a planted bug.

```json
{"unit_source":"blake3:…","driver":"blake3:…","dependencies":[…],"check":"determinism","of":20,"not_ended":1,"secs":60,"when":"2026-12-22T18:04:05Z","measure":"blake3:…"}
```
`unit_source`, `driver`, `dependencies`, `memory_checker`: the files, as in `found-to-vary.jsonl`,
compared the same way. `check`; `of`: how many runs it made; `not_ended`: how many of them did not
end within `secs` seconds (the run limit, or the shorter limit on a test program's own time);
`limit_secs`: how long a run was given then (`timeout_secs`; absent in a note of an earlier harness):
once a run is given longer, the next such measure is a first time again;
`not_started` (when not 0): how many could not be started. `compiler` (when true): it was the
compiler that did not end, and `of` and `not_ended` are 1. `measure`: the hash of
`driver-measure.json` then (left out when there was none); once another measure is stored the note is
no longer shown, and still counts as the first time. A file that cannot be read is no note.

It is never a pass and holds nothing up. While it is the newest thing said of these files:
- a test program whose check counts goes on counting. `state status` adds
  `test-program=measure-did-not-end(…)` (`--json`: `test_program_not_ended`), `run` and `run --list`
  name it once no piece is left to move, the cockpit's card and menu offer the measure, and the chat reads
  `driver_measure_did_not_end`;
- one whose check does not count is out of date as before, its reason ending `and in its last
  measure (<when>) 1 of 20 runs did not end within 60 seconds, which a busy machine does too`, and
  the measure comes first, whatever an earlier measure said. Not where a measure can clear nothing:
  known to vary, a rule that asks for a new one, or a print the memory checker changes.

### found-to-vary.jsonl (2026-12-22)

`units/<id>/found-to-vary.jsonl`: every set of files a test program of the piece was found not to
print the same on every run on, one JSON object per line. Written by `gen-driver` wherever a check
of a test program finds it: the check of a model's answer, the check where a promoted one lives, and
every measure of the one in place (`--measure-again`, `--rule-out`, `--take-back`); and by the
judge, below. Only ever added to; the same files are listed once. Absent until the first finding, as
in a project an earlier harness made: there the two records are all that is known, and what they had
found is added before they are replaced. A record that cannot be read stops nothing, since a new
measure is the way out of it: one line says that what it had found is not kept.

```json
{"unit_source":"blake3:…","driver":"blake3:…","dependencies":[{"unit":"u-a","kind":"c","digest":"blake3:…"}],"check":"determinism","detail":"the test program does not give the same result on every run with the C itself: …","on":"2026-12-22"}
```
`unit_source`, `driver`, `dependencies`: the piece's C, the test program's text and the pieces it
was linked with, as `driver-validation.json`'s `inputs` give them (`dependencies` left out when
empty; compared without regard to order). `memory_checker`: only for a finding of the `sanitizers`
or `sanitizers-rust` check, what those builds were given, as `inputs.toolchain` says it; such a finding counts only under
the same. `check`, `detail`: the check that found it and its words. `seen_twice` (when true): it was
seen in two measures, or two checks of the piece's Rust, of these files. `limit_secs`: beside it, how
long a run was given the second time. `on`: the day (UTC). A finding whose words show only a run that
timed out or could not be started, beside runs that ended well, holds only with `seen_twice`, and
only while a run is given no more time than that (`Finding::holds`): with a higher `timeout_secs`
under `[oracle]` it has lapsed, the test program is measured again, and the Rust is judged by it. Put
back, it holds again. What stops at such a finding names the setting beside the way to mend the test
program. A line of an earlier harness has no `limit_secs`: it holds under any limit, and the setting
is not named for it. The same rule holds for the Rust (below). Without `seen_twice` the line, or an earlier
harness's record that says so, is no finding.
Such a record is not copied to the list, such a line stays where it is and nobody goes by it, and
the test program is measured again. The reader
(`harness_core::found_to_vary::load`) is strict: a link, a file over 4 MiB, an unknown key or a
malformed line is an error that names the file and the line, and the piece's test program then does
not count until the file is put back. `migrate`, `gen-driver` and a `verify` that would go by it stop
with that error and `Put that file back as it was (git)`, the first two before a model is asked.

Such a finding is recognised by its words
(`harness_core::verdict::says_test_changes_from_run_to_run`): those of a piece whose test may run
threads (`the test program does not give the same result on every run with the C itself: …`), and
those of every other piece, `run 2 printed something else than run 1 …` and `run 2 left other files
than run 1: …`. `the -O0 build prints something else than -O2` is not one: that is a difference
between two builds, and each of them may do the same on every run.

The judge finds the same fault while it judges Rust. When every piece the test program was linked with
there was C (`dependencies` of the verdict's `inputs` holds no `rust`), it ran as it does in its own
check, and the finding goes on the list too: from `migrate`, `promote`, `override` and `verify`
(`found_to_vary::add_judged`). With a linked piece in Rust it does not: the fault may be that piece's,
and the list says what a test program does with C alone. Runs that were cut off are no finding of a
verdict: every command ends with `Error::NotJudged` (**When the C does not end**, under the memory
checker), and only the second `verify` in a row on the same files that saw it puts it here, with
`seen_twice`. With a linked
piece in Rust a second time still adds nothing here: `verify` then names `--measure-again`, which
links nothing but C, and says that if that passes, the linked Rust is the suspect. In the
same cases a verdict of `verify` that passes is held to the list: it is red, with the check and words
of the finding, until the test program (or the C, or a linked piece) is another. A replay that
`bench` makes writes nothing here.

### rust-found-to-vary.jsonl (2026-12-22)

`units/<id>/rust-found-to-vary.jsonl`: every time a check saw the piece's Rust give another result
on some of its runs (`the Rust does not give the same result on every run: …`, or a memory fault on
some runs only), one JSON object per line, only ever added to. Rust in this list is never accepted by
a check that passes, whatever became of the try that saw it: finished, dropped, its repair dropped or
refused as too large, its question asked in other words since.

```json
{"files":"blake3:…","inputs":"blake3:…","modules":"blake3:…","check":"differential-driver","detail":"the Rust does not give the same result on every run: 1 of 20 runs …","on":"2026-12-22","attempt":"a-…"}
```
`files`: the digest of the Rust's own two files, `src/logic.rs` and `src/ffi.rs`, whatever a reply
says around them. `inputs`: the digest of what they were
judged with (the C, the test program, the tools with the memory checker's switches, the linked
pieces in any order: `harness_core::verdict::judged_by`). `modules`: the digest of the harness's own
modules beside them (`src/sys.rs`, `src/cmem.rs`, `src/layout.rs`: those the crate holds; left out
when it holds none, and such a line holds beside any). A line holds for the three together: with another compiler, another linked
piece, or a module a later harness mended, another program runs, and the Rust is judged anew.
`check`, `detail`: the check that
saw it and its words. `on`: the day (UTC). `attempt`: the try, where the check knew it.
`seen_twice`, `limit_secs`: only on a line about runs that were cut off (below). The same
three digests are listed once, or once more when such a line has lapsed.

**Runs that were only cut off hold nothing the first time.** Where the only runs that did not match
the C did not end within the time limit, or could not be started, nothing certain is said, since a
busy machine does that too (`harness_core::verdict::says_only_cut_off`, which reads the words of a
test program's runs too). A run that ended and did not match is certain at once, whatever was cut
off beside it; so is a memory fault. The words quote one run that did not match, and are read by
that one.

The first time is a note beside the list, never a line of it, so that every line of the list is one
that was held against the Rust: `units/<id>/rust-not-ended/<16 hex>.json`, one line's object, its
name taken from the three digests, so that two texts judged in turn do not take each other's place.
What happens to the Rust that time:

- a reply `migrate` was judging: `Error::CannotMeasure`; the answer is kept
  (`attempts/<id>/not-judged.json`), no repair is asked for, and the same command judges it again
  before anything new is asked, with `--retry` too. A run says the piece is not moved. When another
  check found something certainly wrong beside it, the turn is red for that, and its repair is asked;
- a finished green try that is judged again: `Error::CannotMeasure`, and no repair is asked for;
- a hand edit: `Error::CannotMeasure`, and no attempt is recorded, so that the same command can
  record it later;
- the Rust in place (`verify`): red, and the line under it names `verify` itself; `state status` says
  it too (`"rust_only_cut_off": true` in its `unit` event), and the cockpit shows the piece as one to
  check again, not as failing;
- a try put in place (`promote`, `migrate`): red, rolled back, and the words name `promote` for that
  try, which asks no model.

A fully green verdict of the judge on the same three digests takes the first time away: the note
moves to `rust-not-ended/withdrawn/`, as `driver-not-measured.json` does. **So only twice in a row
counts, and that has a price:** Rust that hangs once in very many runs can turn red and green again
without ever being held to it; each red says so. The second time in a row the finding goes on the
list with `"seen_twice":true` and `"limit_secs"`, the time limit of one run the second time (never the
longer of the two: a second time under a longer limit is a first time again); the note is moved away the same way; the turn is red, and its repair is
asked for. **Such a line holds while a run is given no more time than that.** With a higher
`timeout_secs` under `[oracle]` it has lapsed, and the Rust is judged anew; put back, it holds
again. A note lapses the same way. The setting is the project's, so raising it frees every piece's
findings of this kind at once, not one piece's. Every other line holds under any limit.

Rust with a fault between its threads can both hang and print something wrong. So a certain finding
is always written down, beside a line about runs that were cut off too, and is the one that is said
from then on: a longer limit does not help against it. `found-to-vary.jsonl` does the same.

**What was refused for nothing but cut-off runs was never judged fairly.** Once its line has lapsed:

- `migrate --retry` judges that answer first, in a new sample, with a connected model as with a
  hand-off, and `harness run` does so for a piece it takes; a model is asked only if the judge says
  no: for a repair, or, where the command may ask for none, by the next `--retry`, which asks for a
  new answer. An answer another try had judged since is not taken again;
- `override` given the same edit judges it anew, as a new sample of it (`<id>.r2`), and says so.
  One that is the same as a model's answer is refused as before, and names `migrate --retry`.

**Cut-off runs take back nothing that was certain before.** When an answer was wrong for certain, its
repair was asked for, and the answer is then judged again under the same inputs with runs that are
only cut off, once or twice in a row, the question that is out is the one that waits: no other is
put beside it, and `migrate` says so in one line. The note, or the line, is written all the same.

What names the next step after a red `verify` of this kind: `verify` itself, in its own line and in
`harness run`'s for a piece it leaves out, for as long as nothing holds against the Rust.

Written at the moment it is seen: by `migrate` for a reply it judges and for a finished try it
checks again (one recorded green too: its record is never rewritten), by `verify` for the Rust in
place, by `promote` for a try it puts in place, by `override` for a hand edit. Asked by the same four
before they accept anything, through one function (`harness_core::rust_varied::known`). Where a
try's own `varied.json` would answer the same question, the list answers; `varied.json` stays what
the try's repair is asked with. `bench --recheck` accepts nothing and neither reads nor writes it.
A replay (`bench check --replay`) reads it, and writes nothing: no line, no note, and none is moved. A
project an earlier harness made has no list: there the tries' own files and the notes of their
repairs are all that is known, as before. The reader is strict, as that of `found-to-vary.jsonl`, and
its error says the way out: put that file back as it was (git). A crate without `src/logic.rs` and
`src/ffi.rs` (one written by hand another way) is not known by this list: `verify` says in one line
that the list was not asked, and adds nothing to it.

### ruled-out.jsonl (2026-12-21)

`units/<id>/ruled-out.jsonl`: the person's decisions on planted bugs, written only by
`--rule-out` and `--take-back`, only ever added to, one JSON object per line:

```json
{"key":"0e65…","file":"programs/dibio.c","line":241,"function":"DiB_fillNoise","operator":"literal","was":"0","replacement":"1","source":"blake3:…","action":"rule-out","reason":"a filler, nothing reads its values","on":"2026-12-21"}
```
`key` … `replacement`: the bug, as a measure keeps a missed one. `source`: the piece's C the
decision was made on (`inputs.unit_source`): on other C the decision has lapsed and counts for
nothing, since the key is built on a byte offset. `action`: `rule-out` or `take-back`.
`reason`: 1 to 400 bytes under the rule of every note a person writes (`note_problem`);
required for `rule-out`, optional for `take-back`. `on`: the day (UTC). For one `key` the last
line wins. The reader (`harness_core::ruled_out::load`) is strict: a link, a file over 1 MiB,
an unknown key, a blank or malformed line or a broken rule is an error that names the file and
the line, for a measure too: a decision is never dropped in silence.

**Promotion.** Green → `units/<id>/driver.c` is written, RE-VALIDATED IN PLACE, and
only then `driver-validation.json` is stored (red → rolled back). When the written bytes
are the ones the run's last green validation judged (by `inputs.driver`), the file in
place is first held to that validation: every input recomputed as a validation records
it (`inputs` and `policy` equal), no name a quoted `#include` of the driver spells (any
`#if` branch, read by the scanner's include reader) exists beside it where it now lives
(file, folder or link: the compiler looks there first, in the -O0 and sanitizer builds
too), `driver-build`, `driver-shape` and `symbols-called` run
there and equal its first three checks, the -O2 program run once prints and leaves exactly
its pinned run, and the driver's object is byte for byte the one its later checks linked.
Then its record is stored (the record a full in-place validation stores, when that
validation's trial changes behave the same twice); anything different → the full
validation in place, as before. A promotion with no green validation of those bytes in
the same run gets the full one. gen-driver never
replaces a driver that has no validation record (human-written) or a configured
driver elsewhere; replacing a generated one needs `--promote`. **Provenance (R6):**
once `driver-attempts/` exists (or a validation record does), `migrate` requires a
FRESH green validation. A red `driver-shape` during `migrate` is a harness error (the
driver's fault), never translator evidence.

## Benchmark suites: `targets/<suite>/`

Layout: `suite.toml`, `corpus.lock`, `cases/<upstream path>/` (one harness target
each: upstream `test_case/` + harness files), `heldout/<upstream path>/{test_vectors,
runner}` + `heldout/tools/…` (never inside a target root), `scores.json`.

- **suite.toml** (v1): `name`, `[upstream] repo tag commit` (40-hex), `[[battery]] dir
  split` (`public|hidden`), DERIVED `[[case]] path split library symbol runner`
  (`library`/`symbol` from the runner's `harness!` literals, else the case-dir
  defaults), `[[excluded]] path reason`.
- **corpus.lock** (canonical JSONL, sorted by path): header
  `{"k":"header","schema":"ruharness-corpus-lock","schema_version":1,"repo","tag","commit"}`,
  then `{"k":"file","path","upstream","hash"}`; `upstream = ""` marks a
  harness-authored LOCKED file (`heldout/Cargo.toml`, `heldout/Cargo.lock`,
  `heldout/patches/**`). Verification: every locked file a regular file, `nlink == 1`,
  exact name, matching hash; every regular file under `cases/`, `heldout/` locked or
  harness-owned (`cases/<case>/{harness.toml,AGENTS.md,CLAUDE.md}`,
  `cases/<case>/migration/**`, anchored to suite cases); no symlinks or special files;
  no case-folded path collisions.
- **scores.json** (`ruharness-bench-scores`, v1): `suite`, `corpus_lock`,
  `scorer_lock` (digests), `environment` (rustc, cc, OS + arch, sandbox, baseline
  cflags), `totals[]` per split (`cases scorable verified strict_pass blind_spots
  oracle_false_negatives unscorable c_baseline_invalid vectors vectors_passed
  vectors_skipped`), `cases[]` sorted by path: `class` (closed: `strict-pass |
  blind-spot | unverified | unscorable | c-baseline-invalid`), `pipeline`, `inputs`
  (unit_source, driver, validation, rust_crate, candidate digests), `c_baseline`,
  `rust`, optional `candidate` counts, `vectors[]` sorted by name with results
  (closed: `pass skip timeout not-run fail:<cando ResultType> fail:dylib-build
  fail:build fail:no-report fail:bad-report fail:runner-exit-<n> fail:runner-killed`).
  A vector's `has_ub` → `skip`, excluded from every denominator.
- **scores.json — unmarked-UB additions** (post-M4, additive, `schema_version` stays 1;
  no `deny_unknown_fields`, so older readers ignore them and newer ones default them;
  every field is omitted when absent/zero, so earlier records stay byte-identical).
  Design and rationale: docs/ORACLE-HARDENING.md §A, §A.R, §A.2.
  - `vectors[].c_sanitized` (optional): the SANITIZED C pass, run only on a vector the
    plain C passed and the verified Rust or scored candidate did not (on a non-infra
    result). Closed: `clean` · `ub:<kind>` — EXCUSED; `<kind>` ∈ {`bounds-safety-trap`,
    `stack-buffer-overflow`, `stack-buffer-underflow`, `heap-buffer-overflow`,
    `global-buffer-overflow`, `dynamic-stack-buffer-overflow`, `heap-use-after-free`,
    `stack-use-after-return`, `stack-use-after-scope`, `use-after-poison`} ·
    `sanitizer:<other ASan kind | malformed-report>` (recorded, not excused) ·
    `fail:<cando ResultType>` · `timeout` · the infra strings above (a PROBLEM, not
    excused). An EXCUSED vector (`unmarked-ub`) is excluded from the case's non-UB set
    exactly like `has_ub`.
  - `cases[].sanitized_build` (optional): `asan+bounds-safety` | `asan` (the C does not
    compile with `-fbounds-safety`) | `none` (did not build: a PROBLEM).
  - `c_baseline`/`rust`/`candidate` counts gain `unmarked_ub`: an excused vector is
    counted there INSTEAD of pass/fail on every side. `totals[]` gain
    `vectors_unmarked_ub`.
  - `environment` gains exactly one of `sanitized-pass: asan+bounds-safety` ·
    `sanitized-pass: skipped (runtime-not-found)` · `sanitized-pass: skipped
    (unsupported-platform)` — so a baseline recorded without the pass is incomparable
    (exit 1) with one recorded with it: re-baselining is deliberate.
  - `bench check`: a vector whose excusal is lost while its MEASURED Rust result is
    not `pass` is a regression (exit 10); any other `c_sanitized` change is drift.

## CLI additions

- `harness gen-driver <UNIT> [--target] [--provider] [--model] [--promote] [--retry]
  [--attempt ID] [--allow-unsandboxed] [--requester chat] [--answer FILE --answer-key KEY
  [--answer-bytes N]]` — exit 0 green · 10 red/blocked/truncated/
  format · 1 harness error (incl. awaiting external responses). Since 2026-10-20
  (docs/COCKPIT-WRAPPER-DESIGN.md §9.4, the cockpit's Make the test program): `--requester`,
  `--answer`, `--answer-key` and `--answer-bytes` as `migrate` has them — a labelled driver
  attempt mixes the label into its `d-` id (blake3(… ‖ request_key ‖ NUL ‖ `requester:chat`);
  unlabelled ids unchanged), its hand-offs live in `units/<u>/driver-traces/chat/`, an answer is
  checked as migrate's and one the run never asked for is `answer-unused`. Its end is an
  `attempt` event (`promotion` "promoted: the unit's test program" when the driver was
  promoted, "not promoted: not green" when red), and a red run's last message names the failed
  checks: "gen-driver: the test program did not pass: <check>, …".
  A new test program accepted for a piece already in Rust ends with the next command:
  `gen-driver: u-dibio is in Rust, and its Rust was checked with the test program this one
  replaces; next, `harness verify u-dibio --tool t` checks it with this one`.
  **A stronger test program** (2026-12-21): `--promote` on a piece whose test program has a
  measure of today's C and test program that missed a planted bug asks with three more sections
  before `[TASK]`, on every turn: `[DRIVER IN USE]` (the whole file), `[PLANTED BUGS IT MISSED]`
  (every one, numbered, `| `-quoted: place, change and line of C as `--missed` prints them, at
  most 24 KB, then how many were left out) and, when there are any, `[RULED OUT]` (the same with
  the person's reason, at most 12 KB); the task asks to keep what the old one tests, add what
  catches these, and print nothing that changes from run to run. A question too large to read is
  asked with the headers' comments shortened further, then without the file, which its section
  says. The command says in one line that the question shows them; when the newest measure is of
  other C or another test program, or was made before streams or signals were compared for a
  piece that has them, or it or the record cannot be read, it says which, names
  `--measure-again` where that helps, and asks the ordinary question. Decisions that cannot be read
  (`ruled-out.jsonl`) stop the command before a model is asked, for any test program: the new one
  is measured by them. The file, the C quoted and the reasons are each said to be data, never
  instructions; a reason's characters outside ASCII are written `\u{3b1}`. When some of the
  missed bugs were tried beyond those that count (a function's own draw), the line and the
  section say how many. Each repair turn chooses anew among the smaller questions, so one that
  outgrew the limit is asked without the file; a replay asks each turn as it was recorded.
  `--provider replay --attempt` asks with the sections the attempt recorded. The
  `[EVIDENCE]` of a repair after a red `mutation` check lists every missed and ruled-out bug the
  same way (before: ten at most, by kind alone; an attempt recorded so reads as drifted, never as
  a judge that changed).
- `harness gen-driver <UNIT> --measure-again [--target] [--tool] [--allow-unsandboxed]`
  (2026-12-19) — the piece's promoted, recorded test program checked once more where it
  lives under today's rules; no model is asked (refused together with `--provider`,
  `--model`, `--promote`, `--retry`, `--attempt`, `--requester`, `--answer`). Green: the
  new record replaces the old ("gen-driver: measured <unit>'s test program again and
  recorded <path>", then the planted-bug line) — exit 0. Not green: the earlier record is
  kept byte for byte and still counts ("gen-driver: its earlier record is kept and still
  counts; `harness gen-driver <unit> --promote … ` asks for a stronger test program") —
  exit 10. No recorded test program of the harness's: refused, with the command that asks
  for one. This is how a record measured before 2026-12-19 is measured again, piece by
  piece, when the user asks: such a record never reads out of date for it. Since 2026-12-21
  the measure is kept in `driver-measure.json` either way; a red one lists every missed bug,
  names `--missed`, and says whether the earlier record still counts.
- `harness gen-driver <UNIT> --missed [--target] [--tool]` (2026-12-21) — runs nothing, asks no
  model, writes nothing: the newest measure's missed bugs, all of them, numbered, each with a
  short key (8 characters, more when two of the list start the same), its place, its change and
  its line of C (at most 120 characters, other bytes escaped; two bugs of one line that read
  the same also say their column; a refusal lists the same without the C); then the bugs ruled out with their day and reason, those
  this test program catches, and the lapsed ones; then one line that says what to do next.
  Exit 0.
- `harness gen-driver <UNIT> --rule-out <KEY> --because "<REASON>" [--target] [--tool]
  [--allow-unsandboxed]` (2026-12-21) — keeps the decision that a missed bug changes nothing a
  test can see (`KEY`: at least 8 characters of its key), then measures again exactly as
  `--measure-again` does, with its exit code. Refused (exit 1, nothing kept), each with the
  command that helps: no reason or one that cannot be kept, a key that matches no missed bug of
  the newest measure or more than one, a measure that is not of today's C and test program, or
  one made before the changes were kept.
- `harness gen-driver <UNIT> --take-back <KEY> [--because "<REASON>"] …` (2026-12-21) — undoes a
  decision, then measures again the same way. These three are refused together, with
  `--measure-again`, and with the flags `--measure-again` refuses.
- `harness migrate` on a unit with no usable `[unit.oracle]` is refused (before any model call,
  exit 1) in words naming the missing stage, without an "invalid plan:" prefix (the plan is
  fine; fix pass 2026-10-20): "error: <unit> has no test program yet: make one first (`harness
  gen-driver <unit> [--tool …] [--target …] [--model <the run's --model>]`, or Make the test
  program in the cockpit)"; the unit holding `main` has its own refusals ("The program's
  start" below: it needs no test program) (a unit that calls others moves, "Beyond the
  leaves" below); a kind other than
  `c-abi-differential`,
  a table with no `driver` and one with no `rust_crate` each say what is missing the same way
  (§9.4). The `--json` error's kind for these is `harness`.
- `harness bench vendor --suite DIR --from CHECKOUT` — checkout's detached HEAD must
  equal the pin; never overwrites a vendored file with different bytes.
- `harness bench verify-corpus | status | init [--check] --suite DIR` (`status`, `init`,
  `score`, `check` and `boundary` take `--adopt`, adopting the suite as one root).
- `harness bench score --suite DIR [--case NAME]… [--write]`.
- `harness bench check --suite DIR [--replay] [--adopt]` — re-verifies verified units,
  re-validates generated drivers, re-scores, compares per vector with the committed
  `scores.json`: exit 0 ok · 10 a Rust vector `pass` → not pass with unchanged
  inputs, or a re-verify/re-validate problem · 1 incomparable (environment, lock or
  membership differs, or a case's inputs changed — re-score required). A C-side
  flip is reported as environment drift, never a regression. With `--replay`, every
  finished attempt bound to the current inputs is verified evidence-first (above) and
  printed `reproduces; prompt: conformant|drifted (turns …)` or `expected divergence
  (superseded by …)`; a divergence without a valid `superseded.jsonl` entry, an
  integrity failure, or an invalid entry is a problem (exit 10). Totals line:
  `N reproduce (C conformant, D drifted), E expected divergence(s), S skipped, P
  problem(s)`. The benchmark's "promoted attempt" is the unique green attempt whose
  `candidate_digest` equals the unit crate on disk (not the `promoted` flag); none
  for a verified unit, or several UNASSISTED ones, is a problem. One implementation
  (`harness_core::attempts::provenance`): green, bound to the current `unit_source`
  AND `driver`, digest equal to the crate's; a steer attempt that reproduced its seed's
  candidate collapses into the seed; then by AUTHORSHIP (`attempts::authorship`, the
  `seeded_from` chain followed through every record of the unit): an unseeded model
  attempt is pipeline output; a steer attempt whose chain reaches a `human` attempt is
  that hand edit (`human`); any other steer attempt is `steered`. The benchmark scores
  UNASSISTED pipeline output only: a verified crate whose provenance is human (a hand
  edit, or a steer attempt of one) or steered (a reviewer's note guided it — free
  human text, which could carry the fix or the vectors, docs/M4-DESIGN.md §2) is a
  PROBLEM ("promoted from human (override) attempt … — not pipeline provenance", "…
  from steer attempt … (seeded from …; a reviewer's note guided it) — not unassisted
  pipeline provenance"), so `--write` refuses it; an unassisted model attempt with the
  same candidate outranks both. Every other pipeline figure of a case
  (`migrate_outcome`, the scored unverified `candidate_attempt`) counts unassisted
  attempts only. `--replay` reports human attempts `skipped (human)` (nothing to
  replay) and verifies a steer attempt from its record (`seeded_from`, `steer_note`,
  `seed_verdict`), its seed checked intact.

## Writer table additions

| File | Writer |
|---|---|
| `units/<id>/driver-attempts/**`, `driver-traces/**` | `gen-driver` |
| `migration/build/<unit>/test-link/**` (fresh each check, gitignored) | `gen-driver` (the check before the first question) |
| `migration/build/<unit>/in-build/**` (fresh each time, gitignored) | `gen-driver`, `migrate`, `override`, `bench --replay` (what the piece's C is in this build) |
| `migration/build/<unit>/layouts/**` (fresh each time, gitignored) | `migrate`, `override`, `bench --replay` (the C compiler's sizes and offsets) |
| `units/<id>/driver.c`, `driver-validation.json` | `gen-driver` (promotion; the record also by a green `--measure-again`, `--rule-out` or `--take-back`) |
| `units/<id>/driver-measure.json` | `gen-driver` (promotion, `--measure-again`, `--rule-out`, `--take-back`) |
| `units/<id>/driver-not-measured.json` | `gen-driver` (`--measure-again`, `--rule-out`, `--take-back`; a pass moves it to `withdrawn/`) |
| `units/<id>/found-to-vary.jsonl` | `gen-driver` (every check of a test program that finds it varies), and `migrate`, `promote`, `override`, `verify` where every linked piece was C; append only |
| `units/<id>/rust-found-to-vary.jsonl` | `migrate`, `verify`, `promote`, `override` (every check that sees the Rust vary; append only) |
| `units/<id>/rust-not-ended/**` | `migrate`, `verify`, `promote`, `override` (runs of the Rust that were only cut off, the first time; a pass, or the second time in a row, moves the note to `withdrawn/`) |
| `units/<id>/ruled-out.jsonl` | `gen-driver --rule-out`, `--take-back` (append only) |
| plan `[unit.oracle]` (only when absent) | `bench init`, `gen-driver` |
| `suite.toml` `[[case]]`/`[[excluded]]`, `corpus.lock` | `bench vendor` |
| `scores.json` | `bench score --write` |
| `units/<id>/superseded.jsonl` | a human (reviewed); verified by `bench check --replay` |

---

# CLI hardening (post-M4; docs/CLI-HARDENING.md, §R authoritative)

The milestone the review cockpit and the MCP bridge need from the CLI: they read the
ledger and spawn `harness` for every write.

## CLI contract additions

- `harness --json <cmd> …` — a global flag: stdout carries the `ruharness-events`
  stream (below) and nothing else; human logs and errors go to stderr. Without it,
  nothing changes.
- `harness migrate` gains `--no-promote` (record a green attempt without promoting;
  conflicts with `--promote`). Promotion precedence: `--promote` > `--no-promote` >
  `[llm.migrate] promote_on_green` > default (promote on green unless the unit is
  already verified). The awaiting-response hint prints the exact resume command,
  flags included.
- `harness promote <UNIT> <ATTEMPT> [--replace] [--target DIR] [--allow-unsandboxed]`
  — promote a recorded green migrate attempt (full id, positional) and verify it in
  place: exit 0 verified · 10 rolled back on a red in-place verdict · 1 refused. Refusals,
  in order, before any write: the id is a clean path segment; the record carries that id
  and belongs to the unit; it is a migrate record (`stage` absent), green, its last turn
  green, with a candidate digest; not already promoted (or `--replace`); the migrate
  preconditions hold (plan `source_hash` matches the tree; R6 — a unit with
  driver-generation history has a `validated` driver); the record's `unit_source` and
  `driver` equal the current tree's (`stale` otherwise); `candidate/` exists and matches
  the digest; the unit is not already verified/merged (or `--replace`). Requires the
  sandbox like `migrate`.
- Signals: on SIGINT/SIGTERM/SIGHUP the harness marks itself cancelled (no child is
  spawned after it, and a child that ends after it is an `interrupted` harness error —
  never journaled evidence), SIGKILLs every live sandboxed process group, emits the
  events-mode `result`, and dies BY the signal.
- Writer lock: every writing subcommand (`scan`, `plan`, `verify`, `detect`, `observe`,
  `review`, `migrate`, `gen-driver`, `promote`, `sync-runtime` without `--check`, and
  `bench score|check|boundary|init` per case) holds an exclusive `flock(2)` on
  `<target>/migration/.lock` (gitignored, never deleted) from just after loading the
  target to exit; a `bench score|check` locks EVERY selected case up front and keeps
  the locks across both of `check`'s passes. Contention is a `locked` error, exit 1:
  `ledger is locked by another harness command (pid N, \`migrate u-lib\`, since
  <RFC 3339>); wait for it or stop it`. Readers (`state status`, clients) never lock:
  they READ the holder line, and a unit that looks inconsistent while a LIVE writer is
  at work is reported `write in flight`, not a contradiction (a dead holder's leftover
  line — every signal death leaves one — is ignored).
- SIGHUP is handled only when stdout or stderr is a terminal; a detached run (`nohup`,
  output redirected or piped) keeps its inherited disposition. SIGINT/SIGTERM are handled
  unconditionally. The handler's stderr line and events-mode `result` are written from a
  helper thread with a 250 ms budget, so a stalled consumer or a closed stderr never
  delays dying by the signal.

## harness.toml additions (optional; additive)

```toml
[llm.migrate]
promote_on_green = false   # default true; false = only `harness promote` (or an
                           # explicit --promote) promotes — "Accept = an explicit act",
                           # sticky across the several runs one `external` attempt takes
```

## The writer lock file: `migration/.lock` (gitignored)

Created on first use, never deleted. Its content is one JSON line written by the holder
under the lock — `{"pid":N,"command":"migrate u-lib","started":"<RFC 3339 UTC>"}` —
and truncated to empty on a clean release; a crashed holder leaves its line (the kernel
freed the lock; the line names the dead pid). Diagnostics only, never consulted for
staleness. Wall-clock is allowed: the file is outside every hashed set and non-canonical.
The harness never truncates through a link: a symlink or hard-linked `.lock`, or a
symlinked `migration/`, is refused.

## The cockpit log: `migration/build/cockpit.log` (gitignored)

The cockpit's diary (docs/RUN-LOG-DESIGN.md): one of the two files the cockpit writes inside
the ledger (the other is the plan run's record, below), in the scratch folder every ledger's `.gitignore` names, append-only, never read back
by the cockpit or by any harness command — nothing in it can steer anything. One JSON object
per line, escaped like the events stream (`harness_core::text::json_safe`: DEL, the C1
controls, the bidi and invisible format characters as `\uXXXX`). Each cockpit session opens
with `{"k":"header","schema":"ruharness-cockpit-log","schema_version":1,"t":"<RFC 3339 UTC,
milliseconds>","pid":N,"harness":"<version>","target":"<root>"}`; every other line is
`{"k":<kind>,"t":…,"pid":N,"piece":"<unit id>" (when it has one),"words":"<the plain
sentence>","raw":"<the command line, the output line as printed, the event record, the tool
call>" (when it has one; cut at 4 000 bytes with ` … (N more bytes)`)}`. `k` is an open set:
`cockpit`, `command`, `chat`, `dialog`, `notice`. Wall-clock is allowed: the file is outside
every hashed set and non-canonical. Two cockpits on one target interleave; the pid tells them
apart. It is never written through a link: a symlinked `migration/`, `build/` or
`cockpit.log`, or a hard-linked file, is refused and the cockpit's Log view says why; the
folder is made 0700 and the file 0600. Adopting a ledger deletes `migration/build/`, and the
log with it: the cockpit closes the file before and opens it again after, with a new header.
Tool results, the model's own text and the chat's environment never reach it, with two
exceptions, both when a plan run does not move a piece. When its chat said something for that
piece, one `chat` line keeps the chat's last message, made plain (whitespace runs one space,
control characters `?`) and cut at 600 characters: `the chat's last words on <unit id>: “…”`.
When the model gave its own reason — the newest Rust try the run made ended blocked, or the piece
stays C because the model answered that no test program can check it — one `chat` line keeps
that reason, made plain and cut the same way: `the model's reason for <unit id>: “…”`. Both come
just before the "was not moved" line, in that order. To the
adoption check a `build/` holding this file alone is bookkeeping, not a result.

## The plan run's record: `migration/build/plan-run.json` (gitignored)

The cockpit's own account of its last plan run (docs/RUN-THE-PLAN-DESIGN.md, "Going on", step
(c)), beside its diary: never the ledger, never read by any harness command, and never read by
the cockpit as the truth about a piece — only to show the run's report and each not-moved piece's
card line again after a restart. It holds the last run only (a new run replaces it). One compact
JSON object, escaped like the diary: `{"schema":"ruharness-plan-run","version":1,"tool":"<the
mapped tool's id>" (absent for a project without a map),"started":"<RFC 3339 UTC,
milliseconds>","accepting":<the person chose that the run accepts each green
piece>,"pieces":[{"id":"<unit id>","outcome":"accepted"|"green"|"not_moved"|"waiting",
"reason":"<one plain sentence>" (not_moved only; when the chat ended its reply before
answering or without asking for anything, it ends with ` — it said: “…”`, the chat's last words
cut at 120 characters; when the model answered that it cannot translate it, or that no test
program can check it, it ends the same way with the model's own reason, when it can be read;
a bare exit code is said only when the project records nothing better of the act's try),"secs":<seconds of its chat's turns>,
"usd":<dollars of usage> (both when the run has them),"not_known":true (on a `waiting` piece
that was in hand when the run was stopped while the project could not be read, so what came of
it was not known; added 2026-12-27; absent otherwise; a cockpit that does not know it lists the
piece as not reached)}, … in the run's order],"ended":{"at":
"<RFC 3339 UTC, milliseconds>","stopped":<false: it reached its end>,"words":"<its end or stop
line, as the status line and the diary got it>","end":["<one sentence>", …] (optional: what a
run that finished the program said after its pieces — its check on real inputs, the program
written or why not — shown under the card's head; absent otherwise, and ignored by a cockpit
that does not know it)}}`. `ended` is absent while the run is on; a
record without it, read at the start, is a run the cockpit did not live to finish. It is written
whole each time — a temporary file in `build/` (created new, owner-only, `O_NOFOLLOW`), then
renamed over it — when the run starts, whenever a piece is accepted, goes green or is not moved,
and when the run ends or stops. A symlinked `migration/` or `build/`, or a `plan-run.json` that is
a link, a hard-linked file or a folder, is refused; a write that fails is said once in the diary
and never disturbs the run. It is read only as a regular file of at most 1 MiB, of this schema
and version, whose `tool` is the open tool's; anything else is ignored. To the adoption check it
is bookkeeping beside the diary, not a result.

## The events stream: `ruharness-events` (v1, `--json`)

Newline-delimited JSON on stdout, one compact object per line, no timestamps. First line
`{"k":"header","schema":"ruharness-events","schema_version":1,"command":"migrate",
"args":[…],"pid":N,"harness":"<version>"}`; last line `{"k":"result","exit":N}` (plus
`"signal":"SIGINT"` when the harness dies by a signal, best effort). `k` is an open
enum: consumers skip unknown kinds and ignore unknown fields; additive changes never
bump the version. Every value is the ledger's own, verbatim.

| `k` | fields |
|---|---|
| `message` | `text` — every human line the command prints, but the line that says where a judge's time went (`verify: took …`, `migrate: took …`, `gen-driver: took …`), which is for a terminal only |
| `facts` | `files`, `stale` (`state status`) |
| `unit` | `id`, `status`, `source_fresh`, `verdict {state: present\|missing\|unreadable, green (present only), stale: [source\|rust-crate\|driver\|driver-missing\|exports\|configuration\|dependencies\|single-run\|memory-checker\|not-judged]}`, `contradiction`, `write_in_flight {pid, command, started}` (only when a LIVE writer holds the ledger — `kill -0`; a dead holder's leftover line is ignored), `attempts [{id, provider_kind, outcome, bound}]` (`state status`, one per unit) |
| `turn-start` | `unit`, `attempt`, `index` (1-based), `kind`, `request_key` (HEAD's rendering) |
| `turn-end` | `unit`, `attempt`, `index`, and the Turn verbatim: `kind`, `result` (the closed set `green \| format \| check \| build \| oracle \| crash-timeout \| truncated \| blocked`, treated as open), `request_key`, `response_hash`, `input_tokens`, `output_tokens` |
| `attempt` | `unit`, `id`, `outcome`, `provider`, `model`, `promoted`, `promotion` (the reason, courtesy) |
| `check` | `unit`, `name`, `passed`, `detail` — one per oracle check (`verify`, `migrate`'s final judged turn, a promotion — including a rolled-back one, whose verdict is not stored) |
| `verdict` | `unit`, `green`, `path` — only after the verdict was stored at `path` (`verify`, migrate's final judged turn at `attempts/<id>/attempt-verdict.json`, a green promotion); a rolled-back promotion emits its `check` lines and `promote{result:"rolled-back"}` but no `verdict` |
| `promote` | `unit`, `attempt`, `result` (`verified` / `rolled-back`) |
| `awaiting` | `attempt` (null for triage), `path`, `resume` (the exact re-run command), `request_key` (the pending request's trace key, when the path names one) |
| `inputs-progress` | `done`, `of` — runs of `inputs check` finished so far |
| `inputs-check` | `runs`, `identical`, `identical_both_error`, `skipped`, `different`, `linked`, `path` — once `inputs check` wrote its report |
| `build` | `dir`, `name`, `c`, `as_it_stands`, `pieces` (how many the program has, counted as `state status` counts them), `stay_c` (since 2026-12-25; how many more pieces stay C, outside that count; absent when none), `in_rust`, `fell_back`, `start_in_rust`, `libraries [{unit, file}]`, `made_elsewhere`, `behind`, `attention [{unit, words}]` (2026-12-21; empty when none), `files`, `replaced` — once `harness build --to` wrote its folder (added 2026-12-15; "`harness build --to`") |
| `own-tests` | `suite`, `outcome` (the report's word), `in_rust`, `pieces`, `stay_c` (these two as in the report; `stay_c` absent when 0) — `harness own-tests run`, one per suite, once its result is written (added 2026-12-25; "`<ledger>/own-tests/`") |
| `doctor-check` | `name`, `state` (`ok` / `MISSING` / `note`), `required`, `words` — one per check of `harness doctor`, in order (added 2026-12-14) |
| `doctor` | `ready`, `missing`, `words` — `harness doctor`'s result, after its checks (added 2026-12-14) |
| `scan-missed` | `file`, `functions` (every name, sorted) — `harness scan`, one per file whose object the project map says defines external functions the scan did not find (added 2026-12-14) |
| `no-program-start` | `files` (the files the map says define `main`; empty when it does not say), `words` — `harness plan` and `state status`, once, when no piece holds the program's start (added 2026-12-14) |
| `whole-program-trial` | `id`, `flags`, `by`, `tried`, `runs [{sample, ended, exit, stdout_bytes, stderr_first_line}]`, `same_output` (since 2026-12-27; absent unless true), `on`, `changed`, … — `project accept`'s trial of how the program is run ("`harness project accept`"; added 2026-12-14) |
| `run-piece`, `run-result`, `run-end` | `harness run`'s turns and its end ("The whole plan from one command: `harness run`"; added 2026-12-18) |
| `error` | `kind` (`locked` / `stale` / `awaiting` / `interrupted` / `answer-unused` / `answer-refused` / `harness`), `message`, `holder` (locked only) |

The kinds come from typed `harness_core::Error` variants (`Locked`, `Stale`,
`Awaiting`, `Interrupted`), not from prose matching.

## Writer table additions

| File | Writer |
|---|---|
| `migration/.lock` | every writing command (holder line; truncated on release) |
| `units/<id>/<crate>/**`, `oracle-latest*.json`, plan status | `migrate` (promotion), `promote`, `verify` |
| `units/<id>/.promote-<attempt>/` (marker, transient) | `migrate` (promotion), `promote`; resolved by recovery |
| `units/<id>/<crate>/target/**`, `Cargo.lock`; `units/<id>/.replay-*/` | `bench score`, `bench check` (builds; scratch) |

---

# Review acts: steer attempts and human attempts (docs/TUI-DESIGN.md §5, §R authoritative)

## CLI contract additions

- `harness migrate <UNIT> … --steer <NOTE> --from <ATTEMPT>` — a NEW attempt seeded
  from a finished attempt of the unit. The two flags go together (either alone is
  refused, exit 1, listing the finished attempts bound to the current inputs).
  Refused before anything is sent: `--from` not a clean attempt id, not an attempt of
  the unit, a driver attempt, still `in-progress`, bound to superseded inputs (the R-5
  binding), without a `candidate/`, with a `candidate/` that no longer matches its
  `candidate_digest` (an integrity error), or without `attempt-verdict.json`; a note
  that is empty, over 2000 bytes, holds a control character other than `\n`/`\t`, or
  has a line that looks like a prompt section header (`[WORDS]`). The first turn (kind
  `steer`) is repair-shaped and built from COMMITTED evidence only: `[CURRENT RUST]` =
  the seed's candidate files; `[FAILURE CLASS]`/`[EVIDENCE]` = the seed's stored verdict
  (green: a fixed "passed every check" lead-in; red: the failed checks quoted as a
  repair turn quotes them, WITHOUT the driver-output excerpt, which lives in the
  gitignored build dir of whatever ran last); `[HISTORY]` names the seed; `[GUIDANCE]` =
  the note, verbatim (after `[HISTORY]`, outside the `[EVIDENCE]` range the render and
  drift rules look at); `[TASK]` = the steer task. Every later (repair) turn of a steer
  attempt carries the same `[GUIDANCE]`. Prompt fixtures: `migrate-steer-red.txt`,
  `migrate-steer-green.txt`, `migrate-steer-repair.txt`. A note that starts with `-`
  must be passed attached (`--steer=<note>`): clap reads a separate `-…` word as a
  flag (clients always pass `--steer=<note>` and `--note=<text>` as one argv
  element). **Integrity on every verification path** (a pinned replay, the re-run of
  a finished trace-backed attempt, `--retry`'s re-verification, `bench check
  --replay`): the record's `seeded_from`/`steer_note`/`seed_verdict` must equal the
  first turn being verified, the recorded turn 1 must be of kind `steer` and pose the
  note as `[GUIDANCE]` right before `[TASK]` with its `[HISTORY]` naming `attempt
  <seed> ` (a non-steer record's turn 1 poses no `[GUIDANCE]`), and the seed's
  `attempt-verdict.json` must still hash to `seed_verdict` — any mismatch is an
  integrity error, never drift and never a divergence.
- `harness override <UNIT> <DIR> [--note <TEXT>] [--target DIR] [--allow-unsandboxed]` —
  a hand edit's only way into the ledger. Reads exactly `DIR/src/logic.rs` and
  `DIR/src/ffi.rs`; refused (exit 1): DIR inside the target's `migration/`; any other
  `src/` entry but a `lib.rs` equal to the harness-owned one (and, for a piece with the
  file grant, a `sys.rs` of any content, which is never taken: the harness writes its
  current module into the candidate, and says so in one line when DIR's copy differs from
  it; and, for a piece whose C has tables the harness carries, a `tables.rs` equal to the
  text the harness writes today and a `lib.rs` with or without its `mod tables;` line —
  a changed `tables.rs` is refused: "src/tables.rs is the harness's own copy of the C's
  tables and is not edited: put it back as it was (or remove it; the harness writes it
  itself)"; and, for a piece with the memory grant, a `cmem.rs` of any content, never
  taken, and a `lib.rs` with or without its `mod cmem;` line — without it, the edit is
  judged as the crate it was made on was, without `src/cmem.rs`, and says so in one
  line; with no `lib.rs` at all, the crate in use decides the same way; and, for a piece
  without the file grant whose C calls what `src/sys.rs` stands for, the same of `sys.rs`
  and its `mod sys;` line; and, for a piece whose request has `[LAYOUTS]`, the same of
  `layout.rs` and its `mod layout;` line); a `Cargo.toml` that differs from the harness-owned manifest (today's, or the one before 2026-12-18); a symlink or non-regular file; a file over 1 MiB; a
  note over 400 bytes or with a control character; source byte-identical to an existing
  attempt bound to the current inputs ("identical to attempt …; nothing to record"), but
  for an edit that was red only for runs that were cut off, once a run is given longer
  ("rust-found-to-vary.jsonl").
  Takes the writer lock, recovers promotions, checks the migrate preconditions (plan
  staleness, R6). The migrate stage's one judge runs over the two files in a new
  `attempts/<id>/` (deny scan, harness-owned `Cargo.toml` + `src/lib.rs`, oracle,
  `attempt-verdict.json`, `candidate_digest` post-build). Record: `provider` and
  `provider_kind` `human`, `model` `-`, `prompt_digest` empty, one turn `{kind: human,
  result: green | the judge's class, request_key: "", response_hash: blake3(logic ‖ NUL
  ‖ ffi), tokens null}`, `outcome` green/red, `note`. Id = the frozen derivation over
  `(unit, unit_source, driver, "human", "-", response_hash)`. A judge harness error
  records nothing. A deny-scan red prints each violation (`override: deny scan: …`,
  a `message` event under `--json`) and keeps the two files in `edit/src/`. An
  `in-progress` human record under the edit's id (or a record-less dir) is an override
  killed mid-judge: the same edit reclaims it and is judged again (the identical-
  source refusal skips unfinished HUMAN records; an unfinished MODEL attempt still
  counts). Exit 0 green · 10 red · 1 refused. Never promotes; `harness promote`
  promotes a green human attempt like any other.
- `awaiting` event: additive `args` — the command line after the program name,
  verbatim, without `--json`, for a client that re-runs instead of parsing `resume`.
  `resume` is the human hint: every value POSIX single-quoted and attached
  (`--steer='- keep it'`, `--target=…`), `--from`/`--steer` kept, global flags
  (`--json`) omitted.
- *Since 2026-12-01 (docs/SPEED-BUDGET-DESIGN.md §4, "As built: step 2"):* `harness migrate
  <UNIT> --steer-speed [--from <ATTEMPT>] …` — make the piece faster: a steer attempt over
  the try its Rust in use came from, with a note the harness writes from the stored Speed
  rows. Refused with `--steer` (by the parser, exit 2) and with `--provider replay`. Without
  `--from` the harness finds the try in use (`attempts::try_in_use`: the matching of
  provenance — a green model try, bound to today's inputs, whose `candidate_digest` is the
  unit crate's; several sharing it: the lowest id); `--from` must name that try or one
  sharing its crate. Refused (exit 1), each with its reason and the way out: the unit is not
  verified/merged or has no crate ("has no Rust in use — accept a try first"); its crate is a
  hand edit or matches no try (naming `--from … --steer …` when a try exists); the try in use
  is bound to an older test program or C, or its `candidate/` is gone ("cannot be
  continued"); no current measured row of the unit (currency as `perf accept` judges it:
  nothing started) ("measure it first: harness perf run --unit <UNIT>"); no current row
  surely slower ("not slower than the C on any workload measured now"). The note
  (`harness_core::perf::note::speed_note`) lists the current rows the row words answer
  "slower", the worst first, at most three: the program and its arguments (`{input}` as the
  input's file name and its size; each argument cut to 48 bytes, all of them to 160, every
  unsafe character `?`), the answer with its interval, the medians of instructions and cycles
  of both sides and their ratio, memory — each part only when the row holds it; the computer
  (CPU name, the Rust compiler's first line, runs a side; "measured on more than one
  computer" when the rows disagree); the earlier speed tries of the same seed that failed the
  judge (`a-… (<first failed check, or the outcome>)`), which also makes the request a new
  one; then a fixed paragraph (*since 2026-12-15* with one sentence more, before the usual
  causes, when a listed workload is at least five times as slow: "A gap this large is rarely
  a slower inner loop: look first for work that grows with the size of the input and is done
  again on every call, …"). Always ≤ 2000 bytes and accepted by `note_problem` (trimmed:
  the arguments, then the earlier tries counted instead of named, then the usual causes and
  that sentence, then workloads past the first; never the two rules). A speed try already in progress, seeded
  from that try, is resumed with its STORED note (`steer_note`), so a measurement taken in
  between does not change the request. The resume hint carries `--steer-speed`, never the
  note. The record gains `note_by: "speed"` (below). `harness perf show`/`perf budget`'s
  `next:` line names the command: `perf: next: harness perf accept u-lz4hc, or make it
  faster: harness migrate u-lz4hc --steer-speed`.
- *Since 2026-12-01:* **the answer-size check.** For every steer attempt (`--steer` or
  `--steer-speed`) through a provider other than `external` and `replay`: when the seed's
  `candidate/src/logic.rs` + `ffi.rs` bytes ÷ 3 (rounded up) exceed the effective
  `max_tokens` (`[llm.migrate] max_tokens`, else `[llm] max_tokens`, in the tool's
  `harness.toml`), refused before any model call ("the answer would not fit: … set
  max_tokens = N under [llm] … in migration/tools/<id>/harness.toml, or answer through the
  hand-off (--provider external)"; past the harness's limit of 65 536, only the hand-off).
  Through `external` nothing is refused.
- *Since 2026-12-16:* **the first translation's reply-size check.** For a translate attempt
  (no `--from`, no `--answer`) of `harness migrate` through a provider other than `external`
  and `replay`, before anything is sent or recorded: the piece's Rust is estimated from its
  own C files (`files` of the plan without headers, bytes on disk): at the fewest C × 1.0 ÷ 4
  tokens, at the most C × 1.7 ÷ 3 (rounded up). The fewest over the effective `max_tokens`:
  refused, exit 1 ("<unit>'s Rust will be about N to M tokens, and this model's reply stops
  at L tokens (max_tokens): the reply would be cut short, so nothing was sent. To translate
  it, set max_tokens = V under [llm] … in <harness.toml>, or answer through the hand-off
  (--provider external), which has no such limit"; V = the most rounded up to a multiple of
  4 096, at most 65 536; the fewest past 65 536: "too large for one reply from a model
  reached with a reply limit … The chat and the hand-off (--provider external) have no such
  limit"). Only the most over it: one `message` line, "migrate: <unit>'s Rust may be …", and
  the run goes on. Request bytes are unchanged. After a `truncated` outcome (not on
  `replay`) `harness migrate` and `harness gen-driver` print one more `message` line,
  "<command>: the model's answer was cut short at the reply limit of L tokens (max_tokens):
  set max_tokens = 2L (at most 65 536) under [llm] … in <harness.toml> and run again, or answer
  through the hand-off …". *Since 2026-12-22*, for an answer that came through `external`, which
  has no such limit: "<command>: the model's answer was cut short: it stops before its end, or
  whoever wrote it says so. No reply limit cut it: a handed-off answer has none. To ask again,
  run `<this command> --retry`: the cut answer is put aside, kept with its try, and no other
  piece's question changes". For a try an earlier harness ended for its count: "…: an earlier
  harness cut it off, for its count of N tokens at a limit of L, and never judged it. The answer
  itself looks whole: it is in <response file>." Then what the command does with it: "To have it
  judged, run `…`, which asks a model only if the judge says no to it" while the piece's C is the
  one it was given for; "What it was asked about has changed since, so this answer is not judged
  any more, and stays where it is. To ask the question of today, run `…`" once it is another; and,
  without "and never judged it", "The try <id> had it judged since: what came of it is there"
  (told from the recorded answer: `harness_core::cut_short::hand_off_words`, which the cockpit's
  card says too). The command the card and `state status` name for a test program's try has
  `--promote` where that try is to take the place of one in use, and never a note's flag.
- *Since 2026-12-01:* attempt record: additive, optional **`note_by`** — closed set
  `speed`: the steer note was written by the harness from the Speed measurement
  (`--steer-speed`). Omitted otherwise (older and other records byte-identical); not an input
  of the id (the note is, through its request); a record with another value is never written
  (`store` refuses it); a reader treats any other value as absent. A hand-given `--steer`
  note identical to a speed try's of the same seed (a retry in its own run shape) keeps the
  mark. `state status` adds ` (note written from the Speed measurement)` after such a try in
  its attempts line, and the `unit` event's attempt summaries carry `note_by`; harness-mcp's
  `harness_unit` shows it beside `steer_note`. *Since 2026-12-15:* the closed set is `speed`,
  `worth-knowing` (below); `state status` adds ` (note written from what is worth knowing)`
  after a `worth-knowing` try. *Since 2026-12-21:* also `varies` (next entry), in a
  driver-stage record too; `state status` adds ` (a repair: its result was not the same on
  every run)`.
- *Since 2026-12-21:* **a result that varies leads to a repair, not to `--retry`.** Verifying a
  finished attempt whose turn was recorded green and whose judge now says that the result varies
  is `Error::Varies` ("attempt … was recorded green, but its result is not the same on every run
  (the record itself is intact, and was left untouched): …"), not "does not reproduce from its
  traces", which every other difference keeps. `harness migrate` and `harness gen-driver` (any
  provider but `replay`) then pose, in the same run, a steer attempt over that one whose note the
  harness writes from the judge's words, with `note_by: "varies"`; they pose it before anything
  else when the piece's last check already says that the Rust (or the test program) in place
  varies, and go on with one that waits, with its stored note (`--retry` changes neither). `gen-driver` takes no other steer.
  The note over a piece's Rust ends with what may change: what varied, and what the rules of the
  request ask for that the files lack (Rust accepted before a rule was there, such as the line after
  every `#[repr(C)]` struct, does not have it, and the reply is held to it).
  A test program that varies stops `migrate` (exit 1) with the `gen-driver … --promote` command.
- *Since 2026-12-22:* the closed set of `note_by` gains `memory-checker`, in a driver-stage
  record: the repair of a test program accepted before it was held to what it prints with the
  memory checker on. It works as `varies` does, with `Error::CheckedDiffers` in place of
  `Error::Varies` (fixture `driver-steer-checked-differs.txt`); `state status` adds ` (a repair:
  it printed something else with the memory checker on)`. `migrate` stops with the `gen-driver …
  --promote` command for it only while the piece has no Rust in use.
- *Since 2026-12-21:* `varied.json` in an attempt's directory: `{"turns":[{"response_hash",
  "class","evidence","record"?}]}`, one entry per turn whose judge said that the result varies,
  written by the run that saw it; `record` is `[<file name>, <text>]` of the judge's own record.
  The words of such a result (how many runs of how many) come out otherwise each time, so a
  resumed or verified attempt takes that turn's `result` and `[EVIDENCE]` from here: it can keep a
  failure a failure, never make one pass. Kept when an unfinished attempt is started over.
  *Since 2026-12-22* evidence is taken once, when it is first seen, because a hand-off's answer is
  found by the bytes of its question. `turns` also holds a test program that printed something else
  on another run or in its `-O0` build, and every entry has `explanation`, the words beside the
  result in its question (absent: those of a result that varies). `seen`, absent when empty, is
  `[{"turn","response_hash","class","explanation","evidence"}]`: every other failed turn, by its
  number and its reply. An older harness reads the file and does not see `seen`.
  - **Which files an entry of `turns` is of.** `files`: the digest of the files the reply holds,
    whatever it says around them, so the same Rust with another sentence beside it is the same
    here: in a repair of the same try, in a new sample, in a steer attempt. An entry without it is
    an older one, found by its `response_hash`.
  - **What an entry is tied to.** `inputs`: the digest of the C, the test program, the toolchain
    (its entries name the memory checker's switches) and the linked pieces, in any order
    (`harness_core::verdict::judged_by`, which `Verdict::keeping_what_varied` compares too);
    `modules`: the digest of the harness's own modules beside a piece's Rust, as in
    `rust-found-to-vary.jsonl` (an entry without it holds beside any);
    `features`: the features' digest; `beside`: the rest of the program's C, or the planted bugs
    the person ruled out. Each is absent when empty. They do not depend on how far a check got,
    but for one: a linked piece whose Rust does not build that day is recorded otherwise, so what
    is judged then is of other inputs (and fails, for its test cannot be linked). An
    entry without `inputs` is one a rule refused before any judge ran, or an older one: in `turns`
    the judge's `record` beside it says what it was judged under.
  - **`turns` holds while `inputs` and `modules` are the same**, whatever the judge says that day: the turn
    stays failed, for a resumed, a new and a verified sample. With another compiler, another
    switch or another linked piece the turn is judged anew, and can pass; the entry stays, for the
    inputs it is of. (That speaks of the Rust. What was found of a test program is in
    `found-to-vary.jsonl` as well, and holds for good, under any compiler.) Other features change nothing: they have no part in whether a result varies
    (they, and `beside`, are for the words of a `seen` entry). A turn recorded green that an entry
    holds is `Error::Varies` (`Error::CannotMeasure` when runs of it were cut off for the first
    time); one recorded red reproduces, and `migrate` and `gen-driver` then say
    in one line that this reply is not judged again, and what asks for something new (`--from=<id>
    --steer=…`; another model for a test program). The entries of every sample of the attempt are
    read when one is verified, for an earlier sample never learns what a later one saw. `harness
    promote` reads them too, before it accepts a try on one more check: whichever check of the
    evidence varied, the first that failed or a later one, the try is refused.
  - **`seen` gives words, never a result.** A turn that passes now passes. One that fails is asked
    about in the first words only while they describe it (the same result, explanation and failed
    checks, and all three of the above the same), or when the question made from them already has
    an answer. Otherwise it is asked about as it fails now, and the entry is replaced. A turn of the
    Rust that varied only because runs were cut off is here and not in `turns`, and one an earlier
    harness put in `turns` holds nothing there: `rust-found-to-vary.jsonl` says when it was seen
    twice in a row, and under which time limit. When a finished attempt is verified, such a turn stays what it was recorded as.
  - **Verifying a finished attempt**, a turn in `seen` that fails in another way with nothing
    changed (it timed out, then it did not) keeps its recorded result; where a rule refused the
    reply, then or now (`check`), it does not, for the rule is what changed. The same failure in
    other words is a divergence, as ever.
  - **A new sample starts with it.** `--retry` gives the new sample every entry of `turns` that any
    earlier sample of the attempt has, and the `seen` of the latest one: all of it after an answer
    that was cut short, and only what comes before the first turn that goes another way when the
    latest sample no longer reproduces. A steer attempt starts with the `turns` of its seed's
    samples, in case the model hands the same files back.
  - **A repair asked for because a finished try varies** (`note_by: "varies"`): the seed's record
    says green, and what was seen of it is in the note alone. So a reply whose files are the
    seed's is failed as `oracle` in the note's words, without a judge (a test program is judged
    too, for what else its check says), and the seed is not accepted any more, by a check that
    passes or by `harness promote`, while its C, its test program and the tools are the same.
- *Since 2026-12-15:* `harness migrate <UNIT> --steer-worth-knowing [--from <ATTEMPT>] …` —
  ask for a revision of what a passed check does not see: a steer attempt over the try the
  piece's Rust in use came from, with a note the harness writes from that Rust's notes
  (`harness_core::worth_knowing`). Refused with `--steer` or `--steer-speed` (by the parser,
  exit 2) and with `--provider replay` (exit 1). The seed is found, and `--from` checked,
  exactly as for `--steer-speed`, with the same refusals (exit 1) in the same words but for
  the note's name ("the harness writes its note on what is worth knowing only over …") and
  without "; then measure its speed". A `worth-knowing` try already in progress, seeded from
  that try, is resumed with its STORED note (`migrate: resuming <id>, waiting to revise
  <UNIT>'s Rust from <seed> (its note, written from what is worth knowing, is kept)`).
  Otherwise, with no note on the Rust in use: refused, nothing written (exit 1): `nothing
  worth knowing in <UNIT>'s Rust: there is no revision to ask for`. *Since 2026-12-15 (the
  same day):* a revision is asked for state kept per thread only, never for memory kept
  (under the tool's rules the Rust may not call C's `malloc`/`free`, so it has no correct way
  to give back memory that crosses to the C side; a memory revision of cJSON passed the judge
  and freed a block in use once the C side had freed a returned string itself). With memory
  kept the only note: refused, nothing written (exit 1): `<UNIT>'s Rust keeps some memory, and
  the tool asks for no revision of that yet (under its rules the Rust cannot give memory back
  the way C does): there is no revision to ask for`. Else the note
  (`worth_knowing::revision_note`), paragraphs apart by a blank line: a fixed opening (the
  judge compares from outside), one paragraph per kind asked for with its places (as the long
  forms name them, at most three, then "and N more"; each file name shown safe and cut to 48
  characters) — per thread: "This Rust keeps state once per thread (…). The C keeps one copy
  for the whole program. Revise it so that this state is one copy shared by every thread." —
  then, when the Rust also keeps memory, "Leave the way this Rust takes, keeps and releases
  memory exactly as it is: do not start releasing memory it keeps now." (no places), then a
  fixed closing (keep every output identical; keep to every rule of the original request; if
  a rule makes part impossible, do as much as the rules allow and say which rule stopped
  which part in a comment at the top of src/logic.rs — since 2026-12-15, as the request's
  output holds nothing but the two files). Always ≤ 2000 bytes and accepted by `note_problem` (past that, the places are
  left out). Said first: `migrate: revising
  <UNIT>'s Rust from <seed> with a note written from what is worth knowing (<N> bytes)` (a
  `message` event under `--json`, as `--steer-speed`'s line; no event of its own). The resume
  hint carries `--steer-worth-knowing`, never the note. The record gains `note_by:
  "worth-knowing"`; a hand-given `--steer` note identical to such a try's of the same seed
  keeps the mark. When a `worth-knowing` try ends green, one line after the verdict and before
  the promotion line says what it changed, comparing the notes of the seed's candidate and
  its own, kind by kind — gone, then still there, then new: ``migrate: the revision no longer
  keeps state per thread; it still keeps some memory (`Box::leak` at logic.rs:348)`` (`now
  keeps …` for a kind the seed did not have). Red: nothing more. *Since 2026-12-15 (the same
  day):* when the try no longer keeps memory its seed kept, the line ends with one more
  sentence: `… no longer keeps some memory. Careful: the judge does not check what happens
  when the program's C side frees memory this Rust handed it, and a revision that gives
  memory back has broken exactly there.` Any other green try seeded from another (a
  hand-given `--steer` note, `--steer-speed`) says the same line, caution included, only when
  that caution is due; otherwise nothing. A green `worth-knowing` try also says, on a line of
  its own before the promotion line, what the revision it asked for can cost, once per kind
  asked for (`harness_core::worth_knowing::costs` of the seed's notes): `migrate: worth
  weighing: one copy shared by every thread sits behind a lock, so a program that works on
  several threads at once can run slower with it`. *Since 2026-12-15 (the memory grant):* on
  a piece with the memory grant (`worth_knowing::memory_granted`: `grants::memory_grant`, and
  not the piece holding `main`) memory kept is asked for too, so memory kept alone is no
  longer refused there (the refusal above stands for every other piece). Its paragraph, in
  the kinds' order (memory first): "This Rust keeps memory it takes (…). The C gives its
  memory back with `free`, and the C side of the program may release what this piece hands
  out, or hand it blocks to release. Revise it so that memory which crosses the C interface is
  taken from C's allocator and given back to it through crate::cmem, as the [MEMORY] section
  says, and nothing the C frees is kept."; the "Leave the way …" paragraph is then not said.
  Its cost line: `migrate: worth weighing: the compiler cannot check that each release is
  right; the judge runs the test program under a memory checker with the new Rust linked,
  which sees what that program does and no more`. The `Careful: …` caution is said only when
  the green try's candidate holds no `src/cmem.rs` (nothing checked its releases); a try of a
  granted piece always holds it, so there the cost line is what is said.
- *Since 2026-12-15:* the `worth knowing:` lines after a green `verify`, a `migrate` whose
  try was promoted and verified, and `promote` end with one more: `<cmd>: worth knowing: To
  ask a model to revise this Rust: harness migrate <UNIT> --steer-worth-knowing` (spelled
  with `--tool`/`--target` as every hint; *since 2026-12-16* followed by `--provider <name>
  --model <model>`, placeholders the person fills). Not after a `migrate` that did not promote (its
  Rust is not in use) nor after a `worth-knowing` try's own run. *Since 2026-12-15 (the same
  day):* only when a revision can be asked for (`worth_knowing::ask_line`, `Some` exactly
  when `revision_note` is): not for memory kept alone; with memory kept and state per thread
  together it reads `To ask a model to revise the state kept per thread: harness migrate
  <UNIT> --steer-worth-knowing`. The memory note's long form (here, in the cockpit's card and
  in the exported README) ends with one more sentence: `The tool offers no revision for this
  yet: under its rules the Rust cannot give memory back the way C does.` *Since 2026-12-15
  (the memory grant):* on a piece with the memory grant that sentence is not said (the
  README reads each piece's grant from the facts), and the ask line counts memory kept as
  asked for: `To ask a model to revise this Rust: …` whatever the piece keeps (beside a kind
  not asked for it would name `the memory this Rust keeps`).
- *Since 2026-12-15 (memory given back by the Rust itself):* a third kind of note,
  `worth_knowing::Kind::ReleasesMemory`, after the other two: noted only when the files
  read hold a top-level `cmem.rs` (the crate holds the memory module) and the piece's own
  Rust calls `cmem::finish(` or `release_text(` (its places, as the other kinds'). Short:
  `gives memory back itself, which the compiler cannot check`; long: `This Rust takes memory
  from C's allocator and gives it back itself (…). The compiler cannot check that each
  release is right. The judge ran the test program under a memory checker with this Rust
  linked, which sees what that program does and no more.` The closing sentence (`The judge
  compares the C and the Rust from outside, so it cannot see this.`) is said only when a note
  of another kind is among them (`worth_knowing::says_closing`, `Kind::closes`), right after
  those notes and before this kind's long form (`long_lines`: on the command line, in the
  cockpit's card). The exported README writes one entry a piece, with this kind's notes after
  the others, and the sentence once after the list; when the list also holds notes it is not true
  of, it reads `The judge compares the C and the Rust from outside. What a note describes was not
  checked unless the note says how.` Never asked for, with or without the memory grant: no
  paragraph in the note to a model, no cost, no caution; `ask_line` names only the kinds
  asked for beside it, and is `None` for it alone. With it the only note,
  `--steer-worth-knowing` is refused, nothing written (exit 1): `<UNIT>'s Rust gives memory
  back itself already: there is no revision to ask for`. What a revision changed names it
  as the others (`… no longer keeps some memory; it no longer keeps state per thread; it now
  gives memory back itself (…)`). In the cockpit, a piece whose notes are all of this kind
  does not list the revision item (as for memory kept alone without the grant); the chat's
  ask is refused with the words above.
- *Since 2026-12-15 (the memory grant):* harness-mcp's `harness_steer` with `worth_knowing:
  true` runs the same `--steer-worth-knowing`, so it follows the same rule; its words say
  that memory kept is asked about only when the piece's C itself calls C's allocator.
- *Since 2026-12-01:* harness-mcp's **`harness_steer`** gains an optional boolean `speed`;
  `from` and `steer` are optional in the schema. Exactly one of `steer` (the note, with
  `from`) and `speed: true` (the harness writes the note; `from` optional) — both, neither,
  or a note without `from` is `-32602`. With `speed` the act is `migrate <unit> … --steer-speed
  [--from=<from>]`: the chat cannot word the note. The cockpit's `harness_steer` lists the
  same arguments (the cockpit's own handling of `speed` is a later step).
- `state status` / the `unit` event: additive `promotion_interrupted` — the attempt id of
  a `.promote-<id>/` marker, or `legacy` for a bare `.<crate>.prev`, reported only when no
  live writer holds the ledger, INSTEAD of `contradiction`; human line `<< promotion of
  <id> interrupted — the next writing command recovers it`. Those commands refuse a unit that is
  no piece of the program, so its line ends `interrupted — left as it is while this is no piece;
  once it is one again, the next writing command recovers it`.

## Writer table additions

| File | Writer |
|---|---|
| `units/<id>/attempts/<human id>/**` (incl. `edit/`) | `override` |


---

# The person's features (docs/FEATURES-DESIGN.md governs; additive)

A target without `migration/features/features.toml` is unchanged in every byte: verify's checks,
verdicts, attempt records, `state status`, harness-mcp's reports, the events.

## `migration/features/features.toml` (`ruharness-features` v1, hand-written)

`schema_version = 1`; `[[feature]]` (`id`, `name`) and `[[scenario]]` (`feature`, `id`, `args`,
`input`, `files`, `stdin`, `stdout`, `env`). Ids `^[a-z0-9][a-z0-9-]{0,23}$`; names 1–60 characters, no control characters,
display-only (never in a check name, verdict, event or prompt); args 0–12 (8 before 2026-12-24), each `{input}`, a flag
`^-{1,2}[A-Za-z0-9][A-Za-z0-9_.#+=:,-]*$` or a word `^[A-Za-z0-9][A-Za-z0-9_.#+=:,-]*$`, 1–64
bytes, never `/` or `..`; input one of `sample:text`, `sample:rand`, `sample:empty` (the
whole-program samples) — any value starting with `sample:` is a sample or refused — or a file in
the project (docs/FEATURES-DESIGN.md §14.1): written relative, no control character, every part
non-empty and not starting with `.` or `-`, not under `migration/` (the workloads' rule), its
basename `^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$` ("name the file so its name is plain"); where it
leads is checked when it is read, once per `verify` / `features map` / read of the snapshot
(canonically inside the project, outside the ledger and any `.git`, a regular file, never
through a link, at most 8 MiB): a file that cannot be used is the scenario's `input-unusable`,
never the file's error. The run copies it into its own folder under its basename with the
samples' fixed modification time; `{input}` is that basename; `{input}` exactly once iff an
input without `stdin`; `files` optional, a list of 1 to 8 strings, each written as an `input` is and
held to all its rules, read when and as it is (docs/topics/features.md; `harness_core::beside`):
every run of the scenario, by the C, the Rust and the copy that notes what runs, starts with
exactly those files and the input in its folder, each under the name an input of that writing
has and with the same fixed modification time; allowed with an input, without one and with
`stdin`; `args` name one by its plain name, and need not; refused: no entry, a ninth, one that is not a
string, two with one name in the folder, one with the input's name (with `stdin` too), names
compared with capital and small letters the same, as a Mac's folder does; a file that cannot be
used is the scenario's `file-unusable`; what no run touched of them is not told as left (below);
added 2026-12-24 without a `schema_version` bump: absent, the file and its `features` digest are
what they were, and an older harness refuses the key as unknown; `stdin` optional, `"file"` or `"pipe"`, only with an input: the program's
standard input holds the input's bytes and nothing else, as a regular file opened for reading
only (in the run's temp dir, outside its folder, `.ruharness-stdin`, with the samples' fixed
modification time) or as a pipe closed after the last byte; the run's folder then holds only the
scenario's `files` (nothing without any) and `{input}` in `args` is refused, as is `stdin` without an `input` and any other value; absent, the
standard input is empty, as it is for a scenario without an input (added 2026-12-24 without a
`schema_version` bump: absent, the file and its `features` digest are what they were, and an
older harness refuses the key as unknown); `stdout` optional, absent (a pipe) or exactly
`"file"` (the program's stdout is a regular
file in the run's temp dir, outside its folder, `.ruharness-stdout`, read back as its stdout —
at most the output cap, more is too much output — and rewritten as a pipe's; stderr stays a
pipe; any other value is refused naming the two choices; added 2026-11-29 without a
`schema_version` bump: absent, the file and its `features` digest are what they were, and an
older harness refuses the key as unknown); `env` optional, a table of variables the scenario's
runs get, the C's and the Rust's alike (added 2026-12-21, in the digest only when non-empty): at
most 8, names `^[A-Za-z_][A-Za-z0-9_]{0,63}$`, never `PATH`, `TMPDIR`, `RUHARNESS_*`, nor what the
system's loader, its allocator or the sanitizers read (`DYLD_*`, `LD_*`, `Malloc*`,
`*SAN_OPTIONS`, a name with `SYMBOLIZER` in it) nor what Rust's own library reads and C's does
not (`RUST_*`); values strings of at most 256 printable bytes, may be empty; ≤ 16 features, ≤ 8 scenarios per feature, ≤ 48 in
all (16 before 2026-11-29, 32 before 2026-12-24), every feature ≥ 1 scenario; ≤ 64 KiB. **Strict**: an unknown key, a
wrong type, a duplicate or unknown id is refused with its key path — so a new key that changes
what an existing file means bumps `schema_version` (an exception to the pass-over-unknown-fields
rule). A file that cannot be
used is a value on every read path (the snapshot's `Invalid`), never an error.

## `migration/features/features.proposed.toml` and `migration/perf/workloads.proposed.toml` (the chat's proposals)

Written only by harness-mcp's cockpit-mode tools `harness_features_propose {model, text}` and
`harness_workloads_propose {model, text}` (docs/COCKPIT-WRAPPER-DESIGN.md §9.6), beside the
person's file in the same ledger folder (a tool's under `migration/tools/<id>/`). The text is
checked first by the person's file's own loader (`features::parse`, `workloads::parse`: the
check `features save` / `perf save` runs) and refused with its message when it does not
validate; the file is then a header comment — "The chat's proposal for your features file,
written by <model> on <YYYY-MM-DD>", and what the person does with it — followed by the chat's
text as sent, so it is itself a valid file of its kind. At most the file's own cap (64 KiB),
header included; written atomically; never through a link (each folder on the way is checked,
made when missing, and an existing proposal must be a regular file); refused when the ledger was
made elsewhere, on the Project view (no tool open), and — by the cockpit's permission check —
while a draft of the person's of that file is kept, or under a model other than the chat's.
Nothing reads a proposal but the cockpit: **Write your features file** (with no file) or **Edit
from the chat's proposal…** (with one) opens it as the person's draft, read with the starter's
safety (a regular file, the cap, UTF-8), and after a successful save the cockpit removes it while
it is still the text the draft started from. The CLI neither reads nor writes these files.
The chat reads the person's file as it is with the cockpit-mode read tools `harness_features_file
{}` and `harness_workloads_file {}` (docs/FEATURES-DESIGN.md §14.3: the chat's fix) — `{kind,
file, exists, text, next}`, the file's text unparsed (a file that does not validate is what a fix
is for), read as a regular file under its own 64 KiB cap, never through a link; refused on the
Project view and by a server outside the cockpit (which does not list them).

## `migration/features/map.json` (`ruharness-features-map` v1, written by `features map`)

`{schema, schema_version, inputs {facts, features, program, platform, probe?}, unwatched [[file,
id]], unwatched_reasons? [{file, id, kind, detail?}], scenarios [{feature, scenario, end,
stdout_bytes, stderr_bytes, stderr_head, stable, probe_agrees, noted, reason?, functions [[file,
id]], files_left?}]}`. `files_left` (2026-11-29, optional, written only above 0, no version bump):
how many entries the first plain run left new or changed in its folder (65, one past the cap,
for more than 64; a larger number is not one the harness writes); `stable` and `probe_agrees`
include the files left, their times aside. `probe` is the probe that made it (today `compiler-guided-2`; a map from another probe reads "made by another version of the harness" — its reasons' details shown safely, never refused); a map without it reads out of
date ("made by an older harness"). `unwatched_reasons` (docs/FEATURES-PROBE-REDESIGN.md §3.7):
`kind` ∈ `parser | not-a-block | conditional-brace | skipped-branch | naked | stringized | data |
compile | elimination | link | file-limit | not-checked`, `detail` ≤ 160 bytes with no control
character (a compiler's message may quote the target's source: display-only, never in prompts,
events or harness-mcp), each pair in `unwatched`. `end` ∈ `exit N | signal N | timed out | too
much output | could not start | not run` — `not run` only for a scenario that names a file that
cannot be used (§14.1): then `noted` is `unavailable`, `reason` is `input-unusable: <token>`
(`missing | link | outside | into-git | not-a-file | too-large | under-migration |
permission-denied | unreadable`), or, for one of its `files`, `file-unusable: <token>: <the file as
it is written>` (since 2026-12-24), the streams 0 and empty, `stable` and `probe_agrees` true, no functions, and
nothing else is accepted; `noted` ∈ `complete | unavailable` (`reason`: `none written |
unreadable | the probe's setup did not run`); `stdout_bytes`/`stderr_bytes` count the first run's streams with paths as `$TMPDIR`/`$PROGDIR`
and no `$$` escape (for a program that prints no path, its own bytes);
`stderr_head` printable ASCII, ≤ 100 bytes, from the rewritten stream (`$TMPDIR`, `$PROGDIR`, `$$`). Current iff all five inputs equal
today's. Read strictly (hostile, committed); pairs today's facts do not know are dropped.

## Verdict and attempt additions

`VerdictInputs.features` (the digest the feature step ran under, or `invalid`),
`.program` (the program digest), `.features_skipped` (`<feature>/<scenario>: <reason>`, reason ∈
`c-side-unstable | c-side-crashed | c-side-timed-out | c-side-overflow | c-side-exec-failed |
c-side-build-failed | not-in-program | input-unusable | file-unusable`; `input-unusable`: the scenario's input file
cannot be used, `file-unusable`: one of its `files` cannot (since 2026-12-24; an older harness
passes over the entry) — marked as the `c-side-*` reasons are, the other scenarios still run) — all omitted when empty, filled only by a run that
reached the feature step. `AttemptRecord.features`, `.program` — omitted when empty; a replay
judges with the recorded features when it can (none or `invalid` → none), else explains a
divergence first ("the features changed since it was recorded" / "other C changed since").
Checks `feature:<feature>/<scenario>` run last (after sanitizers and boundary): pass iff the
mixed program exits with the C's code and byte-identical streams and leaves the same files in its
folder (`run/`, looked at after the input is written and again after the run: each entry walked
without following a link, and only what is seen to be a regular file opened — its relative path,
kind, permission bits, size (a folder's not compared), a regular file's blake3, a link's target; a
link in the place of the folder itself is the one entry and not followed, and a folder the run shut
so that it cannot be looked into is the one entry too; at most 64 entries and 256 MiB of file bytes,
past either the look is "too much"). Two C runs must agree on all of it, times aside (else
`c-side-unstable`; a C look that is too much is `c-side-overflow`);
the mixed run must agree with the first C run on all of it plus each entry's modification time
where the two C runs agree on it. Details are numbers only, never a name: `files left differ (3
vs 2)` / `files left differ (other names)` / `file 2 of 3 differs: contents (sizes 100 vs 0)`,
`permissions (640 vs 644)`, `kind`, `modification time` (an entry's place in the C side's sorted
list; at most three, then `and N more`) / `candidate run failed: left more files than the cap`,
joined with the streams' parts by `; `. A pass reads as before when the C run left its folder as
it found it, times included; otherwise it ends `; N files identical` (`1 file identical`). These
counts and places are of every entry of the folder, the input too, touched or not. For a
scenario with `files` they are of what a run made or changed: an entry that was there before and
that every run compared left as it was, its time included, is not in them (one the C and the
Rust both took away is not, either; one that only one of them took away is).

`UnitReport.features` / the `unit` event's `features` / harness-mcp's unit report `features`:
`"current"` or reasons from `not-yet | changed | invalid | program | skipped` — a marker beside
the verdict, **never** part of `stale`, `fresh_green` or the contradiction rule.

## Digests

`features` = blake3 over each feature's scenarios by id (args, the input's name and bytes — a
file input's basename and bytes, never its path; one that cannot be used hashed as absent; and
`files` (each one's name in the folder and its bytes, or that it is absent, in the order of the
names, whatever the list's), `stdin` and `stdout: "file"` each only for a scenario that has it) + the
program's run
name + `[oracle] timeout_secs` (names excluded). `program` = blake3 over the top-level `.c` of
`source_dir` (canonical when a contained symlink), their facts include closure and every `.h`
under `source_dir` and `include_dirs` (as the shared walk finds them: no dot-folder, no
`migration/`, each header once under its real path), as `(path, hash | missing)` (over 64 MiB reads as
missing), + `source_dir`, `include_dirs`, `[oracle] extra_link_args` — or the sentinel
`facts-stale` when the facts do not describe the program: a recorded file changed or gone, or
a file under `source_dir` they do not record (what a scan changes; never the same program as
any digest, itself included). Taken
before anything is built. Gap: non-C includes (`.inc`) are not in it.

## CLI

- `harness features init [--target]` — a starter (no feature); never overwrites; never through a
  symlink. Exit 0/1.
- `harness features save --expect <blake3|none> --bytes N [--target]` — the text on stdin
  (exactly N bytes, ≤ 64 KiB, UTF-8, not a terminal), saved only when it validates and the file
  is still the one `--expect` names; when it is not, the refusal gives the fingerprint of the file as
  it is now, to give instead (`none` when it is gone). Exit 0/1. An outside editor racing it is not covered.
- `harness features map [--target] [--allow-unsandboxed]` — refuses without a file, scenarios,
  fresh facts, or a sandbox; writes `map.json`; events `scenario {feature, scenario, n, of, end,
  stable, probe_agrees, noted, functions}`. Exit 0 when written, 1 otherwise.
- `harness verify`/`promote` print what the features will do and each skipped scenario.

## Trust boundaries

`features.toml`, `map.json` and verdicts' skip lists are target-owned: only ids and closed
reasons reach checks, prompts, events or harness-mcp; everything shown is display-filtered.
Scenario runs: cwd = `run/` in their own temp dir (fixed-width name; `TMPDIR` the temp dir);
the binary at one path per scenario; streams
rewritten (`$`→`$$`, the temp dir → `$TMPDIR`, the program dir → `$PROGDIR`); the scenario
profile ("The confinements of what the harness runs", below): the run profile without a second
process, without its own faults sent to itself, without the folders of the harness's own tests, and
with signals to itself alone; the process group killed when the leader exits.
Without the sandbox the candidate's inability to spawn or signal
rests on the deny scan and the capabilities check alone, and **a candidate run can write the
build dir** — the C binaries and the whole-program samples: the C program's bytes are noted
when it is built and checked before every C run, whole-program and feature checks alike (a
change fails every later check, never a skip); a rewritten sample is read by both sides alike;
C reads elsewhere are not covered (residual; the sandbox is the boundary). Every tool child (the compiler included) runs with
`SOURCE_DATE_EPOCH=0`. The map is shaped by the target's own C (it can write its notes file,
interpose libc): it gates nothing. The read preflight counts the program digest's files
(each once; ≤ 50 000) against its hash budget. Human CLI lines and errors show control
characters as `?` (a hostile file's key or a parse error's source line never drives the
terminal); `--json` writes every such character (`unsafe_to_show`: controls, DEL, the C1
controls, bidi and invisible format characters) as a `\uXXXX` escape (a surrogate pair past
U+FFFF), so the stream holds none raw and reads back as the same text.

## Writer table additions

| File | Writer |
|---|---|
| `migration/features/features.toml` | a person; `features init`; `features save` |
| `migration/features/map.json` | `features map` |
| `migration/build/.features/**`, `migration/build/<unit>/f/**` (gitignored) | `features map`; `verify` |

---

# C-vs-Rust speed (docs/PERF-DESIGN.md governs; additive)

perf only measures: it never changes a verdict, an attempt, the plan or a unit's crate sources.
A target without `migration/perf/workloads.toml` is unchanged by it in every byte; the cockpit
shows `Speed — not set up` and harness-mcp's `speed` is `null`. macOS only for now: elsewhere every
`perf run` is refused by name ("perf runs on macOS only for now — the Linux launcher is not built
yet").

## `migration/perf/workloads.toml` (`ruharness-perf-workloads` v1, hand-written)

`schema_version = 1`, then `[[workload]]` tables of `id`, `args`, `input`, `runs`. Ids
`^[a-z0-9][a-z0-9-]{0,23}$`, unique; `args` 0–8 strings, each ≤ 256 bytes, no NUL, `{input}`
only as a whole argument and exactly where an `input` is named; `input` (optional) a path relative
to the project — no control character, no empty part, no part starting with `.` or `-`, not under
`migration/`; `runs` 5–31 (default 15) runs a side. ≤ 16 workloads; ≤ 64 KiB. **Strict**: an
unknown key, a wrong type or a broken rule is refused with its line, column and workload — every
new key bumps `schema_version`. A file that cannot be used is a value on every read path (the
cockpit's `Speed (file error)`), never an error; a newer `schema_version` is refused.

The input is read once per measure through one confined, bounded read shared with the cockpit:
a regular file (not a link; a linked folder must stay inside the project and out of `.git` and
`migration/`), ≤ 64 MiB; otherwise the row is `input-unusable` with a closed reason `missing |
link | outside | into-git | not-a-file | too-large | under-migration | permission-denied |
unreadable`. The workload's digest = blake3 over its id, its args and, with an input, its name
and bytes (not `runs`: a row records the n it used); an input perf could not read is hashed as
absent, not as empty, so one that comes back as an empty file reads "your workload changed".

## `migration/perf/program.json` and `migration/perf/units/<id>.json` (`ruharness-perf` v1)

`{schema: "ruharness-perf", schema_version: 1, c_alone: [Row], as_it_stands: [Row]}` and
`{schema, schema_version, unit, rows: [Row]}`, one row per workload, each file ≤ 4 MiB, written
atomically after every row. A Row: `workload`, `outcome` (closed: `baseline | measured |
behaves-differently | stopped-by-sigkill | too-short | run-failed: timeout | run-failed: exit |
run-failed: signal | c-unstable | c-crashed | c-timed-out | output-too-large | c-could-not-start |
not-verified | replaces-mismatch | crate-does-not-build | does-not-link | mixed-panic |
input-unusable | could-not-start | run-failed: unmeasurable`), and as the outcome needs: `short`,
`runs` (5–31), `platform_metrics` (`macos-v6-pnorm | macos-v6-cycles | macos-v6-cycles-phases |
macos-v6-share | macos-v4-cycles | linux-cycles | linux-hybrid-summed | cpu-time`), `c` and
`other` (the timed runs: `instructions`, `cycles`, `cpu_us`, `wall_us`, `memory`,
`p_instructions`, `p_cycles`, `switches_voluntary`, `switches_involuntary`, `load`, `end`),
`std`, `fat_lto`, `profile` (`opt-level | lto | codegen-units | panic` set away from the
defaults), `step1`, `failed_run`, `setup` (closed facts: `runtimes`, `cause` ∈ `no-std |
two-no-std | lto | two-lto | unknown`, `units`, `index`, `log`, `input`, `reason` ∈ `not-fresh |
replaces-changed | rust-changed | accept-interrupted`, `attempt`, `never_started`),
`first_difference` / `found_before` (`stream` ∈ `stdout | stderr | exit`, `c_len`, `other_len`,
`offset`, `c_end`, `other_end`, `over_cap`, `kept [{name, size, blake3}]`; with `over_cap`,
`stream` is the stream that passed the 64 MiB cap, `c_len` the C's length on it, `offset` 0 and
`other_end` `signal 9`, the kill that stopped the run, as in its `step1`), `last_try`
(`{outcome, setup, units}`, `units` on as-it-stands rows). `short` is true when one side's
step-1 run was under both legs of the floor (fewer than 1e9 instructions and under half a second
of CPU); never on the C alone.
`inputs`: `workload`, `program` (the features' program digest), `crates [{id, digest}]` (unit
rows, one; a built as-it-stands row, one per held unit — a set-up as-it-stands row has none; a
crate that does not build records its real digest), `replaces` (unit rows),
`program_name`, `units [{id, crate}]` and `left_out [{id, crate, reason}]`
(every as-it-stands row, set-up ones included; reasons `not-fresh | replaces-mismatch |
replaces-changed | crate-does-not-build | does-not-link | accept-interrupted`), `recipe`
(`perf-recipe-2`: rows of `perf-recipe-1`, whose short runs were judged by either leg of the
floor, read out of date), `launcher` (`perf-launcher-2`), `computer {os, build, arch, cpu,
two_kinds, fast_cores}`, `compilers {cc, rustc?}`. **Strict** (unknown fields refused; every
field checked against its outcome); free text ≤ 160 bytes, no control character; a
difference's lengths and kept files ≤ 64 MiB (the output cap), its `offset` no further than the
shorter length, and 0, 0, 0 on `exit`; a replaces-mismatch's `index` below 65 536 (and within
the row's `replaces` when it holds them). Every list a row holds is capped, its length checked
before its entries, and a row over a cap is refused by name ("left_out holds 1000 entries, at
most 999"): `replaces` ≤ 65 536 paths; `crates`, `units`, `left_out`, a set-up's `runtimes` and
`units` and a last try's `units` ≤ 999 entries each (perf measures a plan of at most 999 units,
one slot each); `profile` ≤ 4 settings; `kept` ≤ 4 files. A last try's `units` are checked as the
row's own: only on an as-it-stands row ("only the program as it stands holds units"), unit ids,
once each, with crate digests. A file's rows lists (`c_alone`, `as_it_stands`, a unit file's
`rows`) hold at most 16 rows each, one per workload (the workloads file's own cap; the writer
already drops the rows of workloads no longer in it), and a longer list is refused by name.
`schema_version` is read first, through that one field: that read scans the whole file but skips
every other value without building it; the typed parse then reads the file again and builds it
once, and the caps are checked after that parse. So the caps bound what the reader hands on (to
the words, `perf show`, the cockpit and harness-mcp); the memory the parse itself takes is bounded
only by the file's 4 MiB cap. A results file the reader refuses is named in its error: "results
file: <path>: <why>".

**The replace rule** (one, in `harness-core`): a set-up outcome never replaces an earlier row that
is not itself a set-up row — it is kept beside it as `last_try`; on the C-alone rows the C's own
outcomes replace a C-side or too-short row and are otherwise kept as `last_try`; a
behaves-differently finding survives every re-measure that does not end `measured` or
`too-short`, kept as `found_before`. A SIGKILL perf did not send that a unit's or the program's
step 1 meets on the C is written to the C alone's row only when no baseline is there (perf
says when it keeps the baseline). Rows of workloads no longer in the file are dropped on the
next write.

**Current** iff every input equals today's: the workload's digest, the program digest, the
program's name, the recipe, the launcher, each unit's crate digest and its `replaces` (unit rows),
the held units, those left out and the plan's order (as-it-stands rows); the computer and the
compilers are checked only by `perf show` (never with `--no-check`, nor when no row is stored),
never by the cockpit or harness-mcp — the computer through the launcher's `perfrun facts`, only
when the launcher cache is current; the compilers as tool runs (`cc --version`, `rustc -V`; the CLI
below), whatever the launcher cache. Each reason has a closed token: `workload | workload-gone |
program | program-name | recipe | launcher | rust | replaces | left-out | accepted | verified |
plan-order | computer | compilers`, and the cockpit's own `measuring | too-large | input-unusable`.

## CLI

- `harness perf init [--target]` — the starter (no workload); never overwrites, never through a
  symlink. Exit 0/1.
- `harness perf save --expect <blake3|none> --bytes N [--target]` — the text on stdin (exactly N
  bytes, ≤ 64 KiB), saved only when it validates and the file is still the one `--expect` names;
  the refusal is `features save`'s. Exit 0/1.
- `harness perf run [--target] [--unit ID]… [--workload ID]… [--runs 5–31] [--as-it-stands-only]
  [--c-only] [--allow-unsandboxed]` — `--c-only` measures only the C alone on the chosen workloads
  (all when none is named), builds no crate and leaves every other stored row as it is; with
  `--unit` or `--as-it-stands-only` it is refused before anything else ("--c-only measures the C
  alone: it cannot be given with --unit or --as-it-stands-only", exit 1); the writer lock (`perf run …` is the holder's command); refuses without
  workloads, with stale facts ("scan the project first"), unknown ids (naming the known ones), a
  plan of more than 999 units (by name, before anything is built or written; with
  `--as-it-stands-only` the early check below refuses it by name too, in the same words), and a
  link or a non-folder at `migration/perf/units` ("…/migration/perf/units: must be a directory (a
  link is refused)") — when the run starts, before anything is built, and again before each unit
  row is written; it never reads through such a folder or removes it. `--as-it-stands-only` with
  fewer than two measurable units is refused before anything is built, naming the units left out
  and why ("one measurable unit (u001) — u-tree left out: verify it first — the program as it
  stands needs two", or "no measurable unit — … — the program as it stands needs two"; "no accepted
  unit to compare yet" when no unit is verified or merged at all); the left-out list ("u-x left
  out: why",
  joined by "; ") names at most 10 units, then "; and N more left out" — in the full run's
  progress lines too. When fewer than two units build, the refusal after the builds uses
  the same words, the units that did not build among those left out ("one measurable unit (ua) —
  ud left out: its crate does not build — the program as it stands needs two"; "no accepted unit
  to compare yet" only when no unit was verified). Without `--unit` / `--as-it-stands-only`: the C
  alone, each measurable unit (verified or merged, verdict green and fresh, no interrupted Accept),
  and the program as it stands; `--unit` alone builds and links only the units named. Each build
  step may write only its own folder (the compiles `.perf/obj`, each link its slot, each crate
  build its `target/` and `Cargo.lock`), and every object and staticlib is checked against its hash
  before each link. When the C fails on a workload in step 1 (one of its own outcomes, or a SIGKILL
  perf did not send), that workload's other rows are not run and keep their earlier rows. The
  progress names each left-out unit in words ("u-tree left out: its crate does not build"); the
  summary counts only what this run measured, and a row the replace rule kept is said to be kept.
  Exit 0 when it ran (a difference is a row, not a failure), 1 refused, 2 usage.
- `harness perf show [--target] [--no-check] [--allow-unsandboxed]` — every stored row's words,
  rebuilt, with why it is out of date. Creates and writes nothing in the target; never builds the
  launcher; refuses a link (or a non-folder) at `migration/`, `migration/perf` or
  `migration/perf/units` instead of reading through it. Besides the launcher's own `perfrun facts`
  (only when its cache is current), it starts only `cc --version` and `rustc -V`, as tool runs
  (the tool sandbox, the tool environment, the allowlist, `[oracle] timeout_secs`); "compilers not
  checked" when either is not allowlisted, either run fails, or no sandbox is available and
  `--allow-unsandboxed` was not given; the two run one at a time and it stops at the first that
  fails (when `cc --version` fails, `rustc -V` is never started). `--no-check` checks neither the
  computer nor the compilers. With no row stored it checks nothing and starts nothing, and its
  last line is "nothing measured yet — run harness perf run". Without facts (none, or unreadable)
  the C is not judged, said once: "perf: the C not checked: no facts — run harness scan", or, when
  a program-as-it-stands row is stored, "perf: the C and the units the program as it stands holds
  not checked: no facts — run harness scan" (whether each unit is still held or left out, accepted
  or verified since, and the plan's order, are then not judged; a held unit whose Rust changed is
  still said); with facts but units that cannot be read, and a program-as-it-stands row stored,
  "perf: the units the program as it stands holds not checked: <error>"; the rest of each row is
  still judged. A results file that cannot be read hides no other row: the rows that read are
  shown, then every error — a `program.json` that does not read, a `migration/perf/units` that is
  a file, a link or unreadable, each unit file that does not read ("results file: <path>: <reason>";
  a too-new file keeps its own words, "<path> has schema_version N, but this harness supports up
  to 1; upgrade the harness") — and the show exits 1. A
  results file of a unit no longer in the plan is named ("perf: u009 — no longer in the plan"),
  not read. Exit 0/1. *Since 2026-11-30:* when a unit's or the program as it stands's row is
  stored (or a budget is set or a piece accepted), the rows are followed by the speed budget's
  lines — the same lines as `harness perf budget` (below) — and, when a piece is raised, a last
  line naming the next command (`perf: next: harness perf accept u-lz4hc, or make it faster:
  harness migrate u-lz4hc --steer-speed`; the second command since 2026-12-01).
  While a results file cannot be read the budget is not judged ("perf: the speed budget is not
  judged while a results file cannot be read (below)"); a budget file that cannot be read is
  named with the other errors (exit 1).
- `harness perf budget [PERCENT|none] [--target]` (docs/SPEED-BUDGET-DESIGN.md) — without a
  value: the budget's line (`budget: up to 20 % slower than the C`, or `no speed budget set —
  every slower piece is shown`), the program's reading on each workload (only with a budget),
  each raised or accepted piece, and the next command when one is raised; it reads the stored
  rows as `perf show --no-check` does (nothing started, the computer and the compilers not
  checked) and writes nothing. With a whole percent from 2 to 1000 it sets the budget; with
  `none` it removes it (the accepted pieces stay). Both take the writer lock (a running `perf
  run` holds it: refused as `locked`) and say what they wrote. Below 2: "the smallest budget is 2
  %: under that, Speed already reads the Rust as about as fast as the C — give 2 or more, or
  none for no budget" (exit 1); not a number: "… is not a budget: give a whole percent from 2 to
  1000 …" (exit 1). A file left with nothing in it is removed.
- `harness perf accept <UNIT> [--undo] [--target]` — under the writer lock, records the piece as
  accepted with today's figures: for each workload where it has a current measured row, the
  high end of its interval rounded up to a whole percent (at least 2), its Rust's digest, and
  the day (UTC). Prints what it recorded and the consequence ("accepted u-lz4hc as it is (asked again above
  5 % on hc12-big, 15 % on hc9-big) — it will not be raised again unless its Rust changes or it
  measures clearly worse (beyond the run-to-run noise)"). Refused (exit 1), each with its way out: not in the plan ("… is not
  a piece in the plan — harness state status lists them"); no current measured row ("… has no
  current speed measurement — measure it first: harness perf run --unit …"); not surely slower
  on any workload ("nothing to accept: … is not slower than the C"); a results file that cannot
  be read. `--undo` removes the entry ("… is not accepted — there is nothing to undo" when
  there is none).
- `harness state status` adds one last line, only when a budget is set or a piece is raised or
  accepted, read from the stored results with nothing started and the computer and compilers
  not checked: `status: speed: over your budget of 10 % (19 % on hc9-big) — see harness perf
  show` (`…, by pieces you accepted` when only accepted pieces cost it), `status: speed:
  u-lz4hc is slower than the C and not accepted — see …`, `status: speed: not judged against
  your budget of 10 % — see …`, `status: speed: not sure it is within your budget of 20 % — see
  …`, `status: speed: within your budget of 20 %`, `status: speed: u-lz4hc accepted as it is —
  see …`; a results or budget file that cannot be read: `status: speed: a speed results file
  cannot be read — see …` (status still exits as before).
- Events (`--json`) of `perf run` (`perf show` sends its lines as `message` events): `perf-row
  {side: c | program | unit, unit (unit rows), workload, outcome, words}` — `words` is a
  display-only courtesy (the CLI's line), never parsed. `perf budget`, `perf show` (when it
  prints the budget's lines) and `state status` (when it prints the speed line) also send
  `perf-budget {percent (null: none), readings [{workload, reading: within | over | not-sure |
  not-judged, reason? (not-judged: out-of-date | not-measured | short-run | too-few | slow-cores
  | measures-disagree | behaves-differently | too-short | outcome), estimate?, low?, high?
  (percent), costs [{unit, estimate, accepted}], words}], units [{unit, standing: raised |
  accepted | slower-than-accepted | lapsed, words}]}` — `words` a display-only courtesy.

## `migration/perf/budget.toml` (`ruharness-perf-budget` v1, written by the harness)

Beside `workloads.toml` (a mapped tool's in its own `perf/`): one per program. Written only by
`perf budget` and `perf accept`, through a temporary file and a rename, units in id order and
workloads in id order; readable by a person:

```toml
schema_version = 1
percent = 20

[[accepted]]
unit = "u-lz4hc"
crate = "blake3:…"
on = "2026-11-30"
[accepted.high]
hc12-big = 11
hc9-big = 20
```

`percent` optional, a whole number 2–1000 (2 is the time margin, under which Speed reads "about
as fast"); `[[accepted]]` at most one per unit (≤ 999): `unit` a clean id, `crate` the digest of
the unit's Rust as its rows record it (`inputs.crates[].digest`), `on` `YYYY-MM-DD` (UTC), `high`
1–16 workload ids each a whole percent 2–100000. **Strict**, ≤ 256 KiB, a link refused: an unknown
key, a wrong type, a duplicate unit or a bad id is refused with a sentence naming the file and
the way out ("remove it to start again (the budget and the accepted pieces go with it)"); a newer
`schema_version` asks for a newer harness. No file is the normal state: no budget, nothing
accepted. **It is no input of any row**: changing it makes no measurement out of date. The
adoption check counts it with `perf/`'s other files (a fixed name: its files are results); the
cockpit's and the chat's readers read only the files they know under `perf/`.

**The readings** (one function, `harness_core::perf::budget`, for the CLI, the chat and the
cockpit), per workload, of the program's row — the program as it stands's; with one piece
measured and fewer than two measurable, that piece's row: `over` when the low end of the
interval is above the budget (a share-rule row, `macos-v6-share`: both measures' low ends);
`within` when the high end is at or below it (both high ends); `not-sure` when it straddles;
`not-judged` with a reason when the row is out of date (never judged), not measured, a short
run, too few values, on the slower cores with no normalised value, its two measures one surely
over and one surely within, or another outcome. Without facts no row is judged. The shown ends
treat the budget as a rounding boundary. **Who costs it** (over or not sure): the pieces whose
own current row there is answered `slower`, largest first. **An acceptance** counts only while
the piece's Rust (today's digest, else the one its rows record) is the one accepted, else it
has `lapsed`; while it counts, the piece is raised again (`slower-than-accepted`) only when a
current row's low end is above `high + 2`, or it is surely slower on a workload the entry does
not list. **Raised**: with a budget, a piece not accepted that costs an over workload, or, where
the program is not judged, whose own row is over the budget; with none, every piece surely
slower somewhere and not accepted.

## harness-mcp

`harness_status.speed`: `null` without a workloads file, else `{state: no-workload | file-error |
not-yet-run | c-only | units, units_measured, units_measurable, measuring, program_checked,
note, unreadable [{file, error}], unreadable_omitted?, orphans [id], orphans_omitted?, c_alone
[row], as_it_stands {units,
units_omitted?, left_out [{id, reason}], left_out_omitted?, rows [row]}}` — `units_measured` the
units with a row perf timed or ran (not
only set-up rows), `units_measurable` those it would measure now (0 for a plan perf refuses, over
999 units, with perf's words fenced in `note`, else `null`); the held and left-out units listed up
to 20
each, with how many more; rows only of workloads still in the workloads file (one each, so at
most 16 a side) — bounded whatever the plan holds. `program_checked: false` when there are no
facts (none; an unreadable facts file is refused as a whole by harness-mcp and the cockpit, where
`perf show` treats it as missing), as `perf show` says it: the C's digest and the units the program
as
it stands holds are then not judged, and the C-alone and as-it-stands rows' `current` is `null`
(not known), not `true` — unless a reason was found anyway (the workload changed), then `false`
with the reason; unit rows are still judged, except their `replaces` check, which needs the facts.
`unreadable` lists the results files that could not be read, each by its file name
(`program.json`, `units/<id>.json`, or `units` for the folder) and its error's reason alone (no
"results file: <path>: " head), both fenced, at most 20 and `unreadable_omitted` for the rest; the
rows of the files that read are still given; `orphans` names the results files of units no longer
in the plan (ids, fenced, sorted, at most 20 and `orphans_omitted`), never read. Without facts
`harness_status.units` lists only the plan units with speed rows, each `{id, speed, speed_rows}`
(`speed_rows` every row of a workload still in the file, worst first, since `harness_unit` needs
the facts); `units_measured` counts those. Each unit's `speed` is its worst row; `harness_unit.speed`
all of the unit's rows, worst first. A row: `workload`, `answer` (closed:
`about-as-fast | slower | faster | probably-slower | probably-faster | close-call-slower |
close-call-faster | no-clear-difference | cant-tell-estimate | cant-tell-short-run |
cant-tell-too-few | cant-tell-slow-cores | baseline | too-short | behaves-differently |
stopped-by-sigkill | run-failed-timeout | run-failed-exit | run-failed-signal` and the C's and the
set-up's outcomes), `outcome`, `platform_metrics`, `short`, `runs`, `shift_percent {estimate,
low, high}` (only when the answer tells), `current` (`true`, `false`, or `null` as above),
`out_of_date` (the closed tokens above, each once), `environment_checked: false`; the C alone's
adds `cpu_seconds` and `memory_bytes` (medians), and `busy_computer: true` only when its own runs say
it was measured on a busy computer (more than 5 % of a typical run's work on the slower cores, or the
load past the cores on a computer with one kind; the key is absent otherwise).
Ids and the workload are fenced as untrusted text; everything else is closed or a number.

*Since 2026-11-30:* `harness_status.speed.budget`, present only when it says something (a budget
set, or a piece raised or accepted): `{percent (null: no budget), line, readings [{workload,
reading: within | over | not-sure | not-judged, source: as-it-stands | one-piece | none,
reason? (not-judged only: out-of-date | not-measured | short-run | too-few | slow-cores |
measures-disagree | behaves-differently | too-short | outcome), shift_percent? {estimate, low,
high}, left_out? [id], costs? [{unit, estimate_percent, accepted}], words}], units [{id,
standing: raised | accepted | slower-than-accepted | lapsed, raised, accepted, accepted_on?,
words}], units_omitted?, next?}` — `readings` only with a budget (one per workload in the
file), `units` at most 20; `line`, `words` and `next` are the CLI's own sentences (fenced, up
to 1 KiB). A budget file that cannot be read gives no `budget` and is listed in `unreadable`
as `budget.toml`.

## Trust boundaries

The results are **forgeable and non-canonical**: committed files any writer of the repository can
edit, and numbers of one computer at one time (another computer, or the same one busy, measures
differently). They gate nothing — no verdict, no promotion, no plan state — and are read strictly
(hostile, committed). The program runs only under perf's profile through the harness-owned launcher
(`perfrun`, outside the sandbox) and trampoline (`perfgo`, inside it): no fork (killed on trying),
no signal out, no network, no reads under the home folder or the target beyond its binary, files
written only in its temp dir (beside them `/dev/null` and its own output by the names of `/dev`),
and nothing started for it by the system — opening an app, a document or a web address
(LaunchServices), Apple events and launchd jobs are denied, and so is reaching the services that do
them; nothing it starts outlives its run. Since 2026-12-25 the profile refuses what it does not
allow, one service of the system excepted ("The confinements of what the harness runs", below);
measurements stored before are read as they were. **That nothing is started by the system holds in
every profile** (compilers and `cargo` too) since 2026-10-03: the perf review found they shared the
gap. Kept outputs are the program's own bytes: shown only after their size and blake3 match the row,
control characters escaped. The launcher cache is per user, outside the target, built only from
harness sources with a compiler found through root-owned paths, and every sandbox profile denies
writes to it.

## Writer table additions

| File | Writer |
|---|---|
| `migration/perf/workloads.toml` | a person; `perf init`; `perf save` |
| `migration/perf/program.json`, `migration/perf/units/<id>.json` | `perf run` |
| `migration/perf/budget.toml` | `perf budget`, `perf accept` |
| `migration/build/.perf/**` (fresh each run), `migration/build/.perf-out/**`, `migration/build/perf-logs/` (last 20) (gitignored) | `perf run` |
| `units/<id>/<crate>/target/**`, `Cargo.lock` | `perf run` (builds, as `verify` does) |
| `~/Library/Caches/ruharness/perf/perf-launcher-2-<hash>/` (outside the target) | `perf run` (only when stale) |
| `~/Library/Caches/ruharness/perf/held-runner-<hash>/` (outside the target) | the first command that runs a test program in the run or the score confinement (only when stale) |

**The folder they lie in**, `~/Library/Caches/ruharness/`, holds the work folder too, and is private
(0700) from the start, whichever command needs it first (since 2027-01-01; until then the work
folder, which comes first, made it with the usual mode, and the programs were refused there on every
new home folder). One left from then that others can read and not write is closed to them and used.
One that is a link, is no folder, is not the person's, or that its mode lets others write is refused
to the programs, before any is built or run: the error names it and says to remove it. It holds
nothing the harness cannot make again. The work folder keeps its own rules ("Sandbox", above), and
is not refused for that mode.

## The ledger's fixed names (docs/PROJECT-MAP-DESIGN.md §3.7)

The only names the harness writes directly inside `migration/`. A `migration/` that holds
`facts.jsonl`, `plan.toml`, `map/` or `tools/` and nothing outside this table is the
harness's; any other is the project's own (its database migrations, say), and every command,
`--adopt` included, refuses it first: "<root>/migration is the project's own folder, and the
harness needs that name for its ledger: rename the folder, or run the harness on a copy of the
project with it renamed". Finder's `.DS_Store` is ignored wherever it appears.

| Name | What |
|---|---|
| `facts.jsonl` | the facts (`scan`) |
| `plan.toml` | the plan (`plan`) |
| `cut/` | the C files too large for one question, cut into parts, and `cuts.json`, their record (`plan`; never edited by hand) |
| `DECISIONS.md` | the target's decision log (a person) |
| `observer/` | findings, triage, reviews, observations, traces |
| `units/` | one folder per unit: verdicts, crate, driver, attempts |
| `features/` | the person's features, their map, and which of the C's functions run on real inputs (`real-inputs.json`) |
| `perf/` | workloads and results |
| `inputs/` | the person's own inputs for `inputs check` (a person; never the harness) |
| `inputs-check.json` | the last real-inputs check (`inputs check`) |
| `own-tests/` | the project's own test commands (`suites.toml`: a person; `own-tests init` writes a starter, never over one), their last results (`report.json`) and the runs' output (`logs/`, which ignores itself in git) (`own-tests run`) |
| `export.json` | where the program was last exported (`export`) |
| `map/` | the project map (`project map`) |
| `tools/` | mapped tools' ledgers (`project accept`) |
| `build/` | scratch (gitignored) |
| `build/cockpit.log` | the cockpit's run log (gitignored; one of the cockpit's two writes into the ledger — below) |
| `build/plan-run.json` | the cockpit's record of its last plan run (gitignored; beside its run log — below) |
| `build/.c-program/<key>/` | the whole program's all-C build, kept between checks (`verify`, `migrate`: the whole-program check, the features step, the program's own judge; `inputs check` and `export` link the C program from its objects, and make it when it is missing; gitignored; only under the sandbox): each C file's object (`<NNN>-<stem>.o`, `NNN` its place among the program's C files), the linked program (`program`) and, written last, `complete`: `ruharness-kept-c-program v1`, `key <blake3>`, one `part <blake3> <name>` per object then the program, one `read <blake3> <absolute path>` per file the compiles read (`cc -M`, asked before they ran). `<key>` (32 hex digits of the fingerprint) covers every compile's and the link's arguments, all `cc --version` prints, the tools' `PATH` and working folder, the sandbox mode, and every file of the project but `.git/` and `migration/` by its bytes (a link by its target). Taken only when `complete` is there for the key and every part and every read file still has its bytes; else built again from nothing. Written by the harness only (compiled in `build/<unit>/whole_c.obj/`, `build/.inputs-check/c/<name>.obj/` or `build/.export/whole_c.obj/`, then moved); the folders of other keys deleted when a new one is made |
| `build/<unit>/timings.json` | where the last judge's run on the piece spent its time (`verify`, `migrate`, `gen-driver`; gitignored, overwritten each run, never read back nor hashed, not part of any verdict): `{"unit", "command", "total_ms", "checks": [{"name", "ms", "parts": [{"name", "ms"}]}]}` |
| `.lock` | the writer lock (gitignored) |
| `.gitignore` | the ledger's own ignore rules |
| `.ruharness-adopted` | the adoption token (gitignored, never committed: each checkout writes its own) |

## Adoption of a ledger made elsewhere (docs/PROJECT-MAP-DESIGN.md §3.7)

Trust is decided once per checkout: each folder on this computer, by its canonical path, so a
copy or a second worktree of the same project is asked again.

**The adoption file** — outside every target, one per computer: `$RUHARNESS_ADOPTED` when set,
else `~/Library/Application Support/ruharness/adopted.toml` (the same spelling on Linux).
TOML, `schema_version = 1`, one `[[root]]` per trusted root: `path` (canonical), `token` (32
lowercase hex digits), `scope` (`project`: the ledger at `<path>/migration/` and each mapped
tool's under `<path>/migration/tools/`; `suite`: every ledger under `<path>`, a benchmark
suite), `how` (`created`: a command on this computer made its first ledger; `adopted`: the
person's `--adopt` or the cockpit's dialog), and for an adopted root `adopted_ms` (when it was
adopted, milliseconds since 1970 UTC; absent for a root made here and for an adoption recorded
before the time was kept) and a table `[root.came_with]` (2026-12-22): every `oracle-latest.json` and
`export.json` that came with it, and since 2026-12-26 the reports `inputs-check.json` and
`own-tests/report.json`, `"<path from the root>" = "blake3:<hex>"`, or `= ""` for one that
was not read: a link, one under a linked folder, one that cannot be read. A verdict stored here
takes its line out, and so does `export`, `inputs check` or `own-tests run` for the file it writes.
`reports_listed = true` (2026-12-26) says that the two reports were looked for; a harness from
before it reads the file all the same, and leaves the mark out when it writes the file. A folder of the ledger that cannot be listed stops the adoption with its name. One `[[yes]]` (2026-12-21) per yes of the person's to `harness
allow`: `path` (the project's canonical root), `tool` (absent for the project's own plan),
`piece`, `allowed` (`environment` or `signals`), `text` (2026-12-22; only for a piece that is a part
of a cut file: `blake3:<hex>` of the part's C when it was said, without the harness's own first line
and `#line` markers; the yes counts for that text alone, and one without the field counts for no
part) and `token`, that of the root (or suite) covering the project when it was said: it goes when no listed root has that token any more, so a folder
adopted anew asks again. A harness from before that date leaves them out when it writes the
file: the pieces ask again. Written atomically (a temp file renamed over it) under an exclusive
lock on `<file>.lock`; each write drops the entries whose path no longer exists. A newer
`schema_version` is refused.

**The token** — `<root>/migration/.ruharness-adopted` for a project, `<suite>/.ruharness-adopted`
for a suite: one line, the entry's token. A root is trusted only when it is listed (or lies
under a listed suite) AND its token file holds the listed token: a different tree unpacked at
the same path is refused again. A project's token is always fresh: the person's `--adopt` and
the first command that makes a ledger each write a new random one, replacing any token the
folder came with (a downloaded token is never trusted). A benchmark suite keeps the token it
holds (its trust is `corpus.lock`).

**The check** — `harness_core::adopt::check`, called by `TargetContext::load` (every CLI command,
the cockpit's read model before its preflight, harness-mcp before every read and act): a root
whose `migration/` holds no results passes (nothing to trust: no `migration/` at all, an empty
one, or one holding only hand-written `tools/<id>/harness.toml` files, `map/config.toml`, the
locks, `.gitignore` and the token); a `migration/` that is not the harness's is refused as the
project's own first (above); a root listed with its token passes; any other is refused, exit 1,
in its reader's words — the command line: "<root>: this folder already holds migration results
made elsewhere (N units, M verified): to trust them here, add `--adopt` once" (N and M from the
plans of the root's ledger and each tool's; "1 unit"); the cockpit away from a terminal: "…: to
trust them here, start the cockpit in a terminal and answer its question"; harness-mcp, with
`error.kind = "not-adopted"`: "…: ask the person to adopt it (`harness state status --adopt
--target <root> --tool <id>`, or the cockpit's question); an agent never adopts" (`--tool` only
when the server was started on one). harness-mcp never adopts. The `bench` commands that read
case ledgers (`init`, `status`, `score`, `check`, `boundary`) check the suite root up front.

**`--adopt`** — a global flag, accepted by every command that opens a ledger (for `bench`, the
suite root is adopted as one root). On an unlisted root: refused for the project's own
`migration/` (above); otherwise deletes only the build folders that came with it — in the
root's ledger and in each tool's under `migration/tools/`: `build/`, each unit crate's
`target/`, each attempt's `candidate/target/` and every `units/<id>/.promote-*/` (a link there
is deleted itself, never its target; a linked folder is never descended into) — and records
the root, a fresh token and the time. It says, each only when it is true, "adopt: deleted N
build folder(s) made elsewhere; the harness builds what it needs again here" and "adopt: M
verified unit(s) came with it, marked "made elsewhere" until you run `harness verify
--made-elsewhere` here (`harness state status` lists them)" (both commands spelled with `--tool` when one is
given). What came with it is listed before anything is deleted: a folder of it that cannot be read
is an error, and nothing was deleted then. On a root already listed with its token it deletes nothing. `--adopt` is never carried
into a resume command. The cockpit asks the same question in a dialog before it takes the
terminal (only a typed `y` adopts; declining names the way back: start the cockpit again).

**Made elsewhere** — a verdict that came with the project (listed in `came_with`, and still the same
byte for byte) is a claim made elsewhere until `verify` writes it here: `state status` adds `made-elsewhere` to its unit
line (and `"made_elsewhere": true` to the `unit` event and to harness-mcp's status), then one
line naming those units and the one command to run: "status: 2 verdicts (u-a, u-b) were made
elsewhere, before you adopted this folder; run `harness verify --made-elsewhere` to make them
here" (for one verdict, "1 verdict (u-a) was …; run `harness verify u-a` to make it here");
the cockpit shows the unit as needing attention, "its last check was not made in this folder on
this computer — Re-check with the judge". A unit that is no piece of the program any more
(`no_piece`) is never marked: no check of it can be made. A record of the Rust program's last write
(`export.json`) that came with it was made elsewhere the same way: `state status`
says "status: the Rust program: written to <folder> on another computer, before you adopted
this folder; `harness export --to <folder>` writes it here" instead of the export line,
`export` without `--to` refuses rather than write into the folder the record names ("export:
the program was written to <folder> on another computer, before you adopted this folder: say
where to write it here: --to <folder>"), and the cockpit counts the program as not written
here. A verdict records no time of its own (it binds content, never timestamps), and the file's time
is that of the copy, the checkout or the backup, so neither is asked.

In this question every doubt answers "made elsewhere"
(`harness_core::adopt::made_before_adoption`). In an adopted project a verdict is made elsewhere when
it is a link, lies under a linked folder, cannot be read, or is listed without a digest, too; so is
one of a project that is neither listed nor being made by this very command, and any when the
adoption file cannot be read. A link is replaced by the file when `verify` stores a verdict in its
place, and is made here then. A verdict under a linked piece folder (or a linked `units/`, `tools/`
or `migration/`) stays made elsewhere whoever stored it, for that folder is not only this project's:
put the folder itself in the place of the link, and check the piece again. `state status` and
`verify --made-elsewhere` say so in one line that names the folder, and so do `run`, `build` and
`export`; none of them counts such a piece among those `verify --made-elsewhere` would settle. (The
`unit` event has the folder in `linked_folder`, harness-mcp's status the sentence.) The cockpit reads
no records behind a link: it does not open such a project, and says to put the folder itself
there. Only an adoption an
earlier harness recorded without a list goes by the files' times, until the next change of the
adoption file (any verdict stored here makes one) lists what they say then: made here is what was
written after `adopted_ms`; a time still to come, one that cannot be read, and an adoption that
recorded no time say made elsewhere. A root made here marks nothing.

**The reports of the two checks of the whole program** (2026-12-26;
`harness_core::adopt::report_made`): `inputs-check.json` and `own-tests/report.json` travel with a
copied project too, and unlike a verdict they say when they ran (`ran_at`; own tests say it of each
suite). So there are three answers, given for each such time:
- *made here*: the project was made here; or it was adopted, the report is not the one that came
  with it, and the time is not before `adopted_ms` (to the second) nor still to come;
- *came with this project*: the list has the report with the digest it still has;
- *not known to have been made on this computer*: anything else. An older time in a report that is
  not on the list, or not as it was; a link or a file that cannot be read; a project that is neither
  listed nor being made; an adoption file that cannot be read.

Where the adoption did not keep its time, a report reads as made here once the list has looked for
the reports and has no word on this one: `inputs check` or `own-tests run` has written it since, or
it was brought in after the list looked. Any other there is not known to have been made on this
computer. A list an earlier harness made has no word on the reports, so
none is said to have come with that project: each goes by its times as above. The next change of the
adoption file then lists, with `""`, each report there whose times do not all say it was made here,
and sets the mark. `state status` asks and writes nothing of this down.

`run` asks it of the check on real inputs before it passes over it ("After the last piece"), and the
exported README of both checks. The cockpit's Inputs row says of a report from elsewhere what
`state status` says, never what it found, and the cockpit's own run of a whole program makes that
check again as `run` does.

"Came with this project" says no more than that: the folder held the report on the day it was
adopted. A copy of a project on the same computer, or one that was moved, is adopted again, and what
it holds may well have been made on this computer.

What cannot be told: a report brought into a project that was made here reads as made here; so does
one brought into an adopted project whose run was after the adoption, or, where the adoption kept no
time, one of any time; and a computer's clock that
was wrong, here or there, makes the times say something else.

What the list does not see: it holds what was there on the day of the adoption. A verdict that was
changed after it, or brought in later (a `git pull`, a copied folder), reads as made here, as it did
before there was a list: check such a piece again (`harness verify <UNIT>`). And a harness from
before 2026-12-22 drops the list when it writes the adoption file; this one then builds it again
from the files' times, which say less.

**Created here** — a command that finds no results in `migration/` when it starts trusts what
it writes there for the rest of its run and, when it ends with a `migration/` (the first `scan`,
`features init`, `bench init` for a suite), records the root (`how = "created"`), writes a
fresh token, and writes `migration/.gitignore` (the same file `project map` writes, never over
one already there) so the token and the locks never show in `git status`.

Cold resume is unaffected: the ledger alone still holds everything needed to resume; only the
one-time trust question is asked again in each checkout.

## Writer table additions

| File | Writer |
|---|---|
| the adoption file (outside every target) and its `.lock` | any command given `--adopt`; the cockpit's adoption dialog; the first command that creates a ledger |
| `migration/.ruharness-adopted` (gitignored) | the same: a fresh token each time a project is adopted or its first ledger made |
| `<suite>/.ruharness-adopted` (gitignored) | the same, when the suite has no well-formed token yet |
| `migration/.gitignore` | `project map`, or the first command that creates a ledger — once, never over an existing one |

## `migration/map/config.toml` (hand-written; the person's statement of the build)

How the project is built, as the map should compile it (docs/PROJECT-MAP-DESIGN.md §3.2).
Without this file the map compiles under a **guess** (no flags) and `project accept` refuses
every program until a configuration is stated — save one case: when nothing at all states the
build (no `config.toml`, no root `harness.toml`, no `compile_commands.json`, so the guess is
`flags = []` with nothing behind it) and a `main` program links with no held choice, `project
accept <id>` writes this file itself, exactly what `project map --flags ""` writes (`from` from
the build files found, else `plain`/`stated`, `flags = []`), and keeps the map it made again to
check the program as the map under it (the same files, programs and links; only the
configuration record and `inputs_hash` differ), so no second map is made. The file is the person's: no command writes
it (`project ask --build` writes a proposal beside it, `config.proposed.toml`, to copy from).
Three lines are enough:

```toml
[[configuration]]
name = "make"
from = "make"
flags = ["-O3", "-Isrc/include"]
```

- **`[[configuration]]`**: one entry per way the project is built, written with double
  brackets (it is a list). With one entry it is the one used; with several, `project map
  --configuration NAME` picks one (without it the map is refused, naming them). No other key
  may stand at the top of the file.
- **`name`** (required): a word of letters, digits, `_`, `-`, `.` (at most 64), unique in the
  file. It is shown on every screen and copied into each accepted tool's `harness.toml`.
- **`from`** (required): what the configuration stands for, one of `make` (the project's
  Makefile), `meson`, `cmake`, `compile_commands` (a `compile_commands.json` the map finds:
  each file then compiles with its own entry's flags, and `flags` only adds to them) or
  `stated` (the person's own statement, with no build file behind it). Write `stated` when you
  wrote the flags yourself rather than copying them from a build; another word is refused
  naming the words allowed.
- **`flags`** (required; `flags = []` states "no flags"): in order, each one argument in its
  joined form and checked by the flag grammar ("harness.toml, file-list form", below): `-I`, `-iquote`,
  `-isystem`, `-idirafter` and `-include` paths written relative to the project's top folder
  (`-Isrc/include`, never `-I../include` nor `-I src/include` with a space) and inside it,
  `-D`/`-U` with a C identifier, `-std=`, `-pthread`, a short list of `-f` flags, and `-O0`…`-O3`
  (recorded, never applied). Warning and tuning flags (`-W`, `-Wall`, `-funroll-loops`), link
  flags (`-l…`, `-L…`, `-Wl,…`) and anything else are refused: leave them out, they do not
  change which files make up a program. A refused flag is named in the refusal, with why.
- **`system_headers`** (optional): header names the project means the system's own
  (`unistd.h`, `sys/types.h`), for a project that ships a file of the same name: a folder
  holding one of these names is searched after the system's (`-idirafter`), in the map and in
  each accepted tool.
- **Unknown keys are refused** (a typo must not pass silently), as are a file reached through a
  link out of the project, one over 1 MiB, one that is not UTF-8, and two entries with one
  name. Each refusal is one sentence that starts with the file's path and says what to fix.
- **A file that came with the project is only proposed.** When `config.toml` still has the
  bytes it had when this computer first saw the project (a download that ships one), the map
  shows it as "it came with the project, so it is proposed", its `source` stays `guessed`, and
  `accept` refuses until the person states it: `harness project map --adopt`, or any edit of
  their own (another hash). See "The project map file", `configuration.proposed`.

The configuration's digest (`{flags, from, name, system_headers}`) is part of the map's
`inputs_hash`: changing the file changes every accepted tool's "what changed" line on the
next map.

## `harness project map` (docs/PROJECT-MAP-DESIGN.md §3.3, §3.6, §3.8, §5 step b)

`harness project map --target DIR [--configuration NAME | --flags FLAGS] [--json] [--adopt]
[--allow-unsandboxed]` maps the whole project at `DIR` (every folder; `migration/` and
dot-folders pruned), under the configuration of `migration/map/config.toml` (or a guess),
runs the link checks, writes `migration/map/project-map.json` and shows it. `--flags FLAGS`
first writes `migration/map/config.toml`, under the project lock: the example a guessed map
prints (one `[[configuration]]`, its `name` and `from` from the build files found), with
`flags` set to the words of `FLAGS` split on blanks, as `project accept --run-with` splits
its flags (`--flags ""` is `flags = []`). The words pass the configuration's own checks
first (a path flag must name a folder or file the project holds: `-Inowhere` is refused
naming `nowhere`; an absolute path is outside the grammar already); a refused flag (exit 1)
names every refused word and writes nothing. An existing `config.toml` of the shape `--flags`
writes (one configuration, the example's own `name` and `from`, no `system_headers`: only its
flags its own) is replaced, and put back as it was when the map does not finish; any other is
refused, nothing written (it is changed there, or removed first; 2026-12-15). The file
written is the person's statement, never one that came with the project (the adoption file
records it so, and records the root as made on this computer when it was not yet). A map that
does not finish removes the file it wrote. One `--flags` line comes before the map's screen:
`project map: wrote migration/map/config.toml (configuration NAME, flags …|no flags); mapping
under it`. `--flags` and `--configuration` together are a usage error (exit 2): the file
written holds one configuration. It takes the
**project lock** `migration/map/.lock` (the ledger's lock type, so another holder is the
usual "ledger is locked by another harness command" sentence), and on a folder-form project
(a root `harness.toml`) that target's ledger lock too, in that order. The first map writes
`migration/.gitignore` (below), never over an existing one. Exit 0 when the map was written
in full (its closures may still be incomplete: that is a fact in it); 1 refused or cut short:
no `.c` or `.h` found (asked before the lock is taken: nothing printed but the refusal, nothing
written; any refusal of a first map removes the `migration/` it made), a cap reached (20 000
files, depth 32, 200 000 distinct symbol names or 64 MiB of them, 30 minutes, a 64 MiB map — the
map file is written with the file facts and no programs, and the refusal names the limit), no sandbox unless `--allow-unsandboxed`, a
`DIR` that is or holds the home folder or the cargo or rustup home, a ledger made elsewhere not
adopted, the lock held; 2 usage.

**The screen** shows: the toolchain with the harness's own flags labelled as the harness's; the
configuration's name, what it stands for (`from`), whose it is and its flags ("a guess (no
migration/map/config.toml)" for a guess; "it came with the project, so it is proposed" for a
shipped one); what a `compile_commands.json` gave (other ones found, not read; the flags not
used by the map on one capped line; the files it does not list) and the build files; then
`programs: N (F fuzzers, D drivers)` and per program (in path order) its index and id, path,
kind and the kind guessed from its folder, the closure's files by folder, a `.c` in it another
file includes as text (named only by its includers that are the program's own: its files and
the headers they include; a `.c` whose includers are all outside the program gets no line,
the map file's `included_as_text` keeps them all), a file left out because it only includes the program's files as text
("<file> only includes 8 of this program's files as text: those files are kept, it is left
out"), a file in a test, example or benchmark folder left out ("<file> defines fclose, fdopen,
fopen and 2 more, which the system provides: the system's are used; the file is in a test
folder and is left out"), the outside symbols (the compiler's and runtime's `__` names folded into
a count) and the guessed libraries, the link check (what was missing, defined twice, not
checked, or did not compile for the link), "incomplete" and why, each duplicate set — settled
by linking (the kept definer), held with its definers and their indexes (the choice is the
person's; no definer is suggested), or "neither choice links" — strong definitions that
override weak ones, needs met by another program, collisions, ambiguous includes the
configuration does not settle, flags that differ between its files, and that the project's
build may link more than the closure; a driver's fuzzers with each one's link result; once
per screen, what the link check proves and does not; then shared files, libraries (with a
warning for a `.c` included as text), duplicates between programs, programs that did not
compile, unreached `.c` files, files that did not compile with their closed reason in words
(an `#error` named as such; a header nowhere in the project adds "— it is not in the project:
its own build makes it (<build file>)" or "(from <template>)", else "its own build may make it,
or it belongs to a library that is not on this computer"), ambiguous includes, set-aside
counts and skipped folders (`migration` as "the harness's own files"); a held set the map did not link because it has
more definers or combinations than linking tries reads "held, the map did not link these
choices (too many to try), so the choice is yours: …" (its link check "not linked: the map did
not link these choices (too many to try) while d1 is open"), never "did not link"; an `-O`
level among the configuration's flags is said to be "recorded only, never applied". Then
**what changed** for each accepted tool (a `migration/tools/<id>/harness.toml` with `map`)
whose digests differ from this map's: its record in the map file's `accepted_tools` (below),
one line each — "accepted tool <id>: <says>" (the record's own words say what changed), or for `none`
"accepted tool <id>: a file elsewhere in the project changed; nothing to do for this tool"; a
tool whose `harness.toml` cannot be read: "…: its harness.toml could not be read, so nothing is
compared"; while any tool exists, "programs not accepted as tools: <id> (<path>), …; accept one
with `harness project accept <id>`" (the `main` programs that are not tools, on every map); a
root with no `harness.toml` whose `migration/` still holds a folder-form ledger
(`migration/plan.toml`): "note: migration/ still holds the ledger of a folder-form target whose
harness.toml is gone (its plan and units); no command reads it while the project is mapped: put
that harness.toml back to use it, or move it away". Last, one sentence saying what was written
and the next step. When a `main` file did not compile for a header that is nowhere in the
project, no flag helps, so the step that comes first is said before any other: "…; <files> did
not compile: <headers> are not in the project — the project's own build makes them (<build
file>; from <template>); first, make them by running the project's own build once and copying
them into a folder of the project (for example generated/), or write them by hand, then run
`harness project map` again" (the headers are every one the compiles reported and the
`build_made_headers`; without evidence "the project's own build may make them, or they belong
to a library that is not on this computer"), then the configuration's sentence as below. While
the configuration is a guess it names no accept — unless a program can be accepted as it
builds (`harness project accept` below, 2026-12-16), when the sentence names that accept
first: "…; the
configuration is a guess, so nothing can be accepted yet: next, state the build in
migration/map/config.toml, for example" and the lines `[[configuration]]`, `name = "<word>"`,
`from = "<word>"` (`make`, `cmake` or `meson` from the build files found, else `plain` and
`stated`) and `flags = []  # the -I and -D flags the build passes, each joined, like
"-Isrc/include"`, then "then run `harness project map` again (or have a model propose one:
`harness project ask --build`)"; a configuration that came with the project names `harness
project map --adopt`; a stated one still a guess (flags that differ, a file in no
`compile_commands.json` entry) says to state one build. Once stated: `harness project accept
<id>`, and — only when a set is held — that the held choices are the person's, named with
`--keep <set>=<index or path>` (no definer is ever suggested) with `harness project ask` to
advise. Lists on one line name at most 24 items, then "… and N more". Every printed project
string has its control characters, newlines and tabs shown as `?`.

**`config.toml`'s refusals** lead with its path relative to the project
("migration/map/config.toml: …"), name every refused flag of an entry in one message joined by
`; `, say a path flag written with a blank (`-I src/include`) is to be written joined ("`-I
src/include` has a blank after -I: write it joined, like -Isrc/include"), and name the warning,
debug and tuning flags (`-W…` but `-Wl,`/`-Wa,`/`-Wp,`, `-w`, `-pedantic`, `-g…`, `-f…` without
`=`, `-march=`/`-mtune=`/`-mcpu=`, `-pipe`, none naming a path) together as ones to drop
("`-funroll-loops`, `-W`, `-Wall` are warning or tuning flags the harness does not pass: drop
them, the map does not need them"); a TOML shape error adds "(its shape: one [[configuration]]
table per build, with name, from and flags, as docs/SCHEMAS.md shows)".

`--json` carries these events (and a `message` for each human line it still prints):

| `k` | fields |
|---|---|
| `project-file` | `path`, `kind` (`c` \| `h`), `compiled` (true when an object was made and read), `reason` (when a `.c` did not compile: the closed set `missing-header` \| `syntax` \| `other`), `header` (`missing-header` only, and only when the name is a clean relative path), `detail` (`other` only: `timeout` \| `output-overflow` \| `too-large-object` \| `unreadable-object`), `at` (`<path>:<line>` inside the project, when known), `too_large` (only when true: over 8 MiB, neither parsed nor compiled), `include_dirs`, `ambiguous: [{header, candidates: [path \| "system"], used?}]` (`used`: the candidate the compile read, from its `-MD` list), `defined`, `needed` (counts), `outside_includes`, `withheld` (only when non-zero: names counted, not kept, because the compile read outside the project and the toolchain's folders), `odd_names` (only when non-zero: names not shaped like a C identifier) |
| `project-build` | `configuration`, `from`, `source`, `proposed` (only when true), `flags`, `system_headers`, `digest`, `compile_commands` (its path or null), `also_found` and `not_in_compile_commands` (only when not empty), `ignored_entries`, `unfound_entries`, `build_files`, `flags_differ` (paths listed twice with other flags), `ignored_flags: [[flag, why, count]]`, `ignored_flag_count`, `set_aside: [[folder, lang, count]]`, `limits_hit` |
| `project-program` | `id`, `path`, `kind`, `kind_guess`, `files` (its closure; empty for a driver), `outside`, `incomplete`, `held` (the indexes of its held duplicate sets) |
| `project-link` | `id` and either `ok: true` or `missing: [sym]` with `doubled: [sym]`, and `not_checked: [sym]` and `not_compiled: [path]` when not empty — from the symbol facts and the linker's exit status, never its text |
| `project-tool-changed` | `id`, `changed`, `says` — one per record of `accepted_tools`, the same words as its line |

Paths, header and symbol names are carried raw, escaped as every event is. Under a cap only
`project-file` and `project-build` are sent before the refusal.

## The project map file: `migration/map/project-map.json` (`ruharness-project-map` v1)

Written **only by `project map`**, only in full (atomically), under the project lock; read by
the "project changed" notice and, later, `ask` and `accept`. Facts and summaries only — **no
source text**. Every string from the project (a path, a header name, a symbol name) is stored
raw. Pretty JSON (two-space indent) with a final newline; fields in the order below; **flags
and include folders keep their order, every other list is sorted by its first field's bytes**,
so the same project, configuration and toolchain give byte-identical files. Optional fields
(`?`) are left out when false, empty, zero or absent.

```
{ schema: "ruharness-project-map", schema_version: 1, root_hash, inputs_hash,
  toolchain: {cc, target, cflags: [flag], system_include_dirs: [path]},
  configuration: {name, from: make | meson | cmake | compile_commands | stated,
                  source: compile_commands | stated | guessed, flags: [flag],
                  system_headers?: [name], digest, proposed?},
  files: [{path, aliases: [path], kind: c | h, bytes, blake3, parsed, too_large?, not_utf8?,
           compiled?: "ok" | {reason: missing-header | syntax | other, header?, detail?, at?,
                              made_by_build?: {template: path} | {named_in: path}},
           outside_includes?, functions, includes: [path], include_dirs: [path],
           ambiguous_includes: [{header, candidates: [path | "system"], used?}],
           included_by: [path], included_other: [path],
           defined_symbols: [{name, kind, weak?}], needed_symbols: [{name, weak?}],
           odd_names, withheld_names?}],
  programs: [{id, index?: "p1", path, kind: main | fuzz | driver,
              kind_guess: tool | test | example | benchmark, serves?: [path]}],
  programs_not_compiled: [path],
  build_made_headers?: [{header, template: path}],
  closures: [{program, files: [path], flags?: [flag], flags_differ?: [{path, flags}],
              incomplete, incomplete_why: [{why: pending | may-be-defined-in | unread |
              unreadable-folder, path?, symbols?}], outside: [sym],
              needs_from: [{sym, program}],
              duplicates: [{set: "d1", symbols, definers: [{index: "d1.1", path}],
                            links: [index], choice?: {keep: index, by: "links"},
                            under?: [index]}],
              collisions: [{sym, definers: [path]}],
              strong_over_weak?: [{sym, weak: [path], strong: [path]}],
              included_as_text?: [{file, by: [path]}],
              stand_ins_left_out?: [{file, names: [sym]}],
              text_includers_left_out?: [{file, includes: [path]}],
              ambiguous_unsettled: [{header, candidates, used?}],
              linked?: "ok" | {missing: [sym], doubled: [sym], not_checked?: [sym],
                               not_compiled?: [path]},
              questions: [index]}],
  between_program_duplicates: [{sym, definers: [path]}],
  shared: [{file, programs: [id]}],
  libraries: [{id, files: [path], needs_from_outside: [path]}],
  system_provides?: [sym],
  set_aside: [{folder, lang, count}], skipped_folders: [{path, count, at_least?}],
  walk_issues: [{path, why}],
  build_evidence: {compile_commands: present | absent | unreadable, compile_commands_path?,
                   ignored_entries, unfound_entries: [path], build_files: [path],
                   flags_differ?: [{path, flags: [[flag]]}],
                   not_in_compile_commands?: [path], also_found?: [path]},
  limits_hit: [{limit: files | depth | symbols | budget | size, at}],
  accepted_tools?: [{id, changed: none | files | configuration | closure | link, says}] }
```

- **`root_hash`** is the file-set hash (Global rules, "Hashes") of every walked `.c`/`.h`,
  every `included_other` file, and `compile_commands.json` when one was read. A README or a
  build file outside these does not move it; a header does. A file over 8 MiB is hashed over
  its size and head: its `blake3` is blake3 of the size in decimal, a newline, then its first
  8 MiB (`files[].blake3` too).
- **`configuration.digest`** is blake3 of the canonical JSON (keys sorted, no blanks) of
  `{flags, from, name, system_headers}`, flag order counting; `system_headers` is left out when
  empty (so a configuration without it keeps its digest).
- **`configuration.proposed`**: the `config.toml` came with the project — it still has the hash
  it had when this computer first recorded the root (the adoption file's `shipped_config` on that
  root's entry, written by the first command that makes the ledger) — so it is shown as proposed
  and `source` is `guessed`. `--adopt` drops the recorded hash (it states the file); the person's
  own edit gives another hash. A root not recorded yet counts its `config.toml` as shipped.
- **`linked`**, when it failed: `missing` holds only names the probes proved the system does not
  provide; a name the probe budget (64 links) or the time budget left undecided is in
  `not_checked`, never `missing`; `not_compiled` lists the files that did not compile for the
  link (each is compiled exactly as the map compiled it: its own `flags`, `-idirafter` for a
  folder holding a `system_headers` name; an object over 64 MiB counts as not compiled). On
  Apple every link passes `-Wl,-ignore_auto_link`, so an object cannot pick its own library.
- **`duplicates[].under`**: every choice the set is reached under, when not every choice
  reaches it (empty, so left out, when it is reached whatever is kept); once settled, the kept
  one. **`strong_over_weak`**: a symbol the closure defines weakly (or as common) and strongly —
  a need met only weakly pulls in its single strong definer. **`included_as_text`**: the
  closure's `.c` files another file includes; such files are left out of
  `between_program_duplicates`, which is drawn from the programs' closures only.
  **`text_includers_left_out`** (2026-12-19, no version bump): a file that defines some of the
  closure's needs only because its includes reach the closure's own `.c` files as text
  (directly, or through headers and further `.c` files) is no rival of them: before the link
  trial it is dropped from every duplicate set it shares with a file it so reaches (a set left
  with one definer is no set), and listed here with those files, which the closure keeps
  (zstd's `build/single_file_libs/zstddeclib-in.c`). Its own text must define no function of
  that name (the parser's names from every `#if` branch, read for a `.c` whose includes reach
  another `.c`), and the file it reaches must not reach it back. When the closure holds such a
  file for another reason (it alone defines something the program needs) the closure is made
  again counting it as every definer is, so that file is the program's as before the rule. The
  libraries and the files reached through a program that did not compile count every definer.
  **`system_provides`** and **`stand_ins_left_out`** (2026-12-19, no version bump): before the
  closures, the names that compiled non-program `.c` files in a test, example or benchmark
  folder (the first folder, as `kind_guess` reads it) define and some compiled file needs are
  probed against the system's libraries (the same probe links as `linked`'s `missing`, at most
  64; a name left undecided counts as not provided); those the system provides are
  `system_provides`. Such a file is not taken into a closure for those names: the system's are
  used, and the closure lists the file with the names it needed from it in
  `stand_ins_left_out` (zstd's `tests/cli-tests/common/parent-race.c`, a stand-in for `fopen`
  and `stat` meant to be preloaded). A closure that needs from it a name the system does not
  provide takes it as before, made again counting it as every definer is. A file outside those
  folders is unchanged: the single definer of `fopen` is taken. `project accept` and the "what
  changed" check read the same names. A fuzzer's
  closure holds its driver's needs too (not the driver file), and it is linked with the driver.
- **Definers and sets** are sorted by their numbers (`d1.2` before `d1.10`, `d2` before `d10`).
- **`not_in_compile_commands`**: walked `.c` files no entry lists; under `from =
  "compile_commands"` a closure holding one keeps `source` `guessed`. An entry's `-o`, `-MF`,
  `-MT`, `-MQ`, `-MD` and `-MMD` are dropped silently, as `-c` is. `also_found`: other
  `compile_commands.json` files one level down, not read.
- **`toolchain`**: `cc` the first line of `cc --version`, `target` `cc -dumpmachine`, `cflags`
  the judge's base flags every map compile takes first, `system_include_dirs` the compiler's
  own `#include <...>` folders in order.
- **`inputs_hash`** is blake3 of the canonical JSON (keys sorted, no blanks) of
  `{"configuration": <configuration.digest>, "toolchain": {"cc", "cflags",
  "system_include_dirs", "target"}}`: a map made under another configuration or compiler is
  visibly another map.
- **`compiled.header`** is kept only when it is a clean relative path (no leading `/`, no `..`
  or empty part, no control character): an absolute name can be a machine path. A failed
  compile's `-MD` list is read too, and when it read outside the root and the toolchain's
  folders (`outside_includes`), neither `header` nor `at` is kept. `detail` may also be
  `not-started` (the compile could not start).
- **`compiled.made_by_build`** and **`build_made_headers`** (2026-12-08, optional, no version
  bump): a `missing-header` whose name (its last part) no walked file has is nowhere in the
  project (the walk's pruning: dot-folders and `migration/`). Its record then holds the evidence
  that the project's own build makes it, read and never run, first match by sorted path:
  `{template: <path>}`, a file named `<header>.in`, `<header>.cmake` or `<header>.in.cmake`;
  else `{named_in: <path>}`, a build file (a build file by name, a `*.cmake`, any `Makefile…`,
  `configure.in`; at most 4 MiB read) whose text holds the header's name or, for a
  `<something>_export.h`, CMake's `generate_export_header`. No evidence: left out. While at
  least one compile stopped at a header the project does not hold, `build_made_headers` lists
  every `X.h` a template (same three suffixes) makes that no walked file is and no compile
  reported, sorted by header, the first template by path for each: the compiler stops at the
  first missing header, so these are the ones the person supplies in the same round.
- **A closure's flags**: `flags` when every `.c` of it compiles with the same list (the
  configuration's, or under `from = "compile_commands"` and a guess each file's entry's then the
  configuration's); otherwise `flags_differ` lists each `.c` with its own and
  `configuration.source` is written `guessed`.
- **`ambiguous_unsettled`**: the closure's files' ambiguous includes that the configuration
  neither names in `system_headers` nor reaches through one of its `-I`, `-iquote` or
  `-isystem` folders, less those a compile took from the system or never reached
  (2026-12-19): a `.c`'s record whose candidates hold `system` and whose `used` is `system`
  asks nothing (the map added no folder to reach that name); so does one whose compile
  succeeded and whose dependency list holds no file of that name at all (the include sits in
  an `#if` branch the build does not take, as zstd's `debug.c` has `<limits.h>`; a compile
  that failed or stopped early settles nothing); and a `.h`'s record (no compile of its own)
  is settled the same way when every `.c` of the asked files whose records name the header
  settles it, and at least one does. The file's own `ambiguous_includes` keep the record.
- **`included_by`**: the files whose own includes reach this one directly.
- **Past a cap** (`limits_hit` not empty) the file holds the file facts and no programs,
  closures, shared files or libraries, and `project map` exits 1 naming the limit. A map whose
  closures are merely incomplete is a full map. The caps (design §3.10): `files`, `depth`,
  `symbols` (200 000 distinct names, or 64 MiB of kept name bytes; a name over 4 KiB is an odd
  name), `budget` (30 minutes, one deadline through hashing, parsing, the evidence reader, the
  compiles and every link and probe; files past it are left out), `size` (a map file over
  64 MiB: the file facts alone are written; when even they are over it, nothing is written and
  the command refuses). `compile_commands.json` is read at most 50 000 entries, 64 flags and
  16 KiB of flags an entry; the rest is counted as ignored. `parser` names are kept only for a
  `.c` that did not compile.
- The ids, indexes and kinds follow docs/PROJECT-MAP-DESIGN.md §3.3 and §3.1; the link check
  and the duplicate sets §3.5.
- **`accepted_tools`**: one record per accepted tool (a `harness.toml` with `map`) whose
  digests differ from this map's, in id order — **what changed since it was accepted**, which
  `state status`, the cockpit and harness-mcp's note read instead of comparing digests, so they
  all say the same sentence. `says` begins with which digest moved ("the project's files
  changed", "the configuration or the compiler changed", or both) and what that did to the tool,
  joined by `; `: "closure changed: it now needs <files>", "… it no longer needs <files>", "…
  the include folders of <files> are different" (the closure recomputed with the tool's own
  picks), "a duplicate set is open that its picks do not settle (…)", "its program is no longer
  in the map …", "its files are now in library <id> (<files>)" (a library whose id moved: the
  accept command then names the new id), "it is no longer a library in the map", "configuration
  changed: it was <name, from, flags>, the map's is <…>", "it no longer links (missing …;
  defined twice …)", ending "accept it again with `harness project accept <id>`". `changed` is
  the first of `closure`, `link`, `configuration` found. When only the configuration's digest or
  the compiler moved and nothing of the tool did: `configuration`, "…, but this tool's files,
  flags and link are the same: accept it again with `harness project accept <id>` only to
  record that". When only the project's files moved and nothing of the tool did, its own files
  (and the headers they include) are compared with the map it was accepted under — read from the
  map file this one replaces, directly when that is the map it was accepted under, else through
  that map's own record: unchanged is `none`, `says` "a file elsewhere in the project changed;
  nothing to do for this tool"; changed is `files`, "its own files changed since it was
  accepted (<files>); its closure, configuration and link are the same: scan it to read them
  (`harness scan --tool <id>`); accepting it again only clears this note" (or, with no earlier
  map to compare, "the project's files changed since it was accepted (the map it was accepted
  under is gone, so its own files are not compared); …").

### `migration/.gitignore`

Written by the first command that makes the project's ledger (or the first `project map`) when
there is none, never overwritten (the person may edit it): a two-line comment ("# Written by the
harness the first time it made this folder; never overwritten."), then one name per line — `build/`, `.lock`, `traces/`,
`.promote-*/`, `.*.prev/`, `.replay-*/`, `target/`, `.ruharness-adopted`, `map/.lock`,
`map/project-map.reply.json`.

### The "project changed" notice

For a mapped tool whose `harness.toml` carries `map = {root_hash, inputs_hash}`, `state status`
(a line `status: …` and a `project-notice {says}` event), the cockpit's read model
(`Snapshot::project_notice`) and harness-mcp's status note read the map file
(`harness_core::ledger::project_changed_notice`); nothing is hashed. Digests that match (a `blake3:`
prefix on either side ignored): nothing — the tool was accepted under this map. Digests that
differ: the `says` of the tool's `accepted_tools` record, through `safe_line`, or nothing when
its `changed` is `none`; a map with no record for the tool (written before the records): "the
project changed since this tool was accepted: run `harness project map`, then `accept` again".
No map file: "no map written yet: run `harness project map` to see whether the project changed
since this tool was accepted". A notice, never staleness: no command refuses because of it. A folder-form target
and a hand-written tool with no `map` get none. The notice **compares, it does not
authenticate**: two files inside the project agreeing proves neither that anyone accepted the
tool nor against which tree (a download can ship both, and `root_hash` can be computed from its
own files), so its silence means only "the digests match".

### Writer table additions

| File | Writer | Lock |
|---|---|---|
| `migration/map/project-map.json` | `project map` (in full, atomically) | the project lock `migration/map/.lock`, then a folder-form target's `migration/.lock` |
| `migration/.gitignore` | the first command that makes the ledger, or the first `project map` (never overwritten) | the same |
| `migration/map/.lock` | `project map`, `project accept`, `sync-runtime` | — (it is the lock) |
| `migration/tools/<id>/harness.toml` | `project accept <id>` (in full, atomically; never through a link) | the project lock, then — when `<id>` was accepted before — that tool's `migration/tools/<id>/.lock`, in that order |

## `harness project accept` (docs/PROJECT-MAP-DESIGN.md §3.6, §3.8, §5 step e)

`harness project accept <id> --target DIR [--keep d1=d1.2 | --keep d1=<path>]…
[--run-name NAME] [--run-with FLAGS] [--allow-unsandboxed] [--adopt]` makes the map's program or library `<id>`
a tool: it writes `migration/tools/<id>/harness.toml` in the file-list form and nothing else.
Before any lock it checks that `migration/`, `migration/tools/` and `migration/tools/<id>/` are
real folders where they exist ("<path> is not a folder (a link or a file), so no tool is
written there and no lock is taken in it: move it away"); then it takes the project lock, then
an existing tool's ledger lock. It reads the map file only to turn the person's indexes into
paths (its ids, set indexes and definer indexes shape-checked first: "… holds an id or an index
that is not one the map writes: run `harness project map` again"), **maps the project again**
under the map's configuration and compares `root_hash` and `inputs_hash` with the file's, then
**recomputes the programs, closures, duplicate sets and libraries with their link checks**, as
`project map` does, and refuses when the map file says otherwise — its programs (id, file,
kind), its libraries (id, files), or the program's closure files and duplicate sets (set,
definers) ("migration/map/project-map.json does not say what mapping the project again finds
(its programs, libraries or the files and choices of <id> differ): run `harness project map`
again, read the screen, then accept"). **No choice, file list or program path is taken from
the map file**: a set is settled by linking only when linking again shows exactly one choice
links. It applies the picks, recomputes the program's closure under them (a file only one
definer needs stays only with it), and **links it again** — never reading a reply, never
trusting the map's own `linked` — before anything is written. Exit 0 written; 1 refused (one sentence, nothing written); 2 usage
(an id outside `^[tl]-[a-z0-9_-]{1,64}$`).

**Picks.** `--keep <set>=<value>`, repeatable: `<value>` is one of the set's definer indexes
(`d1.2`) or a definer's path, so a pick still names the right file when a new file shifts the
indexes. A set the map settled by linking is recorded with `by = "links"`; a person's keep
(on a held set, or over the linking's choice — the re-link then decides) with
`by = "person"`. Only the sets the final closure reaches are recorded; a person's pick for a
set the other picks do not reach is said so: "project accept <id>: d2 is not reached with these
picks; not recorded". Before writing, each pick is printed in words — "project accept <id>:
keeping `<path>` over `<path>` for `<symbols>`" (with " (settled by linking)" for the
linking's) — and each definer not kept as "  <path>: alternative not kept".

**Refusals** (one sentence each, in this order): a root `harness.toml` ("this project is
already a folder-form target …: move that harness.toml away, or map a copy of the project");
no map file ("there is no project map yet: run `harness project map` first …"); a map cut short
at a limit; an id or index outside its shape; an id the map does not hold (its ids named); a
fuzzer or a fuzz driver; `--run-name` for a library ("--run-name names the program a tool runs,
and <id> is a library, which runs nothing: leave --run-name out (a library's name is its id)");
`--run-with` for a library ("--run-with says how a program is run on a file, and <id> is a
library, which runs nothing: leave --run-with out"); `--run-with` flags outside the
whole-program check's own rule, in its words ("--run-with has 5 entries; at most 4 flags are
accepted, so nothing is accepted: give only the flags the program is run with on a file, at
most four, for example --run-with=-9, or --run-with=\"\" when it takes only the file", and
"--run-with entry \"src/a.c\" is not allowed: only flags (^-{1,2}[A-Za-z0-9][A-Za-z0-9-]*$)
are accepted; the harness appends the sample path itself, so nothing is accepted: …");
a `--keep` that names no set of the program ("--keep d2=d2.2 names no duplicate set of <id>:
the map holds no choice for it now, so there is nothing to keep; accept it again without
--keep" when the program has none, as after a map that no longer holds the set; otherwise the
program's sets are named), or no definer of the set, or two definers for one set; the map's digests no longer matching the tree ("the project changed since the map was made (its
files, its configuration or the compiler): run `harness project map` again, read the screen,
then accept"); a configuration that came with the project ("the configuration came with the
project: state it with `harness project map --adopt`, or write your own
migration/map/config.toml"); a guessed configuration; the map file not saying what mapping
again finds (above); a duplicate set the picks leave open
("duplicate set d1 of <id> (<symbols>) is not settled: pick its definer yourself with --keep
d1=<index or path> (its definers: d1.1 <path>, d1.2 <path>)"); an incomplete closure (a file
that did not compile and may define a needed symbol, an unread file, an unreadable folder);
for a library, a file that did not compile, or an incomplete library ("the library <id> is
incomplete (<file> did not compile and may define <symbols>): make those files compile or
readable, map again, then accept" — a symbol its files need that no compiled file defines may
be defined in a file that did not compile, as for a program); an ambiguous include the configuration does not
settle (one a compile took from the system, or never reached, is settled: `ambiguous_unsettled` above); under `from = "compile_commands"`, a file no entry lists; files whose flags differ;
the link failing ("<id> does not link with these files (missing …; defined twice …): pick
another definer with --keep, or fix the program, map again, then accept"); a run name outside
1–64 letters, digits, `.`, `_`, `-` (not starting with `.` or `-`); a `harness.toml` already
there that is not a regular TOML file of at most 1 MiB (accepting again keeps what it holds,
so it must be read); a rendered file that would not load.

**What it writes** (docs/SCHEMAS.md "harness.toml, file-list form"): a three-line comment naming the
command and the map file and what accepting again rewrites; `schema_version = 2`; `[target]` `name` — `--run-name`, else the
program file's name without `.c`; a library's id — `files` (the closure's `.c` files in path
order, each with its include folders as the map recorded them), `configuration = {name, from,
flags}` (the map's configuration's name and `from`, the flags every file of the closure
compiled with, then `-idirafter<dir>` for each include folder the map passed with
`-idirafter` because it holds one of the configuration's `system_headers` — that folder leaves
the file's own list), `map = {root_hash, inputs_hash}` (the map's), `picks` (when any); then
`[oracle] allowlist = ["cc", "cargo", "rustc", "nm"]` with `extra_link_args` the guessed
outside libraries (`-lm`, `-lz`, `-lpthread`, as the link used them; none for a library); for a
program, `[oracle.whole_program] args = [<flags>]` when accept settled it (below), under a
two-line comment ("# How the program is run on a sample file … settled by `harness project
accept <id>`; change it with --run-with."), else, while the check is off, a commented example
— "# The whole-program check is off: … To turn it on, say how the program is run: `harness
project accept <id> --run-with=<flags>` …", `# [oracle.whole_program]`, `# args = ["-c"]`;
and `[llm] provider = "external"`, `max_tokens = 16384` — the case file `bench init` writes —
with, when no `model` is set, a commented `# model = "my-claude-code"` saying to name who
answers the hand-offs. A library is compiled by the map and never linked; its target has no
program and its id as `name`.

**How the program is run: the trial** (2026-12-14). For a program, accept settles
`[oracle.whole_program]` — the flags the whole-program check runs the program with, the
sample's path added after them — by trying it, after the picks' lines and before the file is
written:
- **Without `--run-with`, on a file with no `[oracle.whole_program]`** (a first accept, or a
  tool that never had one), accept tries **no flags**. The trial builds the all-C program as
  the whole-program check builds it and runs it on the check's own three samples, each run
  confined exactly as the check's C side is (the tool sandbox for the build, the run sandbox for
  each run, the `[oracle] timeout_secs` limit, 120 s by default; after a run past the limit the
  others are not made). It keeps, of each run, how it ended, how many bytes it printed on
  stdout and the first line it printed on stderr (machine paths scrubbed, the sample's path as
  its file name, made safe for a terminal, cut at 120 characters), and, of the three together,
  whether they printed the same. The trial **says
  something** when **every** run ended well (exit 0) and at least one printed a byte on stdout
  — every run, because the check fails whenever the C side ends badly. It **shows how the
  program is run** when it says something and the runs did **not all print the same**: the
  same means byte for byte, one byte or more on stdout, and on stderr too (since 2026-12-27;
  the three files are different, so such a program was not seen to read its input, and may have
  printed its help). Then
  `args = []` is written: "project accept <id>: run on the three sample files with no flags,
  the program printed 30,014 bytes, 16,384 bytes and nothing, and ended well each time: the
  whole-program check is on, the program run with no flags. If it should be run with flags,
  accept it again with --run-with." When they all printed the same, the check stays off and the
  line is: "…, the program ended well each time and printed the same 32 bytes for each of the
  three different files, so this does not show that it reads its input (it may have printed its
  help), and the whole-program check stays off: say how the program is run, for example harness
  project accept <id> --target <DIR> [--keep …] --run-with=<flags>, or --run-with="" when it
  takes only the file". A program that prints its file's name is not caught: its runs differ.
  Otherwise too the check stays off (the commented example) and the line says why
  and the way out, with the person's own `--keep` and `--run-name` repeated: "…, the program
  ended with an error each time (it said: \"Usage: …\"), so the whole-program check is still
  off: say how the program is run, for example harness project accept <id> --target <DIR>
  [--keep …] --run-with=<flags>. If it tried to write a file: in this check it may write none
  beside its input, so give the flag that makes it print (often -c)." (the last sentence,
  since 2027-01-01, only when every run ended with an error and in the sandbox) ("ended well each time but printed nothing on any sample (the
  check compares what the program prints)" when it printed nothing; "did not finish within
  <n> seconds on the text sample and was stopped" for a run past the limit; "could not be
  tried with no flags (<why>)" when it did not build or the trial could not be set up). The
  accept itself succeeds either way.
- **With `--run-with FLAGS`** — one value, split on spaces (`--run-with=-9`,
  `--run-with="-c -9"`, `--run-with=""` for none), held to the check's own rule (flags only, at
  most 4) — accept tries those flags and writes the section with them whatever the trial
  shows: "…with -9, the program printed …, and ended well each time: the whole-program check
  is on with these flags." When every run printed the same, the line adds once "Note: the
  program printed the same for each of the three different files, so these runs do not show that
  it reads its input."; nothing is stopped. When the trial does not say something, it adds "Note: with
  these flags the program printed nothing on any sample: the whole-program check will compare
  nothing until that changes." (or "the C program does not end well on every sample, and the
  whole-program check fails whenever it does not: every verify will be red until that
  changes"; "the C program does not end in time on every sample, and a Rust can be compared with
  it only when it does: no verify can judge one until that changes" when a run was stopped at the
  limit; "it is written untried, and verify will meet the same problem" when it could not
  be tried), and after an error each time the same last sentence. It replaces any section the file had.
- **A file that already has the section, and no `--run-with`**: carried over unchanged, no
  trial, nothing said but the closing line's "kept from the harness.toml there:
  oracle.whole_program".
- **No sandbox**: accept is refused unless `--allow-unsandboxed` is given (as before), and
  with it the trial runs unconfined, as every command that runs the project's code does.
  (Should a caller settle with running not allowed, the check stays off and the line says the
  trial needs `--allow-unsandboxed`, or `--run-with`'s flags are written untried.)
- **A changed setting.** A verdict records no whole-program flags, so turning the check on or
  changing its flags makes no piece's verdict out of date (`state status` still reads
  `fresh`). The closing line says it instead, when the check is new or its flags changed and
  the tool has pieces verified or merged: "…; the whole-program check now runs the program with
  -9, and the piece already in Rust, u-add, was checked with no flags: re-check it: `harness
  verify u-add --target <DIR> --tool <id>`" ("the 2 pieces already in Rust (u-a, u-b) were
  checked while it was off: re-check each: `harness verify <piece> …`"). The program's
  start's judge, `inputs check` and `export` always run the whole program with the current
  flags.

The trial writes only its scratch folder `migration/tools/<id>/build/.accept-trial/`, removed
when it ends (with `build/` when nothing else is there).

**Accepting again** rewrites only the tool's `harness.toml`; its ledger (plan, units, verdicts)
is kept. `accept` **owns** `schema_version`, the whole `[target]` (files and their folders,
configuration, map stamp, picks, run name), `[oracle] extra_link_args` and the allowlist's fixed
entries; the file there is read as a TOML table and **every other key or section is carried
over unchanged** — `[oracle.whole_program]` (unless `--run-with` replaces it), other `[oracle]` keys, the person's own allowlist
entries (after the fixed ones), the whole `[llm]` with its stage overrides, `[driver]`, any
other section. The person's comments are not carried over (the file's own are written again).
The acceptance is the written file, reviewed with `git diff`; there is no separate record. The
closing line: "project accept: wrote migration/tools/<id>/harness.toml (<n> file(s), linked
with <libs>, run as <name>; configuration <name>, flags …[; its ledger (plan, units, verdicts)
is kept][; kept from the harness.toml there: oracle.whole_program, llm.model, … (its own
comments are not carried over)]); read it with `cat <path>`, then scan it: `harness scan
--target <DIR> --tool <id>`" — what was kept is named only when something was (an `[llm]` key
equal to what a first accept writes is not named).

**Ids across maps.** `project map` reads every `migration/tools/<id>/harness.toml` (at most
1 MiB, never through a link, its paths not checked): a `t-` tool's listed file that is a `main`
program keeps `<id>`, and an `l-` tool keeps its id for the library holding any of its listed
files — the one holding the most when several do — so a new file that sorts first does not
move it (docs/PROJECT-MAP-DESIGN.md §3.3).

`--json` adds `project-accept {id, path, library, replaced, files, configuration, flags,
extra_link_args, run_name, picks: [{set, definers, keep, by}], not_kept, kept?, dropped?}`
after the picks' `message` lines; then, for a program whose whole-program check accept
settled (above; added 2026-12-14), `whole-program-trial {id, flags, by: "accept" | "person",
tried, not_tried?, runs: [{sample, ended: "well" | "error" | "crash" | "timeout" | "not-run",
exit?, timeout_secs?, stdout_bytes, stderr_first_line?}], same_output?, on, changed, recheck?}` —
`runs` in the samples' order (`sample_text.txt`, `sample_rand.bin`, `sample_empty`; empty when
not tried), `exit` 0 for `well`, `same_output` (since 2026-12-27) written only when it is
`true`: every run ended well and printed the same on both outputs, `on` whether `[oracle.whole_program]` is written, `changed`
whether it is new or its flags changed, `recheck` the pieces verified or merged then — before
the trial's own `message` line.

**Accepted as it builds** (2026-12-16). Under the guess, one program is let through: when
nothing states the build (no `migration/map/config.toml`, no root `harness.toml`, and the map's
configuration is the bare guess — name `guessed`, source `guessed`, `from = "stated"`, no
flags, not proposed, so no `compile_commands.json` was found), no limit was hit, and `<id>` is
a `main` program whose closure holds no choice and whose map link check passed, accept first
writes `config.toml` as `project map --flags ""` would (`config::statement(from, [])`, its
`from` from the build files found, the name `plain` when it is `stated`; created new, never over
a file), then maps under it and checks the program as above. It requires the map made again to
compile every file with no flags and to find what the file says (programs, libraries, the
closure); the stored hashes compared are those the bare guess's map would have. It writes that
map as `project-map.json` (its `accepted_tools` against the previous map, as `project map`
does), then the tool's file, whose `map` stamp is the new map's. A refusal removes the
`config.toml` it wrote unless the new map was already written. A library, a program holding a
choice, one that did not link, or any configuration other than the bare guess keeps the
guess's refusal. After the usual lines it prints "project accept <id>: nothing said how the
project is built, and <id> links with no settings of the project's own, so
migration/map/config.toml now says the build adds none (configuration <name>, no flags); if the
project's build passes its own -D or -I flags, state them with `harness project map --target
<dir> --flags \"<flags>\"` and accept again", then the closing line. `--json` adds (after
`project-accept` and the trial's events) `project-build-stated {path:
"migration/map/config.toml", configuration, from, flags: [], by: "accept"}`. Exit statuses are
unchanged. `project map`'s closing line names this accept when such a program is there ("…;
nothing says how the project is built yet, and t-lzg links with no settings of the project's
own: accept it as it builds with `harness project accept t-lzg` (that states the build as
adding no flags), or, if the project's build passes its own -D or -I flags, state them first in
migration/map/config.toml, for example" and the same example lines; with several, "N programs
(such as <first>) link" and `<id>`).

**The cockpit** (`harness-tui`), opened on a project with no root `harness.toml` and no
`--tool` — no mapped tool yet, a map to act on, or several tools — opens on its **Project
view** (pass 3 of docs/reviews/2026-10-18-cockpit-usability-critique.md): the cockpit's own
screen, panes, key bar and dialogs. Since 2026-10-19 (docs/COCKPIT-WRAPPER-DESIGN.md §9.3,
"one list, one card, one line") its left pane (since 2026-10-20 as wide as its longest row
needs, within 30 columns and a third of the screen while the View keeps 80; `files_width` in
`cockpit.toml` fixes it, within 24 and half the screen) is the only list:
before a map one row, "Map the project"; after a map the heading "Programs (n)", with the counts
of the states present ("· 1 accepted · 2 need a decision", "did not compile" and "did not link"
too) only when the whole heading fits the pane on one line, then one row per program from the
pane's edge — its mark, its id (whole as long as it can be: its state goes to a short form,
"decide", "not scanned", "fuzzer", then goes, its mark staying, before the id is cut in the
middle with "…"; 2026-12-15), its state at the right:
"✓ accepted", "⚠ needs a decision", "✓ links", "✗ did not compile", "✗ did not link", "·
incomplete", "· fuzzer, not a tool" — an accepted program's row being its tool's row (a tool
the map does not name keeps a row of its own); a file holding a `main` that did not compile is
one row, "✗ <file>", "did not compile"; "Libraries (n)" only when there are any. Its right pane
is titled with the folder's name (never the full path) and "n programs found"; line 1 (since
2026-10-20, docs/COCKPIT-WRAPPER-DESIGN.md §9.4) is the journey line — "Map ✓ · Configure ○ ·
Accept · then: scan, plan, and each piece" (a done step `✓` in the good colour, the current `○` in
the accent, later ones in the label colour; under 100 columns "Step 2 of 8: Configure", plain, the
step's name bold, since docs/COCKPIT-WRAPPER-DESIGN.md §9.7); line 2
is the Next step, one line "Next: <verb phrase> — <key>" ("Next:" in the accent, the phrase bold):
"Map the project — Enter"; "Say how the project is built — Enter, it is the first item" (a
guess with no `migration/map/config.toml` yet; "— Enter, or Ask for a proposal in the chat" while
the chat can be used); "Edit the build configuration — the project's own is only a proposal" (a
configuration that came with the project); "Map the project again — Enter" (a configuration written since the map); "Open tool
<id> — Enter on its row" (right after an Accept; "Say how <id> is run — Enter on its row" first
when that accept left the program's whole-program check off, its row's menu then leading with
it, "↳ recommended: its whole-program check is off"); "Accept <id> — Enter on its row, it asks for
the file" (a decision); "Accept <id> — Enter on its row" (ready); with every program a tool, the
tool with the most to do, "Open tool <id> — Enter on its row (not scanned yet)" (then "(N pieces
to move)", then "(its features are not written)"), and only when every tool is that far "Every
program is as far as this version goes — write features and workloads for what matters"
(2026-10-20; an accepted tool's row says its progress where the state word is: "not scanned
yet", "2/4 in Rust", "done"). On a tool's screen with every piece that can move done, the Next is
one line: "Write your features — Enter on the Features row", then "Name a workload for Speed —
Enter on the Speed row", then "Done as far as this version goes — 1 piece stays C" (the piece
holding `main`; why is the Units row's hint and card). Then a card for the selection: its id (bold) and state; its file and what
the map knows it is and why ("src/tools/lzg.c · looks like a tool (it is not in a test, example or
benchmark folder)", "looks like a library (nothing in it has a main)"; only the path once
accepted); a model's label from the
reply's `p<n>` item ("The model calls it “LZG compressor” (a tool)"); an accepted tool's
"Its build configuration: migration/tools/<id>/harness.toml"; a failed program's first error
from the map ("✗ src/a.c:3: a syntax error"); each decision — "Decision: two files define the
same functions. Keep which?", "Asked only if you keep <file>." when reached only under another,
its files numbered "1  <path>", the advised one marked "← the model advises this one", "Why
(<model>): <why>" (the reason in words when the reply holds no why), "This is advice; you pick
the file when you accept." — or, with no advice, how it comes: "Advice comes once the build
configuration is written and the project mapped again" (a guess), "No advice yet — Enter, then
Ask for advice (the chat answers)" (the chat on), "No advice yet — ask a model with harness
project ask on the command line (the models topic)" (the chat off); and "Enter: <what Enter
does>" unless the Next step says the same. The card is at most 100 columns wide; the pane holds
no "Last:" line (the status line does). Before a map the card is the two sentences on
mapping. A menu's "↳ recommended:" line gives the reason ("it needs a decision", "it links",
"the configuration is a guess"), not the item again. The set and definer ids (d1, d1.2) never show on screen; they stay in the reply file
and the accept command's `--keep` flags. The help (`?`) opens on the Project view's own page:
its keys, "What the states mean" (each mark and state word in one line) and what mapping does. `Enter` on a row opens its menu, the
recommended item first (a menu that would hold only that item is skipped: its dialog opens):
"Accept this program" (or "this library") and "Accept it under a run name of your own…", "Open
tool <id>" on an accepted one, once a map exists "Say how the project is built…" while no
draft is kept and `migration/map/config.toml` is absent or of the shape `--flags` writes (its
line then opens holding those flags, and `Enter` replaces it): a dialog of one typed line, "How is this
project built?", whose `Enter` runs `harness project map --target <root> --flags <the words
typed>` at once (the cockpit's own gates first; the words checked by the configuration's own
rules before it runs, a refusal said in the dialog with the line kept; an `Enter` within the
dialog's first 300 ms is not taken), `e` on the empty line opens the editor below, `Esc` leaves;
then "Edit the build configuration (in <editor>)" once the file says more than flags (the person's editor on a private draft,
starting from the map's own example — `[[configuration]]`, `name`, `from`, `flags = []` with its
comment — checked on return by the map's own reader and written by the cockpit only while the
file is still what the edit started from); on an accepted program
whose tool's `harness.toml` can be read, "Say how <id> is run…": a dialog of one typed line, "How
is <id> run?", first saying what the session's last accept of it saw (read from that accept's
`whole-program-trial` event: the cockpit runs `project accept` with `--json` added at its
spawn, the command it shows and offers again staying without it): "Tried on the sample files
with no flags, the program … , so its whole-program check is off." (for one that printed the same
each time "…, the program printed the same for each of the three different files: this does not
show that it reads its input (it may have printed its help), so its whole-program check is
off."), "It was not tried: there is
no sandbox here …", and for flags the person typed that give the check nothing to compare "Its
whole-program check is on as you said, but it compares nothing yet: run with --bogus, the
program ended well each time but printed nothing on any sample." (or "… but every check of it
will fail: run with --bogus, the program ended with an error on the samples (it said: "…").");
or, with no such
accept this session (or when the file no longer says what that accept wrote), the check as its `[oracle.whole_program]` says it ("Its whole-program
check is on: it is run with -d before its input file." / "… is off until you say how the program
is run."). Its line opens holding the flags the check runs with now (empty while it is off);
`Enter` runs `harness project accept <id> --target <root>` again with the same `--keep`
and `--run-name` as that accept (else the person's picks and the run name the tool's file
records) and `--run-with=<the words typed>`, the words held to the check's own rule first (a
refusal said in the dialog, the line kept); nothing is stored beyond what accept writes. An
accept that ended well ends its "Last:" line with what its trial found ("…: its whole-program
check is on, the program run with its input file alone" / "…: its whole-program check is off: it
printed nothing on the samples" / "…: its whole-program check is off: it printed the same for each
sample" (with flags the person typed: "…: its whole-program check is on, the program run with -h
before its input file; it printed the same for each sample") / "…: nothing to compare yet: run this way
the program printed nothing on the samples", for flags the person typed, or "…: every
check will fail: run this way the program ended with an error on the samples (it
said: "…")"); in those last cases the
Next step stays "Say how <id> is run", its reason "its whole-program check compares nothing
yet", on the tool's screen and the Project view alike, as soon as the accept's end is read (no
key needed), until the dialog is left with `Esc`; `Space` on any Next line that names it opens
it. A mapped tool's row offers "Say how <id> is run…" in its menu at any time, beside the piece
the tool moves next. On a mapped tool's screen, while the piece holding `main` waits
only for that check, the tool's and the piece's Next step name the dialog, its card says "Say how
<id> is run: press Space", its menu offers it, and a check not run reads "not configured for this
target (turn it on: Say how <id> is run)" where `verify` prints the command; "Map the project" (then "Map the project again"), and
once a map exists, under the model separator, "Ask for a proposal — ask in chat" (while the
configuration is a guess or nothing is held) or "Ask for advice — ask in chat", then "Ask in
chat…": the question is typed into the chat, which answers through harness-mcp's
`harness_map_questions` and `harness_map_answer` (docs/CHAT-PANE-DESIGN.md §3.6; `harness project
ask` stays the command line's). While the configuration is a guess (or came with the
project) Accept is greyed with "Accept waits until you say how the project is
built: this map's build is a guess (or came with the project) — choose Say how the project is
built (or Ask for a proposal — ask in chat) first" — except on a program the CLI accepts as it
builds (below `harness project accept`, 2026-12-16; the cockpit also wants no draft of the
build open): its row's Next step is "Accept <id> — it builds without your project's
settings", its menu item recommended "it builds as it is", its card and the Accept dialog add
"It was built without your project's settings (no -D or -I flags): accepting it records that
your build needs none. If it needs some, choose Say how the project is built first.", the
dialog's "It writes:" ends "; and migration/map/config.toml, saying the build adds no flags,
with the map it made again under it.", and `y` runs `project accept <id>` alone (no map
before it). The project's own Next step is that Accept only when every `main` program outside
the folded groups builds as it is and no program file there failed to compile; otherwise it
stays "Say how the project is built". Accept asks each decision first, in a
menu titled "Accept <id>": "Keep which file for the functions both define?", the files as items
"1  <path>", the advised one marked "← the model advises this one", none recommended but the highlight starting on it, skipping a
set whose `under` names no choice made so far; a reply bound to the map's digests gives the
model's "Why (<model>): …" above them, each answer checked as `ask` checks one; the Accept dialog then says each choice in words before its command ("Keeps <path> for the functions both files define (the model advised this file)", or which file it advised instead); then, for a run name, a line to type it (letters, digits, `.`, `_`, `-`, not starting with
`-` or `.`). The map file's ids, sets and indexes are shape-checked before anything of them is
shown or put in a command (a map that fails says so and offers Map only), and every string shown
goes through `safe_line` and the display filter. Each act's dialog says what it runs (the
`harness project …` command line, the same words, then the exact argv), how long it takes (Ask:
one model call for each 10 held choices) and what it writes, and runs it only once armed, on
`y`; the command's own words land in the activity details (`c`), and its end reads the map
again. "Open tool" reads that tool as at the start and opens its screen, whose first row, "◂
Back to the project view", comes back (neither while a command runs, a hand edit or a draft is
kept or a hand-off waits; a conversation in the chat asks first, and the move starts a new chat
there). A project with exactly one tool and no
map opens that tool, with the same first row. harness-mcp never runs these acts.

**The guided path** (2026-10-20, docs/COCKPIT-WRAPPER-DESIGN.md §9.4). Every View's first line
is the journey line of the eight stages — Map, Configure, Accept program (the project's), Scan,
Plan (the tool's), Test program, Rust, Accept Rust (each unit's): on a unit's screen its own last
three, on the tool's whole screen the pieces that can move past each ("Test program 2/4 · Rust
1/4 ○ · Accept Rust 1/4": every piece but the one holding `main` and the blocked; none before a plan, "Scan ○" or "Plan ○" alone), the `○` on the stage
the Next line's act belongs to (fix pass 2026-10-20), "Map again" while the build configuration
says something else than the one the map was made under (by the map's `configuration.digest`, never by
which file is the later one), folded to "Step N of 8: <stage>" under 100 columns or where it does not fit.
A unit's state word says its stage: "◇ no test program", "◇ test program out of date", "◈ test
program ready", "◐ Rust tried", "⚑ waiting for your answer" (a try in progress), "✓? Rust green —
accept it", "✓ done" ("(edited by hand)" after a hand edit, else nothing; a verified one no try is
known to have made is "✓ done" too, its card saying "origin not recorded"), "· moves last (the program's start)"
(its plan symbols name `main`, and another piece is still C or the whole-program check is not
set up; its card: "It holds the program's start: it moves last, when every other piece is in
Rust." with the pieces still C), "◈ ready — the last piece" (the same piece once every other
piece is accepted: it has no test program, its Rust is checked as the whole program, and from
there it takes the stage words of any piece), "· stays C (no test found)" (pending, no test
program, none of its test-program tries in progress, and the newest of them for the plan's
`source_hash` — by its record's `step` — `blocked` and on what its test links today (its `linked`): the model answered that none
can check it; counted like "holds main", never the next step; Migrate greyed "it stays in C: no
test program can check it", Make the test program still offered), besides "✗ failing", "⚠ needs
attention" and "⊘ set aside" (its card and step line say the plan's reason); under about 36 columns the short forms "no test", "outdated",
"ready", "tried", "waiting", "accept?", "done", "stays C" (for "holds main" and "stays C (no test
found)"). A piece that calls others has the
stage words like any other (docs/BEYOND-LEAVES-DESIGN.md §5); the tool's Next names the first
piece in the plan's execution order that can move. A caller's card says what it is checked
with ("It calls u-checksum: its test program and its Rust are checked with u-checksum as the
program stands — its Rust once accepted, else its C"); a verdict out of date only for its
callees names which ("its verdict is out of date (a piece it is checked with changed: u-checksum)", from
the report's `changed_callees`); and a callee linked as its accepted Rust whose own verdict is
not fresh and green is named on the caller's state line, hint and card ("a piece it calls is
out of date itself (u-checksum)"), unless the caller's own cause already names it. The
read model's `UnitView.driver` is `None | Validated | Stale` (from the plan's `[unit.oracle]` —
kind, driver, rust_crate — and `driver-validation.json`; a driver with neither a validation nor
driver attempts is one written by hand: Validated), and harness-mcp's `harness_unit` and
`harness_status` report it as `driver` ("none", "validated", "stale"). On a unit with none (or
stale), "Make the test program — ask in chat" leads its menu and the Next step is "Make the test
program — Enter, then ask in chat"; "Migrate — ask in chat" is greyed "it has no test program
yet — Make the test program first". The chat's `harness_gen_driver {unit}` (cockpit mode) is
held as a request; its dialog "Make <unit>'s test program?" says what the chat writes, what the
judge does and what is written, then `harness --json gen-driver <unit> --target=… --provider=…
--model=… --requester=chat` (`--promote` when the generated driver is out of date); a hand-off's
Continue re-runs that shape with `--answer=-`. Its outcome line: "✓ <unit>'s test program is
ready — next, its Rust", or "✗ <unit>'s test program did not pass the judge's checks — it did
not pass: <checks> — ask the chat to make it again". While a dialog, a menu or the help is open
every cell behind it is drawn in the role `backdrop` (243 dark, 242 light, the terminal's bright
black, dim in mono; no bold, no state colours, no reverse), and the box's cells sit on the role
`panel`'s background (237 dark, 254 light, none in terminal and mono): its frame and title in the
section role, bold, its `Command:` line (shown on `c`, hidden again on `c`) in the label role, only the focused button reversed (the
safe one plain, the armed one in the accent). Both roles may be set in `cockpit.toml`'s `[colors]`.
Since 2026-10-20 (docs/COCKPIT-WRAPPER-DESIGN.md §9.7) the theme, when none is named (`--theme`,
`RUHARNESS_THEME`, `cockpit.toml`, `NO_COLOR`), is chosen from the terminal's answer to
`ESC ] 11 ; ? BEL`, written once raw mode is on and read for 150 ms from the tty: relative
luminance under 0.5 → `dark`, else `light`; no answer → `COLORFGBG`'s background (0–6 or 8 dark,
else light), else `terminal`; Help's first page says "theme: <name> (<why>)". In `dark` and
`light` each pane's top border row is a title band (the panel's background, the title bold in the
section role; the focused pane's band the section colour with the title reversed; controls on it
on the panel) and one blank column, taken from the View, separates the panes; the section role
appears only on the pane titles, the tree's group headings ("Units (n)", "Features (n)", "Speed",
"Programs (n)", "Libraries (n)"), the View's "Checks", the help's headings and the menu's model
line.
With the chat off (`--no-chat`) the Next line and the greyed model items name the command line's
step, spelled for the tool (`harness gen-driver <unit> --tool <id>`, `harness migrate <unit>
--no-promote --tool <id>`). The Project view prefers a tool with work waiting (Rust to accept, an
answer to give), then a tool with a piece ready to start (not scanned yet, or pieces to move),
then a program that links, then one that needs a decision; an accepted tool's
card gives its progress from its ledger ("4 pieces · 1 done · 1 stays C (the program's start)").

**Explain anything** (2026-10-20, docs/COCKPIT-WRAPPER-DESIGN.md §9.5). The status line under the
panes keeps "Ready — ↑↓ to choose a row, Enter for what you can do" until the first move; then,
when nothing runs and no "Last:" stands, it is the **hint line**: what the selected row is, in one
sentence of under 160 characters, the longest form that fits ("u-lzg holds main — stays C in
this version: its test program would have to replace main."); under a
run or a "Last:" it takes the row below, after any notice; in a menu, a focused greyed item's
reason. `i` (and **What is this?**, the last item of every Enter menu, accelerator `i`) opens the
row's card: three to eight lines (what it is, where it came from, why it is there, where its files
live), then "Next: Enter, then <the menu's recommended item>", drawn like a dialog without
buttons; Esc or `i` closes it. Both come from `crates/harness-tui/src/explain.rs`, one function per
row kind; neither says `harness.toml` (but a tool's card, on its "Its build configuration:" path
line), "stated", "held", "choice d1", "d1.1", "ledger", "oracle" or "verdict". An act's dialog
holds at most three lines — its `Command:` only on `c` (the key line says `c show command`) — what happens, what it writes, and the chat's line
("Asked in chat by <model>; it answers the model's turns here, up to 4") or a model call's cost;
running without the sandbox is always said there — and `i` in it opens the act's card with the
rest; closing the card goes back to the dialog with its latch starting again. A greyed menu item
shows its label only. In the chat, consecutive reads fold into one line ("· read the project's
status and unit u-x — done") and an act is two lines: "asks: …" and its running line, updated in
place ("running — the chat answers turn 1", "running — continued with the chat's answer to turn
1, as you agreed") until its outcome.


## `harness project ask` (docs/PROJECT-MAP-DESIGN.md §3.4, §3.8, §5 step d)

`harness project ask --target DIR [--build | --programs IDS] [--provider P] [--model M]
[--allow-guessed]` puts the map's open questions (or, with `--build`, its build files) to a
model through the hand-off and keeps the answers as **advice**. It builds nothing and needs no
sandbox; it reads `migration/map/project-map.json` as `project map` wrote it ("no map written
yet: run `harness project map`" without one; a map it cannot read, or whose indexes, ids or
set definers are not the shapes the harness makes, is refused with "run `harness project map`
again"); it takes the project lock `migration/map/.lock` for the whole run. Without a target
there is no `[llm]` section: the provider and model default to the hand-off's own
(`external`, `claude-sonnet-5`, 8192 tokens). Exit 0 with the answers shown and written; 1
refused or awaiting; 2 usage (`--build` with `--programs`, an id that is not `t-…`).
Under `external`, each reply below is written as the `text` of the hand-off envelope
(Global rules); pass `--model` naming who answers on the run that writes the request.

- **The questions** (no `--build`): refused while `configuration.source` is `guessed` unless
  `--allow-guessed` — with nothing held and no `--programs`, "the configuration is a guess, and
  that is the question still open: ask a model to propose one with `harness project ask
  --build`, or state it yourself in migration/map/config.toml, then run `harness project map`
  again"; otherwise "the configuration is a guess, so the questions may be wrong: state it in
  migration/map/config.toml (or ask a model to propose one with `harness project ask --build`)
  and map again, or pass --allow-guessed" — and when nothing is open ("nothing is open: every
  program linked and every duplicate set is settled", or, when a program did not link, "nothing
  is open: no duplicate set is held, but <ids> did not link (see `harness project map`); a
  model is not asked about that"); both before anything is written. The open items are the
  programs `--programs` names (ids joined by commas; only a `main` program — a fuzzer or a fuzz
  driver is refused: "`<id>` is a fuzz driver: only a main program is asked about") and then
  every set some closure lists in `questions`, in index order (`p2` before `p10`). A program's
  facts are `{id, path, folder, bytes, functions, includes}`; a set's `{symbols (the union over
  every closure holding it), programs (their ids), definers: [{index, path, folder, bytes,
  functions, includes, slice_lines, slice, no_slice?, slice_cut?}]}`, the slice being each
  duplicated definition found by its name at file scope (a prototype skipped), read from the
  file (8 MiB cap, never through a link). **Bounds**: a slice holds at most 120 lines and 16 KiB
  per definer, each line cut at 400 characters (ending with `…`), and `slice_cut` says what was
  cut ("N line(s) over 400 characters are cut short and end with …", "the slice stops at 120
  lines or 16 KiB, before the definitions end"); the definitions are found in one pass over the
  file, each character read once, however many times a name appears. A call holds at most 10
  items and its request (system and user text) at most 256 KiB: a batch closes before it would
  pass that, and an item over it alone sends fewer slices, its last definers' left out with
  `no_slice` "left out: the request would pass its size bound". What was cut or left out is
  printed before the calls.
- **The request** (the trusted part holds only harness text and checked indexes): the system
  prompt is the role, the zero-authority policy and the output contract, then one line naming
  the exact delimiters `<project_facts_<nonce> item=".." trust="untrusted">` …
  `</project_facts_<nonce>>`; the user content is, per item, a trusted line (`item=d1
  kind=duplicate-set definers=d1.1,d1.2`, `item=p3 kind=program`) and its facts as compact
  JSON with `<` written `\u003c` inside the delimiters. The nonce is the first 12 hex of
  blake3 over `project-ask` ‖ each item's trusted line ‖ its JSON, concatenated:
  deterministic for replay, and no block can hold its own delimiter.
- **The reply contract**: a JSON array (a Markdown fence is stripped), exactly one object per
  index asked, `{"item":"p3","kind":"tool|test|example|benchmark|other","name":"..",
  "purpose":".."}` (`name` 1–40 characters, `purpose` 1–200) or `{"item":"d1","keep":
  "d1.2|undecided","reason":"platform|alternative-implementation|cannot-tell","why":".."}`
  (`keep` one of that set's own definers; `why` optional since 2026-10-19: one or two plain
  sentences a person who has not read the files would understand, at most 300 characters, one
  line — newlines in it are folded to spaces before any check; longer is refused, "`why` is over
  300 characters"; the reply file keeps it and the cockpit shows it as "Why (<model>): …"). Refused in full, naming the index and the rule, when it names an
  index not asked, skips or repeats one, adds a field (unknown fields are refused), names a key
  twice in one object ("an object names the key `keep` twice"), gives a value outside its
  closed set, gives a `name` or `purpose` of combining marks only ("… holds only combining
  marks, no character of its own"), or holds anywhere a character `unsafe_to_show` names. The
  order of the fields is not checked. A `--build` reply naming a key twice is refused the same
  way.
- **The reply file** `migration/map/project-map.reply.json` (gitignored), pretty JSON with a
  final newline: `{schema: "ruharness-project-map-reply", root_hash, inputs_hash, items:
  {<index>: {kind?, name?, purpose?, keep?, reason?, model, provider}}}` (`provider` is the
  profile name). A file bound to other digests is never read beyond them and is replaced; one
  that cannot be read is replaced; one bound to this map's digests is merged into, batch by
  batch as each batch validates, the latest answer per index winning; each answer already there
  is checked again as a fresh one would be (its index one the map holds, its values in their
  closed sets, its labels one showable line within their limits, its model and provider
  showable) and dropped when it fails. It holds the answers
  only — no source text. It is advice: `accept` never reads it.
- **`--build`**: allowed at any time (a guess too, and with nothing open). Sends the
  `build_evidence.build_files` whose file name is a build file's fixed name (`Makefile`,
  `GNUmakefile`, `CMakeLists.txt`, `configure`, `configure.ac`, `meson.build`, `*.mk`), each a
  regular file reached through no link, at most 64 KiB each and 128 KiB in all — over the total
  the largest is left out first; every file not sent is printed with why. Each file is a
  trusted line (`file=N lines=L`) and a JSON `{path, text}` block between
  `<build_file_<nonce> file="N" trust="untrusted">` delimiters (nonce: blake3 over
  `project-ask-build` ‖ each block). The system prompt carries the flag grammar and says link
  and warning flags are not asked for. The reply is one object `{"name":"..","from":
  "make|meson|cmake","flags":[{"flag":"..","cites":["path:line"]}],"assumptions":[".."]}`:
  `name` `[a-z0-9-]{1,20}`, at most 64 flags each through the grammar (`check_flag`, then its
  path resolved inside the project as `config.toml`'s are), at most 16 cites each naming a file
  sent and a line it has, at most 20 assumptions of one line and 1–200 characters; unknown
  fields and unshowable characters refused. It writes `migration/map/config.proposed.toml` —
  a comment saying it is the model's proposal and how to copy it into `config.toml`, then one
  `[[configuration]]` entry in `config.toml`'s own form, the cites and assumptions as comments
  — and changes nothing else.
- **Calls, traces and resume**: every call goes through `checked_complete`; a truncated or
  refused stop is a hard error, never validated or recorded — under `external` naming the
  response file: "the response file <path> says the reply was cut short (stop_reason
  `max_tokens`): put the whole reply in that file, with stop_reason "end_turn", then run the
  same command again"; under `replay` "record a live run"; live, "run `harness project ask`
  again". Live: a reply that fails the contract gets one retry with the error appended, and the
  validated pair is recorded under the original request's key.
  `external`: a response that fails is a hard error naming the response file, "delete it and
  answer again"; `replay`: "record a live run". The awaiting line says how to answer: "project
  ask: external provider mode — write each response beside its request under
  migration/map/traces as {"text": <the reply>, "input_tokens": 0, "output_tokens": 0,
  "stop_reason": "end_turn"} (the harness sets no limit on the reply's length here: …), then
  re-run (the answer is recorded as `<model>`'s; if another
  model or a person answers, first run it with --model naming who answers: that writes the
  request to answer): <the resume command>" — the model is part of the request's key, so a
  request written under one model is not answered under another. The traces (`<key>.request.json`,
  `<key>.response.json`) live in `migration/map/traces/` (gitignored; made when absent, a link
  refused); a response is bound to its exact question, not to a map, so a stored answer to the
  same question is read again. With several calls every call's request is written in one run;
  the run exits 1 with the `awaiting` event for the first pending one and the resume command:
  `harness project ask --target=DIR [--build] [--programs=IDS] [--allow-guessed]
  --provider=P --model=M` — every flag given but `--adopt` and `--json`, always the provider
  and model (the model is part of the trace key), values shell-quoted and attached.
- **The screen**: each answer labelled as the model's, naming the model (`p3 t-foo (path): the
  model's label (M): kind …, name "…"; purpose, in its words: …`; `d1 (symbols; held by ids):
  the model's advice (M): keep d1.2 <path>, reason …; in t-a that choice linked when the map was made; in t-b it did
  not link`, from the map's own `links` — "in t-c the map did not link these choices (too many
  to try)" for a program held without its choices linked (no `linked` and no set with `links`); `undecided` says the choice goes to the person and
  lists the definers), then once that the words are labels and advice only. Every project and
  model string is printed through `safe_line`. `--json` adds `project-answer {item, model,
  provider, program?, path?, kind?, name?, purpose?, keep?, keep_path?, reason?, linked_in?,
  not_linked_in?}` and `project-proposal {path, name, from, flags, model, provider}`, strings
  raw and escaped as every event is.

### Writer table additions

| File | Writer | Lock |
|---|---|---|
| `migration/map/project-map.reply.json` | `project ask` (in full, atomically, after each batch validates) | the project lock |
| `migration/map/config.proposed.toml` | `project ask --build` (in full, atomically) | the project lock |
| `migration/map/traces/` | `project ask` (request files; a live run's validated pairs) | the project lock |

---

# Mapped tools: the layout, `harness.toml` v2 and `--tool` (docs/PROJECT-MAP-DESIGN.md §3.7, §5 step c)

## The ledger layout

The **project root** is the target root of every target in a project: the base of every path in
the facts and the plan, the folder every compiler input stays inside, the sandbox's read root.
The **ledger folder** is where a target's state lives; every ledger path (`facts.jsonl`,
`plan.toml`, `observer/`, `units/`, `features/`, `perf/`, `build/`, `.lock`) is relative to it.

| Target | Its `harness.toml` | Its ledger folder |
|---|---|---|
| folder form (zopfli's layout; nothing moves) | `<root>/harness.toml` | `<root>/migration/` |
| a mapped tool `<id>` | `<root>/migration/tools/<id>/harness.toml` | `<root>/migration/tools/<id>/` |

Every name the earlier sections spell `migration/…` for a ledger file is the same name under a
mapped tool's ledger folder. `migration/map/`, `migration/.gitignore` and
`migration/.ruharness-adopted` are project-level. A tool is a real folder of
`migration/tools/` (never a link) named by a tool id and holding a `harness.toml`; anything
else there is no tool. The plan's `driver` paths stay root-relative.

**Tool ids** are `^[tl]-[a-z0-9_-]{1,64}$` (`t-` a program, `l-` a library). `--tool` with any
other value is a usage error (exit 2): "`<value>` is not a tool id: it is t- or l- followed by
1 to 64 lowercase letters, digits, _ or -, as `harness project map` prints them".

## Finding a target: `--target` and `--tool`

Every subcommand that takes `--target` takes `--tool <ID>` (`scan`, `plan`, `verify`,
`state status`, `detect`, `observe`, `review`, `migrate`, `override`, `promote`, `gen-driver`,
`sync-runtime`, `features init|save|map`, `perf run|init|save|show`); so do the cockpit
(`harness-tui --tool ID`) and harness-mcp (`--tool ID`, beside `--target`; its per-call
arguments do not change, and a call's other target under a `--target-root` has no tool).
`project map` maps the whole project and takes none; `bench` reads its suite's cases. The
lookup order:

1. `--tool <id>`: `migration/tools/<id>/harness.toml`, never the root's; a project without
   that tool is refused: "<root> has no mapped tool <id> (its tools are t-a, t-b); pick one of
   them with --tool, or run `harness project map` to see its programs".
2. Without `--tool`: the root's `harness.toml` (folder form, ledger `migration/`).
3. Else, when `migration/tools/` holds exactly one tool: that tool.
4. Else, with several tools: refused (exit 1), the tools named: "<root> has N mapped tools and
   no harness.toml of its own; pick one with --tool (t-a, t-b)". The cockpit opens on its
   Project view instead, a row to open each tool.
   With no tool either, the root's missing `harness.toml` is the error, as before.

A resume command (`awaiting`'s `resume`) carries `--tool=<id>` after `--target=`; the cockpit
and harness-mcp pass `--tool=<id>` right after `--target=` in every argv they spawn.

The adoption check runs once, on the project root, and covers its tools: `--adopt` deletes the
build folders of the root's ledger and of each tool's, and the refusal counts the units of
every plan in the project.

## `harness.toml`, read version first

`TargetConfig::load` parses the file to a TOML table and reads `schema_version` before any
other key: a version newer than this harness reads (today 2) is refused, "<path> has
schema_version N, but this harness supports up to 2; upgrade the harness" — never "missing
field". `schema_version = 1` is the folder form, unchanged; `schema_version = 2` is the
file-list form. `[target]` holding both `files` and `source_dir` is refused by name, in either
version: "[target] holds both `files` and `source_dir`; a target is one folder (source_dir,
schema_version = 1) or a list of files (files, schema_version = 2), so keep one". `files` under
version 1, or `source_dir` under version 2, is refused naming the version to write.
`[oracle]`, `[llm]`, `[driver]` and `[plan]` are the same in both forms.

### harness.toml, file-list form (`schema_version = 2`)

(Older pointers, in the code's comments and below, call this section "The file-list form".)

```toml
schema_version = 2

[target]
name = "lz4"            # the run name: what features run the program as
files = [
  { path = "programs/lz4cli.c", include_dirs = ["programs", "lib"] },
  { path = "lib/lz4.c", include_dirs = ["lib"] },
]
configuration = { name = "make", from = "make", flags = ["-DLZ4IO_MULTITHREAD", "-pthread"] }
map = { root_hash = "blake3:…", inputs_hash = "blake3:…" }               # optional
picks = [{ definers = ["a/x.c", "b/x.c"], keep = "a/x.c", by = "person" }]  # optional

[oracle]
allowlist = ["cc", "cargo", "rustc"]
```

- `name`, `files` (non-empty) and `configuration` are required; `map` and `picks` are
  optional (a hand-written target has neither). Unknown keys inside `[target]`, a file entry,
  `configuration`, `map` or a pick are refused (a typo must not pass silently).
- Each `files[].path` is a clean path relative to the project root (`/`-separated parts that
  start with a letter or digit; no `.`, `..` or empty part), never under `migration/`, listed
  once. Each file's `include_dirs` are `.` (the root) or such paths, in search order; they
  replace the folder form's rule that include folders lie inside `source_dir`.
- `configuration`: `name` a word of letters, digits, `_`, `-`, `.` (at most 64); `from` one of
  `make | meson | cmake | compile_commands | stated`; `flags` in order, each checked by the
  grammar below at load.
- `map`'s two digests are `blake3:<64 hex>` (or the 64 hex digits alone); a pick's `by` is
  `person` or `links`, and its `keep` one of its `definers`.
- At load, every path — each file, each include folder, each path a flag names — is resolved
  against the project root with its links followed (the deepest part that exists), and must
  lie inside the root and outside `migration/`; otherwise refused: "… leads outside the project
  or into migration/ through a link; name a path inside the project".

**The flag grammar** (one for every source; joined forms only — one flag is one argument):

| Flag | Rule |
|---|---|
| `-D<name>`, `-D<name>=<value>` | `<name>` a C identifier `[A-Za-z_][A-Za-z0-9_]*` |
| `-U<name>` | `<name>` a C identifier |
| `-I<dir>`, `-iquote<dir>`, `-isystem<dir>`, `-idirafter<dir>`, `-include<file>` | the path `.` or clean and relative to the project root, not under `migration/`; inside the root after its links are followed |
| `-std=<v>` | `<v>` one of `c89 c90 c99 c11 c17 c18 c23 c2x gnu89 gnu90 gnu99 gnu11 gnu17 gnu18 gnu23 gnu2x` |
| `-pthread` | — |
| `-f…` | exactly one of `-fno-strict-aliasing -fwrapv -fno-common -fcommon -fPIC -fpic -fsigned-char -funsigned-char -fno-builtin -fvisibility=hidden -fvisibility=default` |
| `-O0` … `-O3` | recorded, never applied (every compile keeps its own level) |

No value may start with `@` or `-` (a compiler reads `@file` as a file of options), nor hold a
control character. The flags the harness adds to every compile itself — `-c`, `-o…`, `-MD`,
`-MF…`, joined or not — have a sentence of their own: "the flag `-c` is added by the harness
itself: remove it". Anything else — `-B`, `-fplugin`, `-fuse-ld`, `-Xclang`, the rest of the
`-M` family, `-Wl`, `-x`, `-l…`, a separate-argument form — is refused by name, one sentence each:
"the flag `-fuse-ld=/x` is not one the harness passes to a compiler; remove it …", "the flag
`-I@f` has a value starting with `@` or `-`, which a compiler reads as more options; remove
it", "the flag `-DFOO BAR` does not define a C identifier; write -DNAME or -DNAME=VALUE as one
argument", "the flag `-I../x` names a path outside the project or under migration/; name a
folder inside the project, relative to its root".

**Every reader reads the file-list form**: every subcommand, the cockpit (its tree shows the
tool's listed files and the headers the facts record them reaching under their real folders, the
project's other C files greyed as "not part of this tool", `migration/` pruned) and harness-mcp's
reads. The whole program's own files — where a folder target counts the top-level `.c` of
`source_dir` (the features map's units "outside the program", the one-`main` hint) — are the
listed files.

## `sync-runtime`, one block per tool

`AGENTS.md` at the project root holds one generated block per target: a folder-form target's
block keeps its markers byte for byte (`<!-- BEGIN RUHARNESS GENERATED v1 (source: migration/ —
do not edit; run \`harness sync-runtime\`) -->`); a tool's BEGIN marker carries its id —
`<!-- BEGIN RUHARNESS GENERATED v1 tool=<id> (source: migration/tools/<id>/ — do not edit; run
\`harness sync-runtime --tool <id>\`) -->` — and its body names that tool's ledger paths and
the `--tool <id>` its commands take. `sync-runtime --tool <id>` replaces only that tool's block
(appending it when absent) and keeps every other block; `--check` compares only it. A block
whose END marker is missing (before the next block begins), or two blocks for one target, is
refused for repair by hand.

## Writer table additions: the lock column

Every writer of a ledger file takes **that ledger's** writer lock — `migration/.lock` for a
folder-form target, `migration/tools/<id>/.lock` for a tool — so two tools of one project run
their commands side by side. The project lock (`migration/map/.lock`, "The project map
file" above) is taken by `project map`, `project accept` and `sync-runtime`, always before a
ledger's lock.

| File | Writer | Lock |
|---|---|---|
| every file of a ledger folder (the tables above) | the command that writes it today | that ledger's `.lock` |
| `migration/tools/<id>/harness.toml` | a person; `project accept <id>` | `project accept`: the project lock, then an existing tool's `.lock` (read-only to every other command) |
| `AGENTS.md` (the target's block), `CLAUDE.md` (`@AGENTS.md`) at the project root | `sync-runtime [--tool <id>]` | the project lock `migration/map/.lock`, then that target's `.lock` (`--check` writes nothing and takes neither) |

# Beyond the leaves: a piece that calls other pieces (docs/BEYOND-LEAVES-DESIGN.md governs; additive)

A unit whose `depends_on` is not empty is judged with the pieces it calls linked in — each
**as the program stands**: its accepted Rust (status `verified` or `merged`, its unit crate
present and building) else its C. The pieces linked are the unit's `depends_on` and `needs`
(2026-12-09, "What a unit needs that another defines" under plan.toml), transitively, in
`Plan::execution_order`, never the unit itself nor the unit holding `main`; the plan is read
only for a unit that depends on or needs something, so a leaf's builds, prompts and records
are byte for byte what they were. `dependencies` below lists every piece linked, needed ones
too, so a changed needed piece makes the verdict out of date as a changed callee does.

## Verdict and driver-validation additions

`inputs.dependencies` (absent when empty), one entry per callee in execution order:

```json
"dependencies": [ {"unit": "u-checksum", "kind": "rust", "digest": "blake3:…"} ]
```

- `kind` `c`: the C files linked (the callee's `replaces`, else its `.c` files); `digest` is
  their file-set hash with their include closure (as `unit_source`).
- `kind` `rust`: the callee's staticlib, built as verify builds a unit's own (`cargo build
  --release --offline`, or `cargo rustc … --crate-type staticlib` for a manifest that names no
  static library, into its crate's `target/`, under the tool sandbox); `digest` is its
  crate's `rust_crate` digest — the sources, not the archive's bytes, so the record is the
  same on every machine and `state status` compares it without building anything. An
  accepted callee whose crate is refused or does not build is linked, and recorded, as `c`.
- `driver-validation.json`'s `inputs.toolchain` ends with `observable: stdout+stderr+files`
  instead of `observable: stdout+stderr` for a unit whose C opens files, when the record was
  made on or after 2026-11-29: its checks also compared the files each run of the test
  program left in its own folder. Every other unit's record is unchanged, an older record
  of such a unit stays valid (freshness does not read this entry), and a verdict's own
  `toolchain` keeps the shorter entry for every unit.
- `driver-validation.json`'s `inputs.toolchain` gains a last entry `driver streams: made in
  memory` (`harness_core::driver::STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY`), after `observable:
  stdout+stderr`, for a unit with the **stream allowance** (2026-12-10: its C calls one of the
  C stream-reading functions, `harness_core::grants::STDIO_STREAM_READ_FNS`, from a file of its
  include closure, and it has no file grant; `grants::driver_grant` is the one rule): its test
  program was held to the stream rules below. Freshness reads this entry, for such a unit
  only: its record without it was made before a test program could make a stream, so it is
  not fresh — the cockpit reads its test program `out of date`, `migrate` refuses it as a
  stale validation, the chat's and the plan run's next step is to make it again (with
  `--promote`), and `state status` adds `test-program=out-of-date(made before test programs
  could make streams; <the command>)` to its line (the report's `test_program_before_streams`, omitted when
  false; a marker, never part of `stale` or `contradiction`). Every other unit's record, line
  and freshness are unchanged.
- `driver-validation.json`'s `inputs.dependencies` has the same shape, always `kind` `c`:
  validation holds a test program to the original C program. It is fresh only when the
  list equals today's (as are `unit_source` and `driver`); `migrate`'s R6 rule reads it so.
- **Freshness.** `state status` recomputes the list as the program stands; a mismatch adds
  `dependencies` to the verdict's stale inputs, so accepting a callee's Rust makes its
  callers' verdicts out of date until a Re-check tests them against that Rust. The human line
  says it in the cockpit's words (pass B): `verdict=green (out of date: a piece it is checked
  with changed (u-hash))`, with no `<< CONTRADICTION` marker on that line (the `contradiction`
  field is unchanged); other reasons stand beside it in words (`status::stale_words`). The report (and the `--json` `unit` event) gains `changed_callees` (the
  unit ids whose entry differs, today's order first; omitted when empty. A file cut into parts
  since the verdict is no difference while it is the file it was; once it changed it is one
  entry, `src/big.c now cut into u-big-1 to u-big-3`, and its parts are not listed; for a
  verdict made with the parts, `all 3 parts of src/big.c` when each of them differs) and `holds_main`
  (true for the piece holding `main`; omitted when false), whose line reads `status: u-lzg
  [pending] holds main — moves last, when every other piece is in Rust plan=… verdict=…`
  (until its Rust is accepted). After the units, `state
  status` prints one line: `status: the program as it stands: 3 of 4 pieces in Rust (u-lzg
  holds main)` — the pieces not blocked, of them those whose Rust is accepted (verified or
  merged, crate present). A piece that stays C for lack of a test program (see "Pieces no test
  program can check" below) has `no_test_possible` (omitted when false), its line reads
  `status: u-bench [pending] stays C — asked for its test program, the model answered that
  none can check it plan=… verdict=…`, and the program line leaves it out of the count and
  names it: `(u-lz4cli holds main; u-bench has no test program that can check it)`. The
  cockpit's read model words a verdict stale on `dependencies`
  alone as `out of date (a piece it is checked with changed: <ids>)`, with Re-check as its step
  (since 2026-12-09 "is checked with", not "calls": a piece's check also links the pieces its C
  needs; and an accepted green piece in this state reads `✓ done · re-check due` in the cockpit).
- **`inputs.variables` and the `exports` reason (2026-12-08).** A verdict that judged a Rust
  crate records the exported variables its "same exports" check expected beside the
  functions — the unit's plan `variables`, sorted, each once:
  `"variables": ["cmark_strbuf__initbuf"]`. Absent when empty, so every verdict of a unit
  without variables keeps its bytes; `oracle-latest.md` gains one `- exported variable:` line
  per name. `state status` adds `exports` to the stale inputs when the verdict judged a Rust
  crate (`inputs.rust_crate` non-empty, as for `rust-crate`) and its recorded variables differ
  from the unit's today, compared as sets (a variable gained, lost or renamed; another order
  is no change): a green check made before the plan listed a variable says nothing of it. A
  verdict that judged no Rust (driver validation: C against C) never gets it, so a validated
  test program stays valid when the plan gains a variable. The human line says it in words
  (`the plan's list of the shared variables it must define changed since it was last checked`);
  the MCP report passes it as a closed value. The
  cockpit words it alone as "the plan now lists a shared variable its last check never looked
  at — Re-check it" (or "no longer lists a shared variable its last check expected"), with
  Re-check as its step; among other reasons as "the plan's shared variables changed". The
  cockpit also reads each try's own `attempt-verdict.json`: a try whose verdict judged its
  Rust under another list of variables is not offered for Accept or "change with a note" and
  is tagged `of an older plan` (a try with no stored verdict keeps the old rule, bound by its
  C and test program). `harness promote`, `bench` and the other users of
  `attempts::current_binding` are unchanged: promote judges the try again, and its "same
  exports" check refuses a Rust that lacks the variable.
- **Runs made again and again (2026-12-21).** For a piece whose test program may run threads
  (`harness_core::threads::may_start`: its own C calls `pthread_create`, or a function it calls
  does, followed function by function), the judge runs each build of the test program up to 20
  times where it ran it once (built once, a few runs at a time, at most 60 s of repeats per
  check and then at least 8 runs of each build), and both `oracle-latest.json`'s and
  `driver-validation.json`'s `inputs.toolchain` gain `threads: each build of the test program is
  run again and again, up to 20 times`. Every other piece's records keep their bytes; its Rust
  runs twice instead of once. Three wordings of a failed check's `detail` are read by program
  (`harness_core::verdict::says_test_varies`, `says_rust_varies`): it begins `the test program
  does not give the same result on every run with the C itself: `, or `the Rust does not give the
  same result on every run: `, or, for a memory fault, has `(on some runs only: ` after the
  fault's words.
- **The `single-run` reason.** `state status` adds `single-run` to the stale inputs of a green
  verdict that judged a Rust for such a piece and lacks that entry: it rests on one run of each
  build. A piece without threads, a red verdict and one that judged no Rust never get it. Like
  `dependencies`, it needs no model: `harness verify <UNIT>`, or `harness verify --behind`, which
  takes such pieces too; the line reads `out of date: its test program runs threads and was run
  only once, where the judge now runs it many times`, and one line after the units names them all
  with the command. `driver-validation.json` freshness does not read the entry: `verify` runs the
  C again and again itself, and refuses a test program that varies.
- **A result that varied is not taken back by one steady check.** When `oracle-latest.json` holds
  a failed check that says a result varies, and `verify` (or the check in place of a promotion)
  passes on the same `unit_source`, `driver`, `toolchain`, `dependencies` and, for a Rust that
  varies, `rust_crate`, that check stays failed in the earlier words, which end ` (an earlier
  check of these same files found this; the last one did not see it)`; the verdict stored is red,
  exit 10.
- **The features' `program` digest** (pass B). A verdict's `inputs.program` is the program as
  it stands for its unit: the C program's digest (`program_digest_now`), with every OTHER
  accepted piece's (unit id, crate digest) folded in, by unit id — `blake3` of
  `{"v":1,"program":<C digest>,"rust":[[id,digest],…]}` — computed once the crates are built.
  With no other piece accepted (or a `facts-stale` C digest) it is the C digest itself, so
  earlier verdicts keep their bytes. Coverage (`features=…`) compares it per unit, so a
  changed accepted Rust, or a piece accepted since, makes the other pieces'
  `features=behind(program)`. The features map and perf keep the C digest. *Before 2026-12-21*
  the pieces were folded in in the plan's execution order, which cutting a file or a new
  dependency moves: a verdict that recorded that digest stays current while the order stands.

## Builds

Every build of verify, driver validation and the boundary check links the callees, through
one function (`harness_oracle::deps`): driver validation's `-O2`, `-O0`, sanitizer and mutant
builds (only the unit's own C is ever mutated; the callees' C is compiled once per
validation into `dv/dep-<n>/`), both sides of `differential-driver`, the `sanitizers` build
(as the C side), the `sanitizers-rust` build (as the Rust side), and every link of the
boundary check. Callee C files come before staticlibs, staticlibs callers' first.

- **A failed link is a red check, never a harness error.** The C side's test program not
  linking is `differential-driver` red with the detail `the C side does not link: <the
  linker's first two lines>` (`harness_core::verdict::DIFFERENTIAL_C_SIDE_LEAD_IN`: a build
  problem on the harness's side, not the Rust's); the Rust side's is `rust-build` red with
  `the unit's Rust does not link into the test program: <the linker's first two lines>` — a
  candidate that forgot or misnamed a callee gets a red it can repair. Either ends the run.
- **The whole program that does not link with the piece in Rust** (2026-12-08). When the
  all-C program built and the mixed one's compile or link ran and failed, the whole-program
  step records ONE check, `whole-program` (no sample suffix), red, and runs no samples; the
  run goes on (`sanitizers`, the feature step, whose scenarios fail with `the mixed program
  did not link`). The detail names what is missing when the linker says (Apple's ld, GNU ld
  and lld are read): ``the program does not link with this piece in Rust: `name` is missing —
  blocks.c, html.c and inlines.c use it`` — up to 5 names and 5 files, then `and N more`; the
  files are the C files of the objects the linker named, the clause left out when none can
  be told. Otherwise it is `the program does not link with this piece in Rust: ` and the
  linker's first three lines (` / `-joined, cut at 300 characters). The all-C program not
  building stays an error (the set-up is broken), as does a compiler that cannot be started.
- **The whole program as it stands.** `whole-program:*` and the feature step's mixed program
  link all C but the unit's `replaces` and the C of every OTHER accepted piece, plus the
  unit's staticlib and each accepted piece's (built only when a whole program is built).
- **Linux.** Where the linker is GNU ld's kind, two or more staticlibs in one link are
  wrapped in `-Wl,--start-group … -Wl,--end-group`, as perf's program as it stands is.
  Unchecked here: no Linux machine (macOS links them in either order).
- **The build stamp: `<target-dir>/.ruharness-built`** (2026-12-13; harness-written, never
  committed: it lives in cargo's `target/`). Every `cargo build` the judge makes of a crate
  (a piece's crate into its own `target/`, the program crate with every piece into its
  `target/`; verify, driver validation's accepted callees, perf, the symbol-set baseline,
  `build_crate_staticlib`) goes through one function (`harness_oracle` `fresh_build`), which
  never trusts cargo's file dates. JSON, written atomically after a successful build:

  ```json
  { "schema_version": 1,
    "crates": { "<package>": { "folder": "<canonical crate folder>", "digest": "blake3:…" } } }
  ```

  One entry per crate the build compiles: the crate itself and every crate it reaches through
  a `path` dependency. `digest` is the crate's `Cargo.toml` and every file under `src/` (the
  file list of the verdict's `rust_crate` digest), without `Cargo.lock`, taken before the
  build. Before each build, every crate whose folder or digest differs from its entry — every
  crate, when the stamp is missing, unreadable, over 1 MiB, or of another schema — is cleaned
  first with `cargo clean --release --offline --manifest-path … --target-dir … -p <package>…`
  under the build's own sandbox profile (when the crates cannot be named, the whole release
  profile), so the first build after a stamp is lost rebuilds those crates once. The stamp is
  removed while cargo runs; a failed build writes back only the path dependencies whose
  digest already matched, never the crate built. The export's scratch build has no stamp
  (its folder is emptied first); the benchmark scorer's frozen workspace build is outside
  the ledger and has none either.

## What the Rust may call

- **The source rule check.** `src/ffi.rs` may hold `extern "C" { … }` blocks declaring only
  `fn`s named among the symbols of the unit's dependencies (and, for a unit whose C prints,
  the C stdio output functions). Any other foreign declaration is refused, naming it:
  `src/ffi.rs: foreign \`extern { … }\` block declaring <name>, which is not a function of a
  piece this unit calls — such a block may declare only \`fn\`s of those pieces (<symbols>)`.
  Without dependencies the rule and its words are today's. The blocks are read without
  their comments, as the Rust compiler reads them (2026-12-19, zstd's u-zstd_common: a `///`
  line above a declaration got the answer refused): `//` and doc comments end at the line,
  block comments nest, and a `//` or `/*` inside a string, raw string or character literal
  is no comment. Text whose comments cannot be read with certainty (a comment or string
  never closed) is read as it is, comments and all, as before. The words refused anywhere
  in the Rust are still looked for in comments too.
- **A stream it is handed (2026-12-10).** For a unit whose C calls a C stream-reading
  function (`fread`, `fgetc`, `getc`, `fgets`, `ungetc`, `feof`, `ferror`, `clearerr`, the
  list `STDIO_STREAM_READ_FNS`), with or without the file grant, `src/ffi.rs` may also
  declare those eight, and its prompt has a `[STREAMS]` section saying so; `fopen` and the
  `stdin` variable stay refused, and the refusal names them as `the C stream-reading
  functions (<names>)` beside what else is allowed. None of the eight is in a capability
  class, so `capabilities` passes them.
- **What its C names (2026-12-09, later).** The functions allowed are `deps::nameable`'s:
  the dependencies' symbols and the unit's `uses_functions`, both by link name. A foreign
  block may also declare a `static` or `static mut` item whose name is in the unit's
  `uses_variables` (in the form the request gives: `extern "C" { pub static mut NAME:
  CType; }`); any other foreign static stays refused. When the unit has such variables the
  refusal names them: `… (<symbols>) or \`static\` items of the variables of other pieces
  its C uses (<names>)`, or, for a unit with no function to name, `src/ffi.rs: foreign
  \`extern { … }\` block declaring <item>, which is not a variable of another piece this
  unit's C uses — such a block may declare only \`static\` items of those variables
  (<names>)`. The Rust never defines such a variable: `symbol-set` refuses the export.
- **The import rule (`capabilities`).** An undefined symbol of the candidate's own archive
  members that is a public function the facts know in the program's C (not the unit's own)
  must be a symbol of a piece the unit depends on or in its `uses_functions`; otherwise
  `capabilities` fails with `calls <name>, which belongs to a piece it does not depend on`.
  One that is a variable the facts know another piece defines (a `global` record, not one
  of the unit's `variables`) must be in its `uses_variables`; otherwise `uses the variable
  <name>, which belongs to another piece and is not one its C uses`. Imports of libc and
  std are judged as before. Known gap: nothing checks a foreign static's Rust type against
  the C variable's type or size.
- **`symbol-set`** still reads defined symbols only (a candidate may not define a callee).
  A defined symbol shaped `anon.<hex>.<n>.llvm.<n>` — a constant LLVM promoted across the
  crate's codegen units — is not reported when `nm -m` shows it `private external` (macOS);
  on ELF, whose `nm` shows no visibility, the shape alone decides (a `#[no_mangle]` name
  cannot hold a dot and `export_name` is refused by the source rule check).
- **The prompt.** A migrate turn for a unit with dependencies gains the section `[FUNCTIONS
  OF OTHER PIECES YOU MAY CALL]`: a fixed paragraph, then the C prototypes of the callee
  functions the unit's C calls (the facts' resolved `call` refs from its include closure;
  each prototype is the facts' `symbol` record's signature; every dependency symbol when no
  such ref is recorded), fenced as the `[ABI CONTRACT]` lines are (`<abi_NONCE
  kind="callees" trust="untrusted">`). No other prompt changes, so recorded traces of leaves
  replay unchanged. A unit with `uses_functions` or `uses_variables` gains, after it, the
  section `[WHAT THIS PIECE'S C USES OF OTHER PIECES]`: for the functions a fixed paragraph
  and their C prototypes (`kind="used-functions"`; a renamed one under its built name); for
  the variables a fixed paragraph with the one form (`extern "C" { pub static mut NAME:
  CType; }` in `src/ffi.rs`, read or written only through `&raw const` / `&raw mut` inside
  `unsafe`, never defined) and one line per variable, `<the piece whose variables hold
  it>: <its C declaration>` (`kind="used-variables"`). A unit with neither list gets no
  such section, so its request is byte for byte what it was.
- **The piece holding `main`** (its plan symbols name `main`) moves last and is judged as the
  whole program, with no test program ("The program's start" below). Every other unit may
  move whatever it calls.
- **Pieces no test program can check** (2026-11-29). A pending unit that does not hold `main`,
  has no test program, has no test-program try in progress, and whose newest test-program try
  for the plan's `source_hash` (its `unit_source`; the newest by `step`) ended `blocked` with (since 2026-12-09) its `linked` equal to the pieces its test
  links under today's plan (a record without `linked` holds only while the test links no other
  piece; a plan whose links cannot be worked out binds nothing), and (since 2026-12-09) either
  at most one turn (the model's first answer: no check had refused anything) or its
  `driver_rules` equal to today's `DRIVER_RULES` (an answer given after refusals under older
  rules may have been about those rules), stays C: `migrate` refuses it before any request with `<id> stays in
  C for now: asked for its test program, the model answered that none can check it — nothing
  else is affected (to ask again: harness gen-driver <id> [--tool …] [--target …])`; harness-mcp's
  `stays_c` carries the same sentence. `gen-driver` is not refused. Nothing is recorded for it:
  a changed C, a plan that changes what its test links, or a test program written since makes
  it an ordinary piece again.
- **Renamed functions (2026-11-27).** A unit whose plan entry has `link_names` (a build flag
  that puts a prefix in front of its functions, lz4's `-DXXH_NAMESPACE=LZ4_`) is judged
  under the built names: `symbol-set` wants them exported; `driver-shape` lets the test
  program's object reference them and `symbols-called` wants each referenced (the test program
  includes the unit's header, compiled with the build's flags, so the source's spelling and
  the built one both compile to the built name; the source lint guards both spellings). A
  caller's source rule check allows the callee's built names, never its source names; the
  import rule knows a renamed function under both names, so importing it by its built name
  from a piece the unit does not depend on fails `capabilities`. The prompts: the unit's
  `[ABI CONTRACT]` shows its signatures and symbols under the built names, the callees'
  prototypes are shown under theirs, and each section with a renamed function gains one line
  `In this build these functions are named differently from the source; use the built
  names: XXH32 is LZ4_XXH32, …` (after the symbols block; in the callees section after its
  paragraph). A prompt with no renamed function is byte for byte what it was.
- **A build whose names the harness cannot follow.** `harness migrate` and `harness
  gen-driver` refuse, before anything is written or asked (exit 1), a unit that has
  `build_only` names or depends, transitively, on one that has: `error: <unit>'s build gives
  its functions names the harness cannot follow yet (<n> names the source does not have), so
  no question is posed`, or `error: <unit> calls <callee>, whose build gives its functions …`
  (no "invalid plan:": the plan is right). harness-llm refuses the same again, as an invalid
  plan, for every other caller (harness-mcp, the cockpit's chat).

# Tries set aside: `harness drop-try` (2026-11-28; additive)

A **waiting try** is an attempt record of either stage whose `outcome` is `in-progress`. The
request it waits on is read from its record (harness-core `waiting`), never "the newest
request without a response": in its own traces folder (`traces/` or `driver-traces/`, with
`chat/` under it for a `requester: chat` try), the one the record names (`awaiting`, 2026-12-22)
while it has no response. A record that names none: the request its id was derived from while that
one has no response; otherwise (a repair) the unanswered request there whose `[HISTORY]` is the
record's turns and that is no other waiting try's, the last by key of several. A request file with no waiting try behind it is nobody's: no
piece waits on it. A human try poses no request.

`harness drop-try <UNIT> [--attempt <ID>]` sets the unit's waiting tries aside, both stages
(`--attempt`: only that one). It takes the ledger's writer lock and refuses nothing else.

- `units/<id>/dropped/<attempt-id>/` — the try's record folder (`attempts/<id>/` or
  `driver-attempts/<id>/`) moved whole: `attempt.json`, its candidate, its verdicts. A second
  drop of the same id goes to `<attempt-id>-2/`, then `-3/`, …
- `units/<id>/dropped/<attempt-id>/unanswered/<key>.request.json` — the request it waited on.
- Nothing is deleted. The answered request/response pairs of its earlier turns stay in the
  traces folder (the record/replay store). An `attempts/` or `driver-attempts/` folder left
  empty is removed (a `driver-attempts/` folder marks a generated driver).
- No reader of tries or hand-offs looks under `dropped/`; `--adopt` deletes a dropped try's
  `candidate/target/` as it does an attempt's.
- Output, one line per try: `drop-try: <unit> — try <id> of its Rust|test program set aside in
  <ledger>/units/<unit>/dropped/<id> (<n> turns, its unanswered question with it)`, the last
  line ending `; the piece is no longer waiting` (or how many other tries still wait). Exit 0.
- Refusals (exit 1): `drop-try: <unit> has no try waiting — nothing to drop`; with
  `--attempt`, `drop-try: <unit> has no try <id> waiting — nothing to drop`; an unknown unit,
  as everywhere.
- A new `migrate` (or `gen-driver`) of the same piece afterwards, with the same question, is
  the same try (its id is derived from the question). Asked by hand-off, its answered turns
  replay from the traces at no cost and the question it waited on is posed again. With a model
  connected directly the try starts over and every turn is a new call, and an answer the
  dropped try kept (`not-judged.json`) is not judged any more. A changed question (other C,
  plan, model) is a new try with a question of its own.

# Many real inputs: `harness inputs check` (2026-12-13; additive)

The whole-program check runs three generated samples; this command runs the all-C program
and the program as it stands on many inputs, in every way the program is run, and compares
them. It changes no piece's status and no verdict: its only result is a report.

`harness inputs check [--target DIR] [--tool ID] [--allow-unsandboxed]` (and the global
`--json`) takes the ledger's writer lock.

- **Refusals** (exit 1, nothing built): the whole-program check is off — `inputs check: not
  run: the whole-program check is not configured for this target (<way out>)`, the way out of
  "Without `[oracle.whole_program]`" above (a mapped tool's: `harness project accept <id>
  --run-with=<flags>`; a hand-made target's: add the section to its `harness.toml`); no
  piece is in Rust (verified or merged, its crate present) — `inputs check: no piece is in
  Rust yet: the two programs would be the same — accept a piece's Rust first, then run this
  again`; every such piece's crate fails to build now — `inputs check: no piece's Rust builds
  now, so the two programs would be the same — verify the pieces to see why`. No facts: run
  `scan` first. Another writer: locked, as everywhere.
- **The two programs**, in `<ledger>/build/.inputs-check/` (gitignored scratch): `c/<name>`,
  the all-C program, built as the whole-program check builds `whole_c`; `m/<name>`, the
  program as it stands — the program's C files without those of every piece in Rust, and
  those pieces' staticlibs (each crate built as verify builds it; a crate that does not
  build is linked as its C, said in a line). Once the piece holding `main` is accepted, `m/<name>`
  is the program cargo builds from its crate, and every piece in it is Rust; the libraries are still
  built, for naming the piece below, and one that does not build is said as that (`<unit>'s Rust did
  not build as a library of its own this time; its Rust is in the program cargo built`, since
  2026-12-24; before, that its C was used, which was not so). Where cargo does not build that program,
  the line is `<unit>'s Rust does not build now (verify it to see why)`. `<name>` is the program's run name (the
  features' `<build>/f/<name>`). When `m` does not link, that is the result: the report holds
  the linker's words (`mixed_link`, in the whole-program check's plain words), nothing is
  run, exit 10.
- **The ways** (`shapes`, at most 49; 33 before 2026-12-24): the whole-program flags followed by `{input}`, then
  every scenario of the features file with an input (`{input}` in its `args`, or a `stdin`), with
  its own `args`, `stdin`, `files`, `stdout` and `env`, in file order; those alike in all five are one way
  (each scenario named in its `from`; files are alike when they are written alike and hold the
  same bytes: two of one name and the same bytes in different folders make two ways, so that the
  report names both and a change of either is seen). A way with `stdin` gives each input on the program's
  standard input as a scenario does, and is shown with it: `-c (standard input from a pipe)`. One
  with `files` puts the same files beside every input: `-c (with a/x.dict in its folder)`,
  `-c (standard input from a pipe; with a/x.dict and the sample sample_rand.bin in its folder)`. An absent or unusable features file gives none
  of the scenarios'.
- **The inputs**, in this order, at most 2,000: the three built-in samples (`sample:text`,
  `sample:rand`, `sample:empty`); every regular file under `<ledger>/inputs/` (a folder the
  person makes; never created by the harness; at most 8 MiB each), any depth; every regular
  file under the project root, at most 1 MiB each, sorted by path. Both walks are harness-core's
  confined walk: a link is never followed nor taken, a folder whose name starts with `.` is
  skipped at any depth (inside `inputs/` too), and the root's walk skips `migration/`. Past
  2,000 the first 2,000 run and the rest are counted as left out; a file over its cap is
  counted as too large. Each input is read when its run comes, bounded and never through a
  link; one that cannot be read then is a skip. It is copied into each run's folder under
  its own file name (a name starting with `.` or `-`, or holding a control character or `/`,
  is made plain: `f` in front, other characters `_`); in a way with `files` a name that one of
  them has (capital and small letters the same) gets `f` in front too, until none has it, in the
  arguments as in the folder; in a way with `stdin` it is the program's
  standard input instead, and the folder holds the way's `files` alone.
- **The runs**: for every (way, input), in that order, the C program once and the program
  as it stands once, through the scenario runner (a fresh folder holding only the input,
  or not even that in a way with `stdin`, and the way's `files`, the scenario sandbox profile, both streams rewritten, the files left looked at), 10 seconds a
  run (a constant, not `[oracle] timeout_secs`), four at a time; the results are kept in
  (way, input) order whatever the scheduling. **Identical**: the same result as a scenario
  is judged (how it ended, stdout, stderr, the files it left, times aside); counted apart
  when both ended with a non-zero exit. **Skipped**, never a difference: the C run did not
  exit (`c-timed-out`, `c-crashed`, `c-overflow` — more output or files than the cap —
  `c-exec-failed`), the input could not be read (`input-unreadable`), one of the way's `files`
  cannot be used (`file-unusable`, every run of that way; since 2026-12-24), or, on a difference,
  a second C run differs from the first (`c-unstable`). **Different**: anything else.
- **Naming the piece**, for the first difference only: for each piece in Rust, in the plan's
  order, at most 40, the program as it stands is built again with that piece's C in place
  of its Rust (`s/<name>`) and run on the differing (way, input); `goes-away` when its result
  is the C program's, `stays` when not, `does-not-link`. When cargo
  built the program (the piece holding `main` accepted), that piece is tried first: the program with
  the C `main` and every piece's library. **No piece is tried or named** when cargo built the program
  and a piece in Rust did not build as a library of its own (since 2026-12-24): each of those trial
  programs would hold that piece's C, so its fault would go away with the C `main` and be laid on it.
  The report then lists such pieces in `no_library`, and the summary line says why no piece is named.
- **Watching** (*since 2026-12-23*), once the report below is written: which of the C's
  functions some of the same runs run. The copy of the C that `features map` builds, in which
  each function notes that it ran, is built in `<ledger>/build/.inputs-watched/` and run on the
  first 200 of the check's inputs at most (`harness_core::program::MAX_REAL_INPUTS`, the choice
  the check of the program's start makes: the judge's three samples, the person's files, the
  project's), in every way, four at a time, 10 seconds a run. The C program is run first, and
  where it cannot be used (as in the comparison) the copy is not run. A run counts when the copy
  then ended by itself, did as the C program did, and its notes can be read; the others are
  counted apart, each for its reason. Where the copy did otherwise, the C program is run once
  more, as in the comparison: when it differs from itself the reason is that (`c-unstable`). It compares no Rust and changes nothing above: not the report,
  not a count, not the exit code, not what makes any record current. The files are the
  comparison's own, listed and digested once, before its first run: when one of those that are
  watched came, went or changed since, nothing is watched, and the record says so (of the files
  after the first 200 nothing is looked at). Nothing is watched when
  the program as it stands does not link (nothing was run). What cannot be done (the copy does
  not build, the scan is behind the C) is written in the record,
  `<ledger>/features/real-inputs.json` below, and said on the screen; no error of it but an interrupt ends
  the command, and what the comparison came to is on the screen before it begins.
- **Output**: progress lines (`inputs check: building …`, `inputs check: 1,200 of 17,825
  runs` every ten seconds), the left-out and too-large counts, each kept difference with a
  short excerpt of each side, each piece tried, `inputs check: wrote <ledger>/inputs-check.json`,
  and one summary line: `inputs check: 17,825 runs (713 inputs, 25 ways): the Rust
  program and the C program agree on every one that could be compared (412 ended with an error
  on both sides; 3 skipped: the C program did not finish in 10 s)` (`agree on every one` when none
  was skipped), or `inputs check: 3 of 17,825 runs
  differ. First: -t xml on test/spec.txt (stdout differs at byte 1,204). It goes away when
  u-xml is C again.` (`It stays whichever one piece is C again.` when no single piece's C
  makes it go away; `Which piece is behind the first
  difference could not be found: u-xml's Rust did not build as a library of its own, so the trial
  programs that look for it would hold u-xml's C. Verify u-xml, or run the check again.` when no piece
  was tried for that reason). When every run agreed and, for a way, every input gave the C program the
  same result (`one_result`: exit code, stdout, stderr and the files left), one more line follows
  the summary (`harness_core::inputs_check::one_result_remark`): `inputs check: every input gave the same
  output: this program does not seem to read its input, so these runs show one behaviour, not
  229` (for several ways: `in each way it was run, …, so these runs show 2 behaviours, not
  2,000`; for some of them: `run with -9, every input gave the same output: the program does not
  seem to read its input that way`). The cockpit's Inputs View says the same, and the export's
  README adds it to the real-inputs row. All of this is said before anything is watched. Last,
  after the watching's own progress lines, at most two lines on the watched runs, from their
  record and the features map as the export's README reads them, the pieces those in Rust:
  `inputs check: watched 4,998 of the 17,825 runs: they were seen to run 310 functions of the C, 12 of
  which no scenario ran; the scenarios and these runs together were seen to run 325 functions` (`; 2 more were
  chosen and do not count as watched (2 because the C program did not finish in 10 s)`; `(what the scenarios run is not recorded:
  <why>)` without a current map) and `inputs check: no scenario and none of the 4,998 watched runs was
  seen to run a function in the own files of 2 pieces in Rust: u-a, u-b` (at most five names, then `and N more`);
  or `inputs check: which of the C's functions these runs run could not be watched: <why>`; or
  `… is not recorded: <why>` when no record could be made or written; or `… is recorded, and cannot
  be told here: <why>` when runs were watched and the plan, say, cannot be read then.
  **Exit** 0 when no run differed; 10 (a red verify's code) when one did
  or the program as it stands does not link; 1 for a refusal or a harness error.
- **Events** (`--json`): `inputs-progress` `{done, of}` (at the start, every two seconds,
  at the end); `inputs-check` `{runs, identical, identical_both_error, skipped, different,
  linked, path}` once the report is written; every line above as a `message`.

## `<ledger>/inputs-check.json` (`ruharness-inputs-check` v1, written by `inputs check`)

Written atomically (a temp file renamed over it), pretty JSON, replaced by each run.

| Field | What |
|---|---|
| `schema`, `schema_version` | `ruharness-inputs-check`, `1` (a newer version is not read) |
| `ran_at` | when it ran, `YYYY-MM-DDTHH:MM:SSZ` |
| `programs` | `{c, mixed}`: the blake3 of each program's bytes right after its build; `mixed` null when it did not link |
| `pieces` | `[{unit, rust, in_use}]`, the pieces in Rust in the plan's order: the crate digest (as `harness_core::inputs_check::pieces_now` gives it, taken after the builds) and what the program holds of it (`rust`, or `c` when its crate did not build and its C was linked); the piece holding `main` is listed once accepted, and the program is then the one cargo builds: every piece is `rust`, and `c` stands there only where cargo did not build the program (`mixed_link`). In a report of an older version (this was mended on 2026-12-24), `c` beside a listed `main` and a null `mixed_link` says only that the piece did not build as a library of its own: its Rust was in the program that ran, and the summary counted it as C |
| `mixed_link` | the linker's words when the program as it stands does not link, else null |
| `run_timeout_secs` | `10` |
| `shapes` | `[{args, stdout, stdin, files, env, from, one_result, counts}]`: `args` with `{input}`; `stdout` `pipe` or `file`; `stdin` `file` or `pipe` where the input was given on the program's standard input (`args` then has no `{input}`; absent otherwise, 2026-12-24, no version bump: an older harness reads the report and shows the way without it); `files` `[{file, hash}]`, those put beside each input, in the order of their names in the folder: `file` as the features file writes it, `hash` the blake3 of the bytes the runs were given, absent when it could not be used and nothing was run: such a way is listed for its skipped runs, and is counted as `not run` wherever the ways are counted or told (`Shape::was_run`) (absent when there are none, 2026-12-24, no version bump: an older harness reads the report and shows the way without them); `env` the variables its scenario sets (absent when none, 2026-12-21; a scenario with the same arguments and other variables is a way of its own); `from` `whole-program` and/or `feature/scenario`; `one_result` (optional, 2026-12-23, no version bump): `true` when more than one input was run this way, every one of them was compared (none skipped) and every one gave the C program the same exit code, stdout, stderr and files left beyond its input (names and bytes), `false` otherwise; absent when not known (nothing run, or an older report), which is never read as `true`. It takes the place of `one_output` (2026-12-14), which was made from stdout and the exit code alone and so was `true` of a program that writes its answer to a file: a report that holds the old mark still loads, the mark is not read, and nothing is said of it until the check runs again; `counts` (optional, 2026-12-23, no version bump): this way's own runs, `{runs, identical, identical_both_error, skipped, different}`, `skipped` whatever the reason; absent in an older report, whose README then gives the totals only |
| `shapes_left_out` | ways from the features past 49 (33 before 2026-12-24) |
| `counts` | `inputs_found` (not too large, samples included), `inputs_run`, `inputs_left_out`, `inputs_too_large`, `inputs_count_stopped` (a walk stopped counting at 100,000 files: the counts are lower bounds), `runs` (ways × inputs run), `identical`, `identical_both_error`, `skipped` (`{reason: n}`, the tokens above), `different` |
| `differences` | the first 20 in (way, input) order: `{shape, args, input, parts}`; `shape` an index into `shapes`; `input` as a person recognises it (`sample:text`, or the path under the project root); `parts` `[{what, offset, c, rust}]` — `what` `end` (how the runs ended, in words: `exit 0`, `signal 11`, `a time-out after 10 s`, …), `stdout`, `stderr` (`offset` the first differing byte as a person counts the output; `c` and `rust` at most 64 bytes around it, printable, `…` where cut, other bytes as `\n`, `\t`, `\\`, `\xNN`) or `files` (the files each left, in the judge's words, in `c`) |
| `named` | null when nothing differed, or when `no_library` says why no piece was tried; else `{tried: [{unit, outcome}], goes_away_with: [unit], not_tried}` (`outcome` `goes-away`, `stays` or `does-not-link`; `not_tried` the pieces in Rust past 40) |
| `no_library` | (since 2026-12-24; additive, absent when empty) why a difference has no `named`: the pieces in Rust, in the plan's order, that did not build as a library of their own while cargo built the program. A report of an older version has no such field and may name the piece holding `main` for another piece's fault: that can be so where `named.goes_away_with` is that piece and another of its `pieces` has `in_use` `c`; whether it is so, the report does not say (`harness_core::inputs_check::name_may_be_wrong`). The cockpit then does not repeat that name, says why, and offers the check again |
| `plan_pieces` | (since 2026-12-19; additive, omitted when absent) how many pieces the plan held when it ran. When fewer of the report's `pieces` are in use as Rust, the summary names what it compared: `inputs check: 20 runs (10 inputs, 1 way): the program as it stands (3 of 30 pieces in Rust) and the all-C program agree on every one`, or `inputs check: 2 of 20 runs differ between the program as it stands (3 of 30 pieces in Rust) and the all-C program.` The program is called the Rust program, in the words above, only when no piece of it stayed C (`stay_c` below too). A report without `plan_pieces` keeps the words above, unless one of its own `pieces` was in use as `c`: then it says `the program as it stands and the all-C program` |
| `stay_c` | (since 2026-12-25; additive, omitted when 0) how many more pieces stayed C when it ran, outside `plan_pieces`: the pieces set aside and those no test program can check, less the units that are no piece of the program any more, as `build --to` and `own-tests` count them. The summary, and the cockpit's card, then never say the Rust program: `the program as it stands (30 of 30 pieces in Rust; 1 more stays C) and the all-C program agree on every one`. A report written before 2026-12-25 has no such count, and reads as if none stayed C: where every piece `plan_pieces` counts was in Rust and another stayed C, it is still called the Rust program, until the next `inputs check` writes the report again |

**Out of date.** `harness_core::inputs_check::state(root, report, pieces_now)`: `None` without a
report; `Fresh` when its `pieces` (unit and `rust`, in order) are exactly the pieces in Rust
now with their crate digests (`harness_core::inputs_check::pieces_now`, the piece holding `main` included); `OutOfDate` when a
piece's Rust changed, a piece came into Rust or left it, or the plan's order put them in another
order (`harness_core::inputs_check::since` counts which); `OtherFiles` when the pieces are the
same and a file in the `files` of one of its `shapes`, read again where it lies in the project,
has not the `hash` it had there (gone counts too, and a file without a `hash` that can be used now).
A report without `files` is held to the pieces alone. A change to the C alone does not
make it out of date (the report records the C program's bytes, not its sources).

## `<ledger>/features/real-inputs.json` (`ruharness-real-inputs-watched` v1, written by `inputs check`)

*Since 2026-12-23.* Which of the C's functions the watched runs run (`harness_core::watched`). Written
atomically, pretty JSON, replaced by each run that watches. A file of its own, not a field of the
report, and in the folder of the features map: a version of the tool that does not know it reads
the report as before, while a file it does not know directly inside `migration/` would make it
refuse the whole ledger ("The ledger's fixed names"); and a damaged one takes nothing from the
report. It gates nothing; the export's README and the check's last lines read it.

| Field | What |
|---|---|
| `schema`, `schema_version` | `ruharness-real-inputs-watched`, `1` |
| `ran_at` | when the watching began, `YYYY-MM-DDTHH:MM:SSZ`; the README dates the runs by `of.ran_at` |
| `made_from` | `{facts, program, name, platform, probe, forms, at_most, files}`: `facts`, `program`, `platform` and `probe` as in `features/map.json`'s `inputs`; `name` the name the program runs under (`harness_core::features::program_name`), which a program can look at; `forms` the ways, as in the report's `shapes`, without their counts; `at_most` how many of the inputs were taken (200, or fewer when the check itself was cut shorter); `files` the blake3 of their names and bytes, in order |
| `of` | `{ran_at, runs, files}` of the comparison they were chosen from, `ran_at` as in its report |
| `run_timeout_secs` | the seconds each run was given, `10`; the reasons in words name it |
| `files` | how many files the watched runs were chosen on, in every form: those of `watched` and `not_counted` together |
| `could_not` | why nothing could be watched, at most 600 characters; every count is then 0 (absent otherwise) |
| `watched` | the runs that count |
| `not_counted` | `{reason: n}`, the rest: `c-timed-out`, `c-crashed`, `c-overflow`, `c-exec-failed`, `c-unstable`, `input-unreadable`, `file-unusable` (as in the report); `copy-timed-out`, `copy-crashed`, `copy-overflow`, `copy-exec-failed` (the C program ended, and the copy did not); `copy-differs` (the copy did otherwise than the C program); `no-notes`; absent when none. `watched` and these add up to `files` × `forms`; a record of which they do not is not read |
| `functions` | `[[file, id]]`, sorted: the functions that ran in one of the `watched` runs, named as the features map names them |
| `unwatched` | `[[file, id]]` that could not be watched |

**It holds** while what it was made from is as it is today (`MadeFrom::changed` names what is
not: the program's C, or how it is built, the scan, the program's name, the kind of computer, the way
the tool notes what runs, the forms of the command, a file beside the input in one of them, its bytes
or where it lies (`a file that stands beside the input changed`, when nothing else of the forms did), the files; a scenario renamed, or put in another place, changes nothing), **and
only beside the report it was made with**: `inputs-check.json` is there, can be read, is not out of
date (above), holds runs, and has the three of `of` as its `ran_at` and its counts of runs and of
files run. So a piece is told as reached by a
watched run only where a report that counts compared those very runs. One that no longer holds is told as
older, with its date and why (`NoLonger`: what changed since; no report is here; what changed since the
report; it came with the project, or is not known to have been made here; it could not be read; it is of another run of the check, and no record of
watched runs of that one is here), and counted nowhere. One with `could_not` is told as a try that
came to nothing, with its date, why, and what of `made_from` changed since, whatever became of the
report. The compiler is no part of what this record or the features map is held to: another one
leaves both as they are.

## Writer table additions

| File | Writer |
|---|---|
| `<ledger>/inputs/**` | a person (or a chat); never the harness |
| `<ledger>/inputs-check.json` | `inputs check` |
| `<ledger>/features/real-inputs.json` | `inputs check` |
| `<ledger>/build/.inputs-check/**`, `<ledger>/build/.inputs-watched/**` (gitignored) | `inputs check` |
| `units/<id>/<crate>/target/**`, `Cargo.lock` | `inputs check` (builds, as verify's) |

## The program's start: `[unit.oracle] kind = "program-differential"`

The piece holding `main` (its `symbols` include `main`) is judged as the program, never
through a test program. Its oracle table:

```toml
[unit.oracle]
kind = "program-differential"
rust_crate = "u_main_rs"          # the unit id, `-` as `_`, then `_rs`
replaces = ["src/two/main.c"]
```

No `driver`. `harness_core::program::oracle_entries` gives these entries. The kind is refused
on a piece that does not hold `main` (`… does not hold the program's main …`), and
`c-abi-differential` is refused on the piece that does (`… holds the program's main …`),
both before anything is built.

**The program crate**, `units/<id>/<rust_crate>/` (a candidate's at
`units/<id>/attempts/<attempt>/candidate/`):

| File | Writer |
|---|---|
| `Cargo.toml` | the harness, fresh before every cargo run (written only when it differs): `[[bin]] name` = the program's name, one path dependency per accepted piece except `main` in the plan's order, paths relative to the crate's folder, `panic = "abort"`, its own `[workspace]` |
| `src/main.rs` | the harness, fresh likewise: `#![no_main]`, `mod logic; mod ffi;` (and `mod tables;` when the piece's C carries tables), one `use <piece crate> as _;` per piece |
| `src/tables.rs` | the harness, only when the C carries tables |
| `src/sys.rs` | the harness, only when the person allowed the piece something that module serves (`getenv`, `signal`, `raise`, 2026-12-21); `src/main.rs` then has `mod sys;` after `mod ffi;` |
| `src/logic.rs`, `src/ffi.rs` | the model, or a person by hand; `ffi.rs` exports `main` C-shaped (`#[no_mangle] extern "C" fn main(argc, argv) -> c_int`) |
| `Cargo.lock`, `target/**` | cargo, during `verify` and `inputs check` |

Any other file or folder in the crate, or a link, refuses the cargo run, in words naming it.
Every piece crate it depends on is checked as `verify` checks a piece's crate first.

**`harness verify <main unit>`.** Refused, before anything is built, when the whole-program
check is not configured, when a piece of the plan is not yet accepted
(`u-main moves last: these pieces are still C: a, b, c, d, e and 3 more`, then for a set-aside
unit that is a piece still why it stands still and what to do), when the scan or the plan is out
of date, or when the crate folder or one of its two model-written files is missing. Then `cargo build --release --offline`
in the tool sandbox (writes only this crate's `target/` and `Cargo.lock`; no C is compiled
for it, the system's `cc` only links), the binary `target/release/<program name>`. A build
that fails is one red `rust-build` check. Else the checks, in order:
`whole-program:<sample>` (three), `feature:<feature>/<scenario>` (each scenario), and one
`real-inputs` check: the samples, `<ledger>/inputs/` and the project's files as
`inputs check` gathers them, at most 200 inputs, every way; passes when no run differs; its
detail the summary line and the first three differences with both sides, at most 8 KiB.
There is no `symbol-set`, `capabilities`, `driver-shape`, `differential-driver`,
`sanitizers` or `boundary` check for this piece. The verdict: `driver` empty, `rust_crate`
the crate's digest, `dependencies` every accepted piece in Rust with its digest.

**`harness migrate <main unit>`** (2026-12-13). Refused before any request, in this order,
each in one sentence with the way out: the whole-program check not configured (`<id> cannot
move yet: it is judged as the whole program, and the whole-program check is not configured
for this target (<way out>)`, the way out of "Without `[oracle.whole_program]`" above); a
piece still C
(the `moves last` sentence above); a scan that is out of date; then the refusals every piece has (unfollowed names, what
the rules cannot grant). It asks for no test program. With no `[unit.oracle]` yet, migrate
writes `oracle_entries` into the plan (never under `replay`); a table naming a `driver`, or
of kind `c-abi-differential`, is refused in the `… holds the program's main …` words.
`harness gen-driver <main unit>` is refused after its usual first checks: `<id> has no test
program: it is judged as the whole program — migrate it`.

The request has the sections every unit's has (unit, ABI contract, hazards, tables, the
functions of other pieces it calls, used names, helpers, C source) and `[PROGRAM]` in place
of `[ORACLE]`, `[STDOUT]`, `[FILES]` and `[STREAMS]`; it shows the crate's root as the harness
writes it. The system prompt is the same; the rules of it that do not hold for this piece are
named in `[PROGRAM]`. Its own deny scan: `std::fs`, `std::process::exit` and (as for every
piece, since 2026-12-16) `std::process::abort` are allowed, the
rest of `std::process`, `std::net` and `std::env` are not, and the one foreign `extern "C"`
block may declare only the other pieces' functions.

**Its attempt record** is an ordinary migrate record (`attempt.json`, schema 2) with:

| Field | For the piece holding `main` |
|---|---|
| `driver` | `""` (`harness_core::program::NO_DRIVER_DIGEST`): there is no test program, and a `driver.c` lying in its folder is never read. The id is `attempt_id_with(unit, unit_source, "", …)`; an ordinary piece always binds its driver's digest, never empty, so its ids are unchanged |
| `candidate_digest` | the crate's closed file list without `Cargo.toml` and `src/main.rs` (`harness_core::program::candidate_digest`): both are the harness's, and the manifest's paths to the pieces depend on where the crate stands, so the digest holds for the candidate, its replay copy and the accepted crate alike |
| `candidate/` | `Cargo.toml` and `src/main.rs` as the harness writes them for that place, `src/logic.rs`, `src/ffi.rs`, `src/tables.rs` when the harness carries tables; `src/sys.rs` when the person allowed what it serves; no `src/lib.rs` |

The candidate's judge is `verify` above, its package named by the plan's `rust_crate`. A red
verdict's failed checks (`rust-build`, `whole-program:*`, `feature:*`, `real-inputs`) are the
repair's evidence, bounded as for every piece, with the same retry budget. **`harness promote
<main unit> <attempt>`** works as for any piece (no driver to bind; the oracle chosen by the
kind): the candidate copied to `units/<id>/<rust_crate>/`, the harness's files written for
that place, judged there; green sets `verified` and the attempt's `promoted`. `--promote` on
migrate, `drop-try`, the answer flow, steer and retry work the same. `harness override` of
the piece takes `src/logic.rs` and `src/ffi.rs`; the edit's `Cargo.toml` and `src/main.rs`
are the harness's and never used; a `src/lib.rs` is refused.

**Elsewhere.** An accepted piece holding `main` is never linked into another piece's build
(its C `main` is used): `verify` of any other piece, the features, `features map`,
`perf`. `inputs check` with it accepted compares the cargo-built program with the C one,
lists it among `pieces`, and on a difference first tries the program with the C `main`
and every piece's Rust: when that agrees with the C, the piece holding `main` is named;
else each piece's C is put back in turn, with the C `main`.

## Writer table additions

| File | Writer |
|---|---|
| `units/<main unit>/<crate>/Cargo.toml`, `src/main.rs`, `src/tables.rs` | `verify` and `inputs check` (the harness, never the model) |
| `units/<main unit>/<crate>/src/logic.rs`, `src/ffi.rs` | `migrate` / `promote` (the model's answer), or a person |
| `units/<main unit>/attempts/<id>/candidate/**` | `migrate` (its `Cargo.toml` and `src/main.rs` the harness's) |
| `units/<main unit>/<crate>/target/**`, `Cargo.lock` | `verify`, `inputs check` |

## `harness export` (the folder the person is handed)

```
harness export [--to <dir>] [--name <program name>] [--target …] [--tool …] [--json] [--allow-unsandboxed]
```

Once every piece of the tool and its piece holding `main` are in Rust, writes the program as a
cargo workspace of its own into `<dir>`, outside the project. It changes nothing in the project
or its ledger but its scratch folder, `<ledger>/build/.export/` (emptied first), and, once the
folder is written, its record `<ledger>/export.json` (below).

**What it remembers.** Without `--to`, the record's `to` is the folder, as long as that folder
is still there with this program's marker; with no record it is refused before anything else
is read: `export: say where to write the program: --to <folder>, for example --to <the project
folder's parent>/<its name>-rust`; and with a record whose folder is gone (deleted, moved, or
written on another computer: the ledger travels with the project) it is refused too, `export:
the folder the program was written to is no longer there (<to>): say where to write it now:
--to <folder>`, so a record alone never decides where files are written. A record written
before the person adopted the folder (it came with a copy) is refused even when its folder is
there, since that folder is the original's: `export: the program was written to <to> on
another computer, before you adopted this folder: say where to write it here: --to <folder>`.
Without `--name`,
the record's `name`, else the stem rule below. An explicit `--to` or `--name` always wins, and the export's
new record replaces the old.

**Refused, nothing built or written** (exit 1, one sentence with the way out):
- no piece holds `main`, or it is not `program-differential`; a piece still C (in
  `still_c_refusal`'s words); the piece holding `main` not accepted; the whole-program check
  not configured;
- a piece behind: its verdict missing, red or out of date (the staleness `state status` reads),
  its status contradicting it, or one `verify --behind` would re-check —
  `re-check first: a, b, c, d, e and 3 more are behind …`;
- the scan or the plan is out of date (`facts.jsonl is stale: …`, `plan.toml is stale: …`, "What
  finishes the program asks on today's scan and today's plan" above);
- the name: `--name`, else the record's, else the stem of the file holding `main`, refused
  when that is `main`
  (`the program's name is not known: main.c does not say it. Give it with --name, for example
  --name cmark`); a name is an ASCII letter, then letters, digits, `-`, `_`, at most 64 bytes,
  none of Rust's keywords, cargo's own names (`test`, `std`, `core`, `alloc`, `proc_macro`,
  `build`, `deps`, `examples`, `incremental`), `target`, `pieces`, `main`, or Windows' device
  names (case and `-`/`_` ignored); not a piece's crate name (cargo's comparison), not a
  licence file's name;
- `<dir>`: inside the project, holding it, a link, a file, not empty (`.DS_Store` aside)
  without a readable marker, or holding a file the earlier export did not list where this one
  writes (or a non-folder where it needs a folder), named.

**The layout** (every text the harness writes is `harness_core::export`'s):

| File | What |
|---|---|
| `Cargo.toml` | `[workspace] members = ["<name>", "pieces/*"]`, `resolver = "2"`, `[profile.release] panic = "abort"` |
| `README.md` | plain words, short: what it is, build and run, what was checked (`As the tool's records stood on YYYY-MM-DD UTC, when this file was written.`, the export's day and not that of a check; a table: a row for each piece against its C (`45 of 45 pieces, the program's start not counted`: the export needs the start in Rust and names it apart, and a row on own tests counts it), for the whole program on the samples (and scenarios), for the check on real inputs, and for each suite of the project's own tests, below; the scenarios counted are those compared (`1 of 2 scenarios` when one was not)), How far the checks reach (below), Worth knowing (one entry a piece, its folder with all that is said of it under it: the notes from `harness_core::worth_knowing`, a newest check with no verdict, a test program whose strength is not known, and what the writers of its Rust and its test program said they had to guess, each as code, closed once by `What a writer said is its own word: no check looked at it.`; then, once, what the judge cannot see, when a note asks for that sentence; then, when the program has C files no piece holds, how many, the first five and why (`program::held_by_no_piece`); then what the translation is and is not), the pieces and their C files, the licence |
| licence files | each regular file of the project's root whose name starts (ASCII, case ignored) with `LICENSE`, `LICENCE`, `COPYING` or `NOTICE`, at most 1 MiB, byte for byte |
| `<name>/Cargo.toml` | package and `[[bin]]` named `<name>`, version `0.1.0`, edition 2021, `path = "src/main.rs"`, one `<crate> = { path = "../pieces/<crate>" }` per piece in the plan's order |
| `<name>/src/main.rs` | `harness_core::program::root_text` |
| `<name>/src/logic.rs`, `ffi.rs` (and `tables.rs`) | byte for byte from the accepted program crate |
| `pieces/<crate>/Cargo.toml` | the piece's own `[package]` (name, version, edition as given), `[lib] crate-type = ["rlib"]`, and, only for a crate name with a capital letter (`u_cJSON_rs`), `[lints.rust] non_snake_case = "allow"` so cargo does not warn of the name on every build; nothing else |
| `pieces/<crate>/src/*.rs` | byte for byte from the accepted piece's crate |
| `.ruharness-export` | the marker |

No `target/`, no `Cargo.lock`, nothing else of the ledger.

**The rows on real inputs and on the project's own tests** say what `state status` says of each check at
that moment ("What the status says of the two checks of the whole program"), and are made of the same
parts (`harness_core::status::Said`), without the command or the path a line ends with. A row on real
inputs that are of what is there now is the result alone (`5,784 runs: 723 files, 3 of them the judge's
own samples, in 8 forms, all agree`; `no run could be compared`), and, where the record marks accepted
pieces as C, the status's words on them after it (`…, all agree, without the Rust of u-buffer`; `…,
perhaps without the Rust of u-buffer` of an older report that leaves it open): the day and how much of
that program was Rust stand in the section below. Of the own tests there is a row for each line of the
status, in its order, the suite's name in the first cell (``The project's own tests, suite `cli` ``,
`passes (2026-12-20 UTC; 9 of 9 pieces in Rust); the pieces' Rust is the same since`). Without a report:
`no report of it is here`, `no report of them is here`. On both checks a ✓ stands only for a result that
was made on this computer, of the pieces' Rust, and the suite's text or the files beside the inputs, as
they are now, that compared or ran something and found nothing, and whose record does not say, nor leave
open, that an accepted piece's C was in the program. So a report that came with the project, or is not
known to have been made here, has none, and what it found is not told. A report on real inputs that does
not say how many pieces the plan held (one written before 2026-12-19, say) can have a ✓ all the same: the
section below then gives its day, and not how much of that program was Rust.

**How far the checks reach** (a section of the README; the words are `harness_core::reach`'s, the
records are read by harness-oracle's `reach`). `Worth knowing` claims nothing of what was compared:
it says `It is meant as a faithful translation of the C. "How far the checks reach", above, says what
was compared with the C and what was found.`, whatever the records hold. When a difference from the C
is on record, one sentence more says that at least one check found one and that the section tells of
it. A finding of own tests has a sentence of its own, for a command that did not end with 0 is no output
that was compared: `At least one suite of the project's own tests passed with the C and did not pass with
the Rust that is here or an earlier one, which a test that does not end the same way every time can bring
about too: that section tells of it.` (one sentence after the other where both are so). One function decides which are on record, `harness_core::reach::differences`: the current report
on real inputs, an older one, a suite of the project's own tests that did not pass with the Rust (either
only when it was made here), the program's rows of the speed record and the single pieces'
(`behaves-differently`, a run of the program that ended otherwise than the C, `found_before`), and what
checks saw the Rust in use do otherwise from run to run. The line `harness export` ends with reads
the same function and nothing else. It gives the counts of a report on real inputs that is of what is there
now, and where none of its runs could be compared it says that after them (`…, 12 skipped, so no run could be
compared`). Each paragraph comes from the records named here. One
that is missing, one that does not hold for the program as it stands and one that cannot be read
are three things, said in three ways; none of them stops the export:

| Paragraph | Record | When it is missing, does not hold or cannot be read |
|---|---|---|
| The runs of the whole program: the three samples and each scenario compared, as typed (`LEVEL=9 name --best sample_rand.bin`, `(output to a file)`; `name -c < sample_text.txt` and `cat sample_text.txt \| name -c` where the scenario has a `stdin`; its `files` after the line, never in it: ``(output to a file; with `d/x.dict` in its folder)``) | the features file and the checks of the start's last verdict: a scenario counts as compared when that verdict holds its passed `feature:<f>/<s>` check, made under today's features file; `A way of calling the program that is neither listed here nor among the forms below was not compared in any run counted here.` (`that is not listed here` when no form is below); when the start's last check ran real inputs and is not of today's features file, `The last check of the program's start may have run others: it tells how many ways it ran, and not which.` | `No scenario is described for this program.`, and that as far as the records here tell only the three samples were run (beside the runs on real inputs, when there are any; and with a row of the program in the record of the speed, whatever it came to and however old, that the speed measure may have run the program too; and the same of the project's own tests, with a suite's result on record, whatever that came to and wherever it was made; and of a check on many real inputs that is not counted here, one from elsewhere or an older one that counted runs: `(the check on many real inputs, the speed measure and the project's own tests, all told of below, may have run the program too)`); one described and not compared is listed apart with why, and with `this form of the command was run on real inputs, told of below` when it was (`… on real inputs when the program's start was last checked` when only that check is known to have run it); a features file that cannot be read is said to be, and why |
| The real inputs: runs, files (the judge's three samples among them, and said to be), forms, runs that ended with the same error on both sides, what was skipped or left out, its day, how many pieces were in Rust and whose C was in that program all the same (the status's words), that the C or the scenarios may have changed since (only the pieces' Rust makes the report current, and the files it put beside the inputs, which it then says), and the forms: a table with each one's runs when every form has its `counts` and they add up to the report's, else a list of them without counts, and why. A form with a file that could not be used is told as not run, here and in the line `export` ends with: `in 2 forms of the command, 1 of them not run`; in the README's row `in 2 forms, 1 of them not run`; in the table `not run (6 skipped)` in place of its runs; in the list `: not run, a file to stand beside the input could not be used` after it | `inputs-check.json` | `No report of the check of the whole program on many real inputs is here.`; `The check of the whole program on many real inputs: ` and what the status says: of an older one, that its result does not count for the program as it stands; of one that came with the project or is not known to have been made here, that nothing of it is counted, and what "this project" and "this computer" are; of one that made no run, that; `There is a record of the check … and it could not be read (<file>).` |
| The project's own tests: each suite by its name with what the status says of it, never the text of a command; then, once, what a pass means and does not, that the file of suites was made for the tool and need not name every test the project has, and that a finding can come from a test that does not end the same way every time | `own-tests/report.json`, `own-tests/suites.toml` | left out when neither is there; with a file and no report, `No report of them is here.` and the suites' names; of a report that cannot be read, the status's words |
| How much of the C the scenarios run: functions run of those that could be watched, and beside them what the watched runs on real inputs ran: how many of the runs that check counted (its `counts.runs`, those among them that a missing file kept from being made: `Of the 12 runs that harness inputs check counted on <date> UTC, …`, never `made`) were chosen to be watched, on how many files, how many of them count and why the others do not, how many functions those that count were seen to run (without a current map, of how many in the program's C that could be watched), how many of those the features map could watch and no scenario ran, of how many it is not known because the map could not watch them, and how many were seen to run by either; that this compares nothing, and which two paragraphs tell what was compared. Then the pieces of which no scenario was seen to run a function: those a watched run reaches; those that neither reaches, with the number of watched runs, that as far as the records tell only their test programs checked them, and of which other runs it is not known what they ran (those that check counted beside the ones that count as watched, `6 other runs counted by that check`, those on real inputs in the last check of the program's start, any of a speed measure, when a row of one is on record, the program's or a piece's, and any of the project's own tests, when a suite's result is on record); those with some functions that could not be watched. Where the watched runs tell nothing, the pieces no scenario runs, and that whether one of the judge's three samples, or a run on a real input or any of the speed measure or of the project's own tests where one is on record, reaches them is not recorded (not known, when a record is there that cannot be read or is older). And, apart, the pieces with no function in their own files that the tool could watch (a function in a header is not looked for) | `features/map.json` and `features/real-inputs.json`, each when current (the second only beside the report of its own runs, as the paragraph above reads it); the functions are the facts', of the program's own files; where the two disagree on what could be watched, a piece is told as not known | the map: `Not recorded: <why>.`, and no list of pieces while a scenario's record is not `complete` or its probed run differs; without a map, the pieces that no watched run reaches, with `Whether a scenario runs one is not recorded` when one is described. The watched runs: `Which of the C's functions run on real inputs is not recorded: harness inputs check, in the project's folder, records it.`; `There is a record of which of the C's functions ran on real inputs, and it could not be read (<file>). …`; `Runs on real inputs were watched on <date> UTC, to see which of the C's functions they run, and since then <what changed>: that record no longer holds, and nothing of it is counted here. …` with what it held (in place of `since then <what changed>`, when nothing did: `no report of the check on many real inputs is here`, `since the report of the check on many real inputs <what changed>`, `the report of the check on many real inputs came with this project`, `… is not known to have been made on this computer`, `… could not be read`, or `the report here of the check on many real inputs is of another run of it, and no record of watched runs of that one is here`); `Which of the C's functions run on real inputs is not recorded: when harness inputs check tried to watch such runs, on <date> UTC, it could not: <why>.`, then `Since then <what changed>.` when something did; `Which of the C's functions run on real inputs is not known: …` when none of the runs that were chosen counts |
| The program's start: no test program; its last check's `real-inputs` line, as stored; but `agree on every one (… skipped …)`, as versions before 2026-12-23 wrote it, reads `agree on every one that could be compared (…)` | the plan, the start's verdict | |
| The pieces' test programs: the rule applied, caught of counted, tried, places, the three weakest; `Not in these numbers:` the tries made after the rest in single functions (`drawn_on`) and the headers in which no mistake could be planted (`headers_left_out`), when there are any | `units/<id>/driver-validation.json` of each piece whose test program's check counts today | the piece is named: no measure that counts today, or written by a person and never measured |
| `unsafe` Rust: uses of the keyword in code, by kind of file | the files as written out | |
| Speed: every as-it-stands row, in one of the numbers said. `Measured beside the C on N workloads` counts the figures (`measured`) of the program as it stands; then the figures that are not, with why (how many pieces were measured as C, what changed since, or that it could not be worked out); then `The speed measure, in runs of its own, found a difference:` (`behaves-differently`; the program ran out of time where the C did not, `run-failed: timeout` without `failed_run`; a timed run of the program that ended otherwise than its first run, `failed_run.side` `other`), the workloads named; then `came to no figure:`, each reason in words, a run of the C that failed first; each of these says whether it is of the program as it stands. Then an earlier difference no later measure cleared (`found_before`), the later tries that came to no measure (`last_try`), by why, the workloads with a row of the C alone, and the command. `The program as it stands was not measured beside the C` when the record holds rows, and none of it | `perf/program.json`; a row is of the program as it stands when it holds every piece in Rust but the start and nothing it was made of changed (the computer and compilers not looked at); `perf/workloads.toml` | `Not measured.` when no file of the record, the pieces' among them, holds a row; `There is a record of it, and what it says is not known: <file> could not be used.`; when the list of the workloads cannot be gone by, the rows are told all the same, and `The file that lists the workloads, <file>, could not be read` (`used` when it was read and is not valid) |
| The speed of single pieces, after the program's and never among its numbers: one piece in Rust each time and the rest in C. A list in which every row of every file is in one line: the figures, of how many pieces; the differences (as above), each by the piece's folder and the workload; no figure, and why; each says whether it is of the piece as it stands. Then `found_before` and `last_try`, as above | `perf/units/<id>.json`; a row is of the piece as it stands by the same test (`harness_core::perf::currency`); the rows of a unit that is no piece of the program today are told under their file, as older | left out when there is no such file; a file that is not read, or not of this shape, and a `perf/units` that is a link or no folder, by its path: `<file> could not be used` |
| Results that changed from run to run: what a check saw the Rust in use do otherwise on some of its runs, with the day and the check's words, under whatever it was judged with then. Runs that were only cut off, once, are told as saying nothing certain, and are not counted as a difference; nor are those cut off twice in a row under a shorter limit than today's (the finding's `limit_secs` against `[oracle] timeout_secs`), told as `only cut off, under a shorter limit than today's`, with both (one that could not be started falls under the same rule, and is told as `a run could not be started`). Rust that the builds of 2026-12-21 and 22 saw vary stands only in `attempts/**/varied.json`: those files are not read, and what they hold is not told | `units/<id>/rust-found-to-vary.jsonl` and `rust-not-ended/*.json`, those whose `files` is the digest of the Rust in use | left out when nothing was seen; a file, or a line of the list, that cannot be read takes away nothing of what the others hold: that is told and counted, and then `What else an earlier check may have seen is not known: <file> could not be read.` (`What an earlier check …` when nothing was read) |
| Who wrote the Rust: the model of each accepted answer, and how it was asked, by its `provider_kind` alone (`harness_core::attempts::Asked`): `anthropic` and `openai-compat`, the tool called it; `external`, handed over as files, so the name is the one given with them; `demo`, written beforehand for the demonstration, no model asked; `replay`, kept from an earlier run and used again, how it was first asked not recorded; any other, `How it was asked is not recorded.` | the piece's green `attempt.json` whose `candidate_digest` is the Rust in use | `not recorded`, with the pieces |
| The environment: the pieces allowed to read it, and the variables set in the runs listed (the scenarios compared, and the forms run on real inputs, by `harness inputs check` and by the start's last check while it is of today's features file; when it is not, `That does not cover the runs on real inputs of the last check of the program's start: which variables they set is not known.`) | the plan's `allowed`, the scenarios, `inputs-check.json`, the start's verdict | left out when no piece is allowed |

**Checked before it is handed over.** Assembled in `<ledger>/build/.export/tree/`, built there
by `cargo build --release --offline` in the tool sandbox (writes only the scratch folder), and
its program run against the all-C program on the judge's three samples, compared as the
`whole-program:<sample>` checks compare. A build that fails or a sample that differs: nothing
is written to `<dir>`, the checks and one sentence are printed, exit 10. Else an earlier
export's listed files are removed (a folder they leave empty too; a stranger's file stays),
the new files written, the marker last; when a crate has something worth knowing
(`harness_core::worth_knowing`), `export: 1 piece has something worth knowing (what the checks
cannot see); the README lists it under Worth knowing` (`N pieces have …`, `… lists
them …`); when the README quotes writers' notes, `export: the README also quotes what the writers of
N pieces said they had to guess: their own words, which no check looked at`; a piece whose test program's own check does not count stops nothing: `export: <unit>: its test program is out
of date: <why>; <what to do>`, and the README says under Worth knowing that how well its test
program catches mistakes is not known today; so does one whose newest check ended with no verdict
("The answer is kept", below "The builds with the memory checker"), while its last verdict is of
the program as it stands. Pieces whose verdict is older than the project's adoption here stop nothing
either. That is known of them, and no more: a folder copied on this computer looks like one from
another. So it reads `export: N pieces in Rust were last checked elsewhere, not in this folder on
this computer: `harness verify --made-elsewhere` checks them here`, and the README says the same count
under its table (the program's start is one of them), with the same command, its `--tool` too. A piece
behind a linked folder, which that command cannot settle, is said on its own, on the screen and in
the README, without it. The last two lines:
`export: wrote <dir>: <name> as a Rust program, N pieces and its start. Build it there with:
cargo build --release`, and the widest facts of "How far the checks reach": `export: how far the
checks reach: the judge's 3 samples and 2 scenarios; on real inputs 12 runs (6 files, 3 of them the
judge's own samples, in 2 forms of the command), 4 ending with the same error on both sides. The
README says the rest` (then `, 1 with different results` and `, 2 skipped` when there are any, and `, perhaps
without the Rust of u-caller` as the status says it; or
`no report of a check on many real inputs is here`, `the record of the check on many real inputs could
not be read`, or, of one that is older, from elsewhere or made no run, `the check on many real inputs: `
and what the status says; then, only when one is on record, each
other difference: `1 suite of the project's own tests passed with the C and did not pass with the Rust`
(`, and something is different since` when the status can see that), `the speed measure
found a difference on 2 workloads` (`an earlier speed measure` when only `found_before` holds it, `,
with a single piece in Rust` when only the pieces' files do), `another check saw the Rust of 1 piece
do otherwise on some of its runs`; and, when the features file cannot be
read, `the judge's 3 samples, and no scenario is counted because the file that describes them could
not be read`). Events (`--json`): `export-check` per sample (`name`, `passed`,
`detail`), then `export` (`dir`, `name`, `pieces`, `files`, `replaced`, `attention [{unit,
words}]`) or `export-failed`
(`words`); a refusal is the usual `error` event.

### `<dir>/.ruharness-export` (`ruharness-export` v1, written by `export`)

```json
{
  "schema": "ruharness-export",
  "schema_version": 1,
  "written_at": "2026-12-13T10:00:00Z",
  "tool": null,
  "program": "cmark",
  "program_crate": { "unit": "u-main", "crate": "u_main_rs", "digest": "blake3:…" },
  "pieces": [ { "unit": "u-buffer", "crate": "u_buffer_rs", "digest": "blake3:…" } ],
  "files": [ "Cargo.toml", "README.md", "cmark/Cargo.toml", "…" ]
}
```

`tool` is the mapped tool (`--tool`), `null` for a project's own `harness.toml`. Each `digest`
is the crate's digest in the ledger (the verdict's `rust_crate` digest). `files` lists every
file the export wrote, relative to `<dir>`, sorted, the marker itself not listed. A marker
whose list holds anything but plain relative paths (no `.`, `..`, `\` or control characters)
is not read, and the folder is then refused. A second export removes exactly the listed
files.

### `<ledger>/export.json` (`ruharness-export-record` v1, written by `export`)

Written atomically by an export that wrote its folder, after the marker; never by a refusal or
a failed check. `harness_core::export`'s `ExportRecord`.

```json
{
  "schema": "ruharness-export-record",
  "schema_version": 1,
  "to": "/home/p/cmark-rust",
  "name": "cmark",
  "written_at": "2026-12-14T09:30:00Z",
  "program": { "unit": "u-main", "digest": "blake3:…" },
  "pieces": [ { "unit": "u-buffer", "digest": "blake3:…" } ],
  "files": 23
}
```

`to` is the folder, absolute and canonical; `name` the program's name used; `written_at` the
marker's; `pieces` in the plan's order; `files` how many files were written (the marker aside).
Each `digest` is `harness_core::program::crate_digest_of` of the accepted crate as exported —
not the marker's digest, which hashes the files by their paths under the project root (it
changes when the project folder moves); this one hashes them by their paths in the crate, and
for the program's start leaves out the two files the harness writes before every build. It is
the digest every attempt records. A folder whose path is not UTF-8 gets no record.

Read by `harness_core::export::load_record` (at most 1 MiB, never through a link): a missing,
unreadable, wrong-schema or wrong-version record reads as none, and never stops a command.

**Its state** (`harness_core::export::export_state(record, now, marker_there)`, pure; read for a
target by `record_state(ctx)`, which hashes only the accepted crates and builds nothing, and
reads any failure as no record):
- `Gone` — the folder, or a readable marker of this program in it, is no longer there (said
  before any change);
- `Changed { units }` — the crates (the start included) whose digest differs from the
  record's, that the record does not know, or that are no longer in Rust: today's in the plan's
  order, then those gone from Rust;
- `Written` — otherwise; none without a record.

**`harness state status`** adds one line after the program line, only when there is a record:
`status: the Rust program: written to <to> on <date> UTC`, `…; changed since: a, b and N more` (as
many names as keep the line within 100 columns, at most five, always one), or `status: the Rust
program: was written to <to> on <date> UTC; that folder is no longer there`.

**The proposals for a first export** (pure, for the cockpit to show and the person to confirm):
`proposed_folder(root)` — `<the project folder's parent>/<its name>-rust`; `proposed_name(
main_file, root)` — the stem of the file holding `main` (`main_file(facts, unit)`) when the name
rules take it, else the project folder's name when they take that, else none. The command line
uses the folder only as its refusal's example, and never applies the name by itself.

### Writer table additions

| File | Writer |
|---|---|
| `<ledger>/build/.export/**` | `export` (scratch) |
| `<ledger>/export.json` | `export` |
| `<dir>/**` listed in the marker, `<dir>/.ruharness-export` | `export` |

## `harness build --to` (the two programs, for the project's own tests; 2026-12-15; additive)

```
harness build --to <dir> [--target …] [--tool …] [--json] [--adopt] [--allow-unsandboxed]
```

Builds the two programs `harness inputs check` builds, with the same code
(`harness_oracle`'s shared build of the two programs): the all-C program, and the program as it
stands (every accepted piece whose crate builds, in release mode, linked as its static library
in place of its C; the rest C; once the piece holding `main` is accepted, the program cargo
builds from its crate). It writes them, and every Rust piece's static library, into `<dir>`, so
the person can run the project's own tests on both (docs/topics/own-tests.md). It compiles and
links only: it runs nothing. It changes nothing in the project or its ledger but its scratch
folder `<ledger>/build/.build-to/`; it takes the writer lock while it builds.

**The layout.** `<name>` is the program's name as the tool runs it everywhere else
(`harness_core::features::program_name`: the target's `[target] name` when it is a plain file
name, else `program`; for a mapped tool that is its run name, by default the stem of its program
file, `main` for cmark's `src/main.c`). `export`'s naming rule (which refuses `main`) is not used:
these programs are run, not packaged.

| File | What |
|---|---|
| `c/<name>` | the all-C program |
| `as-it-stands/<name>` | the program as it stands |
| `as-it-stands/lib/<file>` | each Rust piece's static library (`lib<crate>.a`, as cargo names it; a name an earlier library has is written `<unit>-<file>`) |
| `.ruharness-build` | the marker |

The libraries are listed, and linked by the tool, callers before the pieces they call (the
plan's execution order, reversed): the order to give a linker. When the program's start is in
Rust, its program is cargo's, which links the same crates as Rust libraries; the static
libraries are still written, built as every check builds them; a piece whose crate does not build
as a library of its own has none, is said (`inputs check`'s line, above), and is counted as Rust,
for its Rust is in that program (since 2026-12-24).

**Still built.** With no piece in Rust (`build: no piece is in Rust yet: the two programs are the
same C`), with accepted pieces whose crate does not build now while the start is still C (each
said, `<unit>'s Rust does not build now: its C is used (verify it to see why)`, and in the event's
`fell_back`; none at all: `build: no piece's Rust
builds now: the two programs are the same C (verify the pieces to see why)`), and with pieces
whose checks were made elsewhere or are behind (said below; never refused, unlike `export`).

**Refused, nothing written** (exit 1, an `error` event, one sentence with the way out): the
whole-program check not configured (`inputs check`'s words); the program as it stands does
not build or link (`the program as it stands does not build, so nothing was written: <the
linker's or cargo's words>`); `<dir>` under `export`'s folder rules, the same code, in this
command's words: inside the project (`<dir> is inside the project, where the harness reads
every file: write them to a folder outside it`; `migration/` included), holding it, a link, a
file, a path that cannot be made, not empty (`.DS_Store` aside) without a readable marker (`<dir>
is not empty and holds no earlier harness build: write them to an empty folder, or to a new
one`), or holding a file the earlier run did not list where this one writes (`<dir> holds
c/<name>, which this build would write and the earlier harness build did not: move it away, or
write them to another folder`). The folder is checked before anything is built; the last
refusal comes after the build, before anything is written.

**Written.** An earlier run's listed files are removed (a folder they leave empty too; a
stranger's file stays), the new files copied in, the marker last. The lines:

```
build: removed the 3 files of the earlier build first          (a second run only)
build: the C program: <dir>/c/<name>
build: the program as it stands (18 of 19 pieces in Rust): <dir>/as-it-stands/<name>
build: the Rust pieces as libraries, in the order to link them: <dir>/as-it-stands/lib/ (18 files)
     1. libu_blocks_rs.a  (u-blocks)
     …
build: 18 pieces in Rust were last checked elsewhere, not in this folder on this computer: `harness verify --made-elsewhere --tool t-src-main` checks them here
build: 1 piece in Rust is not yet checked on the program as it stands: `harness verify --behind --tool t-src-main` checks it
build: to see whether your project's own tests pass on the Rust, run them with each of the two programs and compare: what passes with the first should pass with the second, and about as fast
```

Paths are absolute. In `N of M pieces`, N counts the pieces in Rust in the program as it stands (the
start once it is), and M is the number `harness state status` says of the same program
(`harness_core::status::counted_pieces`): not the blocked units, nor those that stay C for lack of a
test program. When some of those left out are still pieces of the program they are named beside it,
`(28 of 30 pieces in Rust; 2 more stay C)`, `(30 of 30 pieces in Rust; 1 more stays C)`; only when
there are none does the line of a program with every piece in Rust read `(all M pieces in Rust)`. A
unit that is no piece of the program any more (its file left the program, or other pieces hold its
C) is in neither number. Once the C of a piece with no test program changes, the answer that none
can check it was about other C, and `state status`, this command, `own-tests` and `inputs check` all
count the piece as any other at once. (Until 2026-12-25 M was every unit of the plan.) The two
re-check lines appear only when their count is not zero, counting only pieces in Rust in this build,
picked as `verify --made-elsewhere` and `verify --behind` pick them. A piece in Rust whose test
program's own check does not count adds `build: <unit>: its test program is out of date: <why>;
<what to do>`, and is in the event's `attention`; it stops nothing. Progress lines before them are
`inputs check`'s (`build: building the C program…`, …). With `--json` every line is a `message`
event and one `build` event comes before the last line (the events table).

### `<dir>/.ruharness-build` (`ruharness-build` v1, written by `build --to`)

```json
{
  "schema": "ruharness-build",
  "schema_version": 1,
  "written_at": "2026-12-15T10:00:00Z",
  "tool": "t-src-main",
  "program": "main",
  "link_order": [ "libu_blocks_rs.a", "…" ],
  "files": [ "as-it-stands/lib/libu_blocks_rs.a", "…", "as-it-stands/main", "c/main" ]
}
```

`tool` is `null` for a project's own `harness.toml`. `link_order` lists the library files in
the order to link them. `files` lists every file written, relative to `<dir>`, sorted, the
marker not listed; a marker that lists anything but plain relative paths, or is not this
schema and version, is not read, and the folder is then refused. The next run removes exactly
the listed files. Nothing in the ledger records the folder.

### Writer table additions

| File | Writer |
|---|---|
| `<ledger>/build/.build-to/**` | `build --to` (scratch) |
| `<dir>/**` listed in the marker, `<dir>/.ruharness-build` | `build --to` |

# `<ledger>/own-tests/`: the project's own tests, run by the tool (2026-12-25; additive)

```
harness own-tests init [--target …] [--tool …] [--json] [--adopt]
harness own-tests run [--suite <name>] [--target …] [--tool …] [--json] [--adopt]
```

**The rule.** The tool runs the test command the person wrote, and nothing it made up: first with
the program all in C, then with a stand-in that does nothing but fail, then with the program as it
stands (the pieces accepted in Rust, the rest C), each time in a fresh copy of the project and
inside the confinement: no network; nothing of the person's home can be read but that copy and the
program under test; nothing can be written but that copy and a temporary folder of its own (one
exception: files named `/tmp/diff.XXXXXXXX`, for macOS's `diff` needs one when it is given another
command's output); no terminal and no control of another process, so nothing can ask the person for
anything; every process the command started is gone when the run ends. It says "passes" of the
program as it stands only when, in the same call, the test command ended with 0 with the C, ended by
itself and not with 0 with the stand-in, and ended with 0 with the program as it stands. It asks no
model, and it changes nothing of the project outside the tool's own folder (`migration/`). There it
writes the results, the logs and build files (`<ledger>/build/.own-tests/`, the C program kept for
the next check in `<ledger>/build/.c-program/`, and the pieces' own `target/` and `Cargo.lock`, as
every build of them): no verdict, no record of a piece, no report of another command.

`init` writes a starter (`harness_core::own_tests::STARTER`), all of it comments, and refuses when
the file exists. `run` holds the ledger's writer lock to its end. It prints a suite's `first` lines,
its `run` line, its `program` and its `env` as written before the suite's first run starts, so the
person sees what is running (the file may have come with somebody else's project) and can stop it
with Ctrl-C; it asks nothing. `state status` reads the report ("What the status says of the two
checks of the whole program"), and `export` tells the same in its README. The cockpit runs no suite; it
says a finding made on this computer where the finished program is written ("After the last piece").

## `<ledger>/own-tests/suites.toml` (written by the person)

```toml
schema_version = 1

[[suite]]
name = "play"
first = ["make -C tests helper"]
run = "sh tests/play.sh"
program = "wordcount"
env = { WORDCOUNT = "{program}" }
minutes = 30
```

| Key | What |
|---|---|
| `schema_version` | 1; may be left out. A higher one is refused: use a newer harness |
| `name` | required: 1 to 32 letters, digits, `-` and `_`, beginning with a letter or a digit; no two alike, whatever the case (it names the logs' folder) |
| `run` | required: the test command, one line for `/bin/sh -c`, at most 4096 bytes |
| `first` | at most 8 lines for `/bin/sh -c`, run before it, in order |
| `program` | the file name the program under test gets: letters, digits, spaces and `. _ + -`, at most 64; without it, the name the tool runs it under (`program_name`) |
| `env` | at most 32 names set on top of the run's environment; `HOME` and `TMPDIR` are refused |
| `minutes` | how long one run may take, its `first` lines included: 1 to 240, 30 when not said |

At most 8 suites and 64 KiB; a link in place of the file is refused; an unknown key is refused.
`{program}` in `run`, `first` and the values of `env` is the program's path. In a line it is
quoted for the shell as it stands there (bare, in double quotes, in single quotes), so a path with
a space stays one word. One place is not covered: a command written inside double quotes
(`"$( {program} -v )"`, or between backticks), where the shell begins its quoting anew; there an
`env` name is right (`"$( "$TOOL" -v )"`). In `env` it is the path as it is. A suite in which it
stands nowhere is refused. Every refusal names the line, the column, the suite and what to write
instead; nothing is built before the whole file reads.

## The runs

**The programs** are built by the code `inputs check` and `build --to` build theirs with
("`harness build --to`"), in `<ledger>/build/.own-tests/`. **The stand-in** is a two-line shell
script: it prints nothing and ends with 1.

**One run.** `$TMPDIR/ruharness-own-tests-<random>/` (0700) holds `project/` (a copy of the project
but for `migration/` and `.git` at its top: files with their permissions and times, links as links,
never followed; a socket, a named pipe or a device is left out and said; a file locked in the
project (Finder's "Locked", `chflags uchg`) is copied without its lock), `program/<name>`, and empty
`home/` and `tmp/`. It is emptied and laid out again for each run, so the three have the same paths,
and removed at the end, by Ctrl-C too (not when processes of a run may still be there: then it and
the empty folder beside it stay, and the command says so). Two copies that differ (the project was changed meanwhile)
end the command: nothing can be compared. The lines run in `project/`, one after another in shells
of their own, standard output and standard error in one pipe. A `first` line that does not end with
0 ends the run. The limit is one for the whole run, and the time is charged to the line it ran out
in: when that is a `first` line, the test command was not started, and the record says so. Then the
next run is made only when it is worth it: the stand-in when the command ended with 0 with the C;
the program as it stands when the command ended by itself and not with 0 with the stand-in, and at
least one piece's Rust is in it. A command that had not ended with the stand-in cannot be told from
one that ignores the program and is slow, so it is no step to a pass.

**The environment** is `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, `HOME` (`home/`), `TMPDIR` (`tmp/`),
and `ASAN_OPTIONS=symbolize=0` and `UBSAN_OPTIONS=symbolize=0` (a sanitizer's symbolizer, `atos`,
asks for control of the program that failed, and macOS may then ask for a password), the suite's
`env` on top (what the shell itself sets beside: `PWD`, `SHLVL`, `_`).
Standard input is empty. The same for all three.

**The confinement** (`harness_oracle`'s `render_own_tests_profile`, a macOS `sandbox-exec` profile):
everything macOS can refuse is refused, and an act is allowed only because something a project's
tests ordinarily do fails without it. "Everything" is the list
`crates/harness-oracle/src/own_tests/macos-27.0.1-acts.txt`, the 210 names macOS 27.0.1's own
sandbox library knows. A test holds each of them against the profile: it is named in a rule, or it
belongs to one of the three allowed groups (`file-read*`, `file-write*`, `process-exec*`), or it is
itself the name of a group whose acts are all ruled on, or it is one of the seven macOS takes in no
such rule (`mach-message-send` and `iokit-external-method` among them; six of the seven cannot be
asked about either). And the names that are allowed anywhere are exactly those the test writes out.
What tests ordinarily do is a list of commands and small programs
(`crates/harness-cli/tests/fixtures/own-tests-needs.sh`: shell tools, `make`, `cc`, `c++`, a library
loaded at run time, threads, processes, signals, locks, sanitizers, Python with its
`multiprocessing`), which a test runs inside the confinement. The list of acts was made on macOS
27.0.1. On another macOS a run may need an act more: then the test command does not pass with the C,
and its log says "Operation not permitted". And a later macOS may know an act this list does not.
Nothing here refuses such an act by name, `(deny default)` alone left some fifty open on macOS
27.0.1, and the tool does not notice. A macOS that does not know one of the acts by name starts
nothing in the profile: the command then says that this macOS may not know one of its rules, and
runs nothing. Where there is no `sandbox-exec` the command refuses, and no option runs it
unconfined.

Allowed are:

| Allowed | Where, or of what | Fails without it |
|---|---|---|
| read files and their metadata, ask whether a file is there, load a library (`file-read-data`, `file-read-metadata`, `file-test-existence`, `file-map-executable`) | everywhere but `/Users`, `/Volumes`, `/private/tmp`, `/private/var/tmp`, `/private/var/folders`, the home, cargo and rustup folders, `TMPDIR` and the project itself; of those only the run's folder, and the names of the folders above it. The bare question whether a file is there is refused by every name under `/System/Volumes/Data` (not of that folder itself) and `/.vol` too | the shell; `perl`, `cc`, Python |
| start a program, a script by its first line, a copy of oneself (`process-exec*`, `process-exec-interpreter`, `process-fork`) | as reading | the shell; a script |
| write: make, fill, date and remove a file, set its mode, its owner and its extended attributes (`file-write*`) | `project/`, `home/`, `tmp/`, a few device nodes (by the names of what a program has open already, `/dev/stdout`, `/dev/stderr` and what is under `/dev/fd`, the data alone: `file-write-data`), and the one exception below | `mkdir`, `cmp`, `rm`, `chmod`, `utimes`, `tar` |
| a second name, a clone (`file-link`, `file-clone`) | within the run's folder, see below | `ln`, `cp -c` |
| lock a file (`file-lock`) | within the run's folder | `flock` |
| ask about a disk: its size, its free room, its kind (`fs-info`, what `statfs` tells) | any disk, by the path of something on it that the run may ask about | `cp`, `tar` |
| named semaphores (`ipc-posix-sem-*`) | any, by name | Python's `multiprocessing` |
| signals, a priority (`signal`, `system-sched`) | the run's own processes | `kill`; `nice` |
| ask about a process and its signature (`process-info-pidinfo`, `process-info-codesignature`) | the run's own processes | `mktemp`, `cc`; `perl` |
| the same of oneself (`process-codesigning`) | | `perl` |
| read the system's settings (`sysctl-read`) | all but other programs' arguments | `xargs`, `sort`, `cc` |
| system calls (`syscall-unix`, `syscall-mach`, `syscall-mig`, `system-fcntl`, `system-mac-syscall`) | all but the numbers named below | every program; `cc` |

Refused is all else, and these by rules of their own, which hold whatever is allowed later. The
network whole, this computer's own addresses and Unix sockets by name included (a pair of connected
sockets inside a program works). Whether a file it may not read is there: asked for one that is
there and for one that is not, macOS answers "Operation not permitted" for both, by the file's
ordinary name, by the disk's other name (`/System/Volumes/Data/…`), by its number
(`/.vol/<disk>/<number>`) and by its folder's number and its name (`/.vol/<disk>/<number>/<name>`);
by each of them reading it is refused as well. A test pins these answers; other ways to name a file
were not tried. Terminals and pseudo-terminals. Set-user-id programs (`sudo`, `ps`). Of a process
outside the run: signals, a change of its priority, its arguments, its environment, its program's
path and whatever else macOS counts as `process-info*` (the system's plain list of processes stays
readable: numbers, names, owners). A process's own use of the computer, when it asks through
`proc_pid_rusage` (`getrusage` works). Control of ANY other process, one of the same run included,
in every kind (its task port to control, read, inspect or name it, its special and exception ports),
and the system's own process inspectors by their exact paths (`/usr/bin/leaks`, `sample`, `heap`,
`vmmap`, `atos`, `lldb`, `/usr/sbin/dtrace`): a debugger or `leaks --atExit` takes control of a
process it started itself, and macOS, which decides that outside the sandbox, may ask for the
person's password. The same is refused at the door as well: stopping another process and letting it
go on (`system-suspend-resume`), and by number the system calls and traps that ask for control of
one (`ptrace`, `pid_suspend`, `task_for_pid` and their kin); these lines are never tried, only
pinned by a test and, where the system can answer, asked about. Every system service (applications,
the clipboard, the keychain, jobs, Apple events, the lookup of a user's name). Shared memory by
name, and old-style (System V) shared memory, semaphores and message queues whole, making a new one
included (a program sees each such call fail with `EPERM`, "Operation not permitted", and goes on).
Device drivers; mounting; memory that is written and then run as machine code (`MAP_JIT`); searching
the disk's own list of names (`searchfs`); taking a terminal or a file from the programs that use it
(`revoke`); file flags and access rules (ACLs); reading extended attributes. A test asks the system
about each refused act by name, of a process in the profile, and wants "no" to every one; none is
tried for it. (An act that is allowed within the run alone is answered "no" as well when it is asked
about without saying of what, so for those the profile's pinned text is what holds.)

**Second names**: a hard link may be made only of a file in `project/`, `home/` or `tmp/`, and only
there, so no file outside, nor the program under test, gets a second name under which it could be
changed (macOS refuses by itself, too, a link whose new name would allow what the old one does not);
a clone (`clonefile`, `cp -c`) may be made only of a file in the run's folder. **The one exception**
to where a run may write: macOS's `diff`, given another command's output (`cmd | diff - file`),
makes its temporary file in `/tmp`, whatever `TMPDIR` says. So a run may read and write files named
`/tmp/diff.` and eight letters or digits, nothing else of `/tmp`, whose own metadata (that it is
there, its size and times, not its list) `diff` reads first.

**The end of a run.** A small helper of the harness (`testrun.c`, built on first use into the
harness's own cache beside perf's launcher, where no tool and no run may write) starts the
confinement in a session of its own, waits for its end, the limit or the harness's own end, then
kills the run's processes, those that left its group and its session too: it knows them by the
sandbox they are in, which none can leave, and which it finds by three questions to the system about
each process id (`sandbox_check`; nothing is attached to). A process is the run's only when it may
read the run's own folder of the program, may not read the folder the run's folder lies in, and may
not read an empty folder the harness makes beside it
(`$TMPDIR/ruharness-own-tests-beside-<random>/`, removed with the run's). A program shut in by other
rules could answer the first two the same way; only this run's rules allow its random folder and
refuse the neighbour. The neighbour must be there: of a path that is not, the system answers "may
not" for every program. The two refusals are asked first and the reading last (since 2026-12-26):
asked the other way round, a program of the person's that was just putting itself into a sandbox of its
own could answer as the run does, and be ended. The first of them is asked once more at the end, for a
number that is given to a new process meanwhile. Before each run it proves that on a process of its
own, and refuses to go on when it fails. Of the same process it asks the system whether it may take control of another one:
`mach-priv-task-port`, `mach-task-name`, `mach-task-inspect`, `mach-task-read`,
`mach-task-special-port-get`, `mach-task-special-port-set`, `mach-task-exception-port-set` and
`system-suspend-resume` (a name this macOS does not know is passed over, the first one never).
Unless every answer is no, nothing is run. That is only ever asked, never tried. (The answer would
not show a rule that allows it within the run alone; the profile's own text, pinned by a test, is
what rules that out.) The killing is done when eight lists of the processes in a row, each asked
about from the newest on, hold none of the run: a program written to escape the clean-up, by a chain
of processes that each start the next and end, could in theory still be missed, and stays confined.
A process that could not be killed ends the command with an error; when the helper itself ended
before its record and a second try could not tell that all are gone, the error says that processes
the tests started may still run and that restarting the computer ends them. When no process of the
run is said to be left (the helper said so, or said that the command was not started, or a second try
after a helper without its record could tell that all are gone), the harness waits for the run's
output: ten seconds from when the helper's word came or failed to come, so a second try takes its time
out of the same ten. While it waits, the run counts as live. When the output ends in that time, the
run's two folders are kept no longer; when it does not, something still holds it open: an error too,
and the folders stay. They stay as well when processes were said to be left, when the second try could
not tell, or when the helper's record has no word on it. Folders that stay are there after the command
too, which names them at its end (`a_run_is_live_until_its_output_has_ended`, `own_tests/run.rs`: with
a stand-in helper that gives its word, the folders are kept while the harness waits, then kept no
longer or left; the ten seconds themselves and the second try are not in that test, and the second
try is in `a_run_not_known_to_have_ended_keeps_its_folders`, there). When the system does not
give the end of the run's shell, nothing is said of the run and the error says so
(`an_end_that_is_not_learned_is_an_error`, `own_tests/run.rs`). The limit counts the time the
computer was awake. Of the helper's earlier versions in the cache the newest is kept, and
any that a run holds; the others are removed.

**What a run could still do**: fill the disk through its own folders; use the processor, the memory
and the process slots until its limit; read the system's files and whatever is readable outside the
folders denied above (`/Applications`, `/Library`, `/opt/homebrew`), and print it into its log; use,
remove or leave behind named semaphores, those of the same user's other programs too (Python's
`multiprocessing` needs them); and read, change, remove or leave behind files named `/tmp/diff.` and
eight letters or digits, another program's too. The tool does not remove those, because it cannot
tell them from another program's. So the runs are not wholly apart: such a file or such a semaphore
made in one run is still there in the next.

## `<ledger>/own-tests/report.json` (`ruharness-own-tests` v1, written by `own-tests run`)

```json
{
  "schema": "ruharness-own-tests",
  "schema_version": 1,
  "tool": "t-wordcount",
  "suites": [
    {
      "suite": {
        "name": "play",
        "first": [],
        "run": "sh tests/play.sh {program}",
        "program": null,
        "env": {},
        "minutes": 30
      },
      "ran_at": "2026-12-25T10:00:00Z",
      "outcome": "rust-does-not-pass",
      "program": "wordcount",
      "pieces": 2,
      "accepted": [ { "unit": "u-count", "rust": "blake3:…", "in_use": "rust" } ],
      "runs": [
        {
          "given": "c",
          "ended": { "how": "ended", "code": 0 },
          "seconds": 1.5,
          "log": "logs/play/c.log",
          "log_bytes": 412,
          "log_cut": false
        }
      ]
    }
  ]
}
```

| Field | What |
|---|---|
| `tool` | the mapped tool, `null` for a project's own `harness.toml` |
| `suites` | each suite that ran, its last run; a later `run` replaces those it runs and keeps the others, but for a result that came with the project or is not known to have been made on this computer ("Adoption of a ledger made elsewhere"): it is taken out with the first result written. A `run` without `--suite` also takes out the result of a suite that is no longer in `suites.toml`; with `--suite` that one stays. Its logs stay on disk, in `logs/<suite>/`, until a suite of that name runs again. A line says so of each, with what the result was, but for the suite whose new result was just told: `own-tests: cli: its earlier result (it did not pass with the Rust, 2026-12-20 UTC) came with this project, so it is not kept`, `… is not known to have been made on this computer, so it is not kept`, `… is of a suite that is no longer in suites.toml, so it is not kept` |
| `suite` | the suite as written, what was left out filled in (`program` stays `null`) |
| `ran_at` | when its first run began, UTC |
| `outcome` | one of the words below |
| `program` | the file name the program under test had |
| `pieces` | how many pieces the program had, counted as `harness state status` counts them (`harness_core::status::counted_pieces`): not the blocked units, nor those that stay C for lack of a test program. A report written before 2026-12-25, when this count was mended, keeps its older number for a suite that is not run again: it took in the pieces that stay C, so it can be larger |
| `stay_c` | how many more pieces of the program stayed C, outside the count of `pieces`: the blocked units and those with no test program that can check them, less the units that are no piece of the program any more. Absent when 0. While there are some, the sentences never say "all": `(30 of 30 pieces in Rust; 1 more stays C)` |
| `accepted` | the pieces accepted in Rust: the unit, its Rust's digest, and `in_use` (`rust`, or `c` when its crate did not build and its C was used), as `inputs-check.json`'s `pieces` |
| `runs` | the runs made, in order: `given` (`c`, `stand-in`, `as-it-stands`), `ended`, `seconds` (to a tenth; the `first` lines included, the copying not), `log` (relative to `own-tests/`), `log_bytes` (on disk), `log_cut` |
| `ended` | `{"how": "ended", "code"}` (the command's exit code, as the shell gives it: 128 and the signal's number for one a signal ended), `{"how": "out-of-time"}`, `{"how": "could-not-be-prepared", "line", "code"}` (a `first` line failed), `{"how": "not-prepared-in-time", "line"}` (the time was up while that `first` line ran), `{"how": "could-not-be-started"}` |

| `outcome` | When |
|---|---|
| `passes` | 0 with the C, ended by itself and not with 0 with the stand-in, 0 as the program stands |
| `rust-does-not-pass` | 0 with the C, not 0 with the stand-in, and not 0 as it stands, or out of time or not prepared there |
| `nothing-in-rust` | 0 with the C, not 0 with the stand-in; no accepted piece's Rust in the program |
| `c-does-not-pass` | not 0 with the C |
| `stand-in-passes` | 0 with the C and with the stand-in |
| `stand-in-out-of-time` | 0 with the C, and not ended with the stand-in when the time was up |
| `not-prepared` | with the C or with the stand-in, a `first` line failed or had not ended when the time was up |
| `out-of-time` | the test command had not ended with the C when the time was up |
| `not-started` | the confinement did not start a run |

**Exit code**: 10 when a suite is `rust-does-not-pass`; else 0 when every suite run is `passes`;
else 1 (a refusal too). A report this harness cannot read is refused before anything runs, never
written over. `logs/<suite>/c.log`, `stand-in.log` and `as-it-stands.log` hold each run's output; one over
16 MiB keeps its first and its last 8 MiB with a line between them that says how much was left
out. A run not made this time leaves no log of an earlier one. `logs/.gitignore` keeps them out of git.

### Writer table additions

| File | Writer |
|---|---|
| `<ledger>/own-tests/suites.toml` | a person; `own-tests init` (the starter, once) |
| `<ledger>/own-tests/report.json`, `<ledger>/own-tests/logs/**` | `own-tests run` |
| `<ledger>/build/.own-tests/**`, `$TMPDIR/ruharness-own-tests-*/**` | `own-tests run` (scratch) |

# What the status says of the two checks of the whole program (2026-12-26; additive)

`harness state status` prints one line on the last `harness inputs check` and one for each suite of the
project's own tests, in this order, after the line on the program as it stands and before the line on
the written program. Each is there only when its report is, readable or not. Without facts or without a
plan the status ends earlier and says neither. They are made by
`harness_core::status::whole_check_lines` from the reports, the plan, the accepted pieces' Rust,
`suites.toml`, the files a way of `inputs check` puts beside its inputs, and the adoption file; nothing
is run or written, and no report changes the exit status. Under `--json` they are `message` events.

**The lines are not shortened.** A result that is still of what it was made of, and a finding whatever
became since, is said in full: what was found, its day (the report's, which is UTC's; `no date` where
`ran_at` is no time as the reports write it), how many of the plan's pieces were in Rust in that
program, which accepted pieces' C was in it, and what the status can see to be different now, each with
its number. An old result that is no finding says its day and what is different, and no outcome: it was
of another program, or of another suite. A result of own tests that did not come as far as the program
with the Rust (`does not pass with the C`, `could not be prepared`, and the like) says no count, and
neither does one that is ready, for no piece's Rust was in the program (`is ready, with no piece in Rust yet`,
`is ready, and the Rust of … was not in the program`). A line is as long as that takes. Only a list of pieces ends
after six names, with how many more there are, and a name after 32 characters, with `…`.

**How much was Rust** is the record's: `1 of 9 pieces in Rust`, and where more pieces stayed C outside
that count `1 of 1 piece in Rust; 1 more stayed C`, as `inputs check` and `own-tests run` count them.
The pieces in Rust are the report's (`pieces`, for own tests `accepted`) whose `in_use` is `rust`; how
many there are is `plan_pieces`, for own tests `pieces`; those that stayed C are `stay_c`. The line does
not say "all", as `own-tests run` does: a report of real inputs written before 2026-12-25 may not hold
that a piece stayed C. One written before 2026-12-19 does not hold how many pieces the plan had; then
nothing is said of it. A report of own tests always holds it. A line names a piece only when it was
accepted in Rust and its C was in the program all the same; the pieces that were C because nobody had
moved them are in the count alone.

**What the status can see to be different.** The pieces' Rust: the report's list of pieces in Rust with
each one's digest, against the same list today (`inputs_check::since`: how many changed, came into Rust,
left it, or, when none of these, that the plan has them in another order). For own tests, the suite as
written against `suites.toml`. For real inputs, the files that ways of running put beside the inputs
(`files`, above; `inputs_check::files_since`), each read again where it lies: one `changed`; one `went
missing`; one `became unusable` (for example: a folder or a link stands there, it is too large, it
cannot be read, or it leads out of the project through a linked folder); one that could not be used when the check ran, so that its way was not run, and can be now
`became usable`.

**What it cannot see**, and does not say: a change to the C alone, or a piece added to the plan that is
still C; a change to the tests, to what they read or to a program that helps them (nothing of them is
recorded); an input added, removed or changed; a way of running added to the features file, changed or
taken out of it; another order of the plan beside any other change of the pieces. A piece's Rust that
could be read then and cannot be read now is said to have `changed`; Rust that could be read neither
then nor now counts as the same. "The same since" is said of the pieces' Rust and of nothing else.

**Real inputs**: `<result> (<day> UTC[; <how much was Rust>])[, <pieces>]; <what is different>[:
<command>]`. The result is in the words of the exported README's row (`export::real_inputs_result`), or
`inputs_check::nothing_compared`'s. A finding is a run that differed, or a program that did not link;
once anything is different it is said in the past tense. Any other result is then `its last result (<day>
UTC) is from before <what is different>: <command>`, as for own tests. Of a program that did not link
neither the count nor a piece is said: there was none, and the C marked beside a piece may be what its
Rust not building came to. "Perhaps" stands before the pieces, and the count is left out, when the report
also lists the piece with the program's start, for an older report does not tell (`in_use`, above). The
command is there unless all is as it was and the result says something: a run was compared, or the
program did not link.

| The report | For example |
|---|---|
| made here, all as it was | `real inputs: 5,784 runs: 5,784 files, 3 of them the judge's own samples, in 1 form, all agree (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since`; `real inputs: 1 of 4 runs differs (4 files, 3 of them the judge's own samples, in 1 form), 1 could not be compared (2026-12-20 UTC; 1 of 1 piece in Rust; 1 more stayed C); the pieces' Rust is the same since`; `real inputs: the program did not link (2026-12-20 UTC); the pieces' Rust is the same since` |
| nothing was compared | `real inputs: no run could be compared (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since: harness inputs check`; `real inputs: no run was made (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since: harness inputs check` |
| the C of an accepted piece was in the program | `real inputs: 4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all agree (2026-12-20 UTC; 1 of 11 pieces in Rust), without the Rust of u-b and u-c; the pieces' Rust is the same since` |
| an older one, that does not say how many pieces the plan had | `real inputs: 4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all agree (2026-12-20 UTC); the pieces' Rust is the same since`; `real inputs: 4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all agree (2026-12-20 UTC), perhaps without the Rust of u-b; the pieces' Rust is the same since` |
| a finding, and something is different now | `real inputs: 1 of 4 runs differed (4 files, 3 of them the judge's own samples, in 2 forms, 1 of them not run) (2026-12-20 UTC; 1 of 9 pieces in Rust); since then the Rust of 3 pieces changed, 1 piece came into Rust, 2 pieces left Rust and 1 file to stand beside the inputs became usable: harness inputs check --tool t-src-main`; `real inputs: 1 of 4 runs differed (4 files, 3 of them the judge's own samples, in 1 form) (2026-12-20 UTC; 1 of 9 pieces in Rust); since then the plan's order changed: harness inputs check`; `real inputs: the program did not link (2026-12-20 UTC); since then 1 file to stand beside the inputs went missing: harness inputs check` |
| any other, and something is different now | `real inputs: its last result (2026-12-20 UTC) is from before the Rust of 2 pieces changed: harness inputs check`; `real inputs: its last result (2026-12-20 UTC) is from before 1 file to stand beside the inputs became unusable: harness inputs check` |
| came with the project | `real inputs: a report came with this project: harness inputs check` |
| not known to have been made here | `real inputs: a report not known to have been made on this computer: harness inputs check` |
| cannot be read, or is of a newer version | `real inputs: its record could not be read: migration/inputs-check.json` |

**Own tests**: `<suite>: <what is said of it>[: <command>]`, one line for each suite of `suites.toml` in
its order, then one for each result of a suite that is no longer in it. A suite's result is what its last
call of `own-tests run` came to, also when its command was never started; that is why no line says it
ran. "Passes" is `own-tests run`'s own word, above: no line says how many tests there are, nor that an
output is the same.

| The suite's last result | What is said, for example |
|---|---|
| passes or does not pass with the Rust, and all is as it was | the outcome: `own tests: cli: passes (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since`; `own tests: cli: passes without the Rust of u-b (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since`; `own tests: cli: does not pass with the Rust (2026-12-20 UTC; 1 of 1 piece in Rust; 1 more stayed C); the pieces' Rust is the same since`; `own tests: cli: does not pass with the Rust, without that of u-b and u-c (2026-12-20 UTC; 1 of 3 pieces in Rust); the pieces' Rust is the same since` |
| says nothing of the Rust, and all is as it was | that: `own tests: cli: does not pass with the C (2026-12-20 UTC), so nothing is said of the Rust: harness own-tests run --suite cli`; so too "passes with a program that only fails", "had not ended with a program that only fails when its time was up", "could not be prepared", "had not ended with the C when its time was up", "could not be started"; `own tests: cli: is ready, and the Rust of u-b was not in the program (2026-12-20 UTC), so nothing is said of it: harness own-tests run --suite cli` |
| ready, with no piece in Rust then or now | `own tests: cli: is ready, with no piece in Rust yet (2026-12-20 UTC)` |
| did not pass with the Rust, and something is different now | the finding, and what is different: `own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 9 pieces in Rust); since then the Rust of 3 pieces changed, 1 piece came into Rust and 2 pieces left Rust: harness own-tests run --suite cli`; `own tests: cli: did not pass with the Rust, without that of u-b (2026-12-20 UTC; 1 of 10 pieces in Rust); since then the suite changed in suites.toml: harness own-tests run --suite cli --tool t-src-main`; `own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 9 pieces in Rust); since then the plan's order changed: harness own-tests run --suite cli` |
| any other, and something is different now | no outcome, for it was of other Rust or of another suite: `own tests: cli: its last result (2026-12-20 UTC) is from before the Rust of 2 pieces changed: harness own-tests run --suite cli`; `own tests: cli: its last result (2026-12-20 UTC) is from before the plan's order changed and the suite changed in suites.toml: harness own-tests run --suite cli` |
| its suite is gone from `suites.toml` | that first: `own tests: cli: gone from suites.toml; did not pass with the Rust (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since: harness own-tests run`; `own tests: cli: gone from suites.toml; its last result is of 2026-12-20 UTC: harness own-tests run`; `own tests: cli: gone from suites.toml; its last result (2026-12-20 UTC) is from before 1 piece came into Rust: harness own-tests run` |
| came with the project, or is not known to have been made here | that, and nothing it found: `own tests: cli: its result came with this project: harness own-tests run --suite cli`; `own tests: cli: its result is not known to have been made on this computer: harness own-tests run --suite cli` |
| there is none, and the suite is in the file | `own tests: cli: no result yet: harness own-tests run --suite cli` |
| `suites.toml` cannot be read | first `own tests: suites.toml cannot be read: harness own-tests run`, for the command says where it is wrong; then a line for each result, no command at its end. What it came to is said in the past tense, and only when the pieces' Rust is the same or it is a finding: `own tests: cli: passed (2026-12-20 UTC; 1 of 9 pieces in Rust); the pieces' Rust is the same since` |

The command stands at the end where it would tell something, or take a result out of the report: for a
suite of the file the run of that suite; for a gone suite's result, whatever it was, the run of every
suite. When the file holds no suite there is none, for nothing would run.

Of the report itself: `own tests: the report cannot be read: migration/own-tests/report.json`; `own tests: the report is of a newer version than this harness reads: migration/own-tests/report.json`; `own tests: the report holds no result`.

`status/whole_checks/tests/claims.rs` holds two tables of every phrase these lines may use, each with
what has to be so for it, its tense too, and asks of each line that it is full: the day, how many pieces
were in Rust, the accepted ones that were not, what is different, what the result came to where that is
told, the command. It holds to them the lines on every way one result can end, every way the pieces and
the suite's text can have become others, every place it can be from, and a report that does not count the
pieces. The files beside the inputs are held in seven mixtures, not in every one; the numbers, the names
and the forms of the command are examples. A `ran_at` that is no time is held by a test by hand alone. A
test holds every line quoted here to those, and to the lines on a whole report. Over the same cases the
rows of the exported README are held to the lines, and their ✓ to the rule for it ("`harness export`").

# The confinements of what the harness runs (2026-12-25)

Every build and every run of code that comes from the project or from a model is started through
macOS's `sandbox-exec`, in one of eight profiles (`crates/harness-oracle/src/sandbox.rs`). (Where
there is no `sandbox-exec`, such a command refuses, or runs in no confinement at all when the person
passes `--allow-unsandboxed`; nothing below holds there.) That is of the harness's own commands. Of
what a person runs by hand out of this repository it does not hold: the example `cut_proof.rs`
compiles a project's C with a plain `cc`, in no confinement (the programs it builds then run in the
scenario profile), and so does `devtools/project-map/closure.py`, which runs nothing it builds. Four
profiles refuse whatever they do not allow, four allow whatever they do not refuse:

| Profile | What runs in it | What it does not name is |
|---|---|---|
| **run** (`render_run_profile`) | a built test program: a piece's test program with the C or with the Rust, its builds with the memory checkers and with planted bugs, the boundary check's; the whole program on the check's own samples, for `verify`, for the check of the program as a whole and for `export`; the program the project map builds to try it; and `doctor`'s few lines | refused |
| **scenario** (`render_scenario_profile`) | the whole program, all in C or with the Rust in it, in a feature's scenario, the features map and a watched run (in both also a build that notes which functions run), `inputs check` and the same runs over the input files in the check of the program as a whole, and the check of a cut; and in this repository's own `examples/cut_proof.rs` | refused |
| **perf** (`render_perf_profile`) | the whole program while its speed is measured, the first runs, which look at what it prints, among them, and the launcher's second half (`perfgo`) that starts it | refused |
| **own tests** (`render_own_tests_profile`) | a project's own test command, on a copy of the project | refused |
| **tool** (`render_profile`) | `cc`, `cargo`, `rustc`, `nm` and `objdump`, in the starts listed under "Whose code runs where a tool is started", below | allowed |
| **scorer's build** (`render_scorer_build_profile`; since 2026-12-26) | `cargo` as it builds the benchmark's scorer, with the compilers it starts, and with them the build scripts and the procedural macros of the crates that the scorer is made of | allowed |
| **map** (`render_map_profile`) | the C compiler while the project map is made | allowed |
| **score** (`render_score_profile`) | the program that scores a benchmark case (`harness bench`), and nothing else | allowed |

What an act is called, and that there are 210 of them, is macOS 27.0.1's own list
(`crates/harness-oracle/src/own_tests/macos-27.0.1-acts.txt`); what that list is worth on another
macOS is said at the own-tests confinement ("`<ledger>/own-tests/`", above). The word "refused"
below says so of that list and of that macOS.

## One program under test: run, scenario, perf

The three are one text with few differences, made by one function on the own-tests profile's lists
(`render_program_fence`, `sandbox.rs`); in the run profile each run gets two lines more, at its end, from a second place
(`Fence::new`, `held.rs`; "It made one", below).
The rule: a program built from the project can do nothing to what lies outside its run, and can
learn nothing of it, but for what the table says and the paragraphs below from "What such a program
could still do" on. An act is allowed only because something a program ordinarily does fails without
it (each was taken out alone, by hand, on macOS 27.0.1), but for four that are there for the harness:
in perf the launcher's second half, `perfgo`, through which the run is started (the table names it);
and in run a program's own faults (for the boundary check), the `ruharness-turns-` folders (for the
harness's own tests; both below), and the reading of one empty folder made for that run, `mine`, by
which its processes are told from others ("It made one", below; it is made anew for each run under a
random name, so no program needs it). What a program ordinarily does is a C program
(`crates/harness-oracle/src/sandbox/works.c`) that does some forty things, looks at the result of
each (of a line to the system log there is none to see) and prints a line of it. Two tests run it:
`what_a_program_ordinarily_does_works_under_every_run_profile` (`sandbox.rs`), with no confinement
and in run and scenario; and `what_a_program_ordinarily_does_works_in_a_measured_run`
(`perf/launcher.rs`), in perf. The first runs the main list with a plain build and with one that has
the memory checkers in it; the shorter lists (a second process, a given library, and what a program
is told of what it may not read) run with the plain build alone. The second has the plain build
alone. The lines of a given input and of a given library are not run in perf, where an input is a
copy in the run's own folder; those of a second process only with no confinement and in run.

| Allowed | Where, or of what | Fails without it |
|---|---|---|
| read files and their metadata, ask whether a file is there, load a library (`file-read-data`, `file-read-metadata`, `file-test-existence`, `file-map-executable`) | everywhere but `/Users`, `/Volumes`, `/private/tmp`, `/private/var/tmp`, `/private/var/folders`, the home, cargo and rustup folders, `TMPDIR` and the project; of those folders only the program itself (in perf `perfgo` too), the inputs it is given and the run's own folder, in run the one empty folder `mine` made for that run (`file-read-data` alone; "It made one", below) and the folders beside its own (wherever that lies) whose name begins `ruharness-turns-` (reading and whether a file is there, not loading a library; below), and, of the folders above the run's own folder, the metadata and whether they are there (never of the home folder). Not read are the devices of the terminals and the console. The bare question whether a file is there (`file-test-existence`) is refused by every name under `/System/Volumes/Data` and `/.vol`. Of a file in the folders named, no such name tells whether it is there (see below); of a file elsewhere the text still lets such a name be opened or its metadata be asked for, which tells it (not tried) | every program; time zones, a locale, a library in `/opt/homebrew`; a library given to the run, or copied into its own folder |
| start a program (`process-exec*`) | the program itself; in perf `perfgo` too | the run |
| make a second process (`process-fork`) | run alone | a test program that forks |
| write, a second name, a lock (`file-write*`, `file-link`, `file-lock`) | the run's own folder; for writing also `/dev/null` | files, `link`, `flock` |
| write to its own output by name (`file-write-data`, and no more) | `/dev/stdout`, `/dev/stderr` and what is under `/dev/fd`: the names macOS has for what a program has open already (see below) | `-o /dev/stdout`, as people type it |
| clone a file, read its extended attributes (`file-clone`, `file-read-xattr`) | what it may read by the first row: a system file, the program itself, a given input, its own folder's (not the `ruharness-turns-` folders nor `mine`, below); a whole folder is cloned only inside the run's own. And the extended attributes of `/dev/tty` and `/dev/console`, which the first row does not let it read: of these two names the system was asked, and answers "yes" (`the_system_says_no_to_every_act_a_program_may_not_do`); of the other terminals' devices it was not asked. Nothing needs it, and it was not tried | `clonefile`, `getxattr`; Rust's `std::fs::copy` |
| ask about the disks (`fs-info`) | all of them: `statfs` by the path of something the run may ask about, `getfsstat` with no path the list of every mounted disk | `statfs` |
| named semaphores (`ipc-posix-sem-*`) | any, by name | `sem_open`, the one semaphore of C that macOS has (`sem_init` is not there) |
| signals (`signal`) | itself; in run also what it forked | `raise`, `kill` |
| a priority (`system-sched`) | itself, in all three | `nice` |
| ask about a process (`process-info-pidinfo`, `process-info-rusage`) | itself; the first in run also of what it forked | its own path; in run its child's; `proc_pid_rusage` |
| one service of the system (`mach-lookup`, `mach-derive-port`) | `com.apple.system.opendirectoryd.libinfo`, which answers for every account of this computer | `getpwuid`, `getpwnam` |
| read what the system tells of itself (`sysctl-read`) | all but other programs' arguments: more than settings, see below | the number of processors; the memory checker |
| system calls (`syscall-unix`, `syscall-mach`, `syscall-mig`, `system-fcntl`, `system-mac-syscall`) | all but the numbers that ask for control of a process and those of System V shared memory, semaphores and queues | every program; the memory checker |
| have its own faults sent to itself (`mach-task-exception-port-set`) | run alone, itself | the boundary check, which says of a Rust that did so that it tampered with the guard (`each_integrity_check_catches_its_own_tamper`, `tests/boundary.rs`) |

Refused is all else, by the same rules as in the own-tests confinement (there each is said in
words): the network; whether a file it may not read is there, by the names told of there; the
terminal it was started from and every other; signals to a process outside; questions about one, but
for the system's plain list of processes; control of any other process; every other service of the
system (the clipboard, the keychain, notifications, the log, Apple events, jobs); shared memory by
name; device drivers; mounting; and starting any program but itself (in perf but itself and
`perfgo`), by itself or through the system. In scenario and perf a second process too: the call
fails in the first and ends the program in the second. (`getpgid`, `getsid` and `getpriority` of
another process, which tell its group, its session and its priority, fall under no rule here as far
as is known. They were not tried. A line sent to the system log is lost without an error: the log's
service is refused, and C's `syslog` tells the program nothing of it.)

Beyond the own-tests profile are: that one service; reading the extended attributes of what the run
may read; a clone of any file, but of no folder, that lies outside the run's own folder and that it
may read (there only of the run's own); asking `proc_pid_rusage` of itself; the program (in perf
`perfgo` too) and the inputs it is given, read, asked about, cloned and loaded where they lie, and the program
(and `perfgo`) started there, in a closed folder too (there the program lies in the run's folder); its own folder whole, to write and to give second names in (there
three folders inside the run's); in run the program's own faults; in run reading the folders
beside the run's own folder, wherever that lies, whose name begins `ruharness-turns-` (reading and whether a
file is there, and no more: nothing of theirs is cloned or loaded as a library, and their extended
attributes are not read); and in run reading the one empty folder `mine` that is made for that run
(`file-read-data` and no more; "It made one", below). The harness's own tests make the
`ruharness-turns-` folders, to tell a program that it is to wait as on a busy machine; nothing else
does.

**Some refusals rest on how such a text is read**, which was found by trying it (we know of no
document that says it): a rule on one act holds against a rule on a group of acts, wherever the two
stand. They are acts refused by their own names whose group a later line allows, with no line after
it that refuses them again. A script over the 210 names and the three groups these texts allow
(`file-read*`, `file-write*`, `process-exec*`) gives four of them (2026-12-25): `file-read-xattr`,
`file-write-setugid`, `file-write-finderinfo` and `process-exec-update-label`. (`file-write-flags`
and `file-write-acl` are refused once more at the end of each text, and hold however it is read.)
In run the extended attributes of the `ruharness-turns-` folders are not read, though a later line
allows `file-read*` there, because `file-read-xattr` is refused there by its own name. In run,
scenario and perf a file inside the run's own folder gets no set-user-id mark and no Finder's marks,
though a later line allows `file-write*` there, because `file-write-setugid` and
`file-write-finderinfo` are refused by their own names. And `process-exec-update-label`, of which we
know the name only, is refused by its own name, though a later line allows `process-exec*` for the
programs given. In the own-tests confinement the list at the top refuses all four by their own
names, and later lines allow the three groups: reading and starting programs wherever a run may
read, writing in the folders a run may write. The rules are in the pinned texts, but no test tries
or asks whether `file-read-xattr` is refused for the `ruharness-turns-` folders, or the two marks
inside a run's own folder; and of `process-exec-update-label` the test that asks the system asks
plainly, not of a program given.

Three allowances of run, scenario and perf rest on the same reading, the other way round: each is
allowed by its own name and stands before a refusal of its group. They are the look-up of the one
account service (`mach-lookup` and `mach-derive-port`, before `(deny mach*)`), a program's own use
(`process-info-rusage`, before `(deny process-info*)`), and in run a program's own faults
(`mach-task-exception-port-set`, before `(deny mach*)`; a later line also refuses that act by its
name without saying of whom, so this one rests as well on the second thing found by trying: of rules
on one name, one that says of what holds against one that does not). Read otherwise the three would
be refused, nothing would open, and the tests that run a program would show it (`works.c` has the
lines "own account" and "own use").

**The names of what a program has open already** stand for whatever file is open under the number:
`/dev/fd/3` may be a file outside the run that the program opened for reading. So only writing data
is allowed by them, in the own-tests confinement too, and not the mode, the times, the owner or the
attributes. In all four a test has a program open a program file for reading only and ask, by
`/dev/fd/<number>`, for the mode and the times the file already has; both are "not permitted", and
with no confinement both are done. In run, scenario and perf the file is the asking program's own,
and the test looks at it from outside too: its mode and the time of its last change are what they
were (the two tests of `works.c`). In own tests the file is the program the suite was given, and the
test does not look at it from outside (`a_suite_reaches_nothing_of_the_computer_but_its_own_folders`,
`crates/harness-cli/tests/own_tests.rs`). Tried by hand on macOS 27.0.1 (2026-12-25), with a file
outside the run, open for reading only, which was unchanged afterwards in both confinements:

| Asked by `/dev/fd/<number>` | No confinement | All writing (`file-write*`) allowed by the names | Writing data alone, as it is |
|---|---|---|---|
| the mode (`chmod`), the times (`utimes`), the owner (`chown`, to itself); `fchmod` of the open file | done | not permitted | not permitted |
| an attribute (`setxattr`) | not permitted | not permitted | not permitted |
| the length (`truncate`); opening it for writing | permission denied | permission denied | permission denied |
| a line to `/dev/stdout`, opened by name | arrives | arrives | arrives |

So macOS judged the file behind the name even with all writing allowed by it. For the mode, the
times, the owner and the attributes the rule does not rest on that. For the length, and for opening
such a name for writing, it has no refusal of its own, for writing data is what it allows by these
names: what refused them in the trial was macOS itself, with no confinement too, which we take to be
because the file was open for reading only. No test tries these two.

**A clone** of a file gives nothing that reading it does not, but the file's extended attributes. It
is allowed wherever the table's first row lets a file be read, but in the `ruharness-turns-`
folders, because Rust's `std::fs::copy` makes
one first and, where that is "not permitted", does not go on to read and write: it gives the error
back, and a right Rust piece would fail where its C passes. A clone keeps the file's flags: one of a
locked file is locked too, and the harness then cannot remove that run's folder, which stays in the
temporary folder (seen by hand). **A copy over a file that is there** (the same `std::fs::copy`,
which then calls `fcopyfile`) succeeds and brings the contents, the mode, the times and the extended
attributes (a line of `works.c`), but neither flags (hidden, locked, stored compressed) nor access
rules, whose acts stay refused.

**A folder is never cloned from outside the run's own folder.** `clonefile` takes a whole folder in
one call, and macOS asks about the folder named and not about what is in it: with a project at
`/opt/work/p`, a clone of `/opt/work` would put the project where the run may read it. So a clone of
anything that is a folder is refused, but inside the run's own folder. The two tests of `works.c`
try it in all three on a small folder of the system (`/private/etc/pam.d`): "not permitted", and
"yes" with no confinement. What the refusal is for is shown under the score profile alone, by
`a_clone_of_the_folder_above_brings_the_closed_one` (`sandbox.rs`), with folders of its own: with
the refusal taken out of the text the folder above is cloned and the closed file is read in the
copy; with it nothing is copied.

**Asked.** The test `the_system_says_no_to_every_act_a_program_may_not_do` (`sandbox.rs`) asks the
system (`sandbox_check`) about a program held in each of the three. About each act on the profiles'
lists of what is refused (`ACTS_REFUSED`, `ACTS_SHAPED` and `PROGRAM_REFUSED`) it asks plainly, and
wants "no". Among those are acts allowed in one shape only, or of the program itself only: asked
about plainly they answer "no" too. Two answer "yes", a clone and extended attributes, for they are
allowed everywhere but in the fenced folders. By path it asks about reading a file and its metadata,
whether it is there, writing and making one, a second name, a clone, its extended attributes, a
lock, loading it as a library, a terminal's settings and starting a program; not each of these of
each file, but of files the run may touch and of files it may not, and it wants "yes" and "no" as
the table says. It asks the same way about the one service ("yes") and five others ("no"); about
writing each of the names in `/dev`, of which only `/dev/null` answers "yes" (about the names of
what the program has open itself macOS gives no answer); and about a second process, in run ("yes")
and scenario ("no"), not in perf, where the question itself ends the program. A second name is
refused by a rule of its own and asked about by path only; signals are not asked about, but tried.

What the table allows beside is not asked about, nor whether what is allowed of the program itself
is allowed of it; that these work is shown by a run. The facts of the disks, named semaphores,
signals, what the system tells of itself, the system calls, handing out the one service
(`mach-derive-port`), the metadata of the folders above, the program's own output by name, and its
own priority, path and use each have a line in `works.c`, or more; a program's own faults are shown
by the test named in the table.

Of a program in no confinement the plain questions, those about files and those about services must
be answered "yes", but for six acts macOS keeps from every ordinary program, which the test names:
`boot-arg-set`, `mach-host-exception-port-set`, `mach-host-special-port-set`,
`opendirectory-user-modify`, `system-kas-info` and `system-nfssvc`. (Of the names in `/dev` it wants
a "yes" of four only, for macOS itself says "no" of some of the others.) (Of a path where nothing
is, macOS says "no" to every program and every act; so only paths that are there are asked about.)
The system calls refused by number cannot be asked about: they stand in the text and no more. The
text of each of the three is held by a test, written out by hand but for one line:
`the_run_profile_confines_a_built_binary` (run and scenario) and `the_perf_profile` (`sandbox.rs`).
The one line is the long list of acts refused by their names, which these two tests take from the
constant the profile itself is made with (`ACTS_REFUSED`): a name dropped from it would not make
them fail. For run, what these tests hold is the text before the two lines on `mine` and `beside`
that each run gets at its end ("It made one", below). That a run is given the text that was rendered
for it, then those two lines and nothing else is held, for run, for the scorer's and for that of the
scorer's build, by `a_run_is_given_the_rendered_text_and_two_lines` (`held/tests.rs`), which writes the
two out by hand.
That they tell a run's processes from others is shown by runs in the three profiles that get them
(`what_a_program_started_is_gone_when_its_run_has_ended`); that without them nothing is said of a run
that made a process is shown under the scorer's profile alone
(`nothing_is_said_of_a_run_whose_processes_are_not_told_from_others`, which also shows that a run
that made none is told as ever); and that the run's rules do
not name the launcher is shown by `the_witness_is_gone_too` (all in `held/tests.rs`). The long list
of refused acts is written out by hand in the own-tests profile's test,
`own_tests_profile_is_pinned` (`sandbox.rs`), and the profiles share the constant.

**Tried by tests**, from inside, each on something of the test's own or without effect (signal 0 is
checked like any other and does nothing; `SIGCONT` does nothing to a program that is running; of a
service only the look-up is made, and nothing is asked of it). All of it is refused:

| Tried | In | By the test |
|---|---|---|
| signal 0 from one process of the test to another | all three | `no_signal_goes_from_one_run_to_another` (`sandbox.rs`) |
| signal 0 to the program that started it and to the harness | perf | `no_signal_leaves_the_sandbox` (`perf/launcher.rs`) |
| a second process, and `SIGCONT` to the test that started it | scenario | `a_scenario_run_cannot_fork_or_signal_another_process` (`confine.rs`) |
| a second process, in four ways | perf | `every_way_to_start_a_process_is_killed` (`perf/launcher.rs`) |
| a connection to a port of this computer on which the test listens; listing the cargo or the rustup folder; making a file beside the harness's own test program | run | `sandbox_denies_network_home_reads_and_stray_writes` (`exec.rs`) |
| in a test project: opening the C's recorded output and `harness.toml`, making a file in the build folder; listing the home folder; `/usr/bin/true` through `system` | run | `built_binaries_are_confined_to_their_inputs_and_tmpdir` (`tests/mini_target.rs`) |
| the same but for the home folder, and `/usr/bin/true` by `exec` | run | `a_built_binary_cannot_read_the_target_root` (`confine.rs`) |
| listing a test project's top folder and making a file in it | run | `a_test_program_starts_in_its_own_empty_folder` (`confine.rs`) |
| starting a program the profile does not name | perf | `an_exec_the_profile_denies_never_starts` (`perf/launcher.rs`) |
| opening the other side's program | perf | `a_run_cannot_read_the_other_side` (`perf/launcher.rs`) |
| opening a file in a folder of the test's own through a link the program made | scenario | `a_link_in_the_place_of_a_run_s_folder_is_not_followed` (`confine.rs`) |
| a clone of a small folder of the system; `access`, `stat` and `fopen` of a name that is not there, in a closed folder; `fsgetpath` of a file there | all three | the two tests of `works.c`, above |
| giving its own program file, open for reading, the mode and the times it has, by the name of its number | all three | the two tests of `works.c`, above |
| looking up a service that opens apps | run, scenario | `a_run_cannot_open_or_start_anything_through_the_system` (`sandbox.rs`) |
| looking up those, and those of Apple events and jobs | perf | `nothing_opens_or_starts_outside_the_sandbox` (`perf/launcher.rs`) |

The clipboard, the terminal, control of a process, another process's priority, System V pieces,
shared memory, device drivers and a write to another run's files were only asked about, or stand in
the text alone: no test tries them in these three. By hand, on macOS 27.0.1 and in all three, the
other names of a fenced file were tried, with two names in a folder of the harness's own, one of a
file that is there and one of none: other letter case (`/USERS/…`), the disk's other name
(`/System/Volumes/Data/…`) and the file's number (`/.vol/<disk>/<number>`), asked with `access`,
`stat`, `open`, `listxattr` and `clonefile`. Every answer was "not permitted", so none of these
tells whether a file is there. Other ways to name one, but `fsgetpath` (below), were not tried.

**What such a program could still do**: use the processor and the memory until its time limit; fill
the disk through its own folder; read the system's files and what is readable outside the folders
named above (`/Applications`, `/Library`, `/opt/homebrew`), extended attributes included; and use,
remove or leave behind named semaphores, those of the same user's other programs too, by their
names. Two things can stay on the disk outside the run, in any of the three. When a program crashes,
macOS itself may write a crash report into the person's Library folder, as it does for any program.
And the run's own folder stays in the temporary folder when the harness cannot remove it: after a
clone of a locked file (seen by hand), and maybe after one of a file whose access rules forbid that
it is deleted, for a caller may ask that a clone keeps them (`CLONE_ACL`), or after a program has
made folders very deep inside one another (both inferred, not tried). What a program puts
in its folder's place goes with the run, whatever it is: a folder with all it holds, anything else (a
plain file, a pipe, a socket, a link) by its name alone, and what a link that is there when the
harness looks points to keeps its content
and its permissions (`whatever_stands_in_a_folder_s_place_goes_and_no_link_is_followed` and
`rights_are_given_to_no_folder_behind_a_link`, `clear.rs`). Folders that a program shut are opened up
for it a level at a time, and those of a level share one start of `/bin/chmod -h` as far as their names
fit in 128 KiB, so a run that leaves very many does not hold the harness by the start of a program for
each (`folders_that_were_shut_share_one_program`, `clear.rs`). All folders of a level, shut or not,
are looked at before that start and listed by their names after it, so a process that is still alive
(one that a compiler left, or a program run with no confinement; those of a test program, of the
scorer and of the scorer's build are ended, but for what "What is not covered" names below) has a
moment longer than with a start for each to put a link in the place of one of them, or of a folder
above one. What was found by reading that could then
happen, none of it tried: with a link above, something of the person's own that has the same name
behind it gets its owner's rights, and, when it is a folder, so do the folders below it whose owner
lacked one; with a link in a folder's own place, the folders inside the one it points to, and below
those, whose owner lacked a right get it, and that one itself does not. (A right given through a
handle is given by setting the mode anew, so such a folder would also lose a sticky or set-group bit
it had.) The removal that follows goes into no link inside the folder it removes, so nothing behind
one there is removed. It does follow a link in the place of a folder above the one it removes: then
whatever has the same name behind that link is removed, a folder with all it holds (as before, and not
tried either). The listing by name is older than the shared start. What can have grown is the moment
between the look at a folder and the listing of it, and the moment between that listing and the look
at the first folder found in it: both can now take in work on the other folders of the level, and the
second the reading of the rest of the folder's own names. For the folders found after the first, that
second moment may be longer or shorter than it was: what lies below those found before them, with its
starts of `chmod`, is no longer walked in between. When something cannot be removed no
result hangs on it, and the command says so at its end, in one line on its error output
(`what_could_not_be_removed_is_said_in_one_line`, `clear.rs`). Folders that were left on purpose, for
processes of a run may still be there (below), have a line of their own before that one: it names each,
and says that restarting the computer ends those processes and that they can be removed after that
(`a_folder_left_on_purpose_is_said_in_words_of_its_own`, `clear.rs`).

**In run, in the scorer's confinement and in that of the scorer's build, where it may make a second
process, none outlives the run** (since 2026-12-26; `held.rs`). (In the third the program is `cargo`,
and the run is one build.) The program is started by a small helper of the harness's
(`heldrun.c`, built on first use into the harness's own cache, as perf's launcher is; `held-runner-`
and a hash). The helper leads a session of its own, and the program a group of its own in that session
and no session, as it led none when the harness itself started it. Two things hang on that:

- the group can hold nothing foreign: no process may join a group of another session, and this session
  was made for this one run, so whatever is in the group descends from this helper;
- the program's parent is in its session and in another group, as before there was a helper. Where a
  group has no such parent the system drops the signals that stop a program at a terminal, SIGTSTP,
  SIGTTIN and SIGTTOU, and what leads a session may not make a group. So a program that stops itself is
  stopped until its limit, one whose child stops itself sees that
  (`a_program_that_stops_is_stopped_as_it_was`), and `setpgid(0, 0)`, `setpgrp()` and `setsid()`
  answer the program and a child it makes as they did
  (`a_program_leads_a_group_and_no_session_as_it_did`). Opening `/dev/tty` is refused in the same words
  too, "Operation not permitted" (`the_terminal_answers_as_it_did`, in the three profiles, with a
  terminal made for the test). All three are in `held/tests.rs` and make each run with the helper and
  without.

Before the program is let go the system is asked to say when it makes a process, in whatever way
(`EVFILT_PROC` with `NOTE_FORK`).

- *It made none*: nothing is searched, and nothing else is signalled. (At the limit, at too much
  output and when the run is told to stop, the program itself is ended, by its own number.)
- *It made one*: when the program has ended it is not waited for yet, so its number and its group's
  stay its own. That group is ended, and then every process that left it: these are found as those of
  a project's own tests are ("The end of a run", above; the listing and the questions are one text,
  `run_end.c`), until eight lists in a row hold none. A process is of the run when it may not read the
  home folder, may not read one empty folder of the harness's, and may read another beside it that was
  made for this run (`$TMPDIR/ruharness-marks-<random>/`, `beside` and `mine`, removed with the run).
  Where that temporary folder lies in a folder the run may write, it is an error that says to set
  `TMPDIR` to another, before anything is started (`marks_that_a_run_could_write_are_an_error`).
  Two lines at the end of the profile say the last two, in all three alike; the run can write
  neither folder. The refusals are asked first: a program that puts itself into some other sandbox
  while it is asked may read everything before and nothing after, and asked the other way round it
  could answer as the run does. The home folder is asked about once more, last: the number of a
  process that ends meanwhile may be given to a new one, and one in no sandbox may read that folder.
- *The answers are proven first*, for every run that made a process. They must not take the helper or
  the harness for the run (asked before the program is let go, and again here), and they must take a
  witness for it: the helper starts its own program once more, which only waits until its input ends,
  in the run's rules and one line more. That line lets this one program start and be seen to be there
  (`process-exec*` and `file-test-existence` of its path); it may not be read, and the program under
  test never has the line. (Where the system has no room for one more process, it is tried again for
  five seconds.) The witness says that it runs, is asked about, and is gone before the
  search: it ends when its input does, and is killed, by its own number, if it has not ended ten
  seconds later. Where the answers are wrong, or no witness can be had, nothing is signalled on them,
  and the run ends in the error that says that its processes may still be running. All of it rests on
  this: no process of a run can put itself into a second sandbox, in which its answers would be
  others. One search is made without a witness, the one after a helper that was itself ended or stuck:
  nothing is said of that run whatever the search finds, for it always ends in the same error.
- *Its output must end too.* When the helper has said that all are gone, whoever still holds the
  program's output open is of the run: after ten seconds that is the same error. Not when the program
  printed too much: there the reading stops at the cap, and whether the output ended is not seen. Such
  a run is never a pass.

The same is done at the limit, at too much output, at a signal to the harness, and when the harness is
gone, also by SIGKILL: the helper watches it. (After a SIGKILL nobody is left to remove anything: the
run's processes end, but its folder and that of its two empty folders stay in the temporary folder.
When the helper is ended by SIGKILL as well, nobody is left to end the run either: its processes go on,
in the confinement, until they end by themselves or the computer is restarted (not tried).)

Only when the helper has said that every process of the run is gone does the harness read the rest of
the output, look at the run's folder, read a record back and remove the folder.

While a run is live, or is not known to have ended, the harness leaves the run's own folder and that
of its two empty folders alone, at an error and at a stop signal too: the helper asks about the empty
ones to the end, and of what is not there every process is refused the reading. Of a scorer's build
that is not known to have ended the two folders it may write beside its own, which are kept from one
build to the next, are left and named too, and the error says to restart the computer before the
command is run again. (The next command does not know of it: it would take the cargo home away and
build.) A stop signal waits until no run is live, a project's own
tests among them: for a moment, or, on a computer so busy that a helper needs all its time, for at most
a minute, which is more than a helper that is not stuck may take
(`a_stop_waits_as_long_as_a_run_s_helper_may_take`, `live_runs.rs`). When a run is live after two
seconds of that, the command says one line on its error output, once, and waits on
(`a_wait_is_told_once_and_only_when_it_is_long`, there; the words:
`a_stop_that_takes_a_while_says_one_line`, `crates/harness-cli/src/main.rs`).

The tests of a run's end, all in `held/tests.rs`:

| What | By the test |
|---|---|
| a second process made by `fork`, `vfork` or `posix_spawn`, one that left the group (`setpgid`, `setsid`, `posix_spawn` with either flag), a chain of twenty, and one whose program first took its own folder away: gone when the run has ended, in the three profiles, shown by a pipe that every process of the run holds; each is known to have been made; a program that makes none is not searched after | `what_a_program_started_is_gone_when_its_run_has_ended` |
| a program that ends the moment it has made a process, which leaves the group: gone too, in the three profiles, and the witness was recognised | `what_a_program_left_as_it_ended_is_found` |
| the witness is gone when the run has ended, shown by the same pipe, also one built so that it never ends by itself; one that does not start is the error that processes may still be running; the program's own rules do not name the helper | `the_witness_is_gone_too` |
| a process of the run asks for a second sandbox for itself, in the three profiles: refused; the same program in no sandbox gets one | `no_process_of_a_run_can_enter_a_second_sandbox` |
| a process that enters a sandbox while it is asked about, and a number given to another process between two questions, are not of the run (with a stand-in for the system's answers) | `a_process_that_enters_another_sandbox_meanwhile_is_not_of_the_run` |
| the number of a process that has ended and was waited for is not of the run (only asked) | `a_process_that_has_ended_is_not_of_the_run` |
| the system does not give the program's end: an error, never a program that ended well, and nothing is signalled | `an_end_that_is_not_learned_is_an_error_and_nothing_is_signalled` |
| the helper says that all are gone, and the output or the error output stays open: an error, and the run's folder is left alone | `an_output_that_does_not_end_is_a_process_of_the_run` |
| the exit code, twelve fatal signals, the limit and too much output reach the harness as they do without the helper, whether a process was left behind or not | `a_program_s_end_is_told_as_it_was` |
| the harness told to stop, and the harness ended by SIGKILL, in run and in the scorer's build | `a_run_ends_with_its_harness` |
| of the scorer's build: it can make no file in the folder that its temporary one and the marks lie in, nor in the marks, nor take one of them away (asked, and tried); of this computer's shared temporary folders it is only asked, and the answer is "no"; it starts no set-user-id program | `a_scorer_s_build_writes_its_own_folders_and_no_shared_one` |
| the suite holds the home folder: the processes of the scorer's build are told from others all the same | `a_build_in_the_home_folder_is_told_from_others` |
| a scorer's build that may still be running: what it could write is left and named, in words of its own | `a_build_that_may_be_alive_keeps_all_it_could_write` |
| a helper that is stuck, or ends without its record, or says what cannot be read, or that some could not be ended: an error, never a pass, and the run's folder and that of the two empty ones are left alone | `a_launcher_that_does_not_answer_is_an_error_and_the_folder_stays` |
| while a run is live both folders are left alone, and when it has ended both are removed | `a_live_run_keeps_its_folder_and_its_marks` |
| rules under which the witness answers as no process of the run would: an error, whether the program ended at once or was stopped at its limit; its group is ended, for that number is its own, and no process is signalled on such answers. No folder to ask about: an error, and nothing is started | `nothing_is_said_of_a_run_whose_processes_are_not_told_from_others` |
| the system has no room for the witness: one that comes later is recognised; when none can be made, the error | `a_witness_waits_for_room_for_a_process` |
| the helper cannot be built, or was changed, or the two empty folders or the socket to it cannot be made: nothing is run | `without_its_launcher_no_test_program_is_run`, `a_changed_launcher_is_not_run`, `without_its_marks_no_test_program_is_run`, `a_run_without_a_socket_is_none_that_may_be_alive` |

There is no way past the helper: where it cannot be built or cannot ask the system, the program is not
run, and the error says why. It is built, as perf's launcher is, only with a compiler that the system
owns.

What is not covered:

- *a chain of processes that each start the next and end, faster than it is swept*: in theory it could
  still be missed. It stays in the confinement, and no limit holds it: until it ends or the computer
  is restarted it can use the processor, the memory and the disk (the rule on writing names the run's
  folder by its path, so it can make that folder again; inferred from the rules, not tried);
- *a number given again between the last answer and the signal*: a process of the run that ends in that
  moment, and whose number the system gives to a new process at once: a thing of theory, for macOS
  gives numbers out one after another and is long in coming back to one, but no question rules it out;
- *the tool and the map confinements* (the compilers, `cargo`, `nm`): what they leave behind is ended
  only with their group, at the limit. That is every start in the table under "Whose code runs where a
  tool is started", below, that is in the tool or the map confinement. Nearly every one of them makes
  processes (18 of the 22 tool runs of one check of a small piece, counted by hand on 2026-12-26), so
  ending them this way would cost that check about 1.4 seconds, 16 in 100 (reckoned from both counts,
  not measured). What runs there is the first `cc`, `cargo`, `rustc` and `nm` on the person's `PATH`;
  the table says for each start what keeps the project's code and a model's from running with them. Two
  ways that we know of stay open: a fault in a compiler, which code it only reads could use (a thing of
  theory), and a program that the person's own cargo settings name in the place of `rustc` or around it,
  which `cargo` starts;
- *a run with no confinement at all* (a computer without `sandbox-exec`, or `--allow-unsandboxed`):
  nothing tells its processes from others there, and what the program leaves behind goes on;
- *the process slots of the person's account*, which a program can use up until its limit. When it
  fills them with children that left its group, there may be no room for the witness either: then the
  run is the error that its processes may still be running, and those children go on, in the
  confinement, until they end by themselves or the computer is restarted. The tests show the waiting
  and the error with a stand-in for the system's refusal, and use up no slots.

In scenario and perf no second process is made (the two tests in the table of what was tried, above).

**After a run the harness, which is in no confinement, reads what the run left.** It looks at the
run's folder after a piece's test program and before and after a scenario, and compares what was
left (perf looks at none); and it reads back one record, by a name of its own, after a run of the
boundary check, of the features map, of a watched run and of the scorer (`boundary_run.rs`,
`featuremap.rs`, `watched.rs`, `bench.rs`). A program may write its folder, the folder
itself included, and so may put a link in its place, or in that of the temporary folder above it.
The harness does not follow such a link: it is what the run left, one entry like any other, nothing
behind it is listed or read, and a record is not looked for there: the run left none. The tests are
`a_link_in_the_folder_s_own_place_is_recorded_and_never_followed` (`left.rs`),
`a_link_in_the_place_of_a_run_s_folder_is_not_followed` (`confine.rs`, in run and scenario) and, for
the scorer's report, `a_report_behind_a_link_is_no_report` (`bench.rs`, with no run). The example
`cut_proof.rs`, which is run by hand, looks at what its runs left by code of its own (`left_in`,
`tests/common/cut_proof.rs`): it reads and then empties the plain files, and says and leaves alone
whatever is none (`what_a_run_left_is_emptied_and_no_link_is_followed`, `tests/cut_file.rs`).

A program may also shut its folder, or the one above, so that the harness cannot look into it. That
folder is then the one entry, with the permissions the program gave it, never an empty folder
(`a_folder_that_was_shut_is_recorded_as_shut`, `left.rs`;
`a_run_that_shuts_its_folder_does_not_hide_what_it_left`, `confine.rs`). So what a run is told can
change for a program that shuts its own folder: a Rust that shuts it differs from a C that does not.
The check says so without a name. Where the C's folder holds nothing it says `files left differ (0
vs 1)`: the case both tests show. In a usual scenario the input stands in that folder. Where the C
left nothing beside it, its look holds that one entry; the shut folder is one entry too, under
another name, and the check says `files left differ (other names)`. Where the C's look holds more,
the check gives the two numbers (`3 vs 1`). No test shows these two. Where both sides shut it alike,
what lies in it is not compared, and a pass counts the folder itself as one file that is identical.

**Between a look at something and its opening nothing can change any more**, for by then no process of
the run is alive (above). The harness does not lean on that alone: a file that a run left is opened
without following a link and without waiting, and what was opened is asked whether it is the plain file
that was seen; what took its place is recorded as what it is, and a record that is none is no record. So
a named pipe in the place of a file, whose opening would wait for a program to write to it, holds
nothing up (`what_took_a_file_s_place_after_the_look_is_recorded_as_what_it_is`, `left.rs`).

**What such a program could learn**, beside what it can read: of every account of this computer the
whole record (the login name, the full name, the home folder's path, the groups), and on a computer
joined to a company's directory a look-up may go on to that directory's server (not tried here), and
the name asked for goes with it: the program chooses that name, so this is a small way out for what
it knows; every mounted disk with its name, its size and where it comes from, which for a network
share should be its server's name (`getfsstat` listed all this computer's own disks; no share was
there to see); the plain list of the processes (numbers, names, owners); from `sysctl`, beside the
computer's model, name and settings, its network cards with their addresses, its routes and the list
of its open connections; and how busy the computer is, its load and the memory in use (each was seen
to be told, by hand). The arguments of another program are refused. By the text of the rule, which
names no process, a program's own are refused too; tried by hand on macOS 27.0.1 in all three, macOS
told a program its own all the same.

**What it is told of a name in a folder it may not read** is "not permitted", whether a file is
there or not (for a name that is not there the two tests of `works.c` hold it in all three, with
`access`, `stat` and `fopen`; for one that is there it was tried by hand, as said above). Until
2026-12-25 the run profile let macOS say "no such file" of a name that is not there (tried by hand).
So a program that looks for an optional file in the home folder, in the project, in a shared
temporary folder (`/tmp`, `/var/tmp`, `/var/folders`) or on another disk (`/Volumes`), and goes on
only when it is told "no such file", stops now, all in C and with the Rust in it alike. How often a
program asks there without naming the folder depends on where it starts. A test program, a scenario,
a watched run, a measured run and `doctor`'s lines start in a fresh folder of their own, with
nothing in it but their inputs: a bare name that is not there is "no such file". The whole program
on the check's own samples and the project map's trial start in the project's top folder: every bare
name there is "not permitted".

**Other disks and the shared temporary folders are closed since 2026-12-25** in run, scenario and
perf. Before that day the three closed the home folder and the project alone, so a program that
loads a library or reads a file from `/Volumes/…` or `/tmp` worked in a run, and is refused now, all
in C and with the Rust in it alike. A file it needs can be given to a scenario as one of its `files`
(or as its input), from a copy in the project; a library can be installed where a run may read it,
such as `/opt/homebrew`.

**Nor is it told a closed file's name by its number.** `fsgetpath` gives the path of a file to who
knows its disk and its number. Asked for a file of a test's own in a folder the run may not read, it
answers "not permitted" in all three (the same two tests). Of a number that no file has it answers
"no such file" (the same tests), so a program can learn that a number it guesses belongs to some
file it may not read; not which, nor where. By asking about many numbers it could estimate how many
such files the disk holds, and by asking again see some come and go (inferred, not tried). The call
names the disk as well: by the text any mounted disk could be asked about, not only the one the
run's folder is on (inferred, not tried). (In the own-tests confinement the same, tried by hand on
2026-12-25.)

**The launcher of perf** does not ask the system about the profile before each run, as the own-tests
helper does; the test named under "Asked" asks instead. Every stored measurement names the launcher's
version, and that version is raised only when a change to the launcher may alter what a run measures
(`crates/harness-core/src/perf/mod.rs`). Its text changed on 2026-12-26 (every signal goes by one
guarded function, it keeps its children itself until it has waited for them, and a wait that fails is
said) and the version stayed, so no stored measurement was
marked as made with another.

## The tools, the map's compiler, the benchmark's scorer and its build

These allow what they do not refuse. The scorer's build has the tool profile with five things other
(`render_scorer_build_profile`): in the place of the shared temporary folders and the person's it may
write one temporary folder of its own, which is its `TMPDIR`, is made for that build and goes with it;
it may start no program that runs as another user or group by its mark (set-user-id, set-group-id); it
may not mount or unmount; it may give no second name to a file outside the folders it may write; and
the home folder itself may not be listed, also where the suite is that folder or holds it (what lies in
the suite may be read there as ever). What is said of the tool profile
below holds for it but for these five; but where "the three" stands below it is the tool's, the map's
and the scorer's, and what was asked or tried of them by hand was not asked or tried again of the
scorer's build.

Refused, in all four: the network; starting anything through
the system (opening an app, a document or a web address, Apple events, launchd jobs, and the
services that do them); signals to a process outside; control of another process by the names
`mach-priv-task-port`, `mach-task-inspect`, `mach-task-name`, `mach-task-read`,
`system-suspend-resume`, and by the numbers of the calls that ask for it; the terminal, reading,
writing and its settings; the clipboard's service; System V shared memory, semaphores and queues;
the camera and the microphone; `revoke`; `searchfs`; the clone of a whole folder, wherever it lies;
changing this computer's accounts (`opendirectory-user-modify`); and asking the system for an
administrator's right (`authorization-right-obtain`), on which macOS may show its password dialog.
All but the first two since 2026-12-25. What each may read and write is said under "Trust
boundaries" of the oracle; the scorer reads nothing under the home folder or the target but the
runner, its inputs and its own folder, and writes to that folder, to `/dev/null` and to
`/dev/dtracehelper` alone.

The test named under "Asked" asks the system about them in each of the four, and wants "no" (with
no confinement "yes", but for `opendirectory-user-modify`, which macOS keeps from everyone): the
network (`network-outbound`, `network-inbound`, `network-bind`); `lsopen`, `appleevent-send`,
`job-creation` and six of the services that open or start things, by name; the five names of control
of a process; reading and writing the terminal and its settings, by `/dev/tty`, and reading
`/dev/console`; one name of the clipboard's service; the three names of System V; the camera, the
microphone, `revoke`, `searchfs`, the administrator's right and the accounts; the clone of a folder
of the system and of the run's own; listing the home folder, making a file in it and reading its
extended attributes; and, with a home folder that the test makes, reading and cloning a file in it.
It wants "yes" for a clone of a file that may be read. The calls refused by number cannot be asked
about: they stand in the text and no more.

Tried by tests, and refused:

| Tried | In | By the test |
|---|---|---|
| signal 0 from one process of the test to another | all four | `no_signal_goes_from_one_run_to_another` (`sandbox.rs`) |
| looking up a service that opens apps | tool | `a_run_cannot_open_or_start_anything_through_the_system` (`sandbox.rs`) |
| reading the credentials in a pretended cargo folder | tool | `sandboxed_tools_cannot_read_cargo_credentials` (`exec.rs`) |
| reading a header beside a test project, listing the cargo folder, making a file in the project | map | `cc_compiles_and_links_under_the_map_profile` (`sandbox.rs`) |
| in a closed folder the test makes: reading a file, cloning the folder above it, cloning the file, giving it a second name (`link`) | score | `a_clone_of_the_folder_above_brings_the_closed_one` (`sandbox.rs`) |

The last of these is also told something: the closed file's name, by its number (below).

Left open in the three, because the tools need it, or because it is not plain that none does:

- every other service of the system, the keychain's among them (`mach-lookup`, `mach-derive-port`,
  `mach-cross-domain-lookup`), a list of services of its own (`mach-bootstrap`), and offering one to
  other programs under a name (`mach-register`);
- notifications (`darwin-notification-post`, `distributed-notification-post`); shared memory and
  semaphores by name (POSIX: `ipc-posix-shm-*`, `ipc-posix-sem-*`);
- reading and writing the person's settings through the system (`user-preference-read`,
  `user-preference-write`), and reading those a company sets (`managed-preference-read`);
- of a file that may not be read: whether it is there (`file-test-existence`), and with it the file's
  name to who guesses its number (`fsgetpath`; the test under score is told it): a name, not the
  contents; a second name for it (`file-link`), which no line here refuses (the scorer's build has one,
  below) and macOS itself does, as the test under score sees (not tried in tool and map); loading it as
  a library (`file-map-executable`) and a lock on it (`file-lock`), as far as the act goes: both take a
  file that is open, and to open it is refused (not tried);
- a clone of a file that may be read (`file-clone`); it goes where the program may write. Where
  reading is refused by a folder's or a file's name (but for the terminal's devices) a clone is
  refused by the same names since 2026-12-25, and a clone of a folder everywhere. That does not rest
  on what macOS asks by itself when a file is cloned, which is not known in full. What was seen, on
  macOS 27.0.1: under score with the clone's own refusal taken out the clone of a closed file is
  "not permitted" all the same (the test under score, above); in a profile that allows everything
  but one act on the closed folder, the clone was refused with any one of `file-read-data`,
  `file-read-metadata` and `file-read-xattr` refused there, and with `file-read*` refused and
  `file-read-xattr` allowed again (by hand, 2026-12-25, on two files made for it; both carried the
  attribute macOS itself puts on a new file, `com.apple.provenance`, and one had one more, set for
  the trial); and yet in the own-tests confinement, which refuses `file-read-xattr` of every file,
  the program under test is cloned (`a_suite_reaches_nothing_of_the_computer_but_its_own_folders`,
  `crates/harness-cli/tests/own_tests.rs`), and why is not known;
- extended attributes of what it may read; and of what it may write the flags, the access rules, the
  Finder's marks (`file-write-flags`, `file-write-acl`, `file-write-finderinfo`) and the quarantine
  mark macOS puts on a downloaded file (`qtn-user`, `qtn-exec`);
- handing on to another process the leave to use a file, a service, a device driver or something
  else (`file-issue-extension`, `mach-issue-extension`, `iokit-issue-extension`,
  `generic-issue-extension`), and taking such a leave (`consume-extension`);
- making a second process (`process-fork`), which scenario and perf refuse and compilers and
  `cargo` need;
- of another process: its path, its open files and its use of the computer (`process-info*`), its
  arguments (`sysctl-read` of `kern.procargs…`, which the other four refuse), the group of processes
  it is counted in (`coalition-info`); its priority (`system-sched`); the state of its code
  signature (`process-info-codesignature`, `process-legacy-codesigning-*`); what its confinement
  lets it do (`sandbox-check`); its special and its exception ports (`mach-task-special-port*`,
  `mach-task-exception-port-set`), though the calls for both take the process's control port, which
  is refused above; what the system keeps for it by its number (`process-info-setcontrol`,
  `process-info-dirtycontrol`, `system-memorystatus-control`);
- device drivers and input devices (`iokit-*`, `hid-control`); the settings of any device but a
  terminal (`file-ioctl`); commands to the camera's image processor (`isp-command-send`) and to the
  speech recogniser (`asr-parser-enter`); terminals of its own making (`pseudo-tty`); mounting and
  unmounting a disk (`file-mount`, `file-mount-update`, `file-unmount`, `file-graft`,
  `file-ungraft`, `system-automount`) and renaming one (`fs-rename`);
- beside the network, which is refused: the settings of a socket (`socket-ioctl`,
  `socket-option-get`, `socket-option-set`), a socket to the system's kernel (`system-socket`) and
  the system's network rules (`necp-client-open`, `system-necp-client-action`);
- memory it writes and then runs as machine code (`dynamic-code-generation`), and the rank of its
  own reading and writing (`process-iopolicy*`);
- what macOS itself keeps for the administrator, all or most of it, which no line here refuses a
  second time: the clock (`system-set-time`), a restart (`system-reboot`), the kernel's extensions
  (`system-kext-*`), settings (`sysctl-write`), debugging (`system-debug`) and own port
  (`mach-priv-host-port`), disk quotas (`fs-quota*`) and snapshots (`fs-snapshot-*`), the start-up
  memory (`nvram*`), the accounting, the audit and the swap space of the system (`system-acct`,
  `system-audit`, `system-swap`), another root folder (`file-chroot`), device files (`file-mknod`)
  and the check whether it is the administrator (`system-privilege`);
- seven acts whose names say little and which we do not know better: `exception-entitlement`,
  `process-exec-update-label`, `system-fsctl`, `system-info`, `system-mac-label`,
  `system-package-check`, and `process-codesigning`;
- for the tools the shared temporary folders, which they write (the scorer's build does not);
- for the tools and the map's compiler, starting any program of the system, those that run as
  another user (set-user-id, `sudo` among them) and the process inspectors (`lldb`, `leaks`,
  `sample`) included. The scorer may start only its own runner.

The list was held against every name the own-tests profile and the three of one program refuse or
allow in one shape only (by hand, 2026-12-25), and the system was asked about each in all three.
What some of the names mean is taken from the name. To seven more, asked about plainly, macOS says
"no" in these three with no line here that refuses them, by their own name or a group's:
`boot-arg-set`, `mach-host-exception-port-set`, `mach-host-special-port-set`,
`qtn-exec-no-quarantine`, `storage-class-map`, `system-kas-info` and `system-nfssvc`. (Of a program
in no confinement it says "yes" to `qtn-exec-no-quarantine` and `storage-class-map`, and "no" to the
other five.) `file-write-setugid`, asked about plainly, is a "no" too ("yes" in no confinement); the
line that refuses writing (`file-write*`) includes it everywhere but where they may write, and of a
file there it was not asked.

### Whose code runs where a tool is started (2026-12-26)

The list was made by reading the code, twice, for every place that starts a program. For the starts in
the tool, the map and the scorer's-build confinement, and for the scorer's own questions (the row after
its build), it holds that the harness starts only the names on its list of allowed tools
(`tools_outside_the_allowlist_never_spawn`, `exec.rs`), from its own work folder, so that no cargo
setting and no toolchain file of a project is read
(`cargo_never_reads_a_projects_config_or_toolchain_file`), and that of the `PATH` what lies in the
project (of the scorer: in the suite) is dropped (`a_project_cc_on_the_path_never_runs`): what runs is
the first tool of that name on the rest of the person's `PATH`. A flag that a project gives the compiler
must be on a closed list (`a_flag_outside_the_grammar_is_refused_by_name`). The last two rows are
started by their full paths, in no confinement and on no such list: the compiler of the helpers is the
`clang` in a folder of Apple's developer tools (`find_compiler`, `perf/launcher.rs`). By owner and
mode, that file and every folder above it (links resolved) belong to the system, none can be written
by everyone, and besides the system only an administrator's account may write one of them
(`root_owned`, which does not look at access lists; `/Applications`, where Xcode is usually
installed, is such a folder). The same is asked of the linker, its library and the folder of the
system's headers. The compiler is given no `PATH`, and asked for its version it starts in the folder
the command was started from; `claude` is the first on the `PATH`, and `harness-mcp` the one beside
this `harness` or else the first on the `PATH`, both started in the check-up's own new folder.

| Start | Tools | Confinement | What could bring other code, and what keeps it out |
|---|---|---|---|
| the check of a piece, the boundary check, a benchmark case's piece, and the pieces linked with them | `cc`, `cargo`, `rustc`, `nm` (`objdump` off macOS) | tool | the piece's crate: `check_unit_crate`, before cargo starts |
| the crate the piece's symbols are compared with | `cargo`, `nm` | tool | written by the harness, and checked again before it is built |
| the whole program with the Rust in it: for the last piece, and (one function, `build_two`, `inputs_check.rs`) for `inputs check`, `own-tests run` and `build --to` | `cc`, `cargo`, `rustc` | tool | every other piece's crate: `check_unit_crate` on each, before cargo is given it (`a_piece_made_a_procedural_macro_is_never_given_to_cargo`, `tests/program_main.rs`); the last piece's own: `check_program_crate`, and the harness writes its manifest |
| `harness export`'s trial build | `cc`, `cargo` | tool | each piece's crate is checked, and the harness writes every manifest of the copy anew |
| the speed builds | `cc`, `cargo`, `rustc` | tool | every piece's crate: `check_unit_crate` |
| the C alone: the check of a test program, the layout of structs, a cut, the map's trial link, the features map | `cc`; and `nm`, on the test program, after a report of the memory checker | tool | C is read, not run |
| the versions of the tools, for speed | `cc`, `rustc` | tool | nothing is built |
| `harness doctor` | `cc`, `cargo`, `rustc`, `nm` | tool | the harness's own few lines |
| the libraries of a benchmark case, for the scorer | `cc` | tool | C is read, and a built Rust library is linked; neither is run there |
| the project map's compiles, and its links | `cc` | map | C is read; the linked programs are deleted without being run |
| **the scorer, built twice** (the second time for the memory checker) | `cargo`, which starts `rustc`, `cc` and what the crates bring | scorer's build | **nothing does**: build scripts and procedural macros of the fetched crates run, by design |
| the versions of `rustc` and `cc`, and the place of the memory checker's library, for the scorer | `cc`, `rustc` | none | nothing of the project's or the suite's is given to them |
| the harness's own small helpers | Apple's `clang` | none | the harness's own C |
| the versions of `claude` and `harness-mcp`, in `doctor` | `claude`, `harness-mcp` | none | nothing is given to them but `--version` |

Not in the table, for the harness does not start them as tools: the programs that were built and the
command of a project's own tests, in confinements of their own (above); the harness's helpers;
`/bin/kill`, `/bin/chmod` and `/usr/sbin/sysctl`; and what the cockpit starts, `harness` itself,
`claude` for the chat, the person's editor, `ps`, `kill` and `date`.

`check_unit_crate` (`unit_crate.rs`) refuses a build script, dependencies and patches in cargo's
spellings of them, a source outside the crate, and since 2026-12-26 a library that is a procedural
macro (`proc-macro` and `proc_macro` under `[lib]`, and `proc-macro` inside `crate-type` or
`crate_type`, also beside others with a comma between them): the compiler loads such a crate and runs
its code when it builds one that uses it, as the program's crate uses every piece's. That was seen by
hand with two crates made for it. No piece the harness wrote was ever one.

**The person's own cargo settings** (`~/.cargo/config.toml`) are read by cargo in every one of these
starts of it, the scorer's too, though that has a cargo home of its own which is empty: cargo looks for
a `.cargo` folder from its working folder upward as well, and the harness's work folder lies under the
home folder. (Seen by hand with a folder that stood in for the home folder: the program its settings
named as `build.rustc-wrapper` was started. The person's own were not read.) So "the tools" are here
the tools first on the person's `PATH` and whatever the person's own cargo settings put around them. A
project cannot write there.

### The build of the benchmark's scorer

`harness bench score` and `bench check` build the scorer with `cargo build --workspace` from the corpus
and from crates the person fetched by hand (`.scorer-vendor`). Some of these have a build script and
some are procedural macros (`argh_derive`, `clap_derive`, `serde_derive` and others). They are neither
the project's code nor a model's. Since 2026-12-26 each of the two builds is a run like a test
program's ("none outlives the run", above):

- *Ended with it*: whatever the build started is gone before the harness goes on, one that left its
  group too. When that cannot be said, it is an error, and what was built is not used by that command.
  The next command does not know of it (read). It empties the cargo home and gives the kept target
  folder to cargo, which takes what it finds finished there as built. So restart the computer first, as
  the error says. When the command is run again without that, a process that is still alive could
  (inferred from the code and the rules, which name the folders by their paths; not tried) write into
  the new cargo home and the target folder while the new build runs; put another runner in the place of
  one after the harness looked at it, which still runs only in the scorer's confinement (read), so that
  the score could be false; and, while the old cargo home is emptied, do what the paragraph on removal,
  above, says of a process that is still alive when folders are opened up.
- *Which files it may write*: the target folder it builds into (`.bench/scorer-target-<12>`, or the one
  with `-asan`), its cargo home (`.bench/cargo-home`) and its temporary folder, beside `/dev/null` and
  `/dev/dtracehelper`. Until then it could also write the shared temporary folders and the person's.
  macOS's `cc` keeps there, in a file `xcrun_db`, where it found which tool. We take it that what stands
  in that file could decide which program a later `cc` starts; that is inferred, and it was neither
  tried nor looked into. The scorer's build can no longer write it; the other starts of the tool profile
  can. This is of files alone: what the tool profile leaves open ("Left open in the three", above: the
  person's settings through the system, services, named semaphores and the rest) is open to the fetched
  code in this build too, but for the five things named at the head of this part.
- *Second names*: it may give a file a second name (`file-link`) only when that file lies in one of its
  three folders, for `cargo` does so with what it built. The system was asked
  (`the_system_says_no_to_every_act_a_program_may_not_do`, `sandbox.rs`), and it was tried on files
  a test made (`a_scorer_s_build_writes_its_own_folders_and_no_shared_one`, `held/tests.rs`). With the
  line taken out macOS refused that one try too, so the line matters only where macOS would not; whether
  there is such a case is not known.
- *What it leaves*: the cargo home is taken away before each build and made anew, empty; a link in its
  place goes by its name alone (`the_cargo_home_is_made_anew_and_no_link_there_is_followed`). Where the
  person's temporary folder lies in one of the four folders of `.bench` that the harness empties for a
  build or a build may write (`snapshot`, `cargo-home`, the two target folders), it is an error that
  says to set `TMPDIR` to another, before anything is removed
  (`a_temporary_folder_that_a_build_may_write_is_an_error`). The target folders are kept, so that a
  second build is short. A link in the place of one of them is an error that names it, before anything
  is started. (Until 2026-12-26 one that led into a shared temporary folder would have had the next
  build made there, and the runner started from there; one that led elsewhere, a build that failed. Read
  from the code and the rules, not tried.) A runner that a link leads out of the folder it was built
  into is not run (`a_link_in_the_place_of_what_was_built_is_an_error`). All in `bench.rs`.

`what_a_scorer_s_build_starts_and_leaves` (`bench.rs`) shows this for both builds, with a small program
of the test's in the place of `cargo`. No test builds the real scorer, whose crates are not in the
repository. It was built by hand on 2026-12-26, by `harness bench score` on a copy of the suite, in the
confinement as it was and in this one: both of its builds passed in both, and two cases then scored
alike, one of them with the runner built for the memory checker. The command, from nothing built to its
end, took 190 seconds as it was and 185 now (one run of each, so the difference says nothing). With the
rule on second names, which came after that, it was built once more, from a new copy: both builds passed
again, in 202 seconds with other work on the computer, and the two cases scored as before. With a
small workspace made for it, one build script and one macro, the same command took 1.1 to 1.8 seconds as
it was and 1.2 to 1.3 now when nothing was built (three runs of each), and 0.13 in all six when all was.

# A check-up of this computer: `harness doctor` (2026-12-14; additive)

```
harness doctor [--json]
```

Says, before anything else, whether this computer has what a migration needs, so a missing tool
is found in seconds instead of in the middle of a run. It takes no `--target`, reads no project,
takes no lock, writes nothing to any ledger, installs and downloads nothing, and needs no
`--allow-unsandboxed`: the only code it builds and runs is a few lines the harness itself writes.

**The probes** (`harness_oracle::check_computer`, plain data; the words are the command line's).
Each tool runs as a real run starts it: the runner's fixed environment, the pinned toolchain
(`RUSTUP_TOOLCHAIN`, `RUSTUP_AUTO_INSTALL=0`), the work folder as its working folder, the tool
sandbox profile where `sandbox-exec` exists, `[oracle] timeout_secs`'s default (120 s) as its
limit; each program it builds runs under the run profile with only `PATH` and `TMPDIR`. A tool
is looked for on the `PATH` a run gets (absolute entries outside the check-up's folder). What it
builds is written in a fresh folder `ruharness-doctor-<pid>-<n>` (mode 0700) under the system's
temporary folder, registered for the signal's cleanup and removed at the end on every way out;
not under the work folder, which every sandbox profile denies writing.

| # | Check (`name`) | Required | What it does |
|---|---|---|---|
| 1 | the C compiler (`c-compiler`) | yes | `cc --version`; its first line |
| 2 | the C compiler's memory checks (`memory-checks`) | yes | a ten-line C program built with `-ffp-contract=off` and the sanitizer flags of verify's `sanitizers` check (`-fsanitize=address,undefined -fno-sanitize-recover=all -g -O1`), run; it must exit 0 and print its one expected line |
| 3 | Rust (`rust`) | yes | `cargo --version`, then `rustc --version` |
| 4 | C and Rust together (`c-and-rust`) | yes | a three-line `extern "C"` function in a staticlib crate built as a piece is built (`cargo build --release --offline`, through the build guard), linked into a small C program that calls it (`cc -ffp-contract=off -O2`), run; it must print `2 + 3 = 5` |
| 5 | the symbol reader (`nm`) | yes | `nm` with the judge's flags on what 4 (else 2) built; with nothing built, `nm --version` |
| 6 | the safety box (`safety-box`) | no | `sandbox-exec` there or not |
| 7 | the chat's program (`chat`) | no | `claude` on `PATH`, `claude --version` (outside the safety box, 10 s) |
| 8 | the cockpit and the chat's helper (`cockpit`) | no | `harness-tui` and `harness-mcp`, next to this `harness`, else on `PATH`; each is "built before this harness" when its file is older than this `harness`'s, and `harness-mcp --version` (outside the safety box, 10 s) must say `harness-mcp <this version>` |

2 is not checked without 1; 4 not without 1 and 3; such a check says `not checked: it needs the
C compiler` (`… and Rust`) as a `note`, and is not counted.

**Output.** One line per check in that order, `doctor: <state> — <the thing>: <the finding>`,
`<state>` one of `ok`, `MISSING` (a required check that failed), `note` (said, never failing:
the safety box off, `claude` missing, the other programs missing or built before, a check not
run). What a tool printed is shown as at most three of its lines, each cut at 160 characters,
every character `harness_core::text::unsafe_to_show` names written `?`. The way out: the C
compiler and `nm` — `install Apple's developer tools: xcode-select --install` on a Mac, else
`install clang or gcc (on Debian or Ubuntu: sudo apt install build-essential)`; the memory
checks — `the judge needs them to catch memory mistakes: install clang, which has them`; Rust —
`install Rust from https://rustup.rs`, or for a pinned toolchain that is not installed the
runner's own sentence; the other programs — `cargo install --locked --path crates/<program>`
from the RuHarness folder. A small program of 2 or 4 that was not run, or whose run the harness could
not end for certain, says nothing of the compiler: since 2027-01-01 the finding is then the harness's
own words, whole and with no other way out beside them (`no test program was run, for the small
helper that runs test programs cannot be made ready: <the cause>. Put that right, then run this
again`), still `MISSING` and counted. The last line: `doctor: this computer is ready to migrate a C
program` (exit 0), or `doctor: 1 thing is missing; fix it and run harness doctor again` / `N
things are missing; fix them …` (exit 1). A check-up that cannot be set up (no home folder) is
an error, exit 1.

*Since 2026-12-16 (who writes the Rust).* After the eight checks' lines, one more: `doctor:
<ok|note> — who writes the Rust: <ways>`, every way found in this order, `; `-joined: `the chat
(claude was found; whether it is signed in is not checked)` (check 7 worked); `an API key
(ANTHROPIC_API_KEY is set, for --provider anthropic)` (the built-in provider's variable set and
not empty, `harness_llm::providers::builtin_key_is_set`; its value never read into any line);
`a providers file (<path>) with <n> profiles: <names>; nothing was contacted` (the file
`harness_llm::providers::profiles_path` names parses as `--provider` reads it,
`look_for_profiles`). None found: `note — who writes the Rust: nobody yet (the last line says
the ways)`; with something missing, where the last line says that instead (since 2026-12-27):
`… nobody yet (docs/topics/models.md, "Without Claude Code", says the ways)`. A file that is
there and does not parse adds `; note: the providers file <path>
does not parse: <the parser's line>` either way. It never fails and never changes the exit
code. With nothing missing and no way found, the last line is `doctor: this computer can map,
plan and judge a C program, but nothing here can write the Rust yet: install Claude Code for
the cockpit's chat; or set ANTHROPIC_API_KEY and use --provider anthropic --model <model>; or
add a providers file (docs/topics/models.md, "Without Claude Code")` (exit 0). Check 7's
`claude` note ends `the cockpit's chat is off without it; the command line can still write the
Rust (see who writes the Rust)` when a key or a providers file was found, else `…; the last line
says how to write the Rust without it` with nothing missing, and `…; docs/topics/models.md,
"Without Claude Code", says how to write the Rust without it` with something missing (it said
`everything else works` before 2026-12-16, and named the last line in both before 2026-12-27).

**Events** (`--json`): every line as a `message`; one `doctor-check` per check (`name`, `state`,
`required`, `words`: the line after `doctor: `; since 2026-12-16 also `who-writes`, `required`
false, last), then `doctor` (`ready`: nothing missing, whoever writes the Rust; `missing`,
`words`: the last line after `doctor: `). Added kinds: the stream stays v1.

# What the scan missed: the compiler's word (2026-12-14; additive)

The scanner reads C without the preprocessor, so a shape it cannot read hides a function from
the facts, and a function the facts lack gets no piece. Found on cJSON's `test.c` (`int
CJSON_CDECL main(void)`, read since): the program's `main` was missing, `harness plan` made no
piece for it, and nothing said so. Two warnings now say it where the person can act. Neither
refuses anything, writes anything or changes an exit code.

**`harness scan`.** When the project map (`migration/map/project-map.json`) holds a scanned
file — compiled `"ok"`, its size unchanged since (`harness_core::planner::built_symbols`, the
plan's own read) — the external functions its object defines are compared with the external
functions the scan found in it and those a header defines that the plan gives it ("Functions a
header defines and the build compiles into one C file", 2026-12-19). Each name the compiler
made and the scan did not find is a
gap (`harness_core::planner::not_scanned`), unless one prefix the build puts in front of the
scanned names explains them all, as the plan reads such a rename. One line per file with a gap,
in the facts' file order, after the summary line:
`scan: test.c: the compiler made 1 function the scan did not find: main — code in it will not
get a piece` (`… made 7 functions … : f1, f2, f3, f4, f5 and 2 more — code in them …`: at most
five names, `harness_core::program::scan_missed_words`). A name the scan found that the
compiler did not make is never said (code under an inactive `#if`). No map, or one that cannot
be read: nothing is said.

**`harness plan` and `harness state status`.** When no unit of the plan holds `main` and the
harness knows the target is a program, one line (`plan: …`, after the execution order;
`status: …`, after the program line), `harness_core::program::start_gap`:
- the map says files of the target's facts define `main` (`harness_core::program::mains_in_map`):
  `no piece holds the program's start: the map says test.c defines main, but the scan found no
  definition of it — the harness could not read how it is written there; the other pieces can
  still move, but the program cannot be finished until this is fixed` (several files: `a.c, b.c
  define main`, `… written in them; …`);
- else, for a program tool (a `t-` id): `no piece holds the program's start: this tool is a
  program, but the scan found no definition of main — the harness could not read how it is
  written; …` (the same ending);
- else (a library tool, `l-`, whatever the map says; a folder-form target the map says
  nothing of): nothing.

**Events** (`--json`): every line as a `message`; `scan-missed` (`file`, `functions`) per file
with a gap; `no-program-start` (`files`, `words`: the line after `plan: ` or `status: `). Added
kinds: the stream stays v1.

# The whole plan from one command: `harness run` (2026-12-18; additive)

```
harness run [--target … | --tool …] [--provider <name>] [--model <model>] [--allow-unsandboxed]
            [--to <dir>] [--name <name>] [--list] [--json] [--adopt]
```

Moves every piece the plan can move now, one after another, by calling the commands that exist:
for each, its test program when it needs one (`gen-driver --measure-again` when measuring the one
in place may be enough, which asks no model; else `gen-driver`, with `--promote` when the one in
place is out of date and `--retry` when a finished try of it exists), then its Rust (`migrate`,
which judges it, checks it again in place and accepts it when green; `--retry` when a finished
try exists). `--provider` and `--model` are given to every step, as the cockpit gives them; the
tries are ordinary ones (no `--requester`). The run holds no lock and keeps no state of its own:
each step takes the writer lock and lets it go, and running the same command again goes on from
what the project's records say.

**Which pieces, in which order** (`harness_core::plan_run`, the one rule: `harness plan`'s
closing line and the cockpit's "Run the plan" read it too). In the plan's execution order, a run
takes a piece that is still C, can move (`cannot_move` empty), is not set aside (`status =
"blocked"`), does not stay C (no test program can check it), is not failing, and has no green
try waiting for Accept. Unlike the cockpit's run it also takes a piece whose try waits for a
hand-off answer. The piece holding `main` comes last, and only when every other piece still C is
one the run takes and the whole-program check is configured; when its turn comes, it is read
again, and left for later (`run-result` `left-for-later`) unless every other piece is in Rust.
"Failing" is the judge's no at the last check: of accepted Rust at a re-check, or of the newest
Rust try made for today's C and test program — a run leaves such a piece out (trying again is
the person's call, with `migrate <UNIT> --retry`); the cockpit's run tries it again.

**A test program measured again** (2026-12-22) is a step of the run's own. After it the piece is
read again, and the run does what it needs then: its Rust, where a kept answer of the run's own
is judged ("The answer is kept", above). When a try of it waits for the person (one that passed, or one the judge said no
to), it is `left-for-later` with that reason. A measure that does not pass leaves the piece not
moved, as a new test program that does not, and the next run asks for a new one. A question
about a test program holds a piece up only while a new test program is what comes first: with
one that counts today, or one that is measured again first, the piece goes on, here and in the
cockpit. A measure that could not be made (`Error::CannotMeasure`: no copy of the C with a bug in
it compiles, say) leaves the piece not moved and is tried again by the next run. Neither counts
towards the three in a row below: a measure is a result, and says nothing against the set-up. After three in a row that were made and
did not pass, the run says once that `harness doctor` checks the set-up, if nothing those pieces
share was changed, and goes on.

Each piece left out is named with its reason, one line each (`run: left out: <UNIT> — <why>`):
stays C; set aside; another harness command is working on it; cannot move (the plan's own
sentence); needs attention first (the status line's words; also a last check that was red only for
runs of the Rust that were cut off, for the first time: `verify` checks it again, and no model is
asked); the judge said no at its last check
(with the `--retry` command); a try passed and waits (with the `promote <UNIT> <ATTEMPT>`
command); the piece holding `main` while others are still C. After them, a unit that is no piece
of the program any more (`program::no_piece`) is named the same way (`set aside: its file is no
longer among the program's files, so it is no piece of the program`, or `set aside: its C now
belongs to other pieces: …`): it is not one of the pieces left
out, so a run that leaves no other out has every piece in Rust and goes on as below.

**How a piece ends.** Moved: in Rust and accepted (`migrate` ended 0 and the plan says
`verified` or `merged`). Not moved, and the run goes on, when a step ends 10 (the judge said
no; the model answered it cannot do it — its reason quoted; a reply cut short or out of layout)
or refuses (its first line). The run stops with exit 1 when a step waits for a hand-off answer
(the step's own waiting lines, then `run: … waits for an answer — write it as the lines above
say, then run the same command again: <the command>`; when the waiting question was written
because the last answer was refused, a line before it says so (2026-12-19): ``run: … the judge
said no to the last answer (check `<check>` failed: <its first detail line, at most 100
characters>); a new question was written``, or `the last answer was refused before it was
judged (<the refusal's first line>); …`), the project is locked, its records are
stale, the run is interrupted, the model provider fails (`harness_llm::providers::
is_provider_failure`: an error status after the retry — a rate or usage limit, a sign-in or key
refused, the server down — or no answer at all; the provider's own words are the error line), or
three pieces in a row were not moved (`run harness doctor`; one whose test program was measured
again and did not pass, or could not be measured, does not count, nor does it end such a row). Facts that no longer describe the
C, or no plan, are refused before anything runs.

**After the last piece.** When every piece is in Rust (at the end of a run, or at its start), the
run goes on to `harness inputs check` with no flags (`inputs::cmd_check`; passed over, with a
line saying so, when its report is up to date — `inputs_check::State::Fresh` —, holds no
difference, was made here ("Adoption of a ledger made elsewhere") and does not leave open whether an
accepted piece's C was in the program). One that is up to date and holds no difference but came with the
project, is not known to have been made on this computer, or leaves that open does not stand for the
check, and the line says that it is made again for that: `run: every piece is in Rust — now the check on
many real inputs (its report is of a program perhaps without the Rust of u-caller, so it is made again)`.
Only a report from before 2026-12-24, of the program cargo built, leaves it open. The cockpit's own run
goes by the same rule (`harness_core::status::real_inputs_stand`) and gives the same reasons in its log.
It never passes over the check where `run` would make it, with one exception: with the whole-program
check off, `run` is refused there and writes nothing, and the cockpit's run goes on to the write, which
`export` then refuses, so it writes nothing either and says why. It is stricter in three places: it
makes the check again where the features describe more ways now, where no run could be compared, and
where no run was made. A report in which no run could be compared holds no difference: `run` passes over
the check from it as from one that agrees, and what follows is held back by it (below).
The line before the program is
written, or that names the command, says what the run looked at, and no more: `run: the
check on many real inputs agrees — now the program is written`. An accepted piece whose C was in that program is named as the status names it: `the
check on many real inputs agrees, without the Rust of u-caller`, where no piece holds `main` and that
piece's Rust does not build now; the line that says the check is passed over names it the same way (`run:
every piece is in Rust, and the check on many real inputs agrees already, without the Rust of u-caller`). For these words no other check's record is looked at, not the speed measure's and not that of a
check that saw the Rust vary: that is why they do not say that every check agrees. A
difference on real inputs ends the run with the check's own lines, then `run: the check on many real inputs
found a difference (the lines above say where): this run writes no program`, and exit 10; so does a program
that does not link: `run: the program with the Rust does not link (the lines above say why): this run writes no
program`. When
it agrees, nothing holds the write back, and `--to <dir>` was given or an earlier export is on record (`<ledger>/export.json`),
the program is written by `export::cmd_export` with `--to` and `--name` as given (export's own
lines, refusals and exit); without either, the run ends naming the command
(`harness export --to <folder>`, with `--name` when given; every line of the run that names this
command gives the `--to` and `--name` that were typed).

**What holds the write back** (2026-12-27; `harness_core::status::holds_the_write_back`). A run does not write
the finished program while the check on real inputs of the program as it is compared nothing, nor while the
project's own tests have a finding on record that was made on this computer, an older one included (the run
runs none of these tests). It ends with exit 10 and two lines, whether or not a folder was given and whether or
not an earlier export is on record: why, and each way on.

```
run: on many real inputs, no run could be compared; a run writes no program while that is so
run: `harness inputs check` says why and tries again; `harness export --to <folder>` writes it all the same when its own check on the judge's three samples agrees
```

A finding is said in the words the last line of `export` has for it (`harness_core::reach::own_tests_found`):

```
run: the check on many real inputs agrees; 1 suite of the project's own tests passed with the C and did not pass with the Rust; a run writes no program while such a result is on record
run: `harness own-tests run` runs them again; `harness export --to <folder>` writes it all the same when its own check on the judge's three samples agrees
```

`harness own-tests run` is named where `suites.toml` holds a suite to run. With both reasons the first line says
both and ends as the first example, and the second names all three commands. `harness export` asks nothing of
either record: it is the person's way to write the program all the same. The cockpit's run stops by the same
rule before its write, and its end line says why and that the write is on the Program row. With `--json` no event
says that the write was held back: the lines are `message` events, and the exit is 10.

**Pieces in Rust that ask for something** (2026-12-21) are named wherever the run says it is
done: at its start with nothing to move (`run: every piece is in Rust — nothing to move`), with
`--list`, and at its end. One `verify --behind` takes: `run: 1 piece in Rust is not yet checked
on the program as it stands: `harness verify --behind` checks it, and asks no model`, then
`run:   u-mix — its test program was replaced since it was last checked`. A run that has pieces to
move never re-checks those in Rust; it says that one line, without the pieces, after its
`run: left out:` lines (so `--list` shows it) and again where it ends or stops, whatever the
reason (only a Ctrl-C that ends the process at once prints nothing more). The number is what
`verify --behind` would check, read from the same list; `; it passes over 1 more, and says why`
follows when it would pass some over, and with none it would check the line is `run: 1 piece in
Rust cannot be checked again yet: `harness verify --behind` says why`. With none behind, no line. One that needs something else first is left
out, with its own `run: left out:` line. While a piece is behind, the end names that command in place of the export:
`run: re-check first, then the program can be written: …`. While the newest check of a piece ended
with no verdict (and nothing else is missing), the run writes no program either, and its last
line says that `harness export` does, and says so of those pieces on the screen and in the README.

**Exit.** 0 when every piece taken is in Rust and accepted (or nothing was taken), and the check
and the export, when they ran, agreed; 10 at the end when a piece was not moved, the check or
the export found a difference, or the write was held back; 1 when the run stopped; 2 for usage. `--list` prints what it
would do and the pieces left out, runs nothing, and exits 0.

**Lines.** Every line starts `run:`; the steps' own lines are printed between them, unchanged.
The words are the cockpit's (piece, test program, the Rust, accepted). Durations are spoken
(`12 s`, `4 min 12 s`, `1 h 12 min`).

**Events** (`--json`), added kinds, the stream stays v1:

| `k` | fields |
|---|---|
| `run-piece` | `unit`, `index` (1-based), `of`, `step` (`test-program` / `rust`: its first step; a test program measured again is `test-program`) — a piece's turn begins |
| `run-result` | `unit`, `result` (`moved` / `not-moved` / `left-for-later`), `why` (not when moved), `seconds` — a piece's turn ended |
| `run-end` | `moved` and `not_moved` (unit ids), `left_out [{unit, why}]`, `stopped` (`waiting` / `locked` / `stale` / `provider` / `interrupted` / `not-moved-in-a-row` / `not-judged-in-a-row`; absent at the end), `seconds` |

**`harness demo [--to <dir>]`** (2026-12-18; additive) goes through the same path on a made-up
four-piece program (`crates/harness-cli/demo/`, read through `src/demo_program.rs`; the tests of
`harness run` answer with the same files), written into a new `<dir>` (default `./harness-demo`):
scan, plan, the first piece's `gen-driver` and `migrate`, `harness run` for the rest (stopping
before its own check and export), `inputs check`, then `export --to <dir>-rust --name demo`.
Refused, writing nothing, when `<dir>` or `<dir>-rust` exists, or when there is no sandbox (no
`--allow-unsandboxed`). Every answer comes from the provider `demo`
(`harness_llm::providers::written_beforehand`: replies written beforehand, handed out in order;
`live`, so its questions and replies are recorded as a direct connection's), recorded as
provider and kind `demo`, model `written-beforehand`; the first piece's first Rust is wrong on
purpose, so its try holds two turns (a no, then the repair turn's yes). Only `harness demo`
reaches that provider: `providers::resolve` refuses the name `demo` (from `--provider`, a
`harness.toml` or anywhere else), and a profiles file may not define `[providers.demo]`. Its own
lines start `demo:`; the judge's no is read from the repair turn's recorded question (its
`[EVIDENCE]`), the planted bugs from `driver-validation.json`. On a terminal the steps' own lines
are held back (`report::hold`), except each piece's result line from the run (`report::shown`),
and printed only for a step that fails, under `demo: what the step printed:`; `--all` shows
every line as it comes. Exit 0 when every step ended as
expected (a check on real inputs that compared nothing did not); else 1, the step named, the folder kept. `--json`: its lines are `message` events; no
kinds added.

A stop is followed by the usual `error` event of the step's typed error (`awaiting`, `locked`, …).
