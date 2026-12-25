# Features

By the end of this page you will know what a feature and its scenarios are, what the feature map tells you, and why a unit is verified again once you have written features.

## The idea

The judge compares each translated piece with its C on its own. But what a person notices is the whole program: "compress this file", "show the version", "say the file is missing". Your **features** are those things, in your own words, and RuHarness checks them too.

A feature is made of one or more **scenarios**: one run of the whole program with fixed arguments and, if you like, one of three sample files as input (`sample:text`, a page of English; `sample:rand`, 16 KiB of random bytes; `sample:empty`). The program runs in an empty folder of its own, with only its input in it and the files you ask for (see "More files beside the input"), and with nothing typed into it (a scenario can give it its input there instead: see below), so an argument is a **flag** (option starting with `-`) or a plain word, never a path; `{input}` stands for the sample's name. You write them in `migration/features/features.toml`, in the project's record folder (on a mapped project, each tool has its own: `migration/tools/<id>/features/features.toml`, such as `migration/tools/t-lzg/features/features.toml`; its map and proposal sit beside it the same way):

```toml
[[feature]]
id = "version"
name = "Show the library version"

[[scenario]]
feature = "version"
id = "flag"
args = ["-V"]
```

The file starts with `schema_version = 1`. Limits: up to 12 arguments, 16 features, 8 scenarios per feature, 48 scenarios in all. Save it through the harness, which checks it first and refuses a copy cut short: `harness features save --expect none --bytes "$(wc -c < ~/lzg-practice/features.toml | tr -d ' ')" --target targets/lzg < ~/lzg-practice/features.toml` (the cockpit opens your editor on it instead). `--expect none` says that there is no such file yet; when there is one, the refusal gives its fingerprint and you put that in place of `none`.

From then on every verify runs each scenario on the all-C program and on the program with that unit's Rust inside, and compares what a person would see: exit code (closing status number), stdout (normal printed output) and stderr (messages and errors). The files the run leaves in its folder are compared too: their names, kinds, permissions and bytes, and a file's modification time when the C program sets it the same way on both of its runs (a time of "now" is not compared). A pass then ends with how many, such as `; 2 files identical`; a difference names the file by its place in the list, never by its name: `file 1 of 2 differs: contents (sizes 100 vs 0)`. At most 64 entries and 256 MiB are compared; a C run that leaves more is skipped. These are the `feature:<feature>/<scenario>` lines. A scenario the C itself cannot run the same way twice is skipped and named; it never stops your work.

## Input on standard input

A program may also read what it is given on standard input, as `pack < notes.txt` and `cat notes.txt | pack` do. Without a word about it a scenario's standard input is empty. Add `stdin = "file"` to give the scenario's input there as `<` does:

```toml
[[scenario]]
feature = "compress"
id = "from-a-file"
args = ["-c"]
input = "sample:text"
stdin = "file"
```

or `stdin = "pipe"` to give it as `cat … |` does:

```toml
[[scenario]]
feature = "compress"
id = "from-a-pipe"
args = ["-c"]
input = "sample:text"
stdin = "pipe"
```

The two are worth a scenario each when the program looks at which one it has: it can ask a file how long it is and jump about in it, and a pipe can only be read in order. The C program and the Rust one get the same. The input is then not in the program's folder and has no name there, so `{input}` may not be among the arguments. The file can only be read, never written. The check on real inputs then gives the program each of your files that way too. Any other value is refused, and so is `stdin` without an `input`.

Through a pipe a program gets its input in parts, and how large each part is depends on timing, as it does behind `cat … |` in a shell. A program that takes a short part for the end of its input, or shows the sizes, can answer differently from one run to the next. The C program is run twice to catch that, and such a scenario is skipped and named. Now and then both C runs can agree by chance and the Rust run differ: a difference on a piped scenario that is gone when you verify again, or that the same scenario with `stdin = "file"` does not show, may be of this kind. It can also be a real fault: a Rust that takes the first part for the whole input, where the C reads on to the end. Look at how each one reads before you set such a difference aside.

## Stdout as a file

The program's stdout is a pipe by default. A program that seeks on its output, or writes otherwise when it is a file, needs a real file to show that. Add `stdout = "file"` to the scenario:

```toml
[[scenario]]
feature = "compress"
id = "to-stdout"
args = ["-c", "{input}"]
input = "sample:text"
stdout = "file"
```

The harness gives the program a regular file outside its folder as its stdout, and compares what it holds as it compares a pipe's bytes. Any other value is refused.

## An environment variable

A run gets `PATH` (yours, without any folder inside the project) and a `TMPDIR` made for it, and none of your other environment variables, so a program that reads one of those behaves as if it were not set. To compare what it does with a value, set the variable in a scenario:

```toml
[[scenario]]
feature = "compress"
id = "level-from-environment"
args = ["-c", "{input}"]
input = "sample:text"
env = { PACK_LEVEL = "9" }
```

The C program and the Rust one both get it, for this scenario only; the check on real inputs runs your files with it too. Up to 8 variables, each value in quotes (it may be empty: `""` is not the same as not set). `PATH` and `TMPDIR` are the harness's own for every run, and names that change how the system starts or checks a program (such as `DYLD_...` or `ASAN_OPTIONS`) are refused, and so are names beginning with `RUST_`, which only the Rust program would read.

## A real file as the input

A decoder needs data it can decode, and the samples are only text, random bytes and nothing. So a scenario's `input` can also name a small file in your project, by its path from the project's top: `input = "tests/small.lzg"`. The run copies it into the program's own empty folder under its own name, so `{input}` is `small.lzg` and a program that looks at the extension sees it. The rules are the workloads file's: a real file (not a link), at most 8 MiB, not under `migration/` or `.git`, no part of its path starting with `.` or `-`, and a plain name (letters, digits, `_`, `.`, `-`). Commit the file with the project, or a fresh clone cannot run the scenario. The file's name and bytes are part of what your features are, so editing it makes every verdict that ran the scenario "not checked since you changed them", as editing the scenario does. If the file is missing (or is a link, a folder, too big), the scenario cannot run and says why — `its input tests/small.lzg is not here — put the file back or change the scenario` — and every other scenario still runs.

## More files beside the input

Some runs need a second file: a dictionary to compress with, an older version to compare against, five files to learn from. `files` puts up to 8 more files in the folder the program runs in, each written as an `input` is, a sample or a small file of your project:

```toml
[[scenario]]
feature = "compress"
id = "with-a-dictionary"
args = ["-D", "small.dict", "-c", "{input}"]
input = "sample:text"
files = ["tests/dict/small.dict"]
```

The arguments name such a file by its plain name, `small.dict`, for that is its name in the folder. It works without an `input` too (`args = ["--train", "a.txt", "b.txt"]` with both in `files`), and together with `stdin`: the input is then on standard input and the files are in the folder. Every run of the scenario, on the C and on the Rust, starts with exactly those files, the same names and bytes; one that the program changes or removes is compared like any file it leaves, and one it does not touch is not counted. The check on real inputs gives every one of your files the same ones beside it (a file of yours that has the name of one of them gets an `f` in front of its own for that run).

The rules for each file are those of a file as the input, and each needs a name of its own in the folder: two of one name are refused, and so is one with the input's name (`A.txt` and `a.txt` count as one, as they do in a Mac's folder). The bytes are part of what your features are, so editing such a file asks for the checks of your scenarios again. It asks for the check on real inputs again too when a scenario with an `input` puts the file there; one without an `input`, as with `--train`, has no part in that check. For your scenarios it does not matter which folder of the project the file lies in; for the check on real inputs it does, so moving it asks for that check again. When one is missing, that scenario alone is not run and says which: `its file tests/dict/small.dict is not here — put the file back or change the scenario`.

Where a run is shown, its files stand after it: `pack -D small.dict -c sample_text.txt (with tests/dict/small.dict in its folder)`. To try it yourself, type the line in a folder that holds them.

## The feature map

A feature that never runs a unit's code passes whatever that unit's Rust does. So the harness finds out which code each scenario really runs: it builds a scratch copy of the C in which every function leaves a note when it runs, runs each scenario on it, and writes the **feature map** to `migration/features/map.json`. It is always called the feature map; the project map is a different thing.

