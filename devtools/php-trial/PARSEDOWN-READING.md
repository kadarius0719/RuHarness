# Reading Parsedown before moving it (PHP trial, day three, 2026-12-02)

This is an analysis only: nothing was changed or downloaded, and the scratch scripts are in the downloads folder under `work/day3/` (`~/code/ruharness-test-downloads/php-trial/work/day3/`).

Every observation came from the existing `ruharness-php-trial` image (PHP 8.3.37; PCRE2 10.42 with Unicode 14.0.0; PCRE JIT on; `pcre.backtrack_limit` 1,000,000; `pcre.recursion_limit` 100,000).

The scratch scripts:
- `fixtures.php` and `nomarkup.php`: the library's own tests, re-run.
- `probe*.php`, `limits.php`, `threshold*.php`: edge cases.
- `inputs.php`, `bench.php`, `stages.php`, `leaf.php`, `count.php`, `profile.php`: speed and call counts.
- `methods.php`: the method map.

The library is at `~/code/ruharness-test-downloads/php-trial/libs/parsedown/Parsedown.php` (erusev/parsedown 4e433a8, version 1.8.0, 1,995 lines).

**The short answer.** Parsedown cannot usefully move piece by piece. The only piece that can be faster on its own is the whole parse (or, with edits to the PHP that stays, inline-text-to-HTML). Matching it byte for byte also means copying the PCRE engine's resource limits, its Unicode tables and its handling of broken UTF-8. Each of those changes the HTML on inputs we can name. Subclasses are cheap to handle: the original PHP runs for them. It will not be finished to day two's standard in three days.

---

## 1. Structure, as pieces

### The contract

**Public** (methods declared with no visibility keyword are public):
- `text($text)` (lines 24–35)
- `line($text, $nonNestables = [])` (1130–1133): inline Markdown only
- `parse($text)` (1855–1860): deprecated, calls `text()`
- Five setters, each returning `$this`: `setBreaksEnabled`, `setMarkupEscaped`, `setUrlsLinked`, `setSafeMode`, `setStrictMode` (59–100)
- `static instance($name = 'default')` (1939–1951)
- The constant `version = '1.8.0'` (20)

**Protected properties:**
- Settings: `breaksEnabled`, `markupEscaped`, `urlsLinked` (defaults to `true`), `safeMode`, `strictMode`
- Dispatch tables: `$BlockTypes` (126–150), `$unmarkedBlockTypes` (154–156), `$InlineTypes` (1109–1120), `$inlineMarkerList` (1124)
- Regex tables: `$StrongRegex`, `$EmRegex` (1968–1976), `$regexHtmlAttribute` (1978)
- Lists: `$specialCharacters` (1964), `$safeLinksWhitelist` (104–120), `$textLevelElements` (1984), `$voidElements` (1980, never used)
- State: `$DefinitionData` (1959)
- Private: `static $instances` (1953)

**Protected methods**, with line spans and counts from reflection:

| stage | methods (lines) |
|---|---|
| entry | `textElements` 37–53 (17) |
| block pass | `linesElements` 167–317 (151), `extractElement` 319 (16), `isBlockContinuable` / `isBlockCompletable` 336–344 (4 each), `lines` 162 (4, unused inside) |
| block types | Code (has no marker): `blockCode` 24, `blockCodeContinue` 20, `blockCodeComplete` 4<br>Comment: 24 + 16<br>FencedCode: 53 + 28 + 4<br>Header: 31<br>List: 68 + 85 + 15, plus `li` 13<br>Quote: 18 + 21<br>Rule: 15<br>SetextHeader: 14<br>Markup: 27 + 11<br>Reference: 21<br>Table: 122 + 53<br>Paragraph, used when nothing else matches: `paragraph` 14 + `paragraphContinue` 11 |
| inline pass | `lineElements` 1135–1233 (99), `inlineText` 18, `pregReplaceElements` (static) 24, `unmarkedText` 5 (unused) |
| inline types | Code 18, EmailTag 29, Emphasis 34, EscapeSequence 10, Image 34 (calls Link), Link 74, Markup 31, SpecialCharacter 11, Strikethrough 22, Url 27, UrlTag 18 |
| render | `elements` 1771 (27), `element` 1687 (83), `handle` 1589 (35), `sanitiseElement` 38, `filterUnsafeUrlInAttribute` 14, static `escape` 4, static `striAtStart` 13 |
| tree walkers | `handleElementRecursive`, `handleElementsRecursive`, `elementApplyRecursive`, `elementsApplyRecursive`, `elementApplyRecursiveDepthFirst`, `elementsApplyRecursiveDepthFirst` (4 to 15 lines each); unused by Parsedown itself |

One walker has a bug: `elementApplyRecursiveDepthFirst` at line 1659 passes a single element to the function meant for a list of elements. ParsedownExtra uses this walker.

### How a document flows

1. `text()` calls `textElements`, which:
   - empties `DefinitionData` (line 40)
   - turns CRLF and CR into LF (43)
   - trims surrounding newlines (46)
   - splits into lines with `explode` (49).
2. `linesElements` (the block pass) handles each line in turn:
   - A line that is blank after `chop` raises the current block's "interrupted" count (174–184).
   - Tabs become spaces up to the next multiple of 4, counting characters with `mb_strlen` (186–194).
   - The indent is measured, and a `Line` array (`body`, `indent`, `text`) is built.
   - If the current block can continue, `'block'.$type.'Continue'` is called (208), and `...Complete` when it ends (221, 303). Whether those exist is checked with `method_exists` (338, 343).
   - The first character of the text picks the candidate types: `$unmarkedBlockTypes` (Code), then `$BlockTypes[$marker]`. Each is called as `$this->{"block$blockType"}` (248).
   - If nothing matches, the line starts or continues a Paragraph (277–296).
   - Each finished block is turned into an element by `extractElement`.
