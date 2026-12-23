# Speed

By the end of this page you will know what a workload is, how to read the three kinds of answer speed gives, how to say how much slower is acceptable, and what it means when a speed row is out of date.

## The idea

The judge checks that the Rust does the same thing as the C. **Speed** (the command `harness perf`, so the screens say **perf**) tells you whether it does it as fast. It is never part of a verdict (the judge's result): a slower unit is still a correct one, and you decide whether the difference matters. It runs on macOS for now.

## Workloads

A **workload** is one run of the whole program the way it is really used: your own options and, if you like, one input file of yours inside the project (a real file, at most 64 MiB, about 64 million bytes). You write them in `migration/perf/workloads.toml`:

```toml
schema_version = 1

[[workload]]
id = "best"
args = ["-9", "{input}"]
input = "bench/big.txt"
```

`{input}` stands for the input file. `runs` (5 to 31) says how many times each side runs; left out, it is 15. Save it through the harness, which checks it first: `harness perf save --expect none --bytes "$(wc -c < ~/lzg-practice/workloads.toml | tr -d ' ')" --target targets/lzg < ~/lzg-practice/workloads.toml`. `--expect none` says that there is no such file yet; when there is one, the refusal gives its fingerprint and you put that in place of `none`. `harness perf init --target targets/lzg` writes a starter file with these rules as comments. Measuring with no workloads file is refused with `error: write your workloads file first …`.

For each workload perf runs the original C alone, then each verified unit's Rust swapped in on its own, then every verified unit together ("the program as it stands"). The C and the Rust take turns, 15 times each by default, on the same computer. It measures **CPU time** (processor's working time), which varies a little from run to run, and **instructions** (processor's basic steps), which vary much less.

## The three answers

| Kind | Reads like | What to do |
|---|---|---|
| An answer | `about as fast as the C (within 2 %): CPU 0.85 s against 0.86 s, 0.4 % less time`, `slower by 6.2 % (4.1–8.3 %): CPU 0.91 s against 0.86 s`, `faster …`, `probably slower …`, `close call …` | Nothing, or decide whether it matters. The range is where the true value lies; perf is at least 95 % sure of it. The two CPU times are the Rust's, then the C's. |
| Can't tell | `can't tell: the estimate is ±Y %` | The runs varied too much: measure again on a quiet computer; the line gives the command for 31 runs. |
| Too short | `too short to time` | The C ran too briefly (perf wants half a second of CPU time, or a billion instructions): use a bigger input. More runs will not help. |
| The C alone | `CPU 2.33 s · 7.00 MB`, or `CPU 3.68 s · 7.00 MB · measured on a busy computer` | Nothing; the C's own time, for reference. With the busy mark, measure the C again when the computer is quiet (below). |

**On a busy computer.** The comparison rows run the C and the Rust in turns, so other work on the computer mostly cancels out. The C's own row has no such partner: on a busy computer its time simply reads high (the same C measured 2.33 s on a quiet Mac and 3.68 s while a test suite ran). So the C's row checks its own runs: on a Mac with fast and slower cores it is marked when, in a typical run, more than 5 % of the work was done on the slower cores; on a computer with one kind of core, when the load (how many programs want a core at once) less the program's own threads reached the number of cores. A marked row ends `· measured on a busy computer` (in a narrow pane `· busy computer`), its full words say how busy (`load about 18 on 4 fast cores, about 18 % of the work on the slower cores`), and the cockpit's Next step names the workloads: `The C's time on hc12-big was measured on a busy computer — Measure the C again`. **Measure the C again (hc12-big)** in the Speed menu, or `harness perf run --c-only --workload hc12-big`, times only the C on those workloads (a couple of minutes, not the whole measurement): no Rust is built and every other row is left as it is, still current. Before measuring, perf also looks at the load now: at or above the number of cores, the cockpit's Measure dialog opens with `The computer is busy now, or was until a moment ago (load about 18 on 8 cores): times measured now will read high. Wait until it is quiet, or measure anyway.` and `harness perf run` prints the same once (`… — cancel and measure when it is quiet, or let it run`). It never refuses or waits: you decide.

"About as fast" still says how small the difference was (`0.4 % less time`, `0.4 % more time`, or `no difference`), always inside its own words: under the 2 % line, perf cannot say it is real. In the cockpit's Speed view each measured row gives its own numbers first, the way the C's row does, then the C's time it was compared with (from the C's runs taken in turn with it, not the C row's), then its answer: `hc12-big  CPU 2.46 s against 2.35 s · 6.93 MB · slower 4.5 % (4.2–4.9 %)`. In a narrow pane the memory goes first, then `against …`, then the CPU time, then the interval, never the answer. The percentage comes from the processor's own count of work, steadier than seconds, so it can differ slightly from the two times shown. With the keys in the Speed view (`Tab`), `↓` moves to a row and its full sentence opens right under it.

**Measuring again, in the cockpit.** While a measurement you started runs, every row it is going to measure again and has not reached yet is dimmed and ends `· earlier` (a whole measurement: the C, As it stands and every verified piece; Measure this piece's speed: that piece's rows only). The row it is on says so in place of its answer, `hc9-big   measuring — timed run 5 of 30`. A row it has just replaced shows its new line and, after it, what it was: `hc9-big   CPU 1.64 s · 6.87 MB · slower 32 % (31–33 %) · was slower 63 %`. The `was` part appears only when the earlier row was a measured one on the same workload, the same C and the same computer, so the difference is the Rust's, and only when the answer changed. It stays until the next measurement starts or the cockpit is closed: the cockpit keeps the earlier rows in memory, and the files keep only the newest row. In a narrow pane the memory goes first, then the CPU time, then the `was` part.

One more line can appear, and it is not about speed: `behaves differently` means the Rust printed or ended differently from the C on that workload. The judge never runs your workloads, so only perf can find this; both outputs are kept in `migration/build/.perf-out/`.

## The speed budget

A slower piece is still a correct one: whether 13 % matters is yours to say. **The budget** is one number for the program: how much slower than the C the Rust may be. `harness perf budget 20` sets it (the smallest is 2 %, the line under which Speed already reads "about as fast"; over 100 % it reads as `3× as slow`), `harness perf budget none` removes it, and `harness perf budget` shows it with how the program reads against it. Without a budget, every piece that is surely slower and not accepted is shown.

With a budget, each workload of the program as it stands reads one of three ways (with one piece in Rust, that piece's row is the program's):

| Reads | Means |
|---|---|
| `hc9-big: within your budget (12 %, 11–13 %)` | The measurement is sure it is at or under the budget. |
| `hc9-big: over your budget of 10 % (19 %, 17–20 %) — u-lz4hc costs it` | Sure it is over; the pieces surely slower on their own there are named, largest first. |
| `hc9-big: not sure it is within your budget of 20 % (21 %, 19–22 %) — measure again with 31 runs: …` | The range straddles the budget. |

A row that is out of date, could not tell, or was timed partly on the slower cores with its two measures disagreeing is never counted as within: the line says `not judged against your budget — <why>; measure the program as it stands: …`.

**Accepting a piece.** A piece that costs the time is raised until you make it faster or accept it as it is: `harness perf accept u-lz4hc` records today's figures (`accepted u-lz4hc as it is (asked again above 5 % on hc12-big, 15 % on hc9-big)`). It is not raised again unless its Rust changes (`its Rust changed since you accepted it`) or it measures clearly worse (beyond the run-to-run noise) than what you accepted, by more than the 2 % line (`slower than when you accepted it on hc9-big (15 % then, 31 % now)`). `harness perf accept u-lz4hc --undo` takes it back. Both are kept in `migration/perf/budget.toml` (the harness writes it; changing it makes no measurement out of date). `harness perf show` ends with the same lines, and `harness state status` adds one line, such as `status: speed: over your budget of 10 % (19 % on hc9-big) — see harness perf show`, whenever a budget is set or a piece is raised or accepted.

**In the cockpit.** The Speed view says the budget on one line under its heading, `Budget: up to 10 % slower than the C` or `Budget: not set`. The rows the program's reading rests on (the program as it stands's, or the one piece's whose row is the program's) end with it: `hc9-big   slower 37 % (37 %) · over your budget` in the needs-attention colour, `· within your budget`, or `· not sure`; a row not judged says nothing more (its own out-of-date note says why). On such a row the figures are rounded so none sits on the budget from the wrong side: against 10 %, `slower 11 % (10.04–11 %) · over your budget`, never `(10–11 %)`. Every group lists its workloads in the workloads file's order, so a column reads down the same way; the pieces come worst first. In a narrow pane the CPU time, the memory and the range go before the reading does. A piece you accepted ends its rows with `· accepted`; when the acceptance no longer holds, its heading says `slower than when you accepted it` or `its Rust changed since you accepted it`. Select a row in the View to read the reading in full (`The program on hc9-big: over your budget of 10 % (37 %, 37 %) — u-lz4hc costs it`).

