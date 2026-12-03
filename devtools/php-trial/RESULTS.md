# PHP trial, day one: what a call from PHP into Rust costs (2026-12-02)

The question: can a small pure-computation PHP library move to Rust behind the same PHP class
and come out faster? Day one measures the price of the crossing (PHP's built-in FFI calling a
Rust `cdylib`) and whether hashids' work per call is big enough to pay it.

**Short answer: yes for hashids.** One FFI crossing costs about 40 ns bare and 120 to 200 ns in
the hashids shape (a list of integers in, a string out, or back). A hashids call in PHP costs
2 to 16 microseconds, because every step goes through bcmath on decimal strings. A first,
unoptimised Rust core behind the same PHP methods (matched byte for byte against PHP on 18 000
random cases) answers in 0.35 to 1.4 microseconds: **5 to 23 times faster**, with or without
PHP's JIT. The crossing is about a third of the Rust-backed call, so FFI is good enough here
and a native PHP extension is not needed for this library.

## Environment

- Docker 28.1.1 on a Mac (Apple silicon): a **Linux VM**, 8 CPUs and 7.7 GB given to Docker,
  `uname -m` = `aarch64`. Other processes on the Mac were running; the container itself ran
  nothing else. Spreads below show the noise.
- Image `ruharness-php-trial` (devtools/php-trial/Dockerfile): `php:8.3-cli` plus `libffi-dev`,
  `gcc`, `libc6-dev`, `git`, `unzip`, `curl`, `ca-certificates`; `docker-php-ext-install ffi
  bcmath`; rustup stable, minimal profile. 1.53 GB on disk (Rust layer 549 MB, packages and
  extensions 39 MB, the rest the PHP image).
- `php -v`: PHP 8.3.37 (cli, NTS), with Zend OPcache v8.3.37. `php -m` has FFI, bcmath,
  mbstring (no gmp, so hashids uses bcmath).
