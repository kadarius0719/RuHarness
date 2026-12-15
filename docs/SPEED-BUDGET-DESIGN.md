# The speed budget — design (2026-11-30, draft 3)

**Status: steps 1 and 2 are built (the budget, accepting a piece, Make it faster: see the
"As built" sections at the end); steps 3 and 4 of section 8 are not.** Written as a draft
after lz4's first Speed run (DECISIONS 2026-11-30),
proven in part on a copy of lz4 (section 6), and revised after a critical check against
the code (section 9). It adds to `docs/PERF-DESIGN.md` and replaces one thing in it: the
next step of a slower row in §3.11 ("Modify the try with a note about speed (give these
numbers)"). The person's decisions it needs are in section 7.

## 1. The problem, in plain words

Speed found that one lz4 piece's Rust made the program 35 % and 63 % slower than the C. That
is not a defect the judge can settle: the Rust behaves the same. It is a trade-off, and the
person's rule is that the harness shows it with its numbers and the choices, and the person
decides. Today the harness shows the numbers and tells the person to write a note about
speed to the model. On lz4 the session wrote that note twice, after reading the Rust by
hand (63 % to 32 % to 19 %). That hand-written step is the gap this design closes.

## 2. What the person sees

Two sentences carry the whole idea:

- **The budget** (optional, one number per program): how much slower than the C the Rust
  may be. Below it, nothing is raised.
- **Above it**, each piece that costs the time is raised until the person either makes it
  faster or accepts it.

On every workload the program reads one of three ways, never fewer:

- **within your budget** — the measurement is sure of it;
- **over your budget** — the measurement is sure of it; in the attention colour, with the
  pieces that cost it named, the largest first;
- **not sure** — the estimate straddles the budget: `measure again with 31 runs`.

A row that is out of date, could not tell, or was timed on the slower cores is never
counted as "within": the line says `not judged — measure the program as it stands`.

A piece that costs the time offers two acts:

1. **Make it faster** — a model changes the Rust, the judge checks it behaves the same.
2. **Accept this piece as it is** — recorded with today's figures; it is not raised again
   unless its Rust changes or it measures surely worse than what was accepted.

With no budget set, every piece that is surely slower and not accepted is raised as today,
with the same two acts, and one more line: `Say how much slower is acceptable: Set the
speed budget`. The harness never picks, and never loops on its own.

A third choice, putting a piece back in C, is wanted and is not in the first build
(section 5).

## 3. The rules

**The file.** `perf/budget.toml` in the tool's ledger (one per program), written by the
harness, readable by a person: `schema_version = 1`, an optional `percent`, and one
`[[accepted]]` entry per accepted piece (the piece, the digest of its Rust, the high end
accepted on each workload, the date). It is not an input of any row: changing it makes no
measurement out of date. It gets a schema row, a strict capped read, and a place in the
chat's Speed read, so the chat cannot contradict the screen.

**The smallest budget is 2 %**, the line under which Speed already says "about as fast".
A smaller number is refused with that reason.

**What is judged: the program as it stands**, on each workload. With one piece in Rust,
that piece's row is the program's. When the program's row leaves pieces out, the line says
so. The pieces' own rows do not pass or fail the budget: they name who costs it (a piece
whose own row on that workload is surely slower). When no piece is slower alone: `no piece
is slower alone — it is how they work together`.

**Over, within, not sure.** One function in `harness-core` decides, for the command line,
the cockpit and the chat alike. It is the rule Speed already uses to say "slower", with the
budget as the line instead of 2 %: over when the low end of the interval is above the
budget (on rows timed partly on the slower cores, when both of the row's two measures
agree); within when the high end is at or below it; otherwise not sure. A shown end never
sits on the budget (the rounding treats the budget as a boundary).

**An accepted piece** is not raised while its Rust is the one accepted. Measured again, it
is raised only if it is surely above what was accepted plus the 2 % line: `slower than when
you accepted it (19 % then, 31 % now)`. When its Rust changes the acceptance lapses. When
the program is over the budget only by pieces the person accepted, the line says so in the
ordinary colour.

## 4. Make it faster