The Speed row's Next step leads you: `The program is 37 % slower than the C on hc9-big — over your budget of 10 %; u-lz4hc costs it: open it under Pieces`, then, when nothing more urgent is asked, `Not sure the program is within your budget of 14 % on hc12-big — Measure the program as it stands again with 31 runs`, `Not judged against your budget — Measure the program as it stands`, or, with no budget, `u-lz4hc's Rust is slower than the C — open it under Pieces to make it faster or accept it`. When the slower pieces are all accepted and no budget is set: `Say how much slower is acceptable — Set the speed budget`. A program over its budget only by pieces you accepted is said in plain words, with nothing to do: `Over your budget of 10 % by a piece you accepted (u-lz4hc) — nothing to do`. Once every piece that can move is in Rust, the tool row says the same lines; it never raises a piece you accepted, nor any piece while the program is within its budget.

Two acts do what the commands do. **Set the speed budget…**, on the Speed row's menu, opens a list — `2 %`, `5 %`, `10 %`, `20 %`, `50 %`, `100 %` and `No budget`, each with what it means (`the Rust may be up to 10 % slower than the C`), the one set now marked `← now`, under one line on where the program is now (`The program is 17 % slower than the C now (on hc9-big).`) — where `Enter` sets it with no dialog and `Esc` changes nothing. **Accept its speed as it is**, on a piece raised (or whose acceptance no longer holds), asks first, saying what is measured and what is recorded: `Today: 17 % slower on hc9-big, 4.9 % on hc12-big.`, `It is asked about again only if it measures clearly worse than 19 % and 6 %, or its Rust changes.`, `To undo it: Stop accepting its speed, on its menu.` **Stop accepting its speed** says what will really happen: with a budget, `It is asked about again only if the program goes over your budget of 20 %.` A piece slower than the C, not accepted, within the budget says so on its card: `Its speed: 17 % slower on hc9-big — within your budget of 20 %`. It is greyed with `Measure this piece's speed first` while the piece has no current measurement. **Stop accepting its speed** is on an accepted piece's menu. While another command holds the project (a measurement, say), all three are greyed: `busy: measuring speed — wait for it to finish`. The piece's own Next step then reads `Its Rust is slower than the C (36 % on hc9-big) — accept it as it is, or Make it faster — ask in chat` (for a hand edit: `… or change it as said below`), and, once accepted, `In Rust and checked — nothing to do`.