- `ffi.enable => preload` (the command line may use `FFI::cdef`).
- OPcache is **loaded but off** for the command line by default: `opcache.enable_cli => Off`,
  `opcache.jit => tracing` but `opcache.jit_buffer_size => 0`, so no JIT. Every timing was
  run twice: PHP's defaults, and `-d opcache.enable_cli=1 -d opcache.jit=tracing
  -d opcache.jit_buffer_size=64M` (checked in the script: `opcache_get_status()` says JIT on).
- `rustc 1.100.1 (2026-11-25)`, release build, `lto = true`, `codegen-units = 1`, standard
  library only, `cargo build --offline`.

## Method

Each row: a warm-up that doubles the batch until one batch takes 200 ms or more, then 7 batches
of that size; the median batch's nanoseconds per call, with the fastest and slowest batch.
`hrtime(true)`. The empty loop's cost per iteration (1.5 ns default, 0.3 ns JIT) is subtracted
from every row. The library is loaded once with `FFI::cdef` and kept in a static (`T::$f`);
each call goes through that static. Strings go in as `const char *` plus length (PHP passes
its own bytes, no copy). Scripts: `php/bench_ffi.php` (part B), `php/bench_hashids.php` (parts
C and D), `rust/src/bin/native_bench.rs` (the Rust work alone).

## Part B: the cost of crossing (ns per call)

| call | default | JIT |
|---|---:|---:|
| **PHP to PHP:** empty userland function `php_empty()` | 5.2 | 0.0 (inlined away) |
| userland `php_inc($i)` (int in, int out) | 8.4 | 2.7 |
| **PHP to its own C:** `strlen($s16)` (compiled to an opcode, not a call) | 2.0 | 0.3 |
| `crc32($s16)` (16-byte string in, int out) | 6.8 | 4.0 |
| `strrev($s16)` (string in, new string out) | 12.9 | 9.6 |
| `strrev($s1k)` (1 KB) | 30.6 | 28.3 |
| **PHP to Rust by FFI:** 1. `rt_zero()`, no arguments, int out | 42.8 | 44.2 |
| 2. `rt_inc($i)`, int in, int out | 42.1 | 43.5 |
| 3. byte sum of a 16-byte string (pointer + length) | 46.4 | 47.9 |
| 3. byte sum of a 1 KB string | 95.5 | 96.3 |
| 4. reverse into a PHP-owned `char[4096]`, read with `FFI::string`, 16 B | 98.9 | 97.5 |
| 4. same, 1 KB | 109.4 | 113.2 |
| 5. reverse into a Rust allocation, `FFI::string`, then `rt_free`, 16 B | 175.3 | 174.5 |
| 5. same, 1 KB | 192.0 | 190.5 |

Spreads (min to max of the 7 batches) were within 3 % of the median for every row above except
one 1 KB row under the JIT (14 %). The hashids-shape rows below spread more: up to 11 % without
the JIT, up to 23 % with it.

**6. The hashids shape**, each inside a small PHP wrapper function as a real method would be
(the wrapper's own cost is included):

| call | 1 int | 3 ints | 10 ints | 1 int JIT | 3 ints JIT | 10 ints JIT |
|---|---:|---:|---:|---:|---:|---:|
| 6a. ints to string, `new int64_t[n]` each call | 266.8 | 303.5 | 503.0 | 245.4 | 294.8 | 448.4 |
| 6a. ints to string, one reused `int64_t[64]` | 151.3 | 200.2 | 391.2 | 196.3 | 236.8 | 368.1 |
| 6b. string to ints, unpacked into a PHP array | 123.2 | 156.2 | 338.2 | 160.1 | 153.2 | 299.6 |
| PHP alone: `implode(',', $ints)` | 24.6 | 31.7 | 98.9 | 25.6 | 21.4 | 95.3 |
| PHP alone: `explode` + `intval` | 69.8 | 121.4 | 314.8 | 61.1 | 103.7 | 336.0 |

(Rust's body here is a trivial join or split of decimal numbers, a few tens of ns.)

What it says:
- A bare FFI call costs **about 42 ns**: 8 times an empty PHP function, 6 times a built-in C
  function of the same shape. Each argument converted adds a little; reading a result back with
  `FFI::string` adds about 50 ns; a result Rust allocates, plus the second call to free it,
  costs about 75 ns more than writing into a buffer PHP owns, so **write into PHP's buffer**.
- Each element written into or read out of an FFI array costs about **25 to 30 ns** (10 ints
  cost about 240 ns more than 1 int). Allocating the FFI array per call adds about 110 ns; reuse one.
- **The JIT does not make an FFI call faster** (42.8 vs 44.2 ns), while it makes PHP's own
  calls 2 to 5 times faster: under the JIT the gap widens.

## Part C: hashids in PHP

**Its own tests**, unchanged, from the PHPUnit single file (`phpunit-12.phar`, 12.5.45; the
library asks for `^10.5|^11.2|^12.0`). Composer was not needed: a 15-line autoloader
(`php/autoload.php`) stands in for `vendor/autoload.php`.

    run.sh php /dl/tools/phpunit-12.phar --no-configuration --bootstrap /trial/php/autoload.php /dl/libs/hashids/tests
    OK (89 tests, 230 assertions)   in 0.023 s

Clone: vinkla/hashids at 5f18db1 (2026-04-16).

**Per call** (microseconds; the alphabet is the default one; "salt+min16" is salt
`this is my salt`, minimum length 16):

| call | default settings | default, JIT | salt+min16 | salt+min16, JIT |
|---|---:|---:|---:|---:|
| encode 1 int (12345) | 2.23 | 1.89 | 2.75 | 2.33 |
| decode it | 5.07 | 4.44 | 5.73 | 4.96 |
| encode 3 ints (1, 22, 333) | 4.22 | 3.56 | 4.83 | 4.04 |
| decode them | 8.25 | 7.14 | 8.90 | 7.63 |
| encode a large int (`PHP_INT_MAX`) | 9.53 | 8.74 | 10.10 | 9.19 |
| decode it | 15.76 | 14.56 | 16.31 | 15.02 |
| encode 1 int, 1000 different numbers in turn | 2.95 | 2.60 | 3.57 | 3.07 |
| decode those | 6.18 | 5.57 | 6.86 | 6.38 |

Spreads within 3 % for most rows; up to 7 % without the JIT and 19 % with it. The "same input over
and over" rows flatter PHP: hashids keeps every shuffled alphabet in a table on the object
(never emptied), so repeating one input always hits it; 1000 different numbers cost about a
third more. Decode costs twice encode because it re-encodes its result to check it.

## Part D: hashids' core in Rust behind the same PHP methods

Built because it was quick: `rust/src/logic.rs` translates the class's constructor, shuffle,
encode and decode (about 200 lines, safe Rust, ASCII alphabets and salts, numbers 0 to
`PHP_INT_MAX`); `php/RustHashids.php` has the same constructor, `encode(...$numbers)` and
`decode($hash)`, and hands anything else (numeric strings, non-ASCII alphabets, results above
`PHP_INT_MAX`, characters not in the alphabet) to the PHP class. Checked:
`php/check_hashids.php` compares it with PHP's hashids on 18 000 random number lists over six
settings taken from the library's tests (salts `''`, `'0'`, spaces, punctuation; minimum
lengths 0 to 1000; four alphabets), each encoded once and decoded seven ways (as is, padded,
cut, reversed, an extra letter, `'0'`, `''`): **all the same**. The library's own PHPUnit tests
were not run against it today.

**The arithmetic, from B alone** (default PHP, encode 1 int, default settings): crossing in
the hashids shape with a reused array, 151 ns (6a); Rust's own work, measured with no PHP at all
(`native_bench`), 206 ns; best case about **357 ns**. Measured through the real wrapper:
**405 ns**. PHP: **2 229 ns**. So about 5.5 times faster, and the crossing alone is 7 % of PHP's
call. Decode 1 int: 123 ns crossing (6b) + 446 ns Rust = 569 ns estimated, 585 ns measured,
against 5 065 ns: 8.7 times.

**Measured, PHP's hashids against the Rust-backed class** (ns per call):

| call | PHP default | Rust-backed default | times faster | PHP JIT | Rust-backed JIT | times faster |
|---|---:|---:|---:|---:|---:|---:|
| encode 1 int | 2 229 | 405 | 5.5 | 1 889 | 354 | 5.3 |
| decode 1 int | 5 065 | 585 | 8.7 | 4 437 | 568 | 7.8 |
| encode 3 ints | 4 225 | 758 | 5.6 | 3 558 | 666 | 5.3 |
| decode 3 ints | 8 255 | 1 200 | 6.9 | 7 140 | 1 290 | 5.5 |
| encode large int | 9 531 | 406 | 23.5 | 8 744 | 374 | 23.4 |
| decode large int | 15 761 | 700 | 22.5 | 14 563 | 957 | 15.2 |
| encode 1 int, 1000 different | 2 954 | 387 | 7.6 | 2 596 | 517 | 5.0 |
| decode 1 int, 1000 different | 6 182 | 599 | 10.3 | 5 572 | 817 | 6.8 |
| salt+min16 encode 1 int | 2 750 | 543 | 5.1 | 2 330 | 701 | 3.3 |
| salt+min16 decode 1 int | 5 729 | 721 | 7.9 | 4 958 | 1 032 | 4.8 |
| salt+min16 encode 3 ints | 4 829 | 971 | 5.0 | 4 038 | 1 265 | 3.2 |
| salt+min16 decode 3 ints | 8 904 | 1 442 | 6.2 | 7 630 | 2 083 | 3.7 |
| salt+min16 encode large int | 10 097 | 555 | 18.2 | 9 186 | 707 | 13.0 |
| salt+min16 decode large int | 16 311 | 845 | 19.3 | 15 016 | 1 211 | 12.4 |

Rust's work alone (no PHP, `native_bench`, ns): default encode 1 int 206, decode 446; 3 ints
499 / 1 061; large int 206 / 565; salt+min16 encode 1 int 358, decode 562; 3 ints 689 / 1 264;
large int 350 / 684.

**Verdict for day one: clearly faster.** The crossing (120 to 200 ns for this shape) is small
next to hashids' 2 to 16 microseconds in PHP; the Rust-backed class is 5 to 23 times faster
with PHP's defaults and 3 to 23 times with the JIT. The crossing is **not** larger than the
work, so the trial does not need a native extension to win on hashids. Two notes for what comes
next: (1) the Rust core is a straight translation and now does most of the remaining time (it
allocates and divides in the shuffle; a tuned core could roughly halve it, after which the
crossing would be about half the call); (2) under the JIT the Rust-backed rows are slower and
noisier than without it (the JIT speeds up PHP's side but not the FFI calls), so a PHP
developer running the JIT sees the smaller gains (3 to 13 times on salted settings).

## Surprises

- PHP's JIT does nothing for an FFI call, and the Rust-backed class ran slower with the JIT on
  than off in 10 of its 14 rows (all the salted ones).
- Most of hashids' PHP time is bcmath: even small ints go through decimal-string arithmetic,
  which is why the large-int rows are 4 times slower in PHP and no slower in Rust.
- Hashids caches shuffled alphabets on the object with no limit; a long-lived object used on
  many ids grows without bound.
- Decoding a mangled id whose value is above `PHP_INT_MAX` makes PHP's hashids print "Implicit
  conversion from float-string ... loses precision" deprecation notices (line 114); the
  Rust-backed class hands those cases to PHP, so it prints the same.
- PHP 8.3 deprecates calling `FFI::new` statically; it has to be `$ffi->new(...)`.

## What was not measured

- PHP under a web server (FFI there needs preloading; `ffi.enable=preload` was only exercised on
  the command line), or on macOS directly: everything ran in a Linux VM.
- A native PHP extension written in Rust (`ext-php-rs`, not approved for download): the
  comparison of its call cost with FFI's.
- Hashids' own PHPUnit tests against the Rust-backed class; `encodeHex`/`decodeHex` (left to
  PHP); non-ASCII alphabets and numeric-string or above-`PHP_INT_MAX` inputs in Rust (they
  fall back to PHP and were not timed).
- A tuned Rust core; memory use; the cost of loading the library (`FFI::cdef`, paid once per
  process: in a web request that is every request unless preloaded).
- Parsedown: cloned (erusev/parsedown at 4e433a8, 2026-02-18) but not used today.


---

# Day two (2026-12-02): the whole of hashids, behind the same names, judged our way

**Short answer: yes, and it holds.** A drop-in `Hashids\Hashids` backed by Rust passes the
library's own 89 tests unmodified, gives byte for byte the same output as the original on our
test program (2 078 calls) and on 329 278 random calls, hands nothing back to PHP on the
library's tests, and is **4.6 to 26 times faster** on every row measured, the constructor
included. Our test program caught 210 of 220 planted bugs (the 10 left are explained; none is a
hole); the library's own suite caught 192.

Everything below ran in the day-one container (same image, PHP 8.3.37, same machine). Layout,
all under `devtools/php-trial/hashids/`:

| file | what it is |
|---|---|
| `rust/` | crate `hashids_rs` (own `[workspace]`, standard library only, `--offline`): `logic.rs` the whole algorithm, `logic/big.rs` decimal big numbers, both under `#[forbid(unsafe_code)]`; `ffi.rs` the C interface, every `unsafe` line |
| `hashids.h` | the C declarations PHP's FFI reads (with `FFI_SCOPE`/`FFI_LIB` for preloading) |
| `Hashids.php` | the drop-in: class `Hashids\Hashids` (and two `@internal` helper classes) |
| `autoload.php` | stands in for Composer: `HASHIDS_IMPL=rust` (the drop-in, the default) or `=<src dir>` (the original, or a planted copy); `HASHIDS_COUNT=1` prints the fallback count |
| `test_program.php` | the test program (part 3a) |
| `plant.php` | plants the bugs and scores both checks (part 3b) |
| `check_random.php` | random cross-check, original and drop-in in one process |
| `checks.sh` | all the checks in order: `run.sh sh hashids/checks.sh` |
| `bench.php` | part 4 |
| `web/` | part 5: `preload.php`, `index.php`, `serve.sh` |