**Offered** on a piece whose current row is surely slower ("probably slower" is not enough
to spend a model call on). Greyed, each with its true reason and a way out, when: its rows
are out of date (`measure it first`); a question is open on it; its Rust in use was edited
by hand (the hand-edit path stays); the try behind its Rust cannot be continued (its files
are gone, or it was judged against an older test program — said as that, never as "not
written by a model").

**What runs.** `harness migrate <piece> --steer-speed`: the harness finds the try in use
itself (any of several tries that share the Rust), writes the note from the stored rows,
stores the note in the try's record on the first call and reuses it when the hand-off is
resumed, and marks the try as steered by a speed note. It is refused together with
`--steer`. In the cockpit it is a chat ask; the chat's steer tool gets a speed mode that
takes no note, so the chat cannot reword it.

**The note** is one function of the stored rows, always under the 2 000-byte limit of a
steer note: the three worst workloads at most; per workload the program's arguments (cut
and escaped: they are the person's free text), the answer with its interval, the
instructions and cycles of both sides, memory; the computer; any earlier speed try of this
Rust that failed, by its failed check (which also makes the request a new one). Then a
fixed paragraph: work out from the arguments which functions these runs spend their time
in, and say so when the arguments do not tell; the usual causes in translated Rust; keep
the behaviour byte for byte; keep `logic.rs` free of `unsafe`. No profiler.

*Since 2026-12-15:* when a listed workload is at least five times as slow, the paragraph
says, before the usual causes, where a gap of that size usually comes from: "look first for
work that grows with the size of the input and is done again on every call, for example a
whole string or buffer measured, copied or converted (in ffi.rs too) before a call that the
C answers after reading a few bytes". The first such gap met was cmark's scanners, fifty
times as slow on a long run of unclosed comments: the shim walked to the end of the text
before every call. The model that revised it found the cause from the measurement alone,
and said this hint would have pointed there sooner.

**The path after it needs new Next lines.** The check found five places where today's
screen would say something else or nothing; each is part of this build:

1. a green try waiting on a piece that already has Rust: `Accept the faster try a-26dc —
   the judge found the same behaviour`;
2. right after the accept, on the piece: `Re-check the 2 pieces that call it`;
3. then: `Measure this piece's speed — its Rust changed` (today: "nothing to do");
4. then, on the Speed row: `Measure the program as it stands — a piece's Rust changed`;
5. where "over your budget" sits among the Speed row's lines: after "behaves differently",
   before "cannot tell yet".

**A speed try that comes back red or blocked** reads: `the faster version did not keep the
behaviour — the Rust in use is unchanged`, with the model's reason when blocked, and
offers one more round, or accepting the piece as it is.

**Going back** after a round that made it slower uses the act that exists, under its real
name on the earlier try: `Replace u-lz4hc's Rust with a-94c9` (a full check, a re-check of
its callers, a new measurement: its dialog says so).

**Before it ships:** the request tells a model it may answer in 16 384 tokens, and a large
piece's two files need about 25 000. Through the chat nothing enforces it (the person's
two rounds on u-lz4hc carried whole files that way); a direct call would be cut off. The
limit grows with the piece, or the reply carries only what changed.

**Left out of the first build:** "the last round gained little" and "not faster than
before". Both need the earlier figure, which a new measurement replaces; the cockpit
remembers it only while it is open ("· was slower 32 %"). Storing it in the row (a new
version of the results file) brings both, and "was" on the command line: step 3 of the
order of work.

## 5. Put it back in C (its own design, after this one)

`unsafe` in a piece's logic is not offered: the brief allows `unsafe` only at the boundary
shim and the judge's structure check enforces it. A person who needs the C's speed in one
piece gets it by keeping that piece in C.

It is not "undo an accept". What links a piece's Rust into the program is one rule (the
piece is verified and its crate is there), read by the program's build, the callers'
records, the feature checks, the count of pieces in Rust and Speed. The choice needs a
record of its own that each of those honours, that a new plan does not lose, and that
keeps the piece out of the pieces left to move; the callers need a re-check; the piece's
Speed rows must read `stays C (your choice)`, not "over"; bringing the Rust back must be
one act. It also reverses a rejection of 2026-11-29 ("a status the person sets by hand"),
for a reason that did not apply then: nothing in the ledger says a person chose the C for
its speed. Until it is designed and built, the screen does not offer it.

## 6. Proof before building

The risky premise was that a note written from the measurement alone works as well as the
two written by hand. Tested on 2026-11-30 on a copy of the person's lz4 project: a third
round on u-lz4hc from the try in use, the note produced from the stored rows by the rule of
section 4 (1 341 characters, nothing in it from reading the Rust), answered by Opus from
the request alone, judged, accepted on the copy and measured on a quiet machine.

| u-lz4hc against the C | first run | hand note 1 | hand note 2 | harness note |
|---|---|---|---|---|
| level 12 | 35 % | 15 % | 10 % | **5.4 %** (4.9–6.3 %) |
| level 9 | 63 % | 32 % | 19 % | **12 %** (11–13 %) |

