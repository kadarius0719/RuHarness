# The speed budget — design (2026-11-30, draft 3)

**Status: draft, not built.** Written after lz4's first Speed run (DECISIONS 2026-11-30),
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