## Part 1: the drop-in

`Hashids.php` defines `Hashids\Hashids implements HashidsInterface` with the original's public
constants (`GUARD_DIV`, `SEP_DIV`), constructor and four methods, **parameter names, types and
defaults included** (so named arguments work; the test program compares them by reflection:
the same). An autoloader that prefers it loads it; the library is not edited.

**In Rust** (about 300 lines of logic and 100 of big numbers): the alphabet set-up (unique
characters, separators, the 3.5 and 12 ratios, guards), the salt shuffle, encode with numbers of
any size (the PHP's bcmath on decimal strings, done here with base-10^9 limbs, no crate), guard
and minimum-length padding, decode with its re-encode check, `encodeHex`, `decodeHex`. Strings
are Unicode code points, as the PHP's `mb_*` functions see UTF-8. Quirks reproduced on purpose:
- an array's **keys**, not its positions, drive two divisors and the "is this the last number"
  test: `encode([5 => 1, 9 => 2])` has no separator; `encode([-100 => 5])` throws
  `DivisionByZeroError: Modulo by zero`;
- PHP's `%` operator turns a number past `PHP_INT_MAX` into `PHP_INT_MAX` (it saturates), so
  big numbers pick their separator from `PHP_INT_MAX`, not from their value;
- a character not in the alphabet counts as digit 0 in decode (bcadd reads `false` as 0); a
  newline inside an id sticks to the character before it (the PHP's split regex: `.` does not
  match "\n") and that piece counts 0;
- `trim()` of the id (a tab at either end is dropped); `"0"` decodes to `[]`;
- values past `PHP_INT_MAX` come back as strings, the others as ints;
- an id that is not valid UTF-8 decodes to `[]` silently (measured: mbstring turns broken bytes
  into `?`, and the re-encode check can never give the broken id back), unless a part before the
  last could decode past `PHP_INT_MAX` (then it is handed back, below).

**Kept in PHP inside the drop-in, on purpose** (the original's own calls, so the same strings,
warnings and exceptions): the constructor's `mb_detect_encoding`/`mb_convert_encoding` (a
Latin-1 or broken salt becomes `?` exactly as in the original) and the math-extension check;
encode's argument unwrapping and `ctype_digit((string) $x)` check of each value ("Array to string
conversion" warnings at the same moments; `true` and `1.0` accepted as "1", as in the original);
`dechex()` in `decodeHex` when a value is past `PHP_INT_MAX` (PHP's own `TypeError`).

**Notices: reproduced.** The original raises `E_DEPRECATED: Implicit conversion from float-string
"…" to int loses precision` whenever its `%` meets a number past `PHP_INT_MAX`: in encode for each
such number but the last, and in decode's re-encode (also when the id then fails the check and the
answer is `[]`). Decision: the drop-in must raise them too, because a caller whose error handler
turns notices into exceptions (common in frameworks, and PHPUnit run strictly) gets an exception
from the original: without the notice the result differs, not only the log. How: Rust reports
which values the original fed to `%`, and the drop-in feeds the same values to `%` itself, so PHP
decides (it does not notice `9223372036854775808`, whose float is exactly 2^63: measured). Same
level and message; the file and line in the notice are the drop-in's.