Green on the first answer, 36 of 36 checks, no `unsafe` in the logic. The model found the
hot loop itself and named what it changed. The Rust's instructions for the same output
fell from 2.03 to 1.66 times the C's at level 9, and from 1.69 to 1.32 at level 12.

**The stricter proof the check asked for (same day).** The first trial started from Rust
two hand-written notes had already shaped, and its answer came from Opus at high effort
with a brief that told it to take its time. So a second copy was put back to the very
first Rust of the piece (measured again: 35 % and 64 %), the note was produced from those
rows by the same rule, and it was answered by Opus at ordinary effort with a brief that
said only "answer the request".

| u-lz4hc against the C | the first Rust | hand note 1 | harness note, from the first Rust |
|---|---|---|---|
| level 12 | 35 % (34–35 %) | 15 % | **14 %** (13–15 %) |
| level 9 | 64 % (62–66 %) | 32 % | **36 %** (36–37 %) |

Green on the first answer, 36 of 36 checks, no `unsafe`. It found a different cause than
the hand note named (reads that searched up to four memory regions where these runs have
one) and removed about the same share of the slowdown. **The premise holds for a first
version without a profiler.** What stays unproven: a workload whose arguments do not name
the work; a piece whose cost sits in the pieces it calls; the answer coming through the
cockpit's chat (the person's own two rounds went that way with hand-written notes, whole
files and all).

**A second round from the harness's own result, through the built command (2026-12-01).**
On the same copy, `harness migrate u-lz4hc --steer-speed` found the try in use, wrote its
note from the new rows (1 363 bytes), was resumed with the stored note, and Opus answered
at ordinary effort: green on the first answer.

| u-lz4hc against the C | the first Rust | after round 1 | after round 2 |
|---|---|---|---|
| by hand-written notes, level 12 / level 9 | 35 % / 63 % | 15 % / 32 % | 10 % / 19 % |
| by the harness's notes alone, level 12 / level 9 | 35 % / 64 % | 14 % / 36 % | **4.9 %** (4.3–6.0 %) / **17 %** (14–18 %) |

So a later round still gains, and the path works end to end on the command line: pose,
answer, judge, accept, measure.

**Tried and dropped: a build setting.** rust-anything times its Rust with link-time
optimisation. With `lto = true` and `codegen-units = 1` in the piece's manifest (judged
green again), the same Rust measured 4.5 % (4.2–4.9 %) and 13 % (12–14 %): no gain.

## 7. For the person to decide

1. **One optional budget for the whole program**, the smallest being 2 %. Recommended.
2. **Accepting is recorded per piece**, with the figures of the day. (Draft 2 said
   "accepting raises the budget". The check showed what that does: accepting 60 % on one
   workload would let every other piece and workload get that slow with nothing raised.)
3. **No `unsafe` option; "put it back in C" comes with its own design**, after the first
   build. Until then the screen offers two choices, not three.
4. **Each round is the person's act**; the harness never loops by itself (each costs about
   $3 to $5 on lz4 and gains less than the last).

## 8. Order of work

1. The budget, the three readings and Accept: the file, `harness perf budget [N|none]`,
   `harness perf accept <piece>` (and its undo), the lines in `perf show` and `state
   status`, the Speed view, the rows and the Next lines.
2. Make it faster (both proofs of section 6 are done): the note, `--steer-speed`, the
   chat's speed mode, the five Next lines, the reply-size fix.
3. The earlier figure stored in the row: "was" everywhere, "no clear gain", "not faster
   than before".
4. Put it back in C: its design, then its build.

## 9. The check (2026-11-30)

One Opus checker read draft 2 against the code. Taken into this draft: three readings
instead of two; one judging function shared by every surface, with the both-measures rule
and the 2 % floor; the program's row decides and the pieces' rows name who costs it; stale
rows never read "within"; Accept per piece, not a raised budget; the five missing Next
lines; the try in use that cannot be continued; red and blocked speed tries; the note's
length and escaping; the chat's speed mode and the stored note; the command for every act;
the proof's limits and a second proof; "put it back in C" taken out of the first build
with the list of what its design must settle. Left for the build: whether setting the
budget takes the writer lock while a measurement runs; naming the computer on the budget
line; budgets over 100 % in the "3.7× as slow" form; the header fitted to 54 columns.

## 10. Not in this design

A profiler. A budget per workload. Measuring a try before it is accepted (wanted next: the
chat has twice told a person to do it). Any loop without the person. Memory as a budget.

