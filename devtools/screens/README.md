# The picture maker

Draws the README's pictures (`docs/img/*.svg`) from the cockpit's real screen. It runs the
cockpit in a terminal of its own, presses keys from a scene file, keeps every cell of the screen
with its colours, and writes SVG: a terminal window, crisp at any size, columns aligned whatever
font the viewer has. An animation is plain CSS, so it plays inside a README `<img>`. Python's
standard library only; nothing to install.

## Make every picture

```bash
python3 -I devtools/screens/make.py \
  --bin ~/path/to/built/programs \
  --project new=~/path/to/cJSON \
  --project done=~/path/to/cjson-done \
  --project cmark=~/path/to/cmark-copy \
  --work target/screens-work
```

- `--bin`: the folder holding the built `harness` and `harness-tui`.
- `--project new=`: cJSON as cloned, never opened by the tool.
  `--project done=`: the same project with tool `t-test` and both pieces in Rust, each with its
  one green try, copied without its `target` and `build` folders and without the two records
  the ending makes (`migration/tools/t-test/inputs-check.json` and `export.json`): the scene
  re-checks the pieces, checks the real inputs and writes the program out itself.
  Neither is opened in place: each run works on fresh copies.
  `--project cmark=`: a copy of a cmark project with 18 of its 19 pieces in Rust (the first
  picture: the judge re-checking them one after another).
- `--work`: a scratch folder: the copies, their own trust file, every frame as its own still
  (`frames/`), and each snapshot as text.
  Not under `/tmp` or the system's temporary folder: a scene's `home` puts the cockpit's home
  folder there, and the harness refuses to build under a temporary folder (every check would fail).
- `--out` (default `docs/img`), `--only journey cockpit` to make some.

About half a minute for the start screen (`start`: the cockpit's first screen on `--project new=`,
from "press Space to begin" to "Before you start"; it runs with `--no-motion`, so a frame is taken
when the screen changes). The other two cockpit scenes open with `--steps`, the step-by-step view.
About three minutes for the journey: mapping cJSON compiles it twice, and the judge re-checks the
finished copy. About three minutes for the cockpit: the judge re-checks cmark's 18 pieces one by one
(5 to 10 s each here; allow up to 15 minutes on a slower computer).
A picture that would show this computer's home folder or user name is refused.

## Check it without a cockpit

```bash
python3 -I devtools/screens/selftest.py
```

It feeds a hand-written stream through the screen, checks cells and styles, renders, and checks
the SVG (valid XML, no script, no outside link, box characters drawn as lines).

## Add a picture

Copy a file in `scenes/` and change it. One step per line; `#` starts a comment.

| Line | What it does |
|---|---|
| `picture NAME.svg` | the file it writes |
| `title "…"`, `label "…"` | the window's title; what the picture shows, for screen readers |
| `size COLS ROWS` | the terminal (default 100 × 30) |
| `hold S`, `hold-last S` | seconds per frame, and for the last one |
| `home` | gives the cockpit a home folder of its own, so a path it shows as `~/…` is neutral |
| `editor saves-unchanged` | a stand-in `vi` that saves the suggested file as it is |
| `copy NAME FOLDER` | a fresh copy of `--project NAME=…`, named FOLDER (the name the cockpit shows) |
| `start [ARGS]` | opens the cockpit on it: `--no-chat --theme dark`, never a chat; `--steps` for the step-by-step view |
| `wait "TEXT"… [--gone "TEXT"] [--timeout S]` | until the text is on screen, then until it settles |
| `key NAME [N]`, `type "TEXT"` | `Space`, `Enter`, `Down`, `Esc`, `Backspace`, … or one letter |
| `snap ["CAPTION"] [--hint KEY]` | keeps the screen: one snap makes a still, several an animation |
| `stop` | closes the cockpit (another `copy` and `start` may follow) |
| `show` | prints the screen, while writing a scene |
| `transcript FILE` | instead of a cockpit: a command and its output as text; lines starting `$ ` are commands, `+ ` a good result, `~ ` a note |

`screens.py` is the library (the screen, the driver, the SVG), `make.py` the front door.
`devtools/cockpit-drive/cockpit.py` is left as it is: other scripts read its `screen.txt`.