**Handed back to the original PHP class** (the original file, renamed in memory, loaded only when
needed), and counted:
- a salt or alphabet containing "\n": the original's split helper glues the newline to the
  previous character, then indexes past its arrays: a newline salt makes the constructor throw
  `ValueError: mb_ord(): Argument #1 ($string) must not be empty` after a warning and a
  deprecation; a newline alphabet warns `Undefined array key 17` on most calls, fewer on repeated
  calls (the original's shuffle memo table hides repeats, so its warnings depend on call history);
- encode of an array with string keys (the original throws `TypeError: Unsupported operand types:
  string + int`), keys beyond ±2^40, or an object among the values;
- an id that is not valid UTF-8 whose parts before the last are long enough to decode past
  `PHP_INT_MAX` (the notice's digits would depend on how many `?` mbstring makes).

**The fallback rate:** the library's PHPUnit suite **0 of 278 calls**; the random cross-check
**8 of 329 289** (all "id not UTF-8" with long parts); the test program **80 of 2 206 calls
(3.6 %)**: 3 constructions with a newline, 75 calls on the two objects that got one, 2 string-key
encodes. All come from inputs put there to reach these paths, where the original itself throws or
warns.

## Part 2: the library's own tests on the drop-in

    run.sh sh -c 'HASHIDS_IMPL=rust php /dl/tools/phpunit-12.phar --no-configuration --bootstrap /trial/hashids/autoload.php /dl/libs/hashids/tests'
    OK (89 tests, 230 assertions)        drop-in: 278 calls, 0 handed to the PHP class

The first run had 2 failures, both a bug in the drop-in's PHP (FFI gives a NULL pointer back as
PHP `null`, which `FFI::isNull` refuses), fixed. No test reaches into the class's protected parts.
Note: 7 of the 89 (`MathTest`) test the library's `Math\BCMath` class, which the drop-in does not
use; they pass because that file is still the library's.

## Part 3: our judge's method, in PHP

**a. The test program** (`test_program.php`): **2 078 calls, 189 919 bytes of output** (2 065
calls before the holes below were closed), plus one call in its no-bcmath mode. Every result on
its own line: the value with its type (bytes outside printable ASCII as `\xHH`), or `throws
<Class>: <message>`, followed by every warning, notice and deprecation raised during the call.
It covers: the class's shape by reflection; 11 bad constructions (short, empty, a space,
duplicates, broken UTF-8, a NUL, a newline) and argument coercion (`"abc"`, `"7"`, `7.5`, named
and unknown named arguments); 26 settings (default, salts, minimum lengths 1, -5, 16, 30, 100,
the shortest legal alphabet, no separators, separators only, exactly three non-separators,
duplicates, punctuation, Vietnamese, CJK, emoji, a tab, a NUL salt, a Latin-1 salt, a broken-UTF-8
alphabet, newline salt and alphabet); encode of 0, 1, `PHP_INT_MAX` as int and as string, just past
it, 2^64-1, a 60-digit number, lists, arrays with odd keys, negatives, non-numeric strings, `""`,
`null`, `[]`, no arguments, `true`, `false`, `1.0`, `1.5`, nested arrays; decode of every id and of
16 manglings each (cut, reversed, doubled, swapped, padded, a space, tab or newline inside,
upper-cased, `!`, `é`, a broken byte, half a long id) and 14 fixed strings; hex of even and odd
length, invalid, 60 digits, zeros; decodeHex of those and of ids past `PHP_INT_MAX`; ids across
salts; clones; `bcscale(2)`; every minimum length 0 to 60, and 1000; and, run under
`php -n -d extension=ffi`, the missing-math-extension exception.