## As built: step 1, rules and command line (2026-11-30/12-01)

Built: `perf/budget.toml` with its strict capped reader and its writer
(`harness_core::perf::budget`); the one judging function (`judge`, on the statistics the row
words use, `words::time_intervals`) and the whole program's reading (`assess`), with the word
functions every surface shares (`budget_line`, `reading_line`, `unit_line`, `next_line`,
`status_line`, `lines`, `accepted_words`); `harness perf budget [PERCENT|none]`, `harness perf
accept <unit> [--undo]`, the budget's lines at the end of `perf show`, one line in `state
status`, a `perf-budget` event under `--json`; the chat's Speed read (`speed.budget`). The
cockpit's Speed view, its rows and its Next lines are not built (the next task); the cockpit's
read model gained only the file (`PerfRead::budget`) for the chat's read, and the sentence "it
is how they work together" now comes from core (`budget::TOGETHER`) for both.

Where it differs from sections 2, 3 and 7, or settles what they left open:

- **A piece over the budget on its own is raised where the program is not judged.** Section 3
  says the pieces' own rows do not pass or fail the budget. Built that way while the program's
  row is judged; but where it is not (out of date, not measured) a stale row would otherwise
  hide a piece surely over the budget alone, so that piece is raised ("over your budget of 10 %
  on its own"). On lz4 today the program's rows are out of date and u-lz4hc (13 % on hc9-big)
  is raised under a 10 % budget.
- **Not sure raises nothing**; the pieces surely slower there are carried in the data (the
  chat's `costs`), not raised.
- **Share-rule rows:** over when both low ends are past the budget, within when both high ends
  are at or under it; one measure surely over while the other is surely within is "not judged
  — its two measures disagree"; otherwise "not sure". The figure shown is the raw measure, as
  the row's own words show it. Accepting such a row records the higher of the two high ends.
- **Without facts no row is judged** against the budget (the C and the pieces held cannot be
  checked), and `perf budget` and `state status` judge currency as `perf show --no-check` does:
  nothing started, the computer and the compilers not checked.
- **The day accepted is UTC** (`ledger::now_utc`, the code base's one clock): an evening in
  Europe or America can read as the next day (the run below recorded 2026-12-01 on the 30th).
- **Setting the budget takes the writer lock** (section 9 left it open): refused as `locked`
  while a measurement runs, as `perf save` is.
- **The budget's lines in `perf show`** appear once a piece's or the program as it stands's
  row is stored, or a budget or an acceptance is; a show of the C alone is unchanged. A file
  left with nothing in it (`budget none` with nothing accepted, the last `--undo`) is removed.
- **The words left open:** a budget or figure over 100 % reads "N× as slow" (`3× as slow`,
  ends never on the budget from the wrong side); a faster interval reads `10 % faster, 8.1–12 %
  less time`, one holding 0 `0.5 %, -3.0 to 4.0 %`; one piece's row as the program's adds `; u-a
  alone`, a left-out piece `; without u-b`; "not judged" ends `; use a bigger input` on a short
  run and `; see harness perf show` when the program behaves differently; "not sure" at 31 runs
  or on the slower cores says to measure again when the computer is quiet. A raised piece reads
  `u-lz4hc: slower than the C (13 % on hc9-big) and not accepted — make it faster, or accept it
  as it is` (with a budget: `costs your budget of 10 % (…)` or `over your budget of 10 % on its
  own (…)`); a lapsed acceptance is raised too and its next step is to measure the piece. The
  status line says `, by pieces you accepted` when only accepted pieces cost the time.
- **Not done:** naming the computer on the budget line; the 54-column header and the short
  forms a narrow pane needs; the cockpit's acts.

The run on a copy of lz4 (u-lz4hc 4.5 % and 13 % slower, the program's rows out of date): no
budget, u-lz4hc raised; `perf budget 10`, then `perf budget 1` refused; u-lz4hc accepted as
"up to 5 % on hc12-big, 15 % on hc9-big"; then both workloads "not judged against your budget —
out of date: u-lz4hc's Rust changed since; …" and `status: speed: not judged against your
budget of 10 %`.

## As built: step 1, the cockpit (2026-12-01)

Built: the Speed view's budget line (`Budget: up to 10 % slower than the C`, `Budget: not set`),
each reading at the end of the rows it rests on (`· over your budget` in the attention colour,
`· within your budget`, `· not sure`; nothing when not judged), `· accepted` on an accepted
piece's rows and the lapsed or slower-than-accepted words on its heading, the reading and the
standing in core's words in the focused row's full words; the Speed row's, the tool row's and a
piece's Next lines; **Set the speed budget…** (a picker), **Accept its speed as it is** (a
dialog) and **Stop accepting its speed**; the busy words of `perf budget` and `perf accept`; the
Speed row's and a piece's cards; a paragraph in the chat's brief. The judging is core's: the
cockpit's read model (`SpeedModel`) builds `ProgramNow` once (`program_now`) and keeps the
`Assessment`; the chat's Speed read now calls the same construction, so the two cannot disagree.
Core gained the short forms the screen needed, beside the long ones and sharing their words:
`budget_heading`, `Reading::short`, `WorkloadReading::over_by_accepted`, `reading_words` (the
reading without its command; `reading_line` is now built on it), `standing_words` (a unit's
standing without its id or next step; `unit_line` is built on it), `accepted_highs`, and
`estimate_words` made public.

Where it differs from the cockpit's brief, or settles what it left open:

- **The picker runs on Enter, with no dialog.** The brief asked for it; it is the one changing
  item that skips the cockpit's dialog, because the list is itself the deliberate choice. The
  highlight starts on the budget set now, and Enter on that one changes nothing (a notice says
  the budget stays), so a stray second Enter never removes or changes a budget. A budget set on
  the command line that the list does not hold (14 %) is listed in its place, marked `← now`.
  The picker has its own **What is this?** (`i`), a card of six lines.
- **Not judged** reads `Not judged against your budget — Measure the program as it stands` with
  two or more pieces measurable, and `— Measure speed` with fewer (Measure the program as it
  stands is refused then: the one piece's row is the program's). A row not judged because it is
  a short run or behaves differently asks nothing here: measuring again would not settle it,
  and its own row and the behaves-differently line say what does.
- **Not sure** names whose 31 runs: the program as it stands's, or the one piece's whose row is
  the program's (`Measure u-a again with 31 runs`; the Speed menu offers that piece's item too).
  Measure again with 31 runs now also covers the workloads the budget is not sure about
  (`SpeedModel::runs_again`), not only those the row's own words ask about. Where 31 runs could
  not tell either, or the row was timed on the slower cores, the line says to measure again when
  the computer is quiet, with no item.
- **Over only by accepted pieces** is said where "nothing to do" was: `Over your budget of 10 %
  by a piece you accepted (u-lz4hc) — nothing to do`; on the rows `· over your budget` is then in
  the ordinary colour.
- **The tool row** never raised a slower piece before this build: its Next went from the last
  piece moved to "Done as far as this version goes". It now says the budget's lines (over, not
  sure, not judged, a raised piece, set a budget) just before that line, once everything that
  can move is in Rust; a line the tool row's menu cannot act on is said as Speed's, `Speed: … (on
  the Speed row)`, and a raised piece keeps its jump (`Open piece u-a`). Behaves differently,
  cannot tell yet and the busy C stay the Speed row's alone, as before.
- **A raised piece with a budget** reads by why it is raised: `it costs your budget of 10 % (36 %
  on hc9-big) — accept it as it is, or change it as said below`, or `… over your budget of 10 %
  on its own …`. Without a budget, the brief's `its Rust is slower than the C (36 % on hc9-big)`.
  One workload is named, the worst (`standing_words(…, worst_only)`); the full words name all.
- **"Probably slower" no longer raises a piece** in its own Next line or the Speed row's: core's
  rule raises only "slower" rows. The piece's View still shows the "if speed matters here"
  lead-in and the change words for a probably-slower row, as before, but not for a piece
  accepted as it is.
- **The piece's card** gains a line `Its speed: accepted as it is on 2026-12-01 (up to 7 % on
  big-text)` (or the raised or lapsed words), in the View under its Speed lines and on its `i`
  card, rather than a suffix on the `Speed: …` line, which is already cut to 54 columns.
- **The Speed row's card** keeps to its seven lines: the budget now is folded into its `Now:`
  line (`Now: 1 of the 1 pieces in Rust measured; budget: up to 10 % slower than the C.`), and
  the two sentences say what the budget is and what accepting does.
- **The tree's `⚠` count** counts the pieces whose state needs attention (the judge's causes),
  never speed. It is unchanged: a piece over the budget is raised by the Next lines and its rows,
  not by a ⚠ beside a piece the judge passed.
- **The busy words** of the two new commands: `setting the speed budget`, `recording a piece's
  accepted speed`.
- **Not done:** Make it faster (step 2), which the raised lines and the Accept card name only as
  "change it as said below"; the earlier figure (step 3).

## As built: step 2, the command line and the chat's tool (2026-12-01)

Built: the note (`harness_core::perf::note::speed_note`, with `NoteRefusal` and `FailedTry`);
the try in use (`harness_core::attempts::try_in_use`, `TryInUse`, `NoTryInUse`); the record's
`note_by` (`attempts::NOTE_BY_SPEED`, `speed_note_by`); `harness migrate <piece> --steer-speed
[--from <try>]`; the answer-size check for every steer through a direct model connection; the
`next:` line of `perf show` and `perf budget` naming the command; `state status`'s mark on such a
try; `harness_steer`'s `speed` in harness-mcp (both servers' schemas) and `note_by` in its unit
read; one sentence in the chat's brief. Not built: the cockpit's handling of `speed` (its
`harness_steer` ask still needs `from` and `steer` and refuses a speed call as "`from` is
missing"), the five Next lines, the red and blocked speed try's words, going back.

Where it differs from section 4 or the brief, or settles what they left open:

- **The Rust compiler's line is the first line as stored** (`rustc 1.94.1 (e408947bf
  2026-03-25)`), where the proven note said `rustc 1.94.1`. The brief asked for the first line
  as the rows record it; the hash and date cost 22 bytes.
- **Numbers.** Instructions and cycles in billions with one decimal, millions with one decimal
  under a billion, whole under a million; the ratio of the instruction medians at two decimals;
  memory as the row words give it (`6.85 MB`); the input's size whole from 10 MB, one decimal
  under, `under 0.1 MB` below that. From 100 % slower the answer reads `2.4 times as slow (2.3
  to 2.5 times)`. The interval's low end never shows on the 2 % line (`words::end`).
- **The instruction sentence** of the fixed paragraph ("The instruction counts say …") is said
  only when a listed line has instruction counts: without them it would point at nothing.
- **Trimming** never happened on a real row: it needs three workloads with very long arguments.
  The order is the brief's, with one addition: the earlier tries are counted (`… a-1, and 7
  more`, then `8 in all`), never dropped, since that line is what makes the request a new one;
  only then the usual causes, then workloads past the first. The tests drive generated extremes
  (eight 256-byte arguments, 160-byte names, 40 earlier tries with long ids) through every level.
- **A hostile argument** is made safe by the code base's one rule (`text::safe_line`: a control,
  bidi or invisible character becomes `?`); every line of the note starts with `Speed.`, `- `,
  `Earlier` or `Make`, so none can look like a prompt section header.
- **Refusal order:** no Rust in use; the try in use (hand edit, no try, an older test program or
  C, files gone, `--from` not sharing the crate); then a waiting speed try is resumed; then the
  rows (measure it first; not slower). The try comes before the rows so a hand-edited piece is
  told so before being sent to measure; the resume comes before the rows so a measurement taken
  meanwhile never changes the request.
- **Resume** picks, among the in-progress speed tries seeded from the try in use, one asked the
  same way (provider, model, requester), else the lowest id. Its stored note is reused; the
  request (and so the try) is the same only when everything else is: `max_tokens` is part of the
  request, so changing it in between poses a new try with the stored note.
- **A piece that stays in C** (`u-bench`, `u-lz4cli` on lz4) is refused earlier by `migrate`'s
  own preconditions, in their words, before `--steer-speed` is looked at.
- **`note_by` is closed** like `requester`, but a reader treats an unknown value as absent rather
  than refusing the record: refusing would make the whole piece's tries unreadable for a label
  that only says who wrote a note. A hand-given `--steer` note identical to a speed try's of the
  same seed keeps the mark (harness-mcp's `harness_retry` of a speed try passes the note by
  hand).
- **The answer-size check** compares the seed's two files' bytes ÷ 3 with the effective
  `max_tokens` (the `[llm.migrate]` key when it is set, else `[llm]`), by the provider's name
  (anything but `external` and `replay`), before the provider is resolved, so no key or network
  is touched; it applies to a hand-given `--steer` too. On lz4 today: 82 941 bytes, about 27 647
  tokens, against 16 384 — refused, naming `max_tokens = 27648`.
- **The cockpit's tool schema** gained `speed` too (both servers share the tool list's shape and
  the brief's sentence names it), so the chat's call reaches the cockpit, which refuses it until
  the cockpit step handles it.
- **`--steer-speed` with `--provider replay`** is refused: replay verifies a recorded try by
  `--attempt`, from its record.

The run on the scratch copy of lz4 (u-lz4hc measuring 14 % and 36 % slower, current rows): the
command found `a-274306a5d083` itself and stopped awaiting the hand-off with a note of 1 363
bytes (the two workloads, the worst first, and the fixed paragraph); run again, it resumed the
same try with the same request key; `u-lz4` and `u-timefn` were refused as not slower; `u-bench`
and `u-lz4cli` by their stays-in-C preconditions; `--provider anthropic` by the answer-size
check.

## As built: step 2, the cockpit (2026-12-01)

Built: **Make it faster — ask in chat** on a slower piece's menu (`app/faster.rs`): it types `Make
u-lz4hc faster.` into the chat; the chat's `harness_steer` with `speed: true` is accepted (no note;
`from` optional, as both servers' schema says), the request line reads `Make u-lz4hc faster from
a-2743 — a model call, answered here in chat`, its dialog `The chat asks: Make u-lz4hc faster from
a-2743?` with the exact `harness migrate u-lz4hc … --from=<try in use> --steer-speed
--requester=chat`, and `i` there the act's card (what the model is told, what guards it, what it
costs, what comes after). A call with neither `steer` nor `speed: true`, or with both, is refused in
harness-mcp's words. The read model gained the try in use (`UnitView::in_use`, from core's
`attempts::try_in_use`) and a blocked try's reason (`AttemptView::blocked_reason`, from core's
`status::blocked_words`, now public). The four Next lines, the red and blocked speed try, an earlier
Rust and **Go back to a-94c9**, the tree's `faster try ← a-2743`, the cards, and the Help, topic and
design notes.

Where it differs from section 4 or the cockpit's brief, or settles what they left open:

- **Offered** when one of the piece's current rows is surely slower (core's own rule: the note
  `speed_note` would be written), or when its rows are out of date and one was slower when it was
  measured (then greyed). Offered on an accepted piece too; its Next line then asks nothing.
- **Greyed, in this order**, each with its way out: its Rust edited by hand (`… open its Rust and
  choose Hand edit`); its Rust matching no recorded try (`record it or restore it first`); the try it
  came from judged against an older test program or C, or its files gone (`a new try of the piece is
  needed first: run harness migrate <piece> --no-promote`); its measurement out of date (`… —
  Measure this piece's speed first`); a question open on it; no provider; the chat off or not
  connected (the existing words); another command holding the lock (the busy words); a draft in the
  chat. The try's reasons come first, as `--steer-speed` refuses, so a hand edit is never sent to
  measure.
