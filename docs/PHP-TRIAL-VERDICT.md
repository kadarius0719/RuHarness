# The PHP trial: the verdict (2026-12-03)

Three steps of a planned week were done on 2026-12-02; the person stopped the trial on
2026-12-03 and asked for this page. Nothing of it is built into the harness. The numbers
and how each was measured are in
[devtools/php-trial/RESULTS.md](../devtools/php-trial/RESULTS.md) (hashids) and
[devtools/php-trial/PARSEDOWN-READING.md](../devtools/php-trial/PARSEDOWN-READING.md)
(Parsedown).

**The question.** Can a small PHP library that only computes be moved to Rust piece by
piece behind the same PHP names, judged our way, and come out faster?

**The answer.**

- **For a small library: yes, all of it.** hashids (short reversible ids, one class of 308
  lines) runs in Rust behind the same class name. Every check we have agrees with the
  original, and it is 4.6 to 26 times faster, slower nowhere.
- **For a larger, real library: not piece by piece.** Parsedown (Markdown to HTML, 1,995
  lines) was read and measured, not moved. Only the whole conversion can move, as one
  piece, and "the same output" depends on the insides of PHP's pattern-matching engine.
- **So:** PHP to Rust works for a narrow kind of code, and our judge is the part worth
  having. It would be a second product, not an add-on to the C one. **Recommendation: do
  not build it now.**

## What was proven on hashids

| check | result |
|---|---|
| the library's own tests, unchanged, on the Rust-backed class | 89 of 89 pass |
| our test program: every result with its type, every error, every warning | 2,078 calls, identical output on both sides, run twice |
| random calls, original against Rust | 329,278, all identical |
| bugs planted in the PHP, to test the tests | 220 planted: our test program caught 210, the library's own tests 192 |
| speed | 4.6 to 26 times faster (one id: 465 ns against 2,327 ns; a ns is a billionth of a second) |
| under PHP's built-in web server | works, with settings given at start-up (RESULTS, part 5) |

The ten planted bugs nobody caught are all explained: nine change nothing in the result,
one sits on a line this setup cannot reach.

PHP's built-in way of calling outside code costs about 43 ns per call, and 100 to 200 ns
with a string or a list going across (measured). hashids takes 2,000 to 23,000 ns per call
in PHP, so the crossing is small beside the work, and no extra Rust library was needed to
connect the two.

One command re-runs every check: `devtools/php-trial/run.sh sh hashids/checks.sh`

## What it cost

- **Two of the three steps for 308 lines of PHP**, by hand with agents.
- **The PHP that stays is as long as the PHP it replaced** (316 lines against 308). PHP's
  odd behaviours have to be kept somewhere, and that is where they live: warnings a caller
  may turn into errors, an array's keys used where its positions were meant, numbers too
  large for an integer.
- **Some inputs go back to the original PHP on purpose, and are counted:** none in the
  library's own tests, 8 of 329,289 random calls, 80 of 2,206 in our test program (inputs
  put there to reach those paths, where the original itself misbehaves).
- **Not matched:** printing or saving the object, and classes that extend it.

## What reading Parsedown showed

- **It cannot move in pieces.** Its three stages run interleaved and pass nested data to
  each other. Every piece smaller than the whole conversion costs more to cross than it
  saves (measured stage by stage).
- **"The same output" reaches into the engine.** Emphasis longer than 8,190 characters
  stops being emphasis. Brackets nested deeper than 3,072 stop being a link. One malformed
  character makes a whole run of text vanish. A Rust version must copy each of these or
  send those inputs back to the PHP.
- **No Rust pattern library reproduces it.** Of its 28 patterns, the standard one
  (`regex`) cannot express 7, the nearest alternative (`fancy-regex`) cannot express 1
  and differs at the edges, and the third (`pcre2`) is the C engine itself. None was
  downloaded.
- **Classes that extend it would run the original PHP.** That is cheap to arrange, but at
  least about 14 % of installs bring the best-known extension, and those gain nothing.
- **Size:** four to six days, for a gain guessed at 5 to 10 times and not measured.

## Where PHP to Rust pays, and where it does not

**It pays** where the work is done in PHP code itself: arithmetic on strings of digits
(most of hashids' time), encoders, id generators, hand-written loops over characters. And
where the class stands alone: strings and numbers in and out, nothing extending it.

**It does not pay:**

- **Where PHP's speed is already C underneath:** pattern matching, bulk string
  replacement, splitting. One Parsedown step takes 248 ns, of which 74 are already C.
- **For memory safety.** PHP code is memory-safe already, so moving it gains none. The
  connection even adds a small file (235 lines for hashids) holding the only places where
  Rust's safety checks are switched off. PHP's memory-safety bugs live in the C that PHP
  itself is written in, and moving C is what the harness already does.
- **For libraries built to be extended** by other classes.
- **Where the site's owner cannot change PHP's start-up settings.** The official PHP image
  ships without the calling mechanism (the trial added it), and under a web server the
  Rust has to be loaded at start-up.
- **Probably for web applications whose time goes to waiting on a database.** Reasoned,
  not measured.

Of the nine libraries read as candidates for this trial, hashids was the only clean fit.
Of the other eight, four do their work in C already or have no work worth saving, two
were too large for a trial, and two are on this page (Parsedown, and the library held in
reserve for it). They were picked for a small trial, so that is not a survey of PHP.

## What a PHP product would be

1. **The piece is a class** the person names; for a real library, its whole entry point.
   Never a single function.
2. **The original file stays.** A short check at its top sends ordinary calls to the Rust
   and anything unusual to the original PHP. Every call sent back is counted and shown.
3. **The harness writes the mechanical parts:** the PHP class with the same names, the
   connecting file, the conversion of each kind of value.
4. **The judge carries over almost as it is:** a test program run on both sides, planted
   bugs to test it, random calls, the library's own tests unchanged.
5. **The person is asked, per piece:** whether warnings count as behaviour, whether
   classes extending it must keep working, which inputs may go back to the PHP, and how
   the code is deployed. They also sign off each planted bug that changes nothing.

**What it would take.** New: reading PHP code, the generator in step 3, the test
program's rules for PHP values, planted bugs for PHP, Speed for PHP, running PHP in a
container on Linux (the harness has never been built on Linux), the cockpit's words.
Reused: the judge's method, the records, the cockpit, the chat. My guess is four to six
weeks of sessions before it does for a hashids-sized class what the harness does for a C
piece today. That is a guess, not a measurement.

## Recommendation

**Do not build a PHP product now.** Three reasons:

1. **The reach looks narrow.** On what was read, one library of nine fitted cleanly; the
   others were C underneath already, built to be extended, or too large to say.
2. **The C product is not finished.** One larger program has gone through (lz4), the speed
   work has open steps, and the harness has never been built on Linux.
3. **The memory-safety gain the idea started from is in the C under PHP,** not in PHP
   code.

**What would change this:**

- A person or a team with a PHP code base whose slow part is computation written in PHP.
- A real PHP extension written in Rust in place of the built-in calling mechanism. It
  would remove the start-up settings. It needs a Rust library that has not been vetted or
  approved, and it was not measured.
- A half-day check on one more library (voku/portable-ascii): continue only if the Rust is
  at least three times faster.

## What was not measured

Memory use. A whole web request. The servers real sites run (only PHP's built-in one).
Anything outside a Linux container on this Mac. PHP versions other than 8.3. A second
library moved.

## What is left on the machine

The trial's Docker image (`ruharness-php-trial`, 1.53 GB) and its downloads
(`~/code/ruharness-test-downloads/php-trial/`, 9 MB). The checks need both. Nothing was
installed on the Mac.