**Original against drop-in: byte for byte the same** (both modes).

**b. Planted bugs** (`plant.php`): the C judge's operators (arithmetic, comparison, `&&`/`||`,
integer literal +1 and to 0, `!` removed, casts removed, a string literal's first character)
inside method bodies and on class constants, plus two for PHP: `+= -= %=` swapped, and removing a
statement that starts with a variable. **220 planted, 0 do not load** (`php -l`), 220 run. A run
over 20 s counts as caught (6 did: loops that never end).

| | test program, first | test program, holes closed | library's PHPUnit suite |
|---|---:|---:|---:|
| caught, of 220 | **206** | **210** | **192** |

The test program's holes after the first run, and how they were closed:
- line 71 `mb_strlen($this->alphabet) < 3` → `<= 3`, and `3` → `4`: no setting had exactly three
  letters left after the separators; added the alphabet `cfhistuCFHISTxyz`;
- line 140 `if ($excess > 0)` → `> 1`: no minimum length made the padding overshoot by exactly one
  character; added every minimum length from 0 to 60 (47 does it with the default alphabet);
- line 297 the "Missing math extension" message altered: the planting run never ran the test
  program without bcmath; now it does.

**Every survivor after closing them (10), and why:**
- line 58 `alphabet / seps > SEP_DIV` with `/` → `*`, and with `>` → `>=`; line 59 the `(int)`
  cast removed; line 61 `$sepsLength > mb_strlen($this->seps)` → `>=`: **equivalent**. The inner
  test `ceil(a / 3.5) > s` is true exactly when `a / s > 3.5`, so the outer test never changes the
  result; at equality the move is of zero characters; the float is a whole number.