## Make it faster

`harness migrate u-lz4hc --steer-speed` asks a model to make a slower piece faster. The harness finds the try the piece's Rust in use came from and writes the note to the model itself, from the stored measurement: up to three workloads where the piece is surely slower, the worst first, each with its arguments, how much slower it is, the instructions and cycles of both sides and their memory, then the computer, any earlier attempt at this that failed the judge, and a fixed paragraph (find the hot loops these runs use; keep the behaviour byte for byte; keep `logic.rs` free of `unsafe`). Nothing in it comes from reading the Rust. The judge then checks the answer as it checks any try: the new try is green or it is not. While the answer is awaited, the same command resumes the same try with the same note, even after a new measurement. `harness state status` marks such a try `(note written from the Speed measurement)`. In the cockpit's chat, ask it to make the piece faster: it asks for the same thing, and cannot word the note.

It is refused, with the way out, when the piece has no Rust in use (`accept a try first`), has no current measurement (`measure it first: harness perf run --unit u-lz4hc`), is not slower anywhere, or its Rust in use was edited by hand (you can still write a note yourself: `harness migrate u-lz4hc --from <try> --steer "<note>"`). Through a direct model connection (not the `external` hand-off) a reply carries the piece's two Rust files whole: when they would not fit in `max_tokens`, it is refused and says the number to set under `[llm]` in the tool's `harness.toml`.

After a green try: accept it (`harness promote u-lz4hc <try> --replace`, or Accept in the cockpit), re-check the pieces that call it, and measure again (`harness perf run --unit u-lz4hc`) to see what it gained. Each round is yours to start; the harness never loops on its own.