- **The title.** The brief's `Make u-lz4hc faster from a-2743 — a model call, answered here in chat`
  is the request line's (as Modify's is); the dialog's title is in the dialogs' own form, `The chat
  asks: … ?`. The cockpit passes `--from` with the try it names, so the dialog says what runs; a
  `from` the chat gives must share the Rust in use (a short id too), else it is refused naming them.
- **A raised piece's Next line** reads `… — accept it as it is, or Make it faster — ask in chat` when
  harness-core finds the try its Rust came from; its recommended item stays **Accept its speed as it
  is** (a model call is never the default). For a hand edit or code no try made, `… or change it as
  said below` stays, with the View's old words. The View's guidance under a slower row is the act's
  (`choose Make it faster — ask in chat, on this piece's menu: …`); a row that behaves differently
  keeps the Modify words, which change the behaviour, not the speed.
- **The Next lines after it, in order, on the piece:** `Accept the faster try a-26dc — the judge found
  the same behaviour` (`changed` for a hand-noted try; the menu opens on Accept, which now opens that
  try first); `Re-check the 2 pieces that call it — open u-a, then Re-check with the judge`; then
  (after its speed lines) `Measure this piece's speed — its Rust changed`. **The re-check chosen:**
  the piece's menu gains **Open piece u-a** for each caller whose check is out of date because of it,
  and the line recommends the first: a caller's Re-check needs that caller open (the cockpit
  re-checks only code it shows), and `Re-check the pieces not yet checked` is about the features, not
  callers. **On the Speed row**, no budget set: `Measure the program as it stands — a piece's Rust
  changed` (with one piece measurable, `Measure speed — a piece's Rust changed`), after the budget's
  lines; with a budget, "not judged against your budget" asks instead.
