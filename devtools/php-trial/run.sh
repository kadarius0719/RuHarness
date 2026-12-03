#!/bin/sh
# Build the trial image (once; later runs reuse Docker's cache) and run a command in it.
#   devtools/php-trial/run.sh php -v
#   devtools/php-trial/run.sh sh -c 'cd ffi-cost && cargo build --release --offline'
# Mounts: this folder at /trial (working directory), the downloads folder at /dl.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dl="${PHP_TRIAL_DOWNLOADS:-$HOME/code/ruharness-test-downloads/php-trial}"
docker build -q -t ruharness-php-trial "$here" >/dev/null
tty=""; [ -t 0 ] && [ -t 1 ] && tty="-it"
exec docker run --rm $tty -v "$here":/trial -v "$dl":/dl -w /trial ruharness-php-trial "$@"