**In the cockpit.** On a piece that is surely slower and whose Rust a model made, the menu offers **Make it faster — ask in chat**, under the model line. It types `Make u-lz4hc faster.` into the chat; the chat asks for it, and the request reads `Make u-lz4hc faster from a-2743 — a model call, answered here in chat`. Review opens its dialog, `The chat asks: Make u-lz4hc faster from a-2743?` (`c` there shows the exact command); `i` there says what the model is told (the measured numbers, nothing else), what guards it (the judge runs every check again), what it costs (one model call) and what comes after. The piece's Next step then reads `Its Rust is slower than the C (36 % on hc9-big) — accept it as it is, or Make it faster — ask in chat`, and its View says one sentence: `Make it faster — ask in chat, or Accept its speed as it is: both are on this piece's menu.` Once a choice is made it says only that: a faster try waiting, its speed accepted, or (rows out of date) the Next line alone. It is greyed, with the way out, when the piece's measurement is out of date (`… — Measure this piece's speed first`), a question is open on it, the chat is off or not connected, another command holds the project, its Rust was edited by hand (`… open its Rust and choose Hand edit`), or the try its Rust came from cannot be continued (its files gone, or judged against an older test program or C). **Modify with a note** stays on every finished try's menu for a note of your own.

The path after it, one Next line at a time: `Accept the faster try a-26dc — the judge found the same behaviour` (the tool row says `Accept u-lz4hc's faster try a-26dc — …`); once accepted, `Re-check the 2 pieces that call it`, whose item is the tool row's **Re-check the 3 pieces not yet checked** (it re-checks the callers in Rust and your features in one go, with or without a features file; a caller with no Rust accepted is opened and re-checked on its own instead); then `Measure this piece's speed — its Rust changed`; and on the Speed row, with no budget set, `Measure the program as it stands — a piece's Rust changed`. A faster try that comes back red or blocked leaves the Rust in use as it was: the try, its card and the piece say `the faster version did not keep the behaviour — the Rust in use is unchanged` (blocked: with the model's reason), and offer **Make it faster — ask in chat** again (the note then names the failed try) or **Accept its speed as it is**; nothing reads as needing attention. In the tree a speed try reads `faster try ← a-2743`, and once accepted the piece reads `done (made faster)` (its View: `Its Rust: from try a-26dc (made faster)`); a try changed with your own note keeps `(changed with a note)`. A try that was accepted and replaced since reads `an earlier Rust of this piece` and offers **Go back to a-94c9**, whose dialog says what it costs: every check runs again, the pieces that call it need a re-check, and its speed is measured again.

## Out of date

Every row records what it measured: the workload (its options and its input's bytes), the C, each unit's Rust, the way it measured, and the computer. When one of them changes, the row says which, such as `out of date: your workload changed`, and it stays on record until you measure again. The same bytes again make it current. Numbers belong to one computer at one time, and measuring again replaces a row: commit `migration/perf/` to keep a history.

## Try it

These boxes assume the guided liblzg run, with both units verified and the input `targets/lzg/bench/big.txt` already made (the last box makes it). Run them from `~/code/RuHarness`, and keep the computer quiet during the first.

```bash
harness perf run --target targets/lzg; echo "exit=$?"
```

Look for: a line per unit and workload such as `perf: u-checksum on best — about as fast as the C (within 2 %): CPU …`, and at the end `perf: measured 8 rows, 0 too short, 0 behave differently …` and `exit=0`.

```bash
harness perf show --target targets/lzg
```

Look for: the same rows again, each with its CPU time, instructions and memory, without measuring anything.

```bash
echo "one more line" >> targets/lzg/bench/big.txt
```

Look for: nothing printed; the input is now different from the one measured.

```bash
harness perf show --target targets/lzg --no-check | head -4
```

Look for: the third line ending `15 runs · out of date: your workload changed`.

```bash
for i in $(seq 1 900); do cat targets/lzg/src/lzg/*.c; done > targets/lzg/bench/big.txt
```

Look for: nothing printed; the input is made again, byte for byte, and `harness perf show --target targets/lzg` no longer says `out of date`.

The full walk: docs/TESTING-GUIDE.md Part 11. The ideas in full: docs/TUTORIAL.md section 12.
