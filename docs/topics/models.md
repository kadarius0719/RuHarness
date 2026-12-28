# Models

By the end of this page you will know how RuHarness asks a model through the hand-off and its envelope, why you name who answers, how the cockpit's chat uses your Claude subscription, and where a local model and replay fit. No Claude Code on your computer? Read [Without Claude Code](#without-claude-code).

## The hand-off

RuHarness includes no model of its own. It asks one, whichever you choose, and the judge checks every answer the same way, so models are interchangeable. The way it reaches a model is its **provider**. The default is the **hand-off** (provider name `external`): the harness writes its question into a file and stops, and goes on when an answer file appears beside it.

1. A command that needs a model, such as `harness migrate u-checksum --tool t-lzg --model my-claude-code --no-promote`, writes `<key>.request.json` and stops. Its last line starts `error: awaiting response:` and names the answer file, and it ends with exit code (closing status number) 1. That is waiting, not breaking.
2. Someone answers: the cockpit's chat, Claude Code in another window, or you, writing `<key>.response.json` beside the question.
3. The same command again reads the answer and goes on. A migration asks one question per turn (one translation turn, then up to three repair turns), so it may stop several times.

The **key** (question's eight-character name), such as `aaa26e46`, is computed from the question itself: asking the same question again gives the same key, which is how running the command again finds the answer.

## The envelope

An answer is not plain text. The reply must sit in a small **envelope** (the answer's wrapper): `{"text": …, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"}`. The reply goes in `"text"`; the other three fields are bookkeeping a paid service fills in, and for an answer written by hand they are `0`, `0` and `"end_turn"`. A bare answer is refused with "the response file must hold the envelope …". The harness's own waiting message spells the envelope out, the question file says the same in its first field (`how_to_answer`), for an agent that is given that file alone, and one line writes it for a reply saved in a file: `jq -Rs '{text: ., input_tokens: 0, output_tokens: 0, stop_reason: "end_turn"}' ~/lzg-practice/handoff/1.answer.txt > "$RESP"`, where `RESP` holds the answer file's name. The reply may be as long as it needs to be: the harness sets no limit on its length here. The question file holds a number, `max_tokens_if_called_directly`; that is what a model the harness calls itself would be given, and it stops nobody who writes the answer by hand or through an agent. Whatever you put in `"input_tokens"` and `"output_tokens"`, a whole answer is taken as whole. Only an answer that says it was cut (`"stop_reason": "max_tokens"`), or that stops inside its code, is not. The reply itself must follow the layout the question asks for: each file's name, its code between lines of three backticks, and the end line `RUHARNESS_END_OF_OUTPUT`. Before that end line it may hold a line `RUHARNESS_NOTES` with a few notes under it, one a line: what the question did not say and the writer had to guess. They are kept and shown to you as the writer's own words ([The judge](judge.md), "What a passed check does not say").

## Naming who answers

`--model` names who answers, and the name is recorded with every **attempt** (one translation try): `guide-written`, `my-claude-code`, `by-hand`, or a real model's name. Left out, the answer is recorded as `claude-sonnet-5`'s, which would be untrue if someone else answered. Name it on the first run: the name is part of the question, so changing it later asks a new question with a new key, and the harness waits again.

## The cockpit's chat, on your subscription

The easiest way is the cockpit's chat: your own Claude Code, signed in with your Claude subscription, answers the hand-offs a migration or a unit's test program asks, with no **API key** (secret billing code) at all. The cockpit starts it with the line `starting Claude Code (with its own sign-in)`; when the Terminal you started the cockpit from sets an API key, a token or a cloud service for it, the line names that instead. Its review dialog names the model, `Asked in chat by <model>; it answers the model's turns here, up to 4` (`i` in the dialog adds the provider: `A model call: provider external, model <model> (the chat's — it answers the hand-offs)`), and the run records `--requester=chat`. Before you start, check that nothing in your Terminal would make Claude Code bill a key instead of your subscription. If you ever use a key, it lives in your own settings file, never in the project, so a project you open cannot send it anywhere.

In the cockpit, every model item goes through the chat. On a unit, **Make the test program — ask in chat** and **Migrate — ask in chat** type the request into the chat, which asks the cockpit for `harness gen-driver` or `harness migrate` and answers their hand-offs itself. A long answer (a big C file's Rust can be over 100 KB, more than the chat can write in one go) comes in parts: the cockpit keeps each part in memory, asks you nothing until the last one arrives, then goes on with the whole answer, joined exactly as sent, as one ordinary Continue (the transcript says `the chat sent part 2 of its answer (61240 bytes held)` meanwhile). On the Project view, **Ask for advice — ask in chat** and **Ask for a proposal — ask in chat** type the question into the chat (`Which file should t-unlzg keep for choice d1, and why?`, `Propose the build configuration for this project from its Makefiles`); the chat reads the map's open question exactly as `harness project ask` would send it (the harness tool `harness_map_questions`), and its reply is checked by the same rules as a hand-off answer before it is recorded as the chat model's advice (`harness_map_answer`), in `migration/map/project-map.reply.json` (or the proposal in `migration/map/config.proposed.toml`). No answer file to write by hand: `harness project ask` and its hand-off stay the command line's way.

The chat can also **propose** your features and workloads. On the Features row, **Propose features — ask in chat** (on the Speed row, **Propose a workload — ask in chat**) types the question into the chat; the chat reads the program through the harness and writes its proposal with the harness tool `harness_features_propose` (or `harness_workloads_propose`), which checks it by the same rules your save uses and writes only `features.proposed.toml` (or `workloads.proposed.toml`) beside your file, with a header naming the chat's model and the date. The proposal is the model's; the file stays yours: the cockpit opens the proposal in your editor as your draft, and only your save writes it.

If the cockpit does not find Claude Code, it says so before the chat starts. A missing sign-in shows only once the chat has started; the start screen says so too: `its sign-in is checked when the chat starts`. To know beforehand, do steps 1 to 3 below. The cockpit has a dialog for each, `Claude Code was not found` and `Claude Code is not signed in`, with the steps. If it is not installed, install [Claude Code](https://claude.com/claude-code) first. Then:

1. Open a plain Terminal window (not the terminal inside the Claude app).
2. Type `claude auth login` and press Return; follow the sign-in it shows.
3. Type `claude auth status` and press Return: it should say `loggedIn: true`.
4. Come back to the cockpit and choose Check again.

The same dialog, with what Claude Code said, appears when the chat stops by itself.

## What a run has cost

Nobody can say beforehand what your program will take. This is one measured run, on 2026-12-10, on cmark (a small command-line program), with the cockpit's chat on the model Fable:

| What | Measured |
|---|---|
| Pieces tried | 10; 8 were moved, 2 were not |
| Time | 2 hours 23 minutes |
| Usage, as Claude Code counts it | $81.77 |
| One moved piece | 3 to 23 minutes, $2.38 to $13.41 |

The dollars are Claude Code's own count of the usage, not a bill: the run was on a subscription, and that week's allowance for the model went from 26 % to 33 %. Which plan it was is not in our records. It is one run, one program and one model, and only part of cmark: other pieces were moved before and after it. On your own program the chat shows each reply's time and usage, so the first pieces tell you more than this table.

## A local model, and replay

A **local model** runs on your own computer (for example through Ollama): free and private. Small models usually fail, and the judge catches it: a wrong answer is RED like any other. Downloading a model is your choice; the guided run never needs one.

**Replay** re-checks a recorded attempt from its saved answers, calling no model at all. It proves a past result still holds, at zero cost.

Whichever provider answers, the model only ever writes two files for a unit, the translated logic and the thin layer that connects it to the C, and everything it writes is built and run inside the **sandbox** (locked-down build space) before the judge sees it.

**Big constant tables are copied by the harness, not by the model.** Some C is mostly a long list of numbers (cmark's HTML entity table holds over 22,000). When the harness can prove it converts such a table exactly (at least 512 whole numbers, a fixed-width type, nothing a macro could change), it writes the table into the unit's Rust itself, in a file of its own, value for value. The model is shown the C with that table's numbers left out (`= { /* 2125 values not shown */ };`) and a short list of the tables it may use by name; it still writes only its two files. A table the harness cannot prove stays in the request as before. The cockpit's card for the piece says how many tables and values the harness copied.

## Without Claude Code

RuHarness maps, plans and judges a C program on its own. Writing the Rust needs a model.

**One command moves the whole plan:**

```bash
harness run --provider <name> --model <model>
```

It moves every piece that can move, one after another: for each, its test program when it needs one, then its Rust, judged, and accepted when the judge says yes. The piece holding the program's start goes last. A piece the judge says no to is not moved, and the run goes on to the next; at the end it names what each piece left behind needs. It stops, with exit code 1, when the model provider fails (a usage limit, a key refused, no network: the provider's own words are its last line), when another harness command holds the project, or when three pieces in a row were not moved (then run `harness doctor`; a piece whose test program was only measured again does not count). Run the same command again to go on from where it stopped. When every piece is in Rust, it goes on to the check on many real inputs, and with `--to <folder>` (and `--name <name>` when the file holding `main` is `main.c`) writes the program there, as `harness export` does (without it, into the folder of an earlier export made on this computer, while that folder still holds it). A piece in Rust whose newest check ended with no verdict is left out of the run: it then makes no check on real inputs. Where every piece is in Rust and nothing else is waited for, its last line names `harness export`. When the check on real inputs finds a difference, or the program with your Rust does not link, the run writes no program and ends with exit code 10. When no piece waits for a check either, it does the same if the check compared no run, and while the record holds a finding of your own tests that was made on this computer. Its last lines say why. Once no piece waits for a check, `harness export` is the way to write it all the same: it goes by its own check on the judge's three samples. `harness run --list` says what it would do, and why it leaves any piece out, and runs nothing.

There are three ways to reach a model:

| Way | What you need | The two flags | What it costs you |
|---|---|---|---|
| The cockpit's chat | Claude Code, signed in | none: the cockpit sets them | your Claude subscription |
| An API key | an Anthropic API key | `--provider anthropic --model <model>` | each call is billed to the key |
| A providers file | a model server, such as Ollama on your own computer | `--provider <profile> --model <model>` | nothing for a local model, but small ones usually fail |

The flags go on the commands that ask a model: `harness run`, or one piece at a time, `harness gen-driver` and `harness migrate`. `<model>` is the model's own name, as its server knows it.

**An API key needs no file.** Put the key in the **environment variable** (a setting your Terminal passes to the programs it starts) `ANTHROPIC_API_KEY`: `export ANTHROPIC_API_KEY=<your key>`. Then add `--provider anthropic --model <model>`. Keep the key out of the project's files.

**A providers file** names other model servers. Each `[providers.<name>]` table in it is a **profile** (one server, under a name you choose). The file is `~/.config/ruharness/providers.toml`, or the file the variable `RUHARNESS_PROVIDERS` names (a full path). The smallest one, for Ollama on your computer, taken from `providers.example.toml` at the top of RuHarness:

```toml
[providers.ollama-anthropic]
kind = "anthropic"
base_url = "http://127.0.0.1:11434"
context_tokens = 32768
```

Then add `--provider ollama-anthropic --model <model>`. `kind` is how the server is spoken to: `anthropic`, or `openai-compat` for servers that speak OpenAI's way (`providers.example.toml` shows one). `context_tokens`, how much text the model can read at once, may be left out. A server that wants a key gets `api_key_env = "MY_KEY"`: the name of the variable that holds the key, never the key itself. The names `external`, `replay` and `anthropic` are taken.

**Large pieces need a larger reply limit.** This is about a model the harness calls itself, with a key or through a providers file; the hand-off and the chat have no such limit. A model's reply is counted in **tokens** (small pieces of words). The harness gives the service a number, and the service stops the reply there: 16,384 for a program accepted from the project map, 8,192 where `harness.toml` names no number. The question itself never states it, so the model does not know. The largest pieces of a real project needed over 20,000. A reply cut at the limit is not a whole answer. Raise it in the project's `harness.toml` (for a mapped project, the tool's: `migration/tools/<id>/harness.toml`):

```toml
[llm]
max_tokens = 32768
```

`[llm.migrate]` and `[llm.driver]` take their own `max_tokens`, for translations and for test programs. The harness refuses more than 65,536.

Before a translation is sent, `harness migrate` guesses the size of the piece's Rust from its C: when it cannot fit the limit, nothing is sent and it tells you the setting and a value that would fit; when it may not fit, it says so in one line and goes on. When a reply is cut short anyway, the line that says so names the setting and a value to try (twice the limit). For a handed-off answer that stopped early, the line says that no limit did it, and names the command to run: the same one with `--retry`. It puts the cut answer aside (kept, not deleted) and asks that piece's question again; the other pieces' questions stay as they are.

**Where do you stand?** Run `harness doctor`. Its line `who writes the Rust` lists every way it found: the chat, the key (never its value) and the providers file with its profiles. It contacts nothing.

The hand-off (`--provider external`) always works too: you, or any program, write the answer file. `harness run` then stops at each question, prints where the answer goes, and goes on when you run it again.

## Try it

The first two boxes run inside `~/lzg-map`, the guide's copy of the whole liblzg download, after its map and configuration; the others from `~/code/RuHarness`. The last one reads zopfli, the example that comes with RuHarness; if you have not told the harness to trust that folder, add `--adopt` to it once.

```bash
harness project ask --model by-hand
```

Look for: `awaiting response: …/migration/map/traces/<key>.response.json`, the long line spelling out the envelope, and `error: awaiting response: …` last. Once answered, the same box prints the model's advice instead.

```bash
echo "exit=$?"
```

Look for: `exit=1`, run straight after the box above: here 1 means "waiting for an answer".

```bash
env | grep -E '^(ANTHROPIC_|CLAUDE_CODE_USE_)' | cut -d= -f1; echo "check done"
```

Look for: only `check done`; any name above it is a setting that could make Claude Code bill a key instead of your subscription.

```bash
harness state status --target targets/zopfli
```

Look for: the `attempts:` line under `u001-katajainen`. It names each try, how it was answered and how it ended: two sent straight to a small local model, which did not finish (`openai-compat:truncated`, `anthropic:truncated`), and one by hand-off that the judge passed (`external:green`).

The full walk: docs/TESTING-GUIDE.md Part 4 (and Part 6). The ideas in full: docs/TUTORIAL.md section 6.