- **The tool row** says `Accept u-lz4hc's faster try a-26dc — the judge found the same behaviour`
  (it names the piece; it opens it). The callers then read as `u-a needs attention` there, as before;
  the two measure lines stay the piece's and the Speed row's.
- **A failed round** is a finished speed try over the Rust in use that did not come back green, with
  no green one waiting and none in progress. The try's View and card, the piece's View and card and
  both Next lines say `the faster version did not keep the behaviour — the Rust in use is unchanged`
  (Next: `… — Make it faster again, or accept its speed as it is`, recommending the act); a blocked
  one adds `The model's reason: …`. The tree's row keeps the outcome word (`red asked in chat faster
  try ← a-2743`): the sentence does not fit a tree row. The piece's state and the `⚠` count are
  untouched (a speed try never writes the piece's verdict).
- **An earlier Rust** is a try accepted once whose Rust is not the piece's now (and is not among the
  tries that share it), read only while the Rust in use is one the harness recorded. Its Next: `an
  earlier Rust of this piece — nothing to do; Go back to a-94c9 puts it in use again`; its menu: **Go
  back to a-94c9** (the replace-accept), whose dialog is titled with the full id, `Go back to
  a-94c976851dd5?`, and says `It costs: every check runs again on it, the pieces that call it need a
  re-check after, and its speed is measured again.` The piece's Accept list holds earlier Rusts
  after the tries never accepted. One existing screen changed by design: the tractor case's `u-lib`
  try `a-28d8` (accepted once, replaced since) now reads Go back on its menu, its piece's and its
  file's.
- **A waiting speed try** reads like any try in progress (`in progress asked in chat faster try ←
  a-2743`); while it waits the act is greyed as a question open. The chat may still ask for the
  piece: `--steer-speed` resumes the waiting try with its stored note. Asked again with no key held,
  the chat is told to ask again with `speed: true`.

Not done: the tool row's measure lines; the earlier figure (step 3); the piece's origin words
(`from try a-2544 (steered)`) do not say "faster"; the try in use still lists `Replace … with` itself
(as before). Checked as rendered text in tests and once read-only on a copy of lz4 (below), never on
a live screen.

The read-only render of the scratch copy (`u-lz4hc` with the speed try `a-2544` accepted, now 17 %
slower on hc9-big): the piece's Next `Its Rust is slower than the C (17 % on hc9-big) — accept it as
it is, or Make it faster — ask in chat`, its menu with the act under the model line, its five earlier
tries each `an earlier Rust of this piece` with **Go back to …**, the speed try's row `in use
(steered) faster try ← a-2743`, and the Speed row's `Measure the program as it stands — a piece's
Rust changed`.

## As built: after the first live run (2026-12-02)

Six things seen on the person's screen during the first live run, fixed in the cockpit:

- **A row's figures agree with its reading.** Where the program's reading against a budget ends a
  row, its "slower" answer is rounded with the budget as a boundary (`budget::slower_row_words`,
  beside `figure_words`): `slower 11 % (10.04–11 %) · over your budget`, never `(10–11 %)`; the
  estimate keeps the rule too, since a narrow row shows it alone. Rows with no reading are unchanged.
- **The piece says only the choice made.** A faster (or changed) try waiting: its line alone, in the
  View and on the card; accepted: the accepted line alone; rows out of date: the Next line alone;
  raised with nothing waiting: `Make it faster — ask in chat, or Accept its speed as it is: both are
  on this piece's menu.` The "note these numbers first (or commit …/perf/)" lead-in is gone; a piece
  slower but not raised (within the budget, or only probably slower) says nothing more.
- **The callers' re-check is the tool row's.** After a faster try is accepted the piece's Next reads
  `Re-check the 2 pieces that call it`, and its recommended item is **Re-check the N pieces not yet
  checked on the program as it stands** (`verify --behind`, which re-checks the features too), when
  that act takes every caller; without a features file it takes none, and the per-caller `open …,
  then Re-check with the judge` line and its **Open piece …** items stay.
- **"Rows appear as each finishes" is said once**, on the Next line; the line under the Speed
  heading is gone.
- **Every group lists its workloads in the workloads file's order**; the pieces stay worst first,
  by each piece's worst row (`UnitSpeed::worst`), which its header still names. The golden
  `speed-54.txt` changed by this: u001's `many-small` now comes before `compress-a-big-text-file`.
- **A piece whose Rust came from a faster try reads `(made faster)`**: `done (made faster)` in the
  tree, `from try a-26dc (made faster)` in its View, `made faster: steered by a note from the Speed
  measurement` on its card; the speed try's own row reads `in use` (its `faster try ← …` says how).
  A hand-noted try keeps `(steered)`. The read model's provenance is unchanged (harness-mcp's
  `steered` kind too); `UnitView::made_faster` reads the try's `note_by`.

Checked as rendered text in tests, never on a live screen.
