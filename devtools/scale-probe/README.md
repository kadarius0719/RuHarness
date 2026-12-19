# Scale probe

What happens to RuHarness on a C program of a few hundred files? `probe.py` finds out with no
model and no download: it writes a made-up C program of N files (it builds with `cc *.c` and
runs), and, since it wrote every function, it also writes each piece's test program and its Rust,
and answers the tool's hand-off itself. Every command is timed.

```bash
CARGO_BUILD_JOBS=4 nice -n 15 cargo build --release -p harness-cli
mkdir -p target/scale-probe/bin && cp target/release/harness target/scale-probe/bin/
nice -n 5 python3 -I devtools/scale-probe/probe.py --harness target/scale-probe/bin/harness \
    --n 30 --out target/scale-probe/n30
```

It takes the path a stranger takes, from an empty `migration/` to the program in Rust:

1. `harness project map` (no build file: the map compiles under a guess)
2. `harness project accept t-main` (it builds without the project's settings)
3. `harness scan --tool t-main`, then `harness plan --tool t-main`
4. for each piece in the plan's order: `harness gen-driver <piece> … --provider external --model
   scale-probe-script` (asks, the script answers, asked again), then `harness migrate <piece> …`
   the same way (the judge runs and a green Rust is accepted)
5. the piece holding `main` (`migrate` only: it has no test program), `harness inputs check`,
   `harness export --name probe`

What it leaves in the run's folder (`--out`):

| File | What it holds |
|---|---|
| `project/` | the made-up program and its `migration/` |
| `results.jsonl` | one line per command: step, piece, its number in the order, pieces accepted before it, seconds, exit status, the judge's `took` line parsed; the judge's `timings.json` after each piece; the size of `migration/` and the seconds of `state status` after the plan and every 25 pieces |
| `summary.txt` | seconds per stage, the per-piece steps at piece 1, 10, 25, 50, 100, …, the judge's checks with their growth, disk growth |
| `map.out.txt` … | what the first stages printed |

`--stages-only` stops after the plan (for N in the thousands), `--max-pieces K` after K pieces,
`--no-main` before the piece holding `main`. `--summary-only` prints an earlier run's summary.
`--with-run` moves the pieces with `harness run` in place of the script's own loop: the script
runs it, answers every question it left waiting, and runs it again until it ends (it goes on by
itself to the check on many real inputs and the export); `run.out.txt` holds what each run
printed. Both ways end by writing `accepted.txt`, the pieces in Rust and accepted, so two runs
can be compared.
When a step fails, the script records the command, its exit status and last lines, reads the
try's record once to say why, and stops.

The sandbox stays on. The adoption file is kept in the run's folder, never in your home folder.