- line 69 `(int)` removed from `ceil(... / GUARD_DIV)`: **equivalent** (a whole-number float used
  as a length).
- line 121 `mb_substr($ret, 0, 1)` → `0, 2`, and line 127 `mb_substr($ret, 2, 1)` → `2, 2`:
  **equivalent**: `mb_ord` reads only the first character.
- line 140 `$excess > 0` → `>= 0`: **equivalent**: at 0 the cut keeps the whole string.
- line 269 `$inputLength && $alphabet` → `||`: **equivalent**: `$alphabet` is never empty; for an
  empty part the mutant computes 0 through bcmath as `"0"`, which becomes int 0 anyway.
- line 289 `extension_loaded('gmp')` → `'hmp'`: **unreachable here**: the image has no gmp, so both
  use bcmath.

**The library's PHPUnit suite on the same 220:** 192 caught. It missed 28: the 10 above, and 18
the test program catches: `GUARD_DIV` 12 → 13 (no test alphabet makes it matter); the alphabet's
`mb_convert_encoding` removed (only a non-UTF-8 alphabet shows it); both exception messages altered
(the tests check only the class); the three-non-separators branch (`< 3` → `<= 3`, `3` → `4`, the
`0` → `1` in its `mb_substr`); `$numbersHashInt = 0` and `$hash = ''` removed and the `(int)` casts
on `$halfLength` and `$excess / 2` removed (PHP then only warns "Undefined variable" or raises a
deprecation and computes the same, and PHPUnit does not fail on those by default); the guard
conditions `<` → `<=` (lines 120 and 126: an id exactly at the minimum length); `2 === count(...)`
→ `3` or `0` in decode (an id with exactly one guard); the `$excess` `0` → `1`; the memo table
removed (it shows only as extra warnings on a newline alphabet); the math-extension message.
**What the comparison says:** the library's own tests are a good start (87 %) but miss
boundaries, messages and warnings; a test program that prints warnings and messages and walks the
boundaries reaches 95 %, with every survivor explained.

**c. Twice:** each side's output from two runs is byte for byte the same.

**Also** (`check_random.php`, 11 settings including CJK, emoji and `?` in the alphabet; random
ints, numeric strings up to 61 digits with leading zeros, invalid values, ids and their
manglings, random alphabet strings, random bytes, hex of 0 to 60 digits): **329 278 calls,
results and notices all the same.**

## Part 4: speed of the finished class

Day one's method (median of 7 batches of at least 200 ms, minus the empty loop), ns per call.
"Large int" is `PHP_INT_MAX`; "past" is `"18446744073709551616"` (2^64); hex is
`507f1f77bcf86cd799439011`; "new" makes an object per call; "new + encode" is a request's work.
Each side ran in its own process (`bench.php`).