3. The block pass returns a tree of nested PHP arrays. Elements hold `name`, `attributes`, `text`, `rawHtml`, `element` / `elements`, `autobreak`, `nonNestables`, and a **lazy `handler`**: a method name from the tree's own data (`'lineElements'`, `'linesElements'` or `'li'`), its argument, and where the result goes.
4. `elements()` and `element()` render the tree. Each `element()` call:
   - sanitises in safe mode
   - calls `handle()`, which **runs the lazy handler at that moment** (1612, method name taken from data)
   - escapes attributes and text with `htmlspecialchars`.
5. The inline pass (`lineElements`) runs from those handlers:
   - `strpbrk($text, $inlineMarkerList)` finds the next marker (1149).
   - `$InlineTypes[$marker]` gives the candidates, called as `$this->{"inline$inlineType"}` (1166), each with an "Excerpt" (`text` from the marker on, and `context`, the whole span).
   - `nonNestables` are inherited, and an inline that starts later than this marker is refused (1175).
   - Plain runs go through `inlineText`, which looks for line breaks with `pregReplaceElements`.

**The stages are interleaved.** Only the top-level block pass runs before rendering. List items (`li` → `linesElements`), block quotes and every inline span are parsed while rendering, in document order.

I observed the consequence. A reference defined inside a list item applies only to links rendered after that list: `"[x]\n\n- [x]: http://a\n\n[x]"` gives `<p>[x]</p> … <p><a href="http://a">x</a></p>`.

### State

**Kept on the object between calls:**
- The five settings. `setUrlsLinked` stores its value as given, and line 1532 tests `!== true`, so `setUrlsLinked(1)` turns linking off. `setSafeMode` and `setStrictMode` convert to bool. The other two are used as plain true or false.
- `DefinitionData`, the reference table. `text()` empties it, but `line()` does not: `line("[x]")` after `text("[x]: http://prev")` returns a link (observed).

**Kept during one call:** `DefinitionData` gains entries as references are found, including references found while rendering.

**The static registry:** `instance()` keeps one object per name in a private static array and makes it with `new static()`. The registry is shared by all subclasses: `TestParsedown::instance()` returns the `Parsedown` made first, which the library's own `testLateStaticBinding` checks.

**One trap for subclasses:** `escape` and `pregReplaceElements` are called as `self::`, so a subclass that overrides them changes nothing (observed).

### Calls per document (`count.php`)

For the 100 KB input:

| what is called | count |
|---|---|
| render one element | 14,444 |
| render a list of elements | 8,687 |
| `handle` with a handler to run | 3,473 |
| `inlineText` | 4,551 |
| `lineElements` (inline pass) | 2,888 |
| `linesElements` (block pass) | 586 |
| block-type methods | about 9,000 calls, about 2,700 of which match |
| inline-type methods | about 1,700 calls |

### Time per stage (`stages.php`, no instrumentation)

The stages, timed separately on the 100 KB input with PHP's defaults:

| stage | time |
|---|---|
| top-level block pass | 2.6 ms |
| running every handler (all inline parsing plus the nested block passes) | 5.9 ms |
| rendering the finished tree | 3.1 ms |
| `text()` as one call | 9.8 ms |

The finished tree has 14,532 elements and is 13 levels deep. It is 882 KB as PHP `serialize` output and 552 KB as JSON. A `serialize` plus `unserialize` round trip costs 2.2 ms.

Single operations (`leaf.php`):

| operation | time |
|---|---|
| `inlineEmphasis` | 248 ns, of which the regex is 74 ns |
| `blockList` | 470 ns |
| `inlineText` on a plain span | 187 ns |
| `line()` on a short span with a link, code and two emphases | 8.4 µs |

### Proposed pieces, with what crosses the boundary

The crossing costs come from days one and two: 43 ns per call, about 100 ns for a string in and out, 25 to 30 ns per list element, and nested arrays have to be serialised.

| piece | what crosses | crossings per 100 KB doc | can it be faster alone? |
|---|---|---|---|
| line splitter (`textElements`) | string in, list of 5,394 lines out | 1, but about 5,400 elements at 25–30 ns ≈ 150 µs | **No.** PHP does it with three C functions in tens of µs. |
| one block type (e.g. List, Table) | `Line` (3 fields) and `CurrentBlock` (a nested array holding the element tree, so it must be serialised) in; a nested `Block` out | thousands (List alone: 667 + 635 calls) | **No.** Each PHP call is 0.2–0.5 µs; the crossing plus serialising costs more. |
| one inline type | the Excerpt (the text and the **whole span** as context) in; a small nested array out | about 1,700 | **No.** `inlineEmphasis` costs 248 ns in PHP, of which 74 ns is already PCRE's C. |
| rendering alone | the fully resolved tree, serialised | 1 per document, but the tree is 882 KB | **No.** Serialise plus unserialise costs 2.2 ms against 3.1 ms of rendering. Rendering also runs the lazy handlers, so PHP must resolve the whole tree first. Best case about 1.2 times faster overall; realistically nothing. |
| inline span to HTML (what `line()` does: inline pass plus its rendering, escaping and safe-mode filtering) | span string in, HTML string out, plus the settings and the reference table (updates must be sent, because references appear during rendering) | about 2,000–3,500 × 150–250 ns ≈ 0.3–0.8 ms | **Possibly about 2 times overall** (inline parsing plus rendering is most of the 9.8 ms). The catch: the PHP that stays must change its handlers to put raw HTML in place, allowed through in safe mode. That changes the tree that protected methods and subclasses see, so it breaks ParsedownExtra's `inlineText`. |
| whole parse (`text()`) | Markdown in (no copy), HTML out (about 144 KB, one copy), the five settings | 1 | **Yes.** The crossing disappears. |