On liblzg it shows: compressing a file runs `checksum.c`; only `lzg -V` runs `version.c`; a missing file runs neither; and `decode.c` is run by none, so if it were migrated, none of your features would test it. The cockpit says that plainly on such a unit. In its Features group, `◉ holds so far` means every check of a feature's Rust units against it has passed, and `◌ all C` means it reaches only C. A few functions cannot carry a note: they are **unwatched**, never counted as "not run", and the cockpit shows why beside each.

The feature map tells of your scenarios alone. Which functions run on real files is recorded separately, by `harness inputs check` (the judge topic's "Many real inputs"): a piece that no scenario runs may well be reached there.

## Re-verify

A verdict (the judge's recorded result) made before your features existed did not run them. The status line then says `features=behind(not-yet)`: still GREEN, but not yet checked against your features. It is a reminder, not an error. Run `harness verify` on that unit again: the feature lines are added after the other checks, and the status turns to `features=current`. Commit `migration/features/` with your work.

Accepting a piece changes the program as it stands, so every other piece already in Rust is then behind (`features=behind(program)`) until it is checked again. To re-check them all in one step, choose **Re-check the 3 pieces not yet checked** on the tool's row or the Features row in the cockpit, or run `harness verify --behind`: it re-checks them in plan order and stops at the first one that is not green. A piece that waits for you before it can be checked (a yes you have not given on this computer, say) is passed over and named at the end, with what to do. It takes too the pieces whose check is out of date because a piece they are checked with changed, so it is useful without a features file as well.

## A first file from the chat

If you have never written a features file, the cockpit's chat can propose one. On the Features row, choose **Propose features — ask in chat** and send the question it types. The chat reads the program's `main` and its options, writes three to six scenarios — what the program is for, its options, and one wrong input — into `migration/features/features.proposed.toml` beside your file, with a one-line comment above each saying why, and tells you the same in the chat. Nothing is checked against your units yet and your own file is untouched: **Write your features file** opens the proposal in your editor as your draft, and you change what you like and save it as any edit (the proposal file goes once saved). The command line gets nothing new: there you write the file yourself. The same works for speed on the Speed row: **Propose a workload — ask in chat**.

## When a scenario cannot run: the chat's fix

A benchmark prints timings, so its output differs between runs and it can never be a check; a decoder's scenario may name a file that is not there yet. Such a feature shows `⚑ a scenario cannot run`, and its row's menu offers **Fix the features file — ask in chat** (recommended when the chat is on, before **Edit the features file**). It types one line per scenario into the chat, such as `Scenario bench/default cannot be a check: the C program's output differs between runs. Change or remove it, and propose the corrected features file`; the chat reads your file as it is, changes only those scenarios, and writes a corrected proposal. The Next step then reads `Read the chat's fix — Enter, then Edit from the chat's proposal`; nothing changes until you save. On the Speed row, **Fix the workloads file — ask in chat** does the same for a workload whose input cannot be used or whose C perf cannot measure.

## Try it

These boxes assume the guided liblzg run, with the three scenarios `compress/text`, `version/flag` and `no-file/missing` saved. Run them from `~/code/RuHarness`.

```bash
harness features map --target targets/lzg
```

Look for: one `mapped` line per scenario, then `features: mapped 3 scenarios — wrote migration/features/map.json`.

```bash
jq -r '.scenarios[] | "\(.feature)/\(.scenario) runs code in: " + ([.functions[][0]] | unique | join(", "))' targets/lzg/migration/features/map.json
```

Look for: `src/lzg/checksum.c` only on the `compress/text` line and `src/lzg/version.c` only on the `version/flag` line.

```bash
harness state status --target targets/lzg
```

Look for: `features=current` or `features=behind(not-yet)` at the end of the `u-checksum` and `u-version` lines.

```bash
harness verify u-version --target targets/lzg
```

Look for: `verify: running your 3 feature scenarios after the other checks` first, then `[PASS] feature:version/flag — exit 0; stdout 27 bytes identical; stderr empty`: the first whole-program check that really runs `u-version`'s Rust.

The full walk: docs/TESTING-GUIDE.md Part 8. The ideas in full: docs/TUTORIAL.md section 10.
