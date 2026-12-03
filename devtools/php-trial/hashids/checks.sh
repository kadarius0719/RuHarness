#!/bin/sh
# Day two's checks, in order, inside the trial container:
#   devtools/php-trial/run.sh sh hashids/checks.sh
# Builds the Rust, runs its unit tests, the library's PHPUnit suite on the original and on the
# drop-in, the test program twice on each side (outputs compared byte for byte, and each side
# with itself), and the random cross-check. Scratch output goes to /dl/work (not committed).
set -eu
cd /trial/hashids/rust
cargo test --release --offline -q 2>&1 | grep 'test result'
cargo build --release --offline -q
cd /trial
out=/dl/work/checks
mkdir -p "$out"
unit() { php /dl/tools/phpunit-12.phar --no-configuration --bootstrap /trial/hashids/autoload.php /dl/libs/hashids/tests 2>&1 | tail -3 | grep -v '^$'; }
echo "PHPUnit, original:"; HASHIDS_IMPL=/dl/libs/hashids/src unit
echo "PHPUnit, drop-in:";  HASHIDS_IMPL=rust HASHIDS_COUNT=1 unit
for run in 1 2; do
  HASHIDS_IMPL=/dl/libs/hashids/src php hashids/test_program.php > "$out/original-$run.txt"
  HASHIDS_IMPL=rust HASHIDS_COUNT=1 php hashids/test_program.php > "$out/dropin-$run.txt" 2> "$out/dropin-$run.count"
done
cmp "$out/original-1.txt" "$out/original-2.txt" && echo "test program: original, two runs: same"
cmp "$out/dropin-1.txt" "$out/dropin-2.txt" && echo "test program: drop-in, two runs: same"
cmp "$out/original-1.txt" "$out/dropin-1.txt" && echo "test program: original against drop-in: same"
echo "test program size: $(grep -c '^[0-9]' "$out/original-1.txt") calls, $(wc -c < "$out/original-1.txt") bytes of output"
cat "$out/dropin-1.count"
HASHIDS_IMPL=/dl/libs/hashids/src php -n -d extension=ffi hashids/test_program.php nomath > "$out/nomath-original.txt"
HASHIDS_IMPL=rust php -n -d extension=ffi hashids/test_program.php nomath > "$out/nomath-dropin.txt"
cmp "$out/nomath-original.txt" "$out/nomath-dropin.txt" && echo "without bcmath: same ($(cat "$out/nomath-dropin.txt"))"
HASHIDS_COUNT=1 php -d memory_limit=1G hashids/check_random.php 2000
