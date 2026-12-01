# The speed budget — design (2026-11-30, draft 1)

**Status: draft, not built.** Written after lz4's first Speed run (DECISIONS 2026-11-30). It
adds to `docs/PERF-DESIGN.md` (how Speed measures) and changes none of it. The person's
decisions it needs are listed in section 7.

## 1. The problem, in plain words

Speed found that one lz4 piece's Rust made the program 35 % and 63 % slower than the C. That
is not a defect the judge can settle: the Rust behaves the same. It is a trade-off, and the
person's rule is that the harness shows it with its numbers and the choices, and the person
decides. Today the harness shows the numbers and then says "Modify the try with a note
about speed (give these numbers)": the person has to write that note. On lz4 the session
wrote it twice, after reading the Rust by hand (63 % to 32 % to 19 %). That hand-written
step is the gap this design closes.

## 2. What the person sees

One number, set once per program: **how much slower than the C the Rust may be.**

- **Within the budget.** A slower piece is listed with its numbers, in the ordinary colour.
  Nothing asks for action. The Speed header reads `Budget: up to 20 % slower than the C —
  the program is within it (19 % on hc9-big)`.
- **Over the budget.** The Speed row, the piece's row and the Next line say so in the
  attention colour: `The program is 32 % slower than the C on hc9-big — over your budget of
  20 %. u-lz4hc is the piece that costs it.` The piece offers three acts:
  1. **Make it faster** — a model changes the Rust, the judge checks it behaves the same.
  2. **Accept the slowdown** — set the budget to what was measured (`Set the budget to
     33 %`).
  3. **Put it back in C** — the program runs this piece in C again; its Rust is kept.
- **No budget yet.** Today's behaviour, with one more line: `Say how much slower is
  acceptable: Set the speed budget`. Every slower piece still offers Make it faster.

The harness never picks among the three. It never loops on its own: each round of Make it
faster is the person's act, and it costs model usage.

## 3. The rules

**The budget.** A whole number of percent, 0 to 1000, in `perf/budget.toml` beside the
workloads file (`schema_version = 1`, `percent = 20`), written by the harness and readable
by a person. No file means no budget. Command line: `harness perf budget` prints it,
`harness perf budget 20` sets it, `harness perf budget none` removes it. It is not part of
any row's inputs: changing it makes no measurement out of date.

**What it judges.** Every current row that times Rust against the C, on every workload:
the program as it stands, and each piece (a piece's row is the whole program with only
that piece in Rust, so every figure is a slowdown of the program). A row that is out of
date is not judged: the Next line asks to measure it.

**Over or within.** A row is over the budget only when the measurement is sure of it: the
low end of its interval is above the budget (`slower 19 % (17–20 %)` is over a budget of
15, within a budget of 17). This is the same caution Speed already uses before it says
"slower". A row that cannot tell is never over.

**Who costs it.** When the program as it stands is over, the pieces named are those whose
own row on that workload is slower, the largest first.

**Accept the slowdown** is not a separate record. It sets the budget to the high end of the
worst current interval, rounded up to a whole percent. A later measurement is flagged only
if it is surely over that. One number is the whole of the person's decision.

## 4. Make it faster

Offered on a piece with a current slower row. Greyed, with the reason and the way out,
when its rows are out of date (`measure it first`), when its Rust in use was not written
by a model (the hand-edit path stays as it is), or while a question is open on the piece.

**What runs.** A new try from the try in use, with a note the harness writes from the
stored rows: `harness migrate <piece> --from <try in use> --steer-speed`. In the cockpit it
is a chat ask like Make the test program, answered through the hand-off. The try records
that its note came from the measurement.

**The note** is one function of the stored rows (in `harness-core`'s `perf`), so the same
measurement always gives the same words. Per slower workload: the program's arguments, the
answer with its interval, the instructions and cycles of both sides (on lz4 the Rust ran
twice the C's instructions for the same output: the most useful single fact), and memory.
Then a fixed paragraph: work out from the arguments which functions these runs spend their
time in; the usual causes in translated Rust (a check repeated per element, a byte read
where the C reads a word, a bounds check the compiler cannot lift out of the loop, a value
rebuilt each iteration, a helper too large to inline); keep the behaviour byte for byte;
keep `logic.rs` free of `unsafe`. No profiler: the model reads the workload's arguments and
its own code. Section 6 says how that is proven before anything is built.

**The path after it**, each step on the Next line, none of them new machinery: green →
Accept it (the judge found the same behaviour) → Re-check the pieces that call it →
Measure this piece's speed (its Rust changed) → the row shows the new figure beside the old
(`slower 10 % · was slower 15 %`). If it is not faster: `not faster than before — accept
a-94c9 again to go back`. If a round gained less than two points: `the last round gained
little — accept the slowdown, or put it back in C`.

## 5. Put it back in C

The third choice, and the largest to build. `unsafe` in the piece's logic is **not**
offered: the brief allows `unsafe` only at the boundary shim, and the judge's structure
check enforces it. A person who wants the C's speed in one piece gets it by keeping that
piece in C, which gives up memory safety there and nowhere else.

The act undoes an accept: the program links the piece's C again, the piece reads `stays C
(your choice)` and is left out of the pieces that can move, its tries are kept (accepting
one brings the Rust back), and the pieces that call it need a re-check, as after any
accept. It needs a recorded decision (unlike a piece no test program can check, which is
read from the ledger) and its own short design when it is built: what the record is, what
`state status` says, and how it differs from a piece that was never moved.

## 6. Proof before building

The risky premise is that a note written from the measurement alone works as well as the
two written by hand. It is tested first, on a copy of the person's lz4 project: a third
round on u-lz4hc from the try in use (10 % and 19 % slower), the note produced from the
stored rows by the rule of section 4, answered by Opus from the request alone, judged,
accepted on the copy and measured. **Result so far (2026-11-30): green on the first answer, 36 of
36 checks, no `unsafe`; not measured yet.** If the round fails or
gains nothing, the note needs more (a profile of where the time goes) and this section is
revised before any build.

## 7. For the person to decide

1. **One budget for the whole program**, judged on every workload (not one per workload,
   not one per piece). Recommended: one number is what "how much margin do I have" means.
2. **Accepting a slowdown raises the budget**, with no separate list of accepted pieces.
   Recommended: one number to read and to change.
3. **No `unsafe` option; the third choice is the C.** Recommended, and the brief's rule.
4. **Each round is the person's act**; the harness never loops by itself. Recommended:
   every round costs model usage (about $3 to $5 on lz4) and gains less than the last.

## 8. Order of work

1. The proof of section 6.
2. The budget: the file, the command, the words on the Speed view, the rows and the Next
   line, on the command line and in the cockpit.
3. Make it faster: the note, the flag, the chat ask, the Next lines after it.
4. Put it back in C, after its own short design.

## 9. Not in this design

A profiler. A budget per workload. Measuring a try before it is accepted (wanted next: the
chat has twice told a person to do it). Any loop without the person. Memory as a budget
(Speed reports it; lz4's is equal to the C's).