| call | PHP | drop-in | times | PHP JIT | drop-in JIT | times |
|---|---:|---:|---:|---:|---:|---:|
| default encode 1 int | 2 327 | 465 | 5.0 | 1 966 | 358 | 5.5 |
| default decode 1 int | 5 222 | 599 | 8.7 | 4 540 | 551 | 8.2 |
| default encode 3 ints | 4 385 | 789 | 5.6 | 3 656 | 663 | 5.5 |
| default decode 3 ints | 8 506 | 1 211 | 7.0 | 7 252 | 1 188 | 6.1 |
| default encode large int | 9 899 | 476 | 20.8 | 9 134 | 364 | 25.1 |
| default decode large int | 16 243 | 723 | 22.5 | 14 653 | 671 | 21.8 |
| default encode past PHP_INT_MAX | 9 829 | 701 | 14.0 | 8 893 | 533 | 16.7 |
| default decode past PHP_INT_MAX | 16 249 | 1 033 | 15.7 | 14 676 | 983 | 14.9 |
| default encodeHex 24 hex | 14 231 | 553 | 25.7 | 12 779 | 533 | 24.0 |
| default decodeHex 24 hex | 23 296 | 1 161 | 20.1 | 20 512 | 1 152 | 17.8 |
| default new Hashids() | 12 864 | 1 615 | 8.0 | 12 610 | 1 573 | 8.0 |
| default new + encode 1 int | 23 175 | 2 187 | 10.6 | 20 823 | 2 098 | 9.9 |
| salt+min16 encode 1 int | 2 896 | 624 | 4.6 | 2 452 | 513 | 4.8 |
| salt+min16 decode 1 int | 5 846 | 765 | 7.6 | 5 078 | 719 | 7.1 |
| salt+min16 encode 3 ints | 4 965 | 982 | 5.1 | 4 171 | 855 | 4.9 |
| salt+min16 decode 3 ints | 9 238 | 1 428 | 6.5 | 7 786 | 1 357 | 5.7 |
| salt+min16 encode large int | 10 414 | 632 | 16.5 | 9 398 | 524 | 17.9 |
| salt+min16 decode large int | 16 796 | 878 | 19.1 | 15 046 | 839 | 17.9 |
| salt+min16 encode past PHP_INT_MAX | 10 471 | 843 | 12.4 | 9 448 | 669 | 14.1 |
| salt+min16 decode past PHP_INT_MAX | 16 857 | 1 179 | 14.3 | 15 147 | 1 116 | 13.6 |
| salt+min16 encodeHex 24 hex | 14 192 | 558 | 25.4 | 12 764 | 539 | 23.7 |
| salt+min16 decodeHex 24 hex | 23 198 | 1 147 | 20.2 | 20 498 | 1 138 | 18.0 |
| salt+min16 new Hashids() | 22 230 | 1 983 | 11.2 | 19 361 | 1 942 | 10.0 |
| salt+min16 new + encode 1 int | 41 204 | 2 758 | 14.9 | 34 230 | 2 677 | 12.8 |

Spreads (fastest to slowest batch) within 2 % of the median for most rows; the widest was 17 %
(the original's "encode large int" under the JIT). **The drop-in is slower nowhere.** The smallest
gain is encode of one small int with a salt (4.6 times). Against day one's partial core, encode of
one int is a little slower (465 against 405 ns): the full class checks each value's type in PHP,
and its core works on code points instead of bytes. The constructor crosses the boundary once
(salt and alphabet in, a handle out); most of its 1.6 µs is PHP's `mb_detect_encoding` /
`mb_convert_encoding` and two small objects, not Rust. The original's "new + encode" costs more
than "new" plus "encode" because a fresh object starts with an empty shuffle memo table: per
request the original pays about 10 µs more than its repeated-call rows suggest.

## Part 5: under a web server (`php -S`)

Works, with this configuration (`web/serve.sh`):

    php -d opcache.enable=1 -d opcache.preload=/trial/hashids/web/preload.php \
        -d opcache.preload_user=www-data -d ffi.preload=/trial/hashids/hashids.h \
        -S 127.0.0.1:8081 -t /trial/hashids/web

- `ffi.preload` loads `hashids.h` at start-up; its `#define FFI_SCOPE "HASHIDS"` and `FFI_LIB`
  name the scope and the library. A request opens it with `FFI::scope('HASHIDS')` (the drop-in
  tries that first when `opcache.preload` is set, and `FFI::cdef` otherwise).
- `preload.php` preloads the drop-in class and `HashidsInterface`. Needed because with
  `ffi.enable=preload` (the default) FFI's static helpers such as `FFI::string` are refused unless
  the code calling them was itself preloaded.
- The container runs as root, so preloading needs `opcache.preload_user`; with that set, calling
  `FFI::load()` in the preload script is refused: `FFI::load() doesn't work in conjunction with
  "opcache.preload_user". Use "ffi.preload" instead.` Hence `ffi.preload`.

`curl http://127.0.0.1:8081/index.php`, twice, printed `SAPI cli-server, ffi.enable=preload`,
`encode(1, 22, 333) = b59LGlaH9C6v06Dm`, `decode = [1,22,333]`, `encodeHex(…) =
x56QL5Dr4Efom6oN6vWO`, `calls 4, handed to PHP 0`: the same ids the original gives on the command
line. Without preloading, the request fails with `FFI\Exception: FFI API is restricted by
"ffi.enable" configuration directive` (from `FFI::cdef`). Not tried: php-fpm or Apache (not
installed, as asked), and a request's speed.

## Part 6: what a "RuHarness for PHP" would need

- **A piece is a class** (with the private helpers only it calls). PHP code depends on a class by
  its name and interface: callers type-hint it, check `instanceof`, subclass it. What decides the
  cut is the public surface (methods, constants, parameter names, since named arguments use them,
  what reflection shows) and what crosses it. A single method is a bad piece: methods share the
  object's state (hashids' memo table). A file is PHP's loading unit, so the swap itself is "this
  file instead of that one", done by the autoloader.
