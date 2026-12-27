#!/bin/zsh
# The checks before a push. From the repository's top folder:
#   devtools/gates.sh <tag> <crate>...
# One line per step on stdout; each step's whole output in
# target/gates/g-<tag>-<step>.log. A full run names all eight crates:
#   harness-core harness-llm harness-oracle harness-cli harness-tui harness-mcp
#   harness-scan harness-detect
# (Until 2026-12-23 the last two were run beside it by hand, and detect in
# no gate at all: a critic found that.) It takes about 42 minutes
# (2026-12-23), so run it in the background under nice, and read every line
# before pushing:
#   CARGO_BUILD_JOBS=6 RUST_TEST_THREADS=4 nice -n 10 devtools/gates.sh m1 <crates...>
# This script's own exit status is always 0: the lines are the result.
# Far slower than that? Count the files in target/debug/deps: hundreds of
# thousands means stale object files (see [profile.dev] in Cargo.toml), and
# a laptop that sleeps with its lid closed stops the run while it sleeps.
# A clean run reads: `fmt exit 0`, `clippy exit 0`, `build exit 0`, then per
# crate `exit 0; not-ok results 0; FAILED lines 0; passed N`, and last
# `guide pass lines: 1` and `kickoff lines: N (limit 150)` with N at most 150.
# Never run two of these in one checkout at once.
tag=$1; shift
out=target/gates
mkdir -p $out
# No test here should read the person's own list of adopted projects. A test
# that sets no scratch list of its own could, when it ran before a neighbour had
# set one (found 2026-12-26). So the cargo runs below start with the list pointed
# at a path under target/gates that is new each time. This script does not make
# that file, and a missing one reads as an empty list. Not covered: a test run
# by hand with cargo, and a test that clears the environment of what it starts.
export RUHARNESS_ADOPTED=$PWD/$out/adopted-$tag-$$.toml
cargo fmt --all -- --check > $out/g-$tag-fmt.log 2>&1; echo "fmt exit $?"
cargo clippy --workspace --all-targets -- -D warnings > $out/g-$tag-clippy.log 2>&1; echo "clippy exit $?"
cargo build -q -p harness-cli -p harness-mcp -p harness-tui > $out/g-$tag-build.log 2>&1; echo "build exit $?"
for c in "$@"; do
  cargo test -p $c --no-fail-fast > $out/g-$tag-$c.log 2>&1; rc=$?
  notok=$(grep -c "^test result: FAILED" $out/g-$tag-$c.log)
  failed=$(grep -c "^test .* FAILED$" $out/g-$tag-$c.log)
  passed=$(grep "^test result:" $out/g-$tag-$c.log | awk '{s+=$4} END {print s+0}')
  echo "$c: exit $rc; not-ok results $notok; FAILED lines $failed; passed $passed"
done
echo "guide pass lines: $(python3 -I devtools/guide/gates.py docs/TESTING-GUIDE.md 2>&1 | grep -c 'ALL GATES PASS 0')"
echo "kickoff lines: $(wc -l < docs/NEXT-SESSION.md | tr -d ' ') (limit 150)"
