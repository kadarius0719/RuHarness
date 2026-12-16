# Where RuHarness stands (review of 2026-12-16)

A review of the whole project at commit `4f38f445`, asked for by the owner. Nothing was built,
run or changed: this is reading, counting and measuring only. Seven readers each took one area
and reported back; before a finding went in here, the file it names was opened and checked,
and what could not be checked a second time is marked as such.

How sure each finding is, in the words used below:

- **checked**: the file was opened for this review and says what is written here.
- **measured**: a number taken from the repository or from the scratch copy of the cmark project
  (`cmark-speed/migration/`, 19 pieces) or of cJSON (`cjson-mem2/migration/`).
- **a reader's count**: one of the seven readers counted it; it was not counted a second time.
- **needs a run**: a reading of the code that only a real run can confirm.

Words: a *piece* is one part of the C program that moves to Rust at a time (the code calls it a
unit). The *test program* is the small C program that calls a piece with many inputs (the code
calls it a driver). The *judge* is the part that compares the C and the Rust (the code calls it
the oracle). A *hand-off* is the tool writing its question for the model into a file and waiting
for the answer in another file.

---

## The eight things that matter most

Most valuable first. These are the answer to "where can we improve".

**1. A stranger without Claude Code cannot move a single piece in the cockpit, and
`harness doctor` tells them their computer is ready.** The cockpit's "Make the test program" and
"Migrate" do nothing unless its chat is connected, and the chat is the `claude` program under a
Claude subscription. The way to use an API key or a local model exists on the command line but no
page for users explains it. Fix: one page section, one honest line in `doctor`, and the right
command on the cockpit's information card. About a day.

**2. With an API key, the larger pieces are cut off at the reply limit, every time, and the
message names no way out.** The built-in limit is 8,192 tokens and the cmark project sets 16,384;
the real Rust for cmark's four largest pieces is 69,000 to 78,000 characters, which is over
20,000 tokens. The project's own work never sees this, because the hand-off has no such limit.
Fix: check the size before sending, and name the setting to raise in the message. Half a day.

**3. The project's own memory is failing.** The kickoff file is 2,600 lines, of which about 200
are live; the current "next" is at line 2186; three different "next, in order" passages stand in
it. A session spends about 82,000 tokens (two fifths of its working memory) reading before it
works. The script that runs the tests before a push is not in the repository at all. Fix: one
day of tidying and a hard limit of 150 lines.

**4. The disk fills and nothing ever empties it.** Each piece costs about 45 MB; nothing deletes
a build folder until the very end of a migration. That is 9 GB at 200 pieces. Each piece's
library is also stored twice. Fix: delete a finished try's build folder when the piece is
accepted (the code that does exactly this already exists). An hour, and the disk here is 98 %
full today.

**5. The cost of checking one piece grows with the size of the whole program.** Every check
compiles every C file of the program twice, one file after another, and throws the result away;
it also starts the Rust build tool once for every piece already accepted. On cmark that is 5
seconds. On a program of 2,000 files it would be many minutes per check, for every piece. This
needs one run on a larger program to size, and then a day or two to keep the all-C program
between checks.

**6. People wait for things done twice.** Every test program is checked, then checked again in
full: 26 seconds, then 28 more, for one piece of cmark. Its 24 trial changes are run one at a
time though they do not depend on each other. And the project's own tests take 30 to 60 minutes
because 63 separate test programs each start cold. Fixes: a few hours each.

**7. The cockpit reads the command line's sentences back, and the same rule is written in two or
three places.** Seven printed lines are matched by their wording; change a word in one crate and
the cockpit silently stops understanding. One rule ("has the C changed since the scan") is
already written twice and the two copies disagree. Fix: shared constants (an hour), then typed
messages for the three lines that matter (a day).

**8. It is a Mac tool today, without a licence file.** The protection around model-written code
is the Mac's own sandbox; on Linux the tool refuses to run unless told to run unprotected. The
Linux test job has been red since September. The workspace says "MIT OR Apache-2.0" but no
licence text is in the repository, so nobody else may legally use it. The licence is ten
minutes; Linux is a decision.

One more, smaller, but worth knowing: the cockpit's "Find risky patterns" writes a file that
nothing later reads (see "Dead code").

---

## 1. The user's workflow