- **What had to be written, and could be generated mechanically:**
  - the PHP stub: namespace, class, interface, constants, signatures copied exactly from the
    original (reflection gives all of it); the FFI loading, with the preload path; the handle's
    lifetime (an owner object frees it, so the stub adds no `__destruct`/`__clone` that
    reflection would show);
  - the C header and the Rust `extern "C"` side: one function per method, results into a buffer
    PHP owns, a longer result fetched by a second call;
  - the marshalling per kind of value: ints through an `int64_t` array (the fast path); numeric
    strings of any length as text; the keys of an array that is not a list, separately; results
    that may be int or string per element as tagged text; exceptions as negative return codes the
    stub turns into the same class and message; notices as a list of values the stub replays
    through the same PHP operator. Each kind is mechanical once known; knowing which kinds a
    method takes is not: PHP signatures say little (hashids' `encode(...$numbers)` takes ints,
    strings, floats, booleans, null, arrays and objects, each with its own outcome).
  - the list of what stays in PHP: calls into PHP's own library (encoding conversion, type
    checks, `dechex`) whose exact warnings and exceptions are cheapest kept by calling them.
- **The test program's printing rules for PHP values:** the type always (`int(1)` is not
  `string(1) "1"`, and decode returns both); strings by bytes, with an escape rule; arrays with
  their keys, in order; floats in a round-trip form; objects by class; exceptions as class and
  message (a message can contain the caller's file and line: keep the caller fixed); **warnings,
  notices and deprecations as part of the output**, captured by an error handler, because a
  handler can turn them into exceptions; nothing that varies (object ids, times, temporary paths).
- **Planted-bug kinds that were useful:** comparison and literal changes found the real holes
  (boundaries: exactly three letters, an overshoot of one). Removing statements was the largest
  group (88 of 220) and was caught well, but in PHP many removals only add an "Undefined variable"
  warning and compute the same, so the test program must print warnings or they look harmless.
  Changing string literals showed that the library's tests never check an exception's message.
  Removing casts, and `>` to `>=` on tests that a later test guards, made most of the equivalent
  survivors: a product needs a way to mark a survivor equivalent (a person's sign-off).
- **Where PHP's dynamic behaviour made "the same" hard to define:** notices (decided: part of the
  behaviour); array keys against positions; numeric strings against ints, in and out; the `%`
  operator's saturation; mbstring's handling of broken UTF-8 (measured, then reproduced or handed
  back); a split helper that is not quite "split into characters"; a memo table invisible except
  through how many warnings repeat; the math extension that depends on the machine (gmp or
  bcmath); `serialize`/`var_dump` of the object (different here, not compared); subclasses (the
  original's `decode` calls `$this->encode`, so a subclass overriding `encode` changes `decode`;
  the drop-in's does not, and its protected `shuffle`, `hash`, `unhash` do not exist).
- **What a person would have to be asked:** which classes are the pieces and whether subclassing
  them must keep working (then protected methods must call back into PHP); whether notices count
  as behaviour; which inputs may be handed back to PHP (a newline in an alphabet); whether
  `serialize`/`var_dump` must match; how the code is deployed (command line, or a server with
  preloading: part 5's configuration is theirs to accept); whether their machines have gmp.
- **The three things most likely to go wrong on Parsedown** (about 2 000 lines, about thirty
  regular expressions, callers that subclass it):
  1. **Subclassing.** Parsedown is extended by overriding its protected `block…`/`inline…` methods
     and editing its `$BlockTypes`/`$InlineTypes` tables. A Rust core doing the whole parse would
     ignore those overrides. The piece must call back into PHP for each overridable step (many
     crossings, each about 40 ns plus marshalling) or hand any subclass to the PHP class, and then
     the fallback rate could be most of real use.
  2. **Regular expressions.** PCRE's behaviour (Unicode classes, `/u` on broken input, lookaround
     and backreferences, backtracking limits that make `preg_match` quietly return false) must be
     matched by Rust code with no crate allowed so far: hand-written matchers, or calling PHP's
     `preg_*` back from Rust.
  3. **The test program's inputs.** Markdown's input space is huge and the library's tests are
     fixture pairs (Markdown in, HTML out). The test program needs those fixtures plus edge cases
     and HTML-safety cases; the planted-bug score will tell whether that is enough, and regex text
     will produce many equivalent survivors that someone has to sign off.

## What day two did not do

- Reproduce the original for a newline in the salt or alphabet, string array keys, objects among
  the values, or long broken-UTF-8 ids: handed back to the PHP class, counted above.
- Make the object serialize, `var_dump` or `print_r` like the original (its properties differ), or
  offer the original's protected methods to subclasses.
- Run with gmp (not in the image): the original would then use gmp; not compared.
- Measure memory, the one-off cost of loading the library, or a web request's speed.
- Run anything outside the Linux container. Nothing was downloaded.
