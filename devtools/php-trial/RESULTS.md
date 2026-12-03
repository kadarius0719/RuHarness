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