**In good shape.** From a fresh project to a plan is 6 key presses and 3 waits in the best case,
as the documents say (a reader's count). "Run the plan" then takes every piece through its test
program, its Rust and its acceptance in 2 presses and one long wait, goes on past a piece that
fails, pauses at a usage limit, and ends with the Rust program written out. Re-checking every
piece is one action. Every screen has a "Next" line. This is a strong journey; the findings
below are its edges.

**Without the chat, the cockpit cannot move a piece.**
`crates/harness-tui/src/app.rs:5297-5308`: "Migrate" and "Make the test program" do nothing
unless the chat is connected. The cockpit's own `--provider` option says of itself that it
reaches only "Modify" and "Retry" (`crates/harness-tui/src/main.rs:66-69`). With the chat off,
the way out offered is a `harness migrate` command on the hand-off
(`crates/harness-tui/src/app/connect.rs:219-229`), which leaves the person writing the answer
file by hand. Why it matters: anyone without a Claude subscription stops at the first piece.
What could be done: a "Without Claude Code" section in `docs/topics/models.md` (where the
providers file goes, then `--provider` and `--model`), and the information card's command
carrying the cockpit's own provider when one is set. Size: hours. Whether the cockpit's own
"Migrate" should call a provider directly is the owner's decision, not a tidy-up.
Sure: checked.

**`harness doctor` says "ready" when nothing can answer.**
`crates/harness-cli/src/doctor.rs:71` prints "this computer is ready to migrate a C program"
when no tool is missing; when `claude` is missing it says "everything else works" (line 228).
It never looks for a providers file, an API key or a signed-in `claude`. What could be done: one
line, "who will write the Rust: …", and a last line that says so when the answer is nobody.
Size: an hour. Sure: checked.

**The build question is always asked.**
`crates/harness-tui/src/app/project_view.rs:953`: a program can be accepted only once the build
settings have been stated, so the dialog comes even when the first map already built the
program, and the project is mapped a second time. A newcomer cannot answer "-DNAME or -Iinclude".
What could be done: when the first map links, record "nothing to add" and offer Accept at once.
Size: hours. Sure: checked for the rule; that it costs a second full map is a reader's count.

**Four "Next" lines offer nothing to press.**
`crates/harness-tui/src/next.rs:737-742` ("waiting for your answer: … write the reply there,
then run the same command again"), line 746 ("a try has not finished — it may still be running
elsewhere"), and lines 627-630 ("behaves differently on a workload — change its Rust as said
below") each end in `None`: Space does nothing. The person's own rule is that a refusal offers
the way out. What could be done: point Space at "Drop the waiting try", as a neighbouring line
already does. Size: hours. Sure: checked.

**When three pieces in a row fail, the advice is "something may be wrong with the setup".**
`crates/harness-tui/src/app/plan_run.rs:396-401`. The cockpit never mentions `harness doctor`
anywhere (searched: no hit in `crates/harness-tui/src`). What could be done: name it in that
line. Size: minutes. Sure: checked.

**The command line's next-step hint uses the old words and forgets `--model`.**
`crates/harness-cli/src/main.rs:1427-1430` prints "write the first unit's differential driver:
`harness gen-driver …`". The cockpit says "piece" and "test program". Without `--model`, an
answer written by a person or another model is recorded under the default name,
`claude-sonnet-5` (`crates/harness-core/src/config.rs:167-169`), so the record of who wrote the
Rust is false. Size: an hour. Sure: checked.

**By hand, one piece is about 14 presses and 5 waits** (a reader's count; the design document
says about six). This matters less now that "Run the plan" exists; it is the fallback path, and
it is the only path for pieces the run could not move.

**One thing, several names.** piece and unit; test program, driver and `gen-driver`; Accept and
`promote`; Re-check and `verify`; "Write the Rust program" and `export`. Internal names still
show on screen: tool ids such as `t-src-main`, try ids such as `a-1b2c`. What could be done: one
small table of these words in `docs/topics/cockpit.md`. Size: an hour. Sure: a reader's count.

The command line alone needs 6 steps to a plan and, on the hand-off, 4 commands and 2
hand-written files per piece; with a provider it is 2 commands per piece. There is no command
that moves many pieces in one go: that exists only in the cockpit.

---

## 2. Slow processes, and what could run in parallel or be kept

**What one check of one piece does** (`crates/harness-oracle/src/lib.rs`, `run_verify`, lines
926 to 1411): builds the piece's Rust; starts the Rust build tool once more for every piece it
calls and every other accepted piece; reads the list of names the library exports; compiles the
test program; builds and runs the C side and the Rust side; builds the whole program twice (all
C, then C with the Rust in place) and runs its samples; builds both again with the memory
checkers on; then the boundary check and the person's features. On cmark, measured from file
times, the whole of it is 5 to 6 seconds. No step's time is recorded anywhere.

**In good shape.** A piece's verdict goes out of date only when its own source, Rust, test
program or the pieces it calls change, never because some other piece changed. An unchanged
Rust crate is not rebuilt. There are no fixed waits in the product. The speed measurement's many
repeated runs are the price of numbers that can be trusted: leave them.

**Every test program is checked twice.**
`crates/harness-cli/src/gen_driver.rs:254-259` checks the model's test program. Then
`promote_driver` (lines 458-481) writes the same bytes to their final place and runs the whole
check again: "checking it once more where it now lives". Measured on cmark's largest piece: 26
seconds, then 28 seconds. On three other pieces: 14+13, 13+13, 16+14 (a reader's count). What
could be done: on the second pass keep the build and the shape checks, and reuse the result of
the slow part when the bytes are the same. Size: a few hours. What could go wrong: a test
program that behaves differently in its final folder; the second build still catches that.
Sure: checked and measured.

**The 24 trial changes are run one at a time.**
To prove a test program can tell right from wrong, the judge makes small wrong changes to the C
(the code calls them mutants) and expects the test program to notice. Each is compiled, linked
and run in a plain loop (`crates/harness-oracle/src/validate.rs:869-881`). They do not depend on
each other. What could be done: run them on several cores. Size: half a day. What could go
wrong: under load one may run out of time and be counted as noticed, which would flatter the
score; that has to be looked at first. Sure: checked; their share of the 26 seconds is not
measured.

**The all-C program is rebuilt for every check of every piece, and its parts thrown away.**
`crates/harness-oracle/src/perf/build.rs:346` compiles each C file in a plain loop, and lines
277-281 delete the compiled parts after the link. The all-C program is the same until the C
changes. On cmark this is about 2 of the 5 seconds (measured from file times). What could be
done: keep it in the build folder, named by the fingerprint of the C, the settings and the
compiler that the judge already takes; compile on a few cores, as the real-inputs check already
does with 4 (`crates/harness-oracle/src/inputs_check.rs:733`). Size: a day or two. This is the
same finding as the first one under "Scaling": small today, a wall later. Sure: checked.

**Pieces are checked strictly one after another, and that is fine.**
The check holds the project's one writer lock for its whole run
(`crates/harness-cli/src/main.rs:1772`), and a second writer is refused, not queued
(`crates/harness-core/src/ledger.rs:297-306`). But the judge takes seconds and the model takes
minutes per piece, so checking pieces side by side would save little and would disturb the speed
measurement, which depends on a quiet machine. Leave it. The real time is in the model: test
programs depend only on the C, so in principle they could all be asked for at once. That is a
redesign of a week or more and it would hit usage limits sooner. An opinion, not a finding.

**Nobody can see where the time goes.** There is no timing in any verdict or try. What could be
done: print the seconds beside each `verify:` line. Size: an hour. Do this before any of the
speed work above, so the next decisions are measured.

**The project's own tests: why 30 to 60 minutes.** Not measured (no tests were run); this is a
reading.

- There are 2,716 tests (measured) in 63 separate test programs under `crates/*/tests/`
  (measured: 29 for the command line, 22 for the judge, 6 for the cockpit). The test runner
  links each one separately and runs them one after another.
- Every judge test copies its small C project into a fresh folder without its build folders
  (`crates/harness-oracle/tests/common/mod.rs`), so each check there builds the Rust and the
  shared baseline from nothing. About 97 such checks (a reader's count).
- Likely the heaviest: `crates/harness-cli/tests/perf.rs` (75 speed measurements on a fresh copy
  of zopfli), `crates/harness-oracle/tests/features.rs` (one test waits 20 seconds by
  construction), and the test-program checks at 24 trial changes each.

What could be done, smallest first: a fast set for each change (the tests inside the source
files) and the full set before a push, written down as two commands (an hour); share the
baseline between tests (an hour); merge each crate's test files into one program so they link
once and run side by side (a day).

**Tests that depend on the clock.** These pass on a quiet machine and fail on a busy one:
`crates/harness-oracle/src/perf/launcher.rs:2887` and `:2990` (under 250 ms),
`crates/harness-tui/src/load.rs:302` (under 100 ms) are checked. A reader found more: fixed
waits in `crates/harness-tui/src/chat/tests.rs:1391` and `crates/harness-tui/tests/chat_e2e.rs`
(lines 526, 565, 632, 664), and seven bounds of 3 to 20 seconds in
`crates/harness-oracle/src/exec.rs`. The kickoff lists some of these as known; the tight ones in
`launcher.rs` and `load.rs` are not on its list. What could be done: wait for the event, not for
a time; where a bound is the point of the test, make it ten times looser. Size: a day for all.

---

## 3. Context

### (a) What the tool gives a model

**In good shape.** The C source is fenced and labelled as untrusted data, each file wrapped so
that text inside it cannot pose as an instruction (`crates/harness-llm/src/trajectory.rs:2338-2344`).
The evidence given back after a failure is bounded. The cockpit's chat has no tools of its own,
every act it asks for needs the person's yes, and it starts fresh for each piece, so piece 1
does not ride along to piece 19. A request is the same bytes every time for the same inputs,
which is what makes replay possible.

**What a request holds.** A fixed part of about 6,000 characters (about 1,500 tokens; 16,000
characters when the memory rules are included; measured from `crates/harness-llm/tests/prompt-fixtures/`),
then the piece's C and every header it includes, whole. On cmark the C is 80 to 99 % of every
request (a reader's count). The 72 stored requests of the cmark project total 6.6 MB (measured).

**The reply limit against real pieces.**
The built-in limit on a reply is 8,192 tokens (`crates/harness-core/src/config.rs:170-172`); the
cmark project sets 16,384; the most a project may set is 65,536 (line 25). Measured Rust of the
accepted cmark pieces: 78,038 characters (2,719 lines), 72,096, 69,371, 43,807. At three to
four characters per token the first three are 20,000 to 26,000 tokens. A cut-off reply is
noticed (`crates/harness-llm/src/emission.rs:222-235`) and the try ends as "truncated"
(`crates/harness-llm/src/trajectory.rs:1654-1657`); a new try is cut off the same way. The
person reads "the model's answer was cut short" (`crates/harness-tui/src/app/plan_run.rs:323`)
and nothing about what to do. There is a check that a reply will fit, but only for the
"make it faster" tries (`answer_fits`, `crates/harness-cli/src/speed.rs:311`). There is no way
to split a piece or to continue a reply. Why it matters: this never shows in this project's own
work (the hand-off has no limit), so the first stranger with an API key meets it. What could be
done: use the existing fit check for first translations, estimating from the size of the C (the
Rust here ran 1.0 to 1.7 times the C); say in the message which setting to raise; raise the
default. Size: half a day. Sure: checked and measured; the characters-per-token figure needs a
run.

**Files that call each other in a ring become one piece, with no limit on its size.**
`crates/harness-core/src/planner.rs:103-105`. A large tangle gives one piece too big for any
reply. The only guard is a check that runs when the provider's settings declare how much the
model can read (`crates/harness-llm/src/migrate.rs:1022-1027`); the built-in profile declares
nothing. What could be done now: have the plan say so plainly ("this piece is N lines; it may be
too large for one answer"). Size: an hour. Splitting such a piece is a design, for when a real
program needs it. Sure: checked.

**Every repair turn sends everything again, and nothing marks it as already seen.**
A repair turn (the model asked again after a failure) sends the whole fixed text, the whole C
and the whole previous Rust. Measured on cmark's largest piece: 112,602 bytes for the first
request, 197,651 for the second. That is by design (each request stands alone). But the direct
connection sends one plain block (`crates/harness-llm/src/adapters.rs:346-351`) with no marker
that would let the provider bill the repeated part cheaply; providers offer this as a "prompt
cache". No `cache_control` appears anywhere in `crates/`. What could be done: send the fixed
part and the changing tail as two blocks, the first one marked. Size: a day. Sure: checked; the
saving needs a run.

**The chat reads the same request again inside one conversation.** A reader's finding, not
checked beyond the page size (`crates/harness-mcp/src/reads.rs:875`, 40 KiB pages): on a repair,
the chat is told to read every page of a request whose C source and previous Rust it already
holds. For cmark's largest piece that is about 110,000 tokens in one conversation. What could be
done: answer "the same as request X up to this point" for the repeated pages. Size: a day.
Needs a run.

**Every header is sent whole, with its comments.** `src/cmark.h` (716 lines) is named in 70 of
the 72 stored requests (measured) and is about a quarter of all the text sent for the whole
project (a reader's count). Without comments it is well under half the size. But comments
sometimes carry the rules of an interface. This is a trade-off for the owner, not a fix:
tokens against the chance of losing a rule.

**What a piece cost is never recorded.** `crates/harness-llm/src/trajectory.rs:1705` keeps token
counts only for a live provider. All 28 turns in the cmark copy record `input_tokens: null`
(measured). The budget and usage parts of the briefing are marked "not built", honestly. What
could be done: record the counts when the hand-off's answer carries them, and show a piece's
total on its card. Size: half a day. Sure: checked and measured.

**Three known gaps, confirmed.**

- A test program that runs out of time reports only how many bytes arrived and the last line
  (`crates/harness-oracle/src/exec.rs:390-416`). A C program writing to a pipe holds its output
  back in blocks of 4,096 bytes, so that last line is not where it stopped. The code says as
  much in its own words. What could be done: make the judge's runs print line by line. An hour
  or two; needs a run.
- The request says a panic is a failure (`crates/harness-llm/src/migrate.rs:515-522`) but never
  says how C's `abort()` should be written. In the cmark copy the model invented the same
  workaround twice (a reader's count). One sentence. An hour with the fixtures.
- The request says `src/ffi.rs` holds only the exported wrappers, so a C callback written
  `static` has no allowed home. One sentence.

**The test program's rules are sent twice in every request.** The text "DRIVER CONTRACT"
appears three times in `crates/harness-llm/tests/prompt-fixtures/driver-generate.txt`; about
3,100 characters are in both the system part and the user part (a reader's count). An hour.

### (b) What the project's own sessions depend on

**In good shape.** `CLAUDE.md` is the right size. `docs/README.md` is short and clear. The index
at the top of `DECISIONS.md` really works: 124 entries, 124 index lines (measured), and the
reason for an old decision is found in under a minute.

**The kickoff is a diary, and the next step is buried in it.**
`docs/NEXT-SESSION.md` is 2,600 lines and 214,533 characters (measured). Its title still says
2026-10-21. It was last cut that day, to 149 lines (measured, commit `2a030d7a`); 148 commits
have touched it since, and it has only grown. A reader mapped it: about 8 % is live state and
next work, about 77 % is finished work that is also in `DECISIONS.md`, 13 % is ideas. The
current "NEXT, IN ORDER" is at line 2186; an older one stands at line 1500 and another at 2459,
both stale. Line 13 says "1 820 tests"; there are 2,716. Why it matters: a session reads about
54,000 tokens to find about 115 live lines, and can act on a stale "next" first. Together with
the briefing, the index and the last entries, the reading before any work is about 82,000
tokens, two fifths of a 200,000-token working memory (a reader's count from measured sizes).
Sure: checked.

**Things a fresh session needs are not in the repository.** The kickoff tells a session to run
`$S/gates5.sh` before a push (lines 2111, 2279, 2370). `$S` is a session's temporary folder.
The script is not in the repository (searched), and line 2370 itself records that the folder was
cleared once already. What could be done: commit the script under `devtools/`. Size: an hour.
Sure: checked.

**The rule learned the hard way is not where a helper will see it.** "Never run a debugger" is
in the briefing (line 95). It is not in `CLAUDE.md` (searched), which is the one file every
handed-off helper is given. The incident of 2026-12-15 came from a handed-off experiment. What
could be done: one line in `CLAUDE.md`. Five minutes. Sure: checked.

**Two rules disagree.** `CLAUDE.md` says every handed-off call runs on Opus. The briefing's
principle 9, its section 16 and its closing line say "route every call to the cheapest capable
tier". A session that takes the briefing at its word breaks the owner's rule. What could be
done: make the briefing point at `CLAUDE.md`. Half an hour. Sure: checked. One thing to look
at: in the cmark scratch copy, 18 of 23 tries record `claude-fable-5-2` as the model and 5
record `claude-opus-5-5` (measured). The files do not say whether those were the cockpit's chat
on its own model, which is allowed, or hand-offs answered against the rule.

**The briefing describes a plan from September more than the program of December.** About a
sixth of it describes things marked "not built" (a reader's count). It never mentions the
export, "Run the plan", or the stages of the journey a user walks today. Three claims in its
section 13 describe things that do not exist and are not marked (a registry of extensions,
settings for detectors and sandbox in `harness.toml`). What could be done: a page of about 60
lines, "what the program is today", and the never-built parts moved to a history file. Two
hours.

**Recent decision entries have become diaries too.** Entries averaged about 47 lines in
September and 103 in December; the three largest, 13 to 17 KB each, are all from the last week
(a reader's count). The file's first line promises "decision, rationale, alternatives rejected,
revisit-when".

**A shorter, safer arrangement, with plain files only:**

- `CLAUDE.md`, about 45 lines: the reading order and every rule that binds any session or
  helper, the debugger rule and the test command among them.
- `docs/NEXT-SESSION.md`, at most 150 lines: where things stand (dated), next in order (at most
  8), waiting on the owner, open items (dated, at most 20). The rule: a session that adds lines
  cuts lines; finished work goes to `DECISIONS.md` in the same commit.
- Ideas go to their own file, not read at the start. Diaries of runs stay in git history.
- The briefing: standards and rules, plus the new "what the program is today" page.
- `DECISIONS.md`: keep the index; at the start read only its last 15 lines; one entry per
  decision.

The reading before work falls from about 82,000 tokens to about 25,000. The tidy-up is one day.
The risk is cutting an open item that lives only in the kickoff. A reader found three: the
4,096-byte blocks (line 2132), a possible fault in lz4's own C (line 2567), and wording to add
at the memory module's next change (lines 2153-2157). The guard: list every line marked open
before cutting, give each a place, and have the owner read the new page before it is committed.

---

## 4. Scaling to a large code base

Everything proven so far is small: 19 pieces, 33 files. The findings here are certain as code
and uncertain as cost. The owner's rule applies: prove before planning. One run on a program of
a few hundred files, with the seconds printed, would say which of these are real.

**Disk: what was measured.** The cmark copy's `migration/` folder is 727 MB today (the 1.4 GB
written down earlier was before its build folders were deleted once and rebuilt).

| What | Size | Count |
|---|---|---|
| Each accepted piece's own build folder (`target/`) | 586 MB | 18, at 32.5 MB each |
| Build folders of tries that were kept | 98 MB | 3 |
| The shared baseline, built once | 32 MB | 1 |
| The judge's build folders (`build/<piece>/`) | 12 MB | 2 so far, about 6 MB each |
| Everything else: requests, answers, sources, records | 12 MB | |

Why 32.5 MB: each piece is built as a library that carries its own copy of Rust's standard
library, 16.6 MB, and that file is there twice, in `release/` and in `release/deps/`, as two
separate files (measured). The build tool normally makes the second a link to the first. A
reader's guess is that the sandbox forbids making links; that needs a run.

At about 45 MB a piece: **200 pieces is about 9 GB; 2,000 is about 90 GB.**

**Nothing deletes any of it until the end.** The only deletion is at adoption, the very last
step (`crates/harness-core/src/adopt.rs:969-975`). The storage settings and `harness state gc`
in the briefing are marked "not built", and they are not. What could be done: when a piece is
accepted, delete the build folders inside its finished tries; the sources and records stay, and
a re-check rebuilds what it needs. The function that walks exactly these folders exists. Size:
an hour. Then find why the library is stored twice: that would halve what is left. Do not
delete an accepted piece's own build folder: every later check links it. One shared build
folder for all pieces would save almost nothing, because the pieces have no dependencies; the
weight is the library itself. Sure: checked and measured.

**Each check compiles the whole C program twice.** Described under "Slow processes". The cost of
one check grows with the number of C files, and the cost of the whole migration with pieces
times files. At 0.1 to 0.3 seconds a file, a 2,000-file program is 7 to 20 minutes of compiling
per check (an estimate; needs a run).

**Each check starts the Rust build tool once for every accepted piece.**
`crates/harness-oracle/src/lib.rs:1086-1090`: once for the pieces this one calls, then again for
every accepted piece, so the called ones twice. Nothing is recompiled, but each start is a
process under the sandbox. On cmark, 30 starts cost about a second (a reader's count). At 2,000
pieces the last checks would spend minutes on this alone. What could be done: skip the start
when the stored fingerprint matches and the library is unchanged. Size: a few hours. Needs a
run.

**Reading the state of the project repeats work for every piece.**
`crates/harness-core/src/status.rs:728` calls, once per piece, a function that reads and parses
`plan.toml` from disk again (`crates/harness-core/src/deps.rs:124-129` and `:232-240`), though
the caller already holds the plan. Finding a piece by its name walks the whole list
(`crates/harness-core/src/plan.rs:332-336`), and the ordering of pieces does that for every
piece (line 382). So one reading of the state costs pieces times pieces, and in one path pieces
cubed. The cockpit asks for such a reading every 2 seconds while a command runs
(`crates/harness-tui/src/app.rs:3062-3065`). At 19 pieces nobody notices. At 200 it would be
seconds; at 2,000, minutes, with the screen showing old state meanwhile (an estimate). What
could be done: pass the plan that is already loaded, and look pieces up by name in a table.
Size: a day. Sure: checked for the code; the times need a run.

**Hard limits that exist today.**

- The speed measurement refuses a plan of more than 999 pieces
  (`crates/harness-oracle/src/perf/build.rs:26-32`).
- The cockpit's file tree stops at 20,000 files (`crates/harness-tui/src/files.rs:22`).
- The map stops at 20,000 files and 30 minutes (`crates/harness-oracle/src/projectmap.rs:56`
  and `:78`), and compiles one file after another; a project of 5,000 files might not finish in
  time (needs a run).
- There is no search or filter in the list of pieces (a reader's search). At 19 rows it is not
  missed.

**In good shape.** The scan and the plan are one-off costs and fine at any size looked at. The
facts file would be about 23 MB for 5,000 files, read once per command in a straight line. What
the chat's tools return is cut into pages of 20 items. The cockpit draws only the rows on
screen.

---

## 5. Dead code and stale material

**The code is tidier than three months of changes would suggest.** A reader listed every public
function and type in all eight crates (about 3,600 names) and searched for callers. Almost
nothing is dead. There are no TODO or FIXME marks. Every dependency in every crate is used.
Every setting in `harness.toml` is read. Every test fixture is named by a test. Every one of the
8 skipped tests says why.

**Certainly dead: about 65 lines.** No caller anywhere (checked: one hit each, the definition):
`heldout_dir` (`crates/harness-core/src/bench.rs:124`), `listed_files`
(`crates/harness-core/src/sources.rs:280`), `Field::is_folder`
(`crates/harness-tui/src/app/rust_program_acts.rs:32`), `tool_label`
(`crates/harness-tui/src/project.rs:1049`). Five more are called only by tests (a reader's
count). Under an hour to remove.

**Alive, but feeding nothing: the "risky patterns" chain, about 5,200 lines.**
The cockpit's "Find risky patterns" runs `harness detect`. Its findings reach the model's
request only once they are confirmed (`crates/harness-cli/src/main.rs:2419`), and a finding is
confirmed only by `harness observe` or by hand
(`crates/harness-core/src/observer.rs:393-396`). The cockpit never runs `observe`, and neither
the cockpit nor the chat's tools ever read the findings (searched: no hit). So on the guided
path the action writes a file nothing reads, while the kickoff says of it "its confirmed
findings go into the prompt" (`docs/NEXT-SESSION.md:640`). The scores of risk feed only a
report and a generated block for other tools; the plan does not use them. Lines: detectors
1,395 plus tests, the observer 762, the model's triage 1,698, risk 164 (measured). What could be
done is a decision for the owner, not a clean-up: take the item off the cockpit's menu (an
hour), or show a piece's findings on its card (a day), or remove the chain. Sure: checked.

**Alive but idle: the TRACTOR benchmark, about 4,600 lines and 24 MB.** Last recorded in
September, last replayed in October, not run by the automatic checks. It cannot simply go: 42
tests use a few of its cases as fixtures (a reader's count). Leave it.

**Two of the four extension points have one user each.** The traits for "a language" and "a
detector" (`crates/harness-core/src/traits.rs`) each have one implementation, and the program
calls that one directly. They are kept for milestones not reached. Harmless; the comment at the
top of the file is out of date.

**Copies in the tests.** `fn copy_dir` is written 26 times (measured), mostly once per test file
in the command line's and the cockpit's tests, which have no shared helper file; the judge's
tests have one. About 450 lines. Two hours.

**Stale documents.**

- `docs/NEXT-SESSION.md`: see "Context".
- `README.md` says the Linux test job "has been red since 2026-09-17" (line 345). A job that
  has failed every push for three months teaches everyone to ignore red. Fix it or remove it.
- `docs/TESTING-GUIDE.md`, 7,882 lines, is kept true by hand: the script under `devtools/guide`
  checks its shape, never whether a step still works. A spot check found it correct today (a
  reader's count). It will drift.
- `deny.toml` still allows two licences no dependency carries (lines 12 and 17).
- The history documents cannot be retired: comments in the code cite them more than a hundred
  times. Leave them.

---

## 6. Structure

**The standards of the briefing are mostly held, and that is worth saying.** Every crate
forbids unsafe code (checked: no crate root lacks the line). The core crate starts no
processes. There is no `unwrap()` in the product's code and the few `expect`s state why they
cannot fire (a reader's count). The command-line error library stays in the command line. There
is no async runtime (checked in `Cargo.lock`). Two things the briefing names are absent:
property tests and snapshot tests through the named libraries; the project uses its own golden
files instead.

**The large files are less of a problem than their size says.**

| File | Lines | Of which tests | What is really long |
|---|---|---|---|
| `crates/harness-tui/src/view.rs` | 16,125 | 8,091 (from line 8035) | `draw_overlay`, 611 lines |
| `crates/harness-llm/src/migrate.rs` | 11,169 | 8,100 (from line 3070) | nothing over 200 lines |
| `crates/harness-tui/src/app.rs` | 11,157 | 2,561 (from line 8597) | one block of 6,650 lines; `on_key_inner`, 537 |
| `crates/harness-oracle/src/perf/measure.rs` | 5,060 | 2,561 | `perf_run`, 704 lines |
| `crates/harness-oracle/src/lib.rs` | 3,590 | 1,169 | `run_verify`, 485 lines |
| `crates/harness-cli/src/main.rs` | 3,358 | 197 | `cmd_migrate`, 471 lines |

(Test starts are checked; function lengths are a reader's count.) `migrate.rs` was named as a
worry. It is three quarters tests, its request text is already in named constants, and no
function in it is over 200 lines. Moving its tests and its text into files of their own is an
hour of moving and changes nothing. The two splits that pay: move the tests out of `view.rs`
into the `view/tests/` folder that already exists (halves the file; mechanical), and cut
`app.rs`'s one big block along the lines its 22 sibling files already follow (a day).

**The cockpit understands the command line by matching its sentences.**
The cockpit runs the `harness` program and reads what it prints. Much of that is structured,
which is good. But these are matched as words:

- `plan: …` lines, counted as changes unless they begin with one of three known phrases
  (`crates/harness-tui/src/app.rs:2367-2371`). A new summary line would be counted as a change.
- `verify: u-x (1 of 3)`, taken apart to know which piece a re-check stopped at
  (`crates/harness-tui/src/narrate.rs:156-158`).
- The exit number for "the judge said no" is a named constant in the command line
  (`crates/harness-cli/src/main.rs:39`) and a bare `10` in the cockpit
  (`crates/harness-tui/src/narrate.rs:606`); "locked" and "interrupted" are bare words there
  too.
- Four more of the same kind, for the speed bar, skipped checks, the export and the test
  program (a reader's count).

No test ties the two sides together; the cockpit's tests feed it made-up lines. Why it matters:
a wording fix in one crate breaks the other without any test failing. What could be done: the
exit numbers and the error kinds as shared constants in the core (an hour); then the three
lines that steer the cockpit sent as typed messages in the stream that already exists for that
(a day). Sure: checked.

**The cockpit picks its advice by searching an error's words.**
`crates/harness-tui/src/view.rs:3973-3979`: if the message contains "symlink", advise replacing
the symlink; if it contains "newer harness", advise updating. A features file in a folder
called `symlink-tests` with any other error gets the wrong advice. What could be done: carry
the kind of error beside its words. An hour. Sure: checked.

**The same rule in two or three places.**

- "Has the C changed since the scan": the command line treats a file that was unreadable at the
  scan, and still is, as unchanged (`crates/harness-cli/src/main.rs:1366-1373`); the cockpit's
  copy counts any file it cannot read as changed (`crates/harness-tui/src/model.rs:799-806`).
  With one unreadable file, the cockpit would say "scan again" for ever while the command line
  says all is current. One shared function. An hour. Sure: checked for the code; the effect
  needs a run.
- The largest answer accepted, 512 KiB, is defined four times (checked:
  `crates/harness-cli/src/main.rs:2521`, `crates/harness-mcp/src/acts.rs:294`,
  `crates/harness-mcp/src/map.rs:28`, `crates/harness-tui/src/app/asks.rs:32`).
- Which model and how many repairs, the rule for when the chat may retry a try, and "what to do
  next" each exist in two crates (a reader's count). The retry rule is a safety rule.

**A shared crate is missing** (a reading). The chat's tool server depends on the cockpit crate
with its screens switched off, to reach the parts both need. The parts that build command lines
and decide the next step sit behind the screens, so the tool server wrote its own. Moving the
shared parts into a crate of their own removes the copies above. One to two days of moving
code. Worth doing after the constants and typed messages, not before.

**The cockpit's state is one structure of 104 fields** (measured;
`crates/harness-tui/src/app.rs:1109-1381`), 93 of them open to every module, so tests and other
files set state directly. How the last command ended is five separate yes/no flags set in six
files (a reader's count). Three small changes would lower the risk of a fix on one screen
breaking another: one value for "how the last command ended" (half a day); each mode's key
handler returning the next mode instead of 26 hand-written restores (a day); names for the
seven yes/no values that describe a dialog (an hour).

**Changing one user-facing word touches hundreds of tests.** The word "piece" stands in about
890 quoted lines, about 480 of them in tests (a reader's count). This is the price of testing
real screens, which has caught real bugs. Leave it, but know it.

---

## 7. And the rest: between this and a tool a stranger can install

**No licence file.** `Cargo.toml` line 14 says `MIT OR Apache-2.0`; no `LICENSE` file exists in
the repository (searched). Without the text, nobody else has the right to use or share the
code. Ten minutes. Sure: checked.

**Installation is a clone and three builds from source** (`README.md`, lines 49-55), which
needs the Rust tools and several minutes. There is no ready-made download. That is acceptable
for a first public version aimed at people who are moving C to Rust: they have the tools. Say
it plainly in the README.

**It is a Mac tool.** The sandbox (the fence around every build and run of model-written code)
is the Mac's `sandbox-exec` (`crates/harness-oracle/src/sandbox.rs`). On any other system the
mode is "none" and the command line refuses to run without `--allow-unsandboxed`
(`crates/harness-cli/src/main.rs:1506-1513`), which is the honest thing to do. The speed
measurement is Mac only. The Linux test job is red. Two things follow. First, say "macOS only,
for now" at the top of the README. Second, a note for later: Apple has marked `sandbox-exec` as
deprecated for years; it still works, but the product's safety rests on it (general knowledge,
not something read in this repository).

**Running model-written code is well fenced on a Mac.** No network, no reading the home folder,
writing only into one fresh folder, nothing started but the program itself. The chat cannot act
without the person. This is one of the project's real strengths.

**Dependencies are modest.** 171 packages in `Cargo.lock` across all eight crates, tests and
platforms included; no async runtime; one TLS stack (measured). Nothing to do.

**The provider story is the gap** (the first finding of this review). The pieces exist: three
adapters, a providers file, a replay mode. What is missing is the page that tells a stranger
which of them to use, and a cockpit that says what to do when the chat is not there.

---

## What I would do first

Two weeks, in this order. The first week is small and sure. The second proves before it plans.

**Days 1 and 2: stop the bleeding.**

1. Delete the build folders of finished tries when a piece is accepted. An hour. The disk is
   98 % full.
2. Tidy the project's own memory: the kickoff to 150 lines with its rule, the test script into
   `devtools/`, the debugger rule into `CLAUDE.md`, the briefing pointing at `CLAUDE.md` for
   models. A day. Every later session is cheaper and safer for it.
3. Print the seconds beside each step of a check. An hour. Everything about speed after this is
   measured, not guessed.

**Days 3 to 5: the stranger's path.**

4. `harness doctor` says who will write the Rust, and says so when the answer is nobody.
5. The "Without Claude Code" section, and `--model` in the hints.
6. The reply limit: check the fit before sending, name the setting in the message, raise the
   default.
7. The four "Next" lines with nothing to press; `harness doctor` named where three pieces fail
   in a row; the build question skipped when the first map already links.
8. The two sentences the model is missing (`abort()`, the `static` callback), and the test
   program's rules sent once.
9. The licence file, and "macOS only, for now" in the README.

**Days 6 and 7: the waits.**

10. The test program checked once in full, not twice.
11. A fast set of tests for each change and the full set before a push, written down; the
    shared baseline for the tests.

**Week 2: prove, then fix what the proof shows.**

12. One run on a C program of a few hundred files (a download the owner must approve first),
    with the seconds printed. Before it, only two changes, both certain from the code: pass the
    already-loaded plan when reading the state, and keep the all-C program between checks.
13. From what the run shows: the build tool started once per accepted piece, the trial changes
    on several cores, the library stored twice.
14. Structure, small steps: exit numbers and error kinds as shared constants; one rule for "has
    the C changed"; typed messages for the three lines the cockpit matches; the tests moved out
    of `view.rs`.
15. One decision for the owner: "Find risky patterns" comes off the menu, or its findings go on
    the piece's card.

**What I would deliberately leave alone.**

- Checking pieces side by side. The judge takes seconds, the model takes minutes, and the speed
  measurement needs a quiet machine.
- Asking for many pieces' test programs at once. It is where the real time is, but it is a
  redesign and it meets usage limits sooner. Not before a stranger can finish one piece.
- Splitting `migrate.rs`. It is mostly tests.
- The speed measurement's repeated runs.
- The TRACTOR benchmark and the history documents.
- A general clean-up command with storage settings. The one deletion above is enough until a
  real project says otherwise.
- Stripping comments from headers. A trade-off to show the owner with numbers, not to decide
  for them.
- The memory module. It is two days old and being proved now. Nothing wrong was seen in
  passing.
- A new shared crate, until the constants and typed messages are in.
- Linux. A decision, not a task; say "macOS only" first.

---

## What I did not look at

- Nothing was built or run. Every time and every "would" in the scaling section is a reading or
  an estimate from small projects. The 30 to 60 minutes of the tests was not measured.
- The correctness of the judge itself: whether a wrong piece could pass. Earlier reviews did
  that; this one did not.
- The memory module and its request sections, beyond what was seen in passing.
- `docs/SCHEMAS.md` (4,354 lines) against the code, line by line. Only its commands and
  options were spot-checked.
- `docs/TESTING-GUIDE.md` by walking it.
- The cockpit crate in depth for dead code: 108,000 lines were covered by a search of names and
  a sample. Private functions, unused fields and unused cases were not checked; the compiler's
  own warnings cover most of those.
- The direct connection to a provider, by use. It was read, never exercised: no API key is used
  in this project.
- The lz4 and zopfli projects' folders, and the owner's own project folders. Only the two
  scratch copies were measured.
- Counts marked "a reader's count" were not counted a second time. They are: the key presses
  per stage, the share of C in a request, the classification of the kickoff's lines, the entry
  sizes in `DECISIONS.md`, the function lengths, and the list of clock-dependent tests beyond
  the three that were opened.