**Plainly: for speed, the honest answer is the whole parse as one piece.** The inline-span piece is the only step in between that could pay, and only by editing the PHP that stays.

---

## 2. The regular expressions

### Engine settings that apply to every pattern

PHP's settings, from `ext/pcre/php_pcre.c` on the PHP-8.3 branch (https://raw.githubusercontent.com/php/php-src/PHP-8.3/ext/pcre/php_pcre.c):
- The `/u` flag turns on both PCRE2_UTF and **PCRE2_UCP**, so `\w`, `\s` and `\b` follow Unicode rules.
- The JIT stack is 32 KB minimum and 192 KB maximum.
- The match limit is `pcre.backtrack_limit` (1,000,000) and the depth limit is `pcre.recursion_limit` (100,000).
- Locale-specific character tables are built when `setlocale(LC_CTYPE)` has been set to something other than C, so `\w`, `\s` and `/i` in patterns without `/u` depend on the locale.

How the Rust options compare:
- **`regex` crate:** no possessive quantifiers, no lookaround, no backreferences, no recursion. `$` means end of text only (PCRE's also matches before a final newline). `\s`, `\w` and `\b` are Unicode by default, so the patterns without `/u` need `regex::bytes` with `(?-u)`. It does keep backtracking engines' "first alternative wins" rule for captures.

### Every call

28 pattern families, built from 25 `preg_*` call sites plus `preg_quote`.

**Columns in the table below:**
- Features: A = anchors; L = lazy quantifier; P = possessive or atomic; LA = lookahead; LB = lookbehind; BR = backreference; R = recursion; U = `/u`; I = `/i`; S = `/s`; OC = `PREG_OFFSET_CAPTURE`; V = built from variables at run time; Lim = PCRE limits change the result (observed).
- Engine verdicts: (a) hand-written Rust, rated T (trivial), M (moderate) or R (risky); (b) `regex`; (c) `fancy-regex`; (d) `pcre2`. Y means exact; "~" means exact on ordinary inputs, with the caveat noted.

| # | line | function | pattern, exactly as PCRE sees it | flags / features | (a) | (b) | (c) | (d) |
|---|---|---|---|---|---|---|---|---|
| 1 | 578 | preg_match | `^([*+-]([ ]++\|$))(.*+)` or `^([0-9]{1,9}+[.\)]([ ]++\|$))(.*+)` | A P V (2 variants) | T | Y (possessive can be dropped) | Y | Y |
| 2 | 608 | preg_quote | builds `\*` `\+` `\-` `\.` `\)` for #3 and #4 | (not a match) | – | – | – | – |
| 3 | 656 | preg_match | `^[0-9]++\.(?:[ ]++(.*)\|$)` (or `\)`) | A P V | T | Y | Y | Y |
| 4 | 659 | preg_match | `^\*(?:[ ]++(.*)\|$)` (or `\+`, `\-`) | A P V | T | Y | Y | Y |
| 5 | 721 | preg_replace → '' | `^[ ]{0,N}+` (N = indent + marker length) | A P V | T | ~ | ~ | Y |
| 6 | 750, 774 | preg_match | `^>[ ]?+(.*+)` | A P | T | Y | Y | Y |
| 7 | 836 | preg_match | `^<[\/]?+(\w*)(?:[ ]*+ATTR)*+[ ]*+(\/)?>` | A P V; `\w` and `\s` ASCII or locale | M | ~ (needs a proof that the possessives change nothing) | Y | Y |
| 8 | 875 | preg_match | `^\[(.+?)\]:[ ]*+<?(\S+?)>?(?:[ ]+["'(](.+)["')])?[ ]*+$` | A L P | R (captures follow backtracking order) | Y (bytes, `(?-u)`) | Y | Y |
| 9 | 1036 | preg_match_all | ``(?:(\\[\|])\|[^\|`]\|`[^`]++`\|`)++`` | P | M | Y | Y | Y |
| 10 | 1262 | preg_match | ``^([`]++)[ ]*+(.+?)[ ]*+(?<![`])\1(?!`)`` | S L P LA LB BR V (the marker is interpolated) | R | **N** | Y | Y |
| 11 | 1265 | preg_replace → ' ' | `[ ]*+\n` | P | T | Y | Y | Y |
| 12 | 1285 | preg_match | `^<((mailto:)?LOCAL++@LABEL(?:\.LABEL)*)>` | I A P V | M | Y (`(?i-u)`) | Y | Y |
| 13 | 1316 | preg_match | `^[*]{2}((?:\\\*\|[^*]\|[*][^*]*+[*])+?)[*]{2}(?![*])` | S A L P LA **Lim** | R | **N** | ~ (no PCRE limits) | ~ (set the JIT stack) |
| 14 | 1320 | preg_match | `^[*]((?:\\\*\|[^*]\|[*][*][^*]+?[*][*])+?)[*](?![*])` | S A L P LA **Lim** | R | **N** | ~ | ~ |
| 15 | 1316 | preg_match | `^__((?:\\_\|[^_]\|_[^_]*+_)+?)__(?!_)` | **U** S A L P LA **Lim** | R | **N** | ~ | ~ (broken UTF-8 differs) |
| 16 | 1320 | preg_match | `^_((?:\\_\|[^_]\|__[^_]*__)+?)_(?!_)\b` | **U (Unicode `\b`)** S A L P LA **Lim** | R | **N** | N (Unicode tables differ) | ~ |
| 17 | 1408 | preg_match | `\[((?:[^][]++\|(?R))*+)\]`, **not anchored** | **R** P **Lim** | M (bracket counter, but the limit must be copied) | **N** | **N** | ~ (set the JIT stack) |
| 18 | 1421 | preg_match | `^[(]\s*+((?:[^ ()]++\|[(][^ )]+[)])++)(?:[ ]+("[^"]*+"\|'[^']*+'))?\s*+[)]` | A P | M | ~ (needs a proof) | Y | Y |
| 19 | 1434 | preg_match | `^\s*\[(.*?)\]` | A L | T | Y | Y | Y |
| 20 | 1470 | preg_match | `^<\/\w[\w-]*+[ ]*+>` | S A P | T | Y | Y | Y |
| 21 | 1478 | preg_match | `^<!---?[^>-](?:-?+[^-])*-->` | S A P | M | Y (`-?+` can be dropped) | Y | Y |
| 22 | 1486 | preg_match | `^<\w[\w-]*+(?:[ ]*+ATTR)*+[ ]*+\/?>` | S A P V | M | ~ (needs a proof) | Y | Y |
| 23 | 1498 | preg_match | `^&(#?+[0-9a-zA-Z]++);` | A P | T | Y | Y | Y |
| 24 | 1514 | preg_match | `^~~(?=\S)(.+?)(?<=\S)~~` | A L LA LB **Lim** | M | ~ (rewrite as `^~~(\S\|\S.*?\S)~~`; no limit) | ~ | ~ (match limit not settable) |
| 25 | 1538 | preg_match + OC | `\bhttps?+:[\/]{2}[^\s<]+\b\/*+`, unanchored, run over the whole span | **U I** P OC | R | **N** (Unicode tables) | **N** | ~ (broken UTF-8 differs) |
| 26 | 1560 | preg_match | `^<(\w++:\/{2}[^ >]++)>` | I A P | T | Y | Y | Y |
| 27 | 1247 → 1827 | preg_match + OC, in a loop | breaks on: `[ ]*+\n` | P OC | T | Y | Y | Y |
| 28 | 1247 → 1827 | preg_match + OC, in a loop | breaks off (default): `(?:[ ]*+\\\|[ ]{2,}+)\n` | P OC | T | Y | Y | Y |
| 29 | 1886 | preg_match | `^[a-zA-Z0-9][a-zA-Z0-9-_]*+$` (`$` also matches before a final newline) | A P | T | Y (with `\n?\z`) | Y | Y |

(Rows 3 to 29 are the 28 families; row 2 builds patterns and matches nothing.)

**The pieces used inside the patterns above:**
- ATTR = `[a-zA-Z_:][\w:.-]*+(?:\s*+=\s*+(?:[^"'=<>`\s]+|"[^"]*+"|'[^']*+'))?+`. It is the property `$regexHtmlAttribute`, which a subclass can change.
- LOCAL = ``[a-zA-Z0-9.!#$%&'*+\/=?^_`{|}~-]``.
- LABEL = `[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?`.
- Rows 13–16 are the four entries of `$StrongRegex` and `$EmRegex`, chosen by `$marker`.

### Counts

| engine | result |
|---|---|
| (a) hand-written | 13 trivial, 8 moderate, 7 risky |
| (b) `regex` | 16 exact; 3 probably exact once a proof shows the possessives can be dropped (7, 18, 22); 2 exact except at the edges (5: N above 65,535; 24: the 1,000,000 limit); **7 impossible** (10, 13–17, 25) |
| (c) `fancy-regex` | parses 27 of 28; it **cannot do #17**: PCRE's `(?R)` is not supported, and subroutines recurse at most 20 levels. Edges differ on 13–16 and 24 (no PCRE limits) and on 16 and 25 (Unicode tables). |
| (d) `pcre2` | parses all 28; it is the same engine, so ordinary inputs match. Edges still differ, see the next section. |

### Three behaviours a Rust version must copy whatever the engine (observed)

**1. PCRE's resource limits change the HTML.**

With the JIT on (PHP's default):

| input | still works up to | beyond that |
|---|---|---|
| `**`, `*`, `_` and `__` emphasis bodies | 8,190 characters | no bold or italic |
| nested link brackets | depth 3,072 | no link |
| `~~` strikethrough body | 1,000,000 bytes (the match limit) | not struck through |

With `pcre.jit=0`, the emphasis threshold becomes 99,995 (the depth limit).

So the output depends on three ini settings (`pcre.jit`, `pcre.backtrack_limit`, `pcre.recursion_limit`). A Rust version must either copy these thresholds or check those settings and hand the input back.

**2. Broken UTF-8.**
- The three `/u` patterns (15, 16, 25) return false: no emphasis and no autolinking.
- More seriously, `htmlspecialchars(…, 'UTF-8')` without `ENT_SUBSTITUTE` (line 1922) returns `''`, so **the whole text node disappears**. For example, `x \xc3\x28 y` gives `<p></p>`, and `a _b\xff c_ d` gives `<p>a _ d</p>`.

**3. The Unicode tables in the `/u` patterns.** PCRE2 10.42 with UCP treats `\w` as letters, numbers and underscore:
- `_a_é` gets no emphasis, while `_a_e` does not either and `_a_.` does.
- `http://ex.com/a²` keeps the `²` in the link.
- A combining accent ends the link.
- No-break space (U+00A0) and U+3000 end it as whitespace.
- `httpſ://` (long s) is linked, because of Unicode case-insensitivity.

The `regex` crate's Unicode `\w` counts combining marks as word characters and leaves out `²`, so it differs on these inputs.

**One more case (observed):** when N in pattern #5 goes above 65,535, PHP warns "Compilation failed: number too big in {} quantifier", then raises a deprecation for `chop(null)`, and the line's text disappears.

### Vetting the three crates

| | `regex` | `fancy-regex` | `pcre2` (with `pcre2-sys`) |
|---|---|---|---|
| latest version and date | 1.13.2, 2026-11-18 | 0.20.2, 2026-11-11 | 0.2.11, 2025-09-25; `pcre2-sys` 0.2.10, 2025-09-21 |
| licence | MIT OR Apache-2.0 | MIT | Unlicense OR MIT |
| downloads, all time / recent | 1.49 billion / 364 million | 338 million / 122 million | 6.0 million / 2.7 million |
| maintenance | rust-lang project | "community-maintained"; README says "Still in development"; 5 open issues, 6 pull requests; much change in 2026 (0.18 to 0.20.2, with fixes to lookbehind, atomic and possessive handling) | README: "my bandwidth for maintenance is limited"; 7 issues, 9 pull requests |
| advisories (rustsec.org) | RUSTSEC-2022-0013, fixed in 1.5.5 or later | none listed (the page is a 404) | none listed (404) |
| dependencies | `regex-automata`, `regex-syntax`; optional `aho-corasick`, `memchr` | `bit-set`, `regex-automata`, `regex-syntax` | `libc`, `log`, `pcre2-sys`; `pcre2-sys` needs `libc`, and `cc` and `pkg-config` to build |

**What `pcre2` would put inside the "moved to Rust" result:** C code. The build script uses the system `libpcre2-8` through pkg-config when it finds one; otherwise, or when `PCRE2_SYS_STATIC=1`, it compiles the bundled PCRE2 C source. The bundled build turns on the JIT except on some musl, Android and iOS targets.

**What `pcre2` still does not copy:**
- It always sets PCRE2's invalid-UTF option, so broken input behaves differently from PHP's error.
- The builder offers no match limit or depth limit.
- The JIT stack defaults to 32 KB; it can be raised to PHP's 192 KB with `max_jit_stack_size`.
- The bundled PCRE2 version is not named anywhere I could read (the bindings were generated for 10.42), so its Unicode tables may differ from PHP's.

Sources: crates.io API pages for each crate; https://docs.rs/fancy-regex/latest/fancy_regex/; the fancy-regex CHANGELOG; https://github.com/BurntSushi/rust-pcre2, its `pcre2-sys/README.md` and `build.rs`; https://docs.rs/pcre2/latest/pcre2/bytes/struct.RegexBuilder.html; https://rustsec.org/packages/regex.html.

### Other string functions whose exact behaviour matters

- **`trim` and `chop` with their default character list** (space, tab, `\n`, `\r`, NUL, `\x0B`), at lines 174, 922, 929, 957, 969, 1033 and 1042. A line holding only NUL or `\x0B` counts as blank (observed).
  - Other character lists used: `"\n"`, `'#'`, `' '`, `"\t "`, `'|'`, `" $marker"`, `' -:|'`.
- **`mb_strlen($beforeTab, 'utf-8') % 4`** for tab stops (188): counted in characters, so `é\tx` gets 3 spaces.
- **`strspn`, `strcspn`** (with `" \t\n\f\r"`), `strstr`, `strpos`, `substr_count(… ) >= 3` (796), and `strpbrk($text, '!*_&[:<`~\\')` (1149).
- **`strtolower`** for reference ids and tag names: ASCII only since PHP 8.2 (`[ÄB]` does not find `[äb]`, observed). It followed the locale before 8.2, and Parsedown supports PHP 7.2 and up.
- **`htmlspecialchars($t, ENT_QUOTES or ENT_NOQUOTES, 'UTF-8')`**: no `ENT_SUBSTITUTE`; the HTML 4.01 default; `'` becomes `&#039;`; existing entities are escaped again.
- **`in_array` with loose comparison** (1344, 1805, 840), and `$Line['text'][0] <= '-'`, a byte comparison that picks between `ul` and `ol` (576).
- **`explode('|')`** for table headers, `array_combine` and `array_merge` for `nonNestables`, and `method_exists`.

**What depends on locale or settings:**
- The patterns without `/u`, if a program calls `setlocale(LC_CTYPE, <single-byte locale>)`.
- `strtolower` before PHP 8.2.
- The three pcre ini settings.

---

## 3. Subclassing and the rest of the contract

### ParsedownExtra, the canonical subclass

Read from https://raw.githubusercontent.com/erusev/parsedown-extra/master/ParsedownExtra.php (version 0.9.0; my reader gave approximate line counts, roughly 600 to 700 lines).

**Its constructor** checks that `parent::version` is at least 1.8.0. It then edits the tables:
- adds `DefinitionList` to `':'`
- adds `Abbreviation` to `'*'`
- puts `Footnote` first on `'['` in `$BlockTypes`
- puts `FootnoteMarker` first on `'['` in `$InlineTypes`.

**New methods:**
- Blocks: `blockAbbreviation`, `blockFootnote` (with Continue and Complete), `blockDefinitionList` (with Continue)
- Inline: `inlineFootnoteMarker`
- Helpers: `insertAbreviation`, `addDdElement` (keeps a reference into the parent `dl`), `buildFootnoteElement` (calls `parent::textElements`), `parseAttributeData`, `processTag`, `sortFootnotes`.

**Overrides:**
- `text()`: renders, merges `</dl><dl>` with a regex, and appends the footnotes.
- `blockHeader`, `blockSetextHeader`, `inlineLink`: call the parent, then edit the result's attributes.
- `blockMarkup`, `blockMarkupContinue`, `blockMarkupComplete`: rewritten.
- `inlineText`: calls the parent, then walks the element tree with `elementApplyRecursiveDepthFirst` and `pregReplaceElements` to insert abbreviations.

**Other dependencies:**
- It reads and writes `DefinitionData['Footnote']` and `['Abbreviation']`.
- `processTag` uses PHP's `DOMDocument` (libxml), `mb_encode_numericentity`, and calls `text()` again for `markdown="1"`.
- It has 14 more patterns of its own, several built at run time from a tag name.

**What a Rust-backed parent would need for this:**
- dispatch through the edited tables at run time
- a call back into PHP for every new or overridden method, carrying `Line` and `Block` arrays (nested, holding the element tree) both ways
- `parent::` calls from that PHP back into Rust (re-entry)
- the element tree handed to PHP between stages (for `inlineText` and `text()`)
- shared `DefinitionData`
- `DOMDocument`, which is C that stays in PHP.

Realistically none of this works unless the tree lives in PHP.

**The README** (local `readme.md`; https://github.com/erusev/parsedown) has no section on writing extensions. It lists "Extensible" among the features, links to Markdown Extra, and warns: "Safe mode does not necessarily yield safe results when using extensions to Parsedown."

### Option (i): the Rust version serves plain `Parsedown`; any subclass runs the PHP

This is cheap and exact if the drop-in **is the original file**, with a short fast path at the top of `text()` (and `line()`):
- take it only if `static::class === self::class`
- and the pcre ini settings have their defaults
- and the input is valid UTF-8
- otherwise run the original body.

Subclasses then inherit the untouched original methods. The stub stays short (unlike day two's 316 lines), and reflection shows the same class. The five settings cross with PHP's own meaning (`urlsLinked === true`). `line()` would have to carry `DefinitionData` between calls.

**What share of real use subclasses** (Packagist stats pages):

| package | all-time installs | last 30 days |
|---|---|---|
| parsedown | 166.9 million | 2.38 million |
| parsedown-extra | 16.5 million | 333,000 |

So at least about 14% of monthly installs bring ParsedownExtra. The CMSs the README lists probably subclass as well; I did not verify that. Laravel's mail Markdown began on Parsedown plus Extra (a 2016 Laravel News article) and later moved to league/commonmark. Parsedown has 835 dependents on Packagist, and that count includes development-only dependencies. I could not determine an exact share.

### Option (ii): keep PHP's dispatch and move only leaf stages

Part 1 rules this out for speed. The leaves are already PCRE's C (74 ns of `inlineEmphasis`'s 248 ns), and a leaf's inputs and outputs are nested arrays. Each move adds 150 ns or more and saves less.

### Option (iii): Rust calls back into PHP through FFI

PHP's manual (https://www.php.net/manual/en/ffi.examples-callback.php) says that passing PHP callbacks to C "is not supported on all libffi platforms, is not efficient and leaks resources by the end of request", and recommends using callbacks as little as possible. Each overridable step would become a leaking, slow call carrying nested arrays. This is not viable.

---

## 4. The tests as a judge

**What the library ships:** 64 fixture pairs in `test/data` (`.md` in, `.html` out; 14,470 bytes of Markdown in all). By theme:

| theme | fixtures |
|---|---|
| headings (4) | `atx_heading`, `setext_header`, `setext_header_spaces`, `strict_atx_heading` |
| text (5) | `whitespace`, `line_break`, `special_characters`, `escaping`, `html_entity` |
| emphasis (5) | `emphasis`, `em_strong`, `strong_em`, `compound_emphasis`, `strikethrough` |
| code (4) | `code_block`, `tab-indented_code_block`, `fenced_code_block`, `code_span` |
| lists (11) | `unordered_list`, `ordered_list`, `compound_list`, `deeply_nested_list`, `lazy_list`, `multiline_lists`, `multiline_list_paragraph`, `paragraph_list`, `separated_nested_list`, `sparse_dense_list`, `sparse_list` |
| quotes (3) | `simple_blockquote`, `compound_blockquote`, `lazy_blockquote` |
| rule (1) | `horizontal_rule` |
| links and images (11) | `inline_link`, `inline_link_title`, `inline_title`, `image_reference`, `image_title`, `implicit_reference`, `reference_title`, `text_reference`, `automatic_link`, `url_autolinking`, `email` |
| HTML (12) | `block-level_html`, `nested_block-level_html`, `self-closing_html`, `span-level_html`, `sparse_html`, `html_comment`, and the six `markup_consecutive_*` |
| tables (5) | `simple_table`, `aligned_table`, `aesthetic_table`, `untidy_table`, `table_inline_markdown` |
| safe mode (3) | `xss_attribute_encoding`, `xss_bad_url`, `xss_text_encoding` |

**How they run:** `test/ParsedownTest.php` runs each pair through `TestParsedown`. Safe mode is on for names starting `xss`, strict mode for names starting `strict`, and the comparison uses `assertEquals`. There are also four other tests:
- `testRawHtml` and `testTrustDelegatedRawHtml`: subclasses that override `blockFencedCodeComplete`
- `test_no_markup`: `setMarkupEscaped`
- `testLateStaticBinding`: `instance()`.

**Options exercised:**
- `setSafeMode` and `setStrictMode`: yes (strict mode in one fixture only)
- `setMarkupEscaped`: once
- `setUrlsLinked(false)`: only in the CommonMark tests
- `setBreaksEnabled`, `line()`, `parse()`: never.

**Running them:** the suite needs PHPUnit `^8.5.52|^9.6.33` (`composer.json`). With the PHPUnit 12 phar we have, it stops at once: "Cannot override final method PHPUnit\Framework\TestCase::__construct()" (observed). A PHPUnit 9.6 phar would be a download, so ask first.

My copy of the same logic (`fixtures.php`, `nomarkup.php`) passes everything on PHP 8.3.37: 64 of 64 fixtures and all four other tests.

**CommonMark tests:** `CommonMarkTestStrict.php` and `CommonMarkTestWeak.php` exist, but they download `spec.txt` from the CommonMark master branch at run time. They are not in `phpunit.xml.dist`'s suite, and their results depend on the day's spec. The README says only that Parsedown "passes most of the CommonMark tests". I found no published pass count, so I could not determine it; running them is a download.

**What the fixtures do not cover**, and a test program should add (all observed in the probe scripts):
- **Broken UTF-8:** whole text nodes vanish; no emphasis or URLs.
- **Long runs past the PCRE limits:** the 8,190, 3,072 and 1,000,000 thresholds, and each limit under `pcre.jit=0`.
- **Unicode next to `_` emphasis and URLs:** `é`, `²`, combining accents, no-break space, `ſ`.
- **Line endings and control characters:** CR-only and CRLF (both normalised); tabs after multibyte or broken characters; NUL and `\x0B`.
- **Deep nesting:** 500 nested list levels take 151 ms, which is quadratic; 200 nested quotes.
- **Unclosed HTML:** a block runs on to the next blank line.
- **Entity edge cases:** `&nosemi`, `&;`, `&#xZZ;` (the last passes through as written).
- **Ordered lists:** a 10-digit number makes a paragraph; `0009.` gives `start="9"`.
- **Reference order and case:** references defined inside lists apply only to later links; non-ASCII reference ids are case-sensitive.
- **Every setter, with values that are not booleans** (`setUrlsLinked(1)`).
- **`line()`**, including its leftover references from the previous `text()`.
- **Warnings and deprecations** (the >65,535-space indent).
- **Safe-mode cases beyond the three xss fixtures.**

**How a planted-bug run would go:**
- **Changes in PHP code** (indent 4 to 5, `$level > 6`, `$contentIndent >= 5`, `count(...) >= 3`, statements removed): the fixtures will catch the gross ones. The boundary ones need targeted cases, like day two's.
- **Regex text** is most of the logic and needs a new kind of plant: change a character class, a quantifier's bound (`{1,9}`, `{0,61}`, `{2,}`), lazy to greedy, or drop a lookaround. Many will survive as **equivalent**: dropping a possessive mark is usually harmless, `\s*+` against `\s*` usually is too, and so are the character-list order inside `chop` and `isset` checks on keys that are always set.
- **Code nothing reaches:** plants in the unused helpers (`elementApplyRecursiveDepthFirst`, `unmarkedText`, `lines`, `$voidElements`) are unreachable.
- **Many survivors expected** in the breaks-on regex, `urlsLinked`, strict mode, `line()`, the safe-mode branches and table alignment, until the test program covers them.

Expect day two's "a person signs off the equivalent ones", at a larger scale.

---

## 5. Speed of the PHP alone

**Inputs** (`inputs.php`): the fixtures sorted by name, leaving out `xss_*` and `strict_*` (the tests run those with other options). Whole fixtures are joined by blank lines and cycled, each added only while the total stays at or under the target.

| input | size | lines |
|---|---|---|
| 1 KB | 1,017 B | 98 |
| 10 KB | 10,236 B | 400 |
| 100 KB | 102,394 B | 5,394 |
| `readme.md` (extra, prose-heavy) | 4,627 B | 99 |

**Method:** day one's (double the batch until one takes 200 ms or more, then the median of 7 batches). One object is reused. Output is the same with and without the JIT (same md5).

| input | default µs/call | default MB/s | JIT µs/call | JIT MB/s |
|---|---:|---:|---:|---:|
| 1 KB | 109.4 | 9.3 | 82.0 | 12.4 |
| 10 KB | 699.7 | 14.6 | 506.5 | 20.2 |
| 100 KB | 9,261.5 | 11.1 | 6,528.3 | 15.7 |
| readme | 218.5 | 21.2 | 162.0 | 28.6 |

The spread between fastest and slowest batch was within 6%. A second run (in `stages.php`) gave the 100 KB input 9.8 ms, so expect about 5% noise.

**So the bar is about 10 to 20 MB/s with PHP's defaults, and 12 to 29 MB/s with the JIT.**

**For scale (a different machine and different documents, so only indicative):** ferromark's README, written by a competing parser's author and so biased, reports on Apple Silicon in July 2026 (https://docs.rs/crate/ferromark/0.1.4/source/README.md):

| parser | 5 KB | 50 KB |
|---|---:|---:|
| pulldown-cmark 0.13.4 | 254.5 MiB/s | 275.2 MiB/s |
| comrak 0.53 | 67.9 MiB/s | 71.8 MiB/s |
| md4c (C) | 243.1 MiB/s | 253.3 MiB/s |

pulldown-cmark's and comrak's own READMEs publish no figures.

A faithful port of Parsedown's line-based, copy-heavy method should land well below pulldown-cmark. If it reached 50 to 150 MB/s, the whole parse would be about 5 to 10 times faster; that range is my guess, not a measurement.

---

## 6. Recommendation

**Parsedown is not a three-day library.** In order of weight:

1. **It cannot move piece by piece.** The block pass, the inline pass and rendering are interleaved through lazy handlers, and they pass nested arrays between them. Only the whole parse pays for its crossing. That leaves the trial's "piece by piece" question answered "no" for this shape of library.
2. **"The same output" reaches into PCRE's internals.** The JIT stack, the match and depth limits, PHP's ini settings, Unicode 14 tables for three patterns, and `htmlspecialchars` dropping text on broken UTF-8 all change the HTML on inputs we can name. No crate copies all of that:
   - `regex` cannot express 7 of the 28 patterns.
   - `fancy-regex` cannot express one, differs at the edges, and is still changing.
   - `pcre2` is C, forces a different broken-UTF-8 mode and cannot set PHP's limits.
3. **The work:** about 1,300 lines of logic and 28 patterns, 7 of them risky by hand. A port that matches the 64 fixtures plus a differential random corpus is honestly 2 to 3 days. The test program, the regex-plant operator and closing the survivors is 1 to 2 more. That makes **4 to 6 days**, with 3 left.

**If the person still wants Parsedown** (it teaches the product the most), the scope that could work:
- **One piece, the whole parse**, behind the original file with the guarded fast path. Subclasses, broken UTF-8, non-default pcre settings and runs past the observed limits are handed to the PHP and counted, as on day two.
- **Hand-written matchers, no crate.** Take the `\w` and `\s` tables for the three `/u` patterns from PHP's own PCRE inside the container, by testing every code point: no download needed.
- **Downloads to ask for:** a PHPUnit 9.6 phar to run the library's own suite unchanged; optionally the CommonMark spec.
- **What counts as success:**
  - all 64 fixtures and the four other tests pass on the drop-in
  - a test program of the edge cases above matches byte for byte, warnings included
  - a random corpus (mutated fixtures) matches, with the hand-back rate reported
  - 5 times faster or better at 10 KB, with and without the JIT
  - a planted-bug score with every survivor explained.
- **Checkpoint:** if the 64 fixtures do not all match by the end of day four, stop and write up.

**My recommendation is to stop and write up rather than start Parsedown.** Hashids already answered the trial's question for a small library: it is faster, it matches, it is judged our way. This reading answers the harder product questions without building anything:
- For a real library, a piece is the whole entry point.
- Subclasses are handled by a guarded fast path inside the original file.
- Regex fidelity means engine fidelity, limits included, so it must be a decision for the person.
- Equivalent survivors from regex text will need a sign-off.

**voku/portable-ascii, as the replacement** (read from https://github.com/voku/portable-ascii and its `src/voku/helper/ASCII.php`):
- **What avoids Parsedown's problems:**
  - It is a `final class` of 15 public static string-to-string functions, so there is no subclassing.
  - It is what Laravel's `Str::ascii` and `Str::transliterate` call (Laravel 12.x `Str.php`).
  - Its patterns are mostly byte ranges with no lookaround or recursion. The exceptions: one named backreference (`(?<first>[a-z]+)_\g{first}`, applied to language codes) and a few `/u` patterns, such as `[^\P{C}\s]` and `\s+`.
  - It has no `mb_*`, and intl only with `strict: true`.
  - It is ideal for byte-for-byte and random checks.
- **Its own problem is speed, not fidelity:**
  - The work is already done in C by `strtr` and `str_replace` over large data tables loaded lazily from `data/*.php`.
  - It keeps static caches, some without a limit.
  - Its most common input (plain ASCII) returns early after a single `preg_match` costing roughly 100 ns, which is less than an FFI crossing. So the drop-in would have to keep that check in PHP, and the gain on non-ASCII text is unknown until measured.
- **Worth it only with a half-day gate first:** measure `to_ascii` and `to_slugify` on non-ASCII strings, and continue only if the Rust is at least 3 times faster with the ASCII check kept in PHP. Otherwise write up.

## What I could not determine

- Parsedown's CommonMark pass count.
- The exact share of real use that subclasses.
- ParsedownExtra's exact line count.
- Which PCRE2 version the `pcre2-sys` crate bundles.
- `fancy-regex`'s default backtrack limit.
- Whether `mb_strlen` with broken bytes changes tab expansion visibly, because `htmlspecialchars` hides that text anyway.
- Any Rust parser figures measured on this machine.

## Sources

[ParsedownExtra.php](https://raw.githubusercontent.com/erusev/parsedown-extra/master/ParsedownExtra.php), [Parsedown on GitHub](https://github.com/erusev/parsedown), [PHP FFI callbacks](https://www.php.net/manual/en/ffi.examples-callback.php), [php_pcre.c (PHP-8.3)](https://raw.githubusercontent.com/php/php-src/PHP-8.3/ext/pcre/php_pcre.c), [fancy-regex docs](https://docs.rs/fancy-regex/latest/fancy_regex/), [fancy-regex CHANGELOG](https://raw.githubusercontent.com/fancy-regex/fancy-regex/main/CHANGELOG.md), [rust-pcre2](https://github.com/BurntSushi/rust-pcre2), [pcre2-sys README](https://raw.githubusercontent.com/BurntSushi/rust-pcre2/master/pcre2-sys/README.md), [pcre2-sys build.rs](https://raw.githubusercontent.com/BurntSushi/rust-pcre2/master/pcre2-sys/build.rs), [pcre2 RegexBuilder](https://docs.rs/pcre2/latest/pcre2/bytes/struct.RegexBuilder.html), [rustsec: regex](https://rustsec.org/packages/regex.html), [RUSTSEC-2022-0013](https://rustsec.org/advisories/RUSTSEC-2022-0013.html), [Packagist parsedown stats](https://packagist.org/packages/erusev/parsedown/stats), [parsedown-extra stats](https://packagist.org/packages/erusev/parsedown-extra/stats), [Packagist parsedown dependents](https://packagist.org/packages/erusev/parsedown/dependents?order_by=downloads), [ferromark README](https://docs.rs/crate/ferromark/0.1.4/source/README.md), [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark), [comrak](https://github.com/kivikakk/comrak), [portable-ascii](https://github.com/voku/portable-ascii), [portable-ascii ASCII.php](https://raw.githubusercontent.com/voku/portable-ascii/master/src/voku/helper/ASCII.php), [Laravel 12.x Str.php](https://raw.githubusercontent.com/laravel/framework/12.x/src/Illuminate/Support/Str.php), [Laravel News on Markdown mail](https://laravel-news.com/laravel-markdown-emails), and the crates.io API pages for [regex](https://crates.io/api/v1/crates/regex), [fancy-regex](https://crates.io/api/v1/crates/fancy-regex), [pcre2](https://crates.io/api/v1/crates/pcre2) and [pcre2-sys](https://crates.io/api/v1/crates/pcre2-sys).
