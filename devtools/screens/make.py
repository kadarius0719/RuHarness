"""Make the README's pictures from the scenes in devtools/screens/scenes/.

Usage:
  python3 -I devtools/screens/make.py --bin DIR --project NAME=DIR ... --work DIR
                                      [--out docs/img] [--only SCENE ...]

  --bin DIR          the folder holding the built harness and harness-tui
  --project NAME=DIR a project a scene copies (a scene's `copy NAME FOLDER`);
                     never opened in place: each run takes a fresh copy
  --work DIR         a scratch folder of your own: the copies, a trust file,
                     each frame as its own still, the screens as text
  --out DIR          where the pictures go (default: docs/img)
  --only SCENE       make only these scenes (their file names without .scene)

Every scene file is one picture; see devtools/screens/README.md for the
steps. A picture that would show this computer's home folder or user name is
refused, never written.
"""
import argparse
import getpass
import os
import shlex
import shutil
import sys
import time

sys.dont_write_bytecode = True  # no __pycache__ beside the scripts
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import screens  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
SCENES = os.path.join(HERE, "scenes")

# The stand-in for a person who opens the suggested file in their editor and
# saves it unchanged. It is called vi, so the cockpit names it as it would a
# person's vi; it waits a moment, as an editor a person reads in does.
EDITOR_SCRIPT = "#!/bin/sh\n# stands in for a person who saves the suggested file unchanged\nsleep 2\n"


class SceneError(Exception):
    pass


def parse(path):
    """A scene file: settings and steps, one per line (shell-style words)."""
    settings = {"size": (100, 30), "hold": 2.5, "hold-last": None, "title": "", "label": ""}
    steps = []
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            words = shlex.split(line, comments=True)
            if not words:
                continue
            verb, args = words[0], words[1:]
            if verb == "picture":
                settings["picture"] = args[0]
            elif verb in ("title", "label", "transcript"):
                settings[verb] = args[0]
            elif verb == "size":
                settings["size"] = (int(args[0]), int(args[1]))
            elif verb in ("hold", "hold-last"):
                settings[verb] = float(args[0])
            elif verb in ("copy", "home", "editor", "start", "wait", "settle", "key", "type",
                          "snap", "stop", "show"):
                steps.append((n, verb, args))
            else:
                raise SceneError(f"{path}:{n}: unknown step {verb!r}")
    if "picture" not in settings:
        raise SceneError(f"{path}: no `picture` line")
    return settings, steps


def options(args, flags):
    """Split a step's words into plain words and --flag values."""
    plain, opts = [], {}
    i = 0
    while i < len(args):
        if args[i] in flags:
            opts[args[i]] = args[i + 1]
            i += 2
        else:
            plain.append(args[i])
            i += 1
    return plain, opts


def private_words():
    """What no picture may show: this computer's home folder and user name."""
    words = {os.path.expanduser("~"), "/Users/", "/home/"}
    for name in (os.environ.get("USER"), os.environ.get("LOGNAME"), getpass.getuser()):
        if name and len(name) > 2:
            words.add(name)
    return sorted(w for w in words if w)


def check_private(text, where):
    for w in private_words():
        if w in text:
            raise SceneError(f"{where}: the picture would show {w!r}; refused")


def grid_text(grid):
    return "\n".join("".join(ch for ch, _ in row).rstrip() for row in grid)


def run_scene(name, settings, steps, ns):
    cols, rows = settings["size"]
    work = os.path.join(ns.work, name)
    if os.path.exists(work):
        shutil.rmtree(work)
    os.makedirs(work)
    trust = os.path.join(work, "adopted.toml")
    base, home, editor, folder, cockpit = work, None, None, None, None
    snaps = []
    harness = os.path.join(ns.bin, "harness")
    tui = os.path.join(ns.bin, "harness-tui")
    try:
        for n, verb, args in steps:
            where = f"{name}.scene:{n}"
            if verb == "home":
                # A home folder of the cockpit's own, so a path it shows as
                # ~/… is neutral; the Rust tools stay where they are.
                home = base = os.path.join(work, "home")
                os.makedirs(home, exist_ok=True)
            elif verb == "editor":
                if args != ["saves-unchanged"]:
                    raise SceneError(f"{where}: only `editor saves-unchanged` is known")
                d = os.path.join(work, "editor")
                os.makedirs(d, exist_ok=True)
                editor = os.path.join(d, "vi")
                with open(editor, "w") as f:
                    f.write(EDITOR_SCRIPT)
                os.chmod(editor, 0o755)
            elif verb == "copy":
                src = ns.projects.get(args[0])
                if not src:
                    raise SceneError(f"{where}: no --project {args[0]}=DIR given")
                folder = os.path.join(base, args[1])
                print(f"  copying {args[0]} …", flush=True)
                shutil.copytree(src, folder, symlinks=True)
            elif verb == "start":
                if folder is None:
                    raise SceneError(f"{where}: `start` before `copy`")
                env = {k: os.environ[k] for k in ("PATH", "USER", "LOGNAME", "SHELL", "LANG", "TMPDIR",
                                                  "CARGO_HOME", "RUSTUP_HOME") if k in os.environ}
                real_home = os.path.expanduser("~")
                env["HOME"] = home or real_home
                if home:
                    env.setdefault("CARGO_HOME", os.path.join(real_home, ".cargo"))
                    env.setdefault("RUSTUP_HOME", os.path.join(real_home, ".rustup"))
                env.setdefault("LANG", "en_US.UTF-8")
                env["TERM"] = "xterm-256color"
                env["RUHARNESS_ADOPTED"] = trust
                # No settings file: the cockpit's own colours, not this computer's.
                env["RUHARNESS_COCKPIT_CONFIG"] = os.path.join(work, "no-cockpit.toml")
                if editor:
                    env["EDITOR"] = env["VISUAL"] = editor
                argv = [tui, "--target", os.path.basename(folder), "--no-chat", "--harness", harness,
                        "--theme", "dark"] + args
                cockpit = screens.Cockpit(argv, rows, cols, os.path.dirname(folder), env,
                                          os.path.join(work, "raw.bin"))
                cockpit.settle(1.0, 20)
            elif verb == "stop":
                cockpit.close()
                cockpit = None
            elif verb == "wait":
                texts, o = options(args, ("--gone", "--timeout"))
                gone = [o["--gone"]] if "--gone" in o else []
                timeout = float(o.get("--timeout", 30))
                if not cockpit.wait(texts, gone, timeout):
                    raise SceneError(f"{where}: waited {timeout:g} s for {texts} (gone {gone}); "
                                     f"the screen:\n{cockpit.screen.text()}")
            elif verb == "show":
                # For writing a scene: print the screen as it stands.
                cockpit.settle(0.8, 10)
                print(cockpit.screen.text(), flush=True)
            elif verb == "settle":
                cockpit.settle(float(args[0]) if args else 1.0)
            elif verb == "key":
                cockpit.key(args[0], int(args[1]) if len(args) > 1 else 1)
                cockpit.pump(0.2)
            elif verb == "type":
                cockpit.type(args[0])
                cockpit.pump(0.2)
            elif verb == "snap":
                plain, o = options(args, ("--hint", "--hold"))
                cockpit.settle(0.8, 10)
                grid = cockpit.screen.snapshot()
                check_private(grid_text(grid), where)
                hold = float(o["--hold"]) if "--hold" in o else None
                snaps.append((grid, plain[0] if plain else None, o.get("--hint"), hold))
                with open(os.path.join(work, f"screen-{len(snaps)}.txt"), "w") as f:
                    f.write(grid_text(grid) + "\n")
                print(f"  snap {len(snaps)}: {plain[0] if plain else '(still)'}", flush=True)
    finally:
        if cockpit:
            cockpit.close()
    return snaps


def write(path, svg):
    check_private(svg, path)
    with open(path, "w", encoding="utf-8") as f:
        f.write(svg)
    print(f"  wrote {path} ({len(svg.encode())} bytes)", flush=True)


def make(name, ns):
    settings, steps = parse(os.path.join(SCENES, name + ".scene"))
    out = os.path.join(ns.out, settings["picture"])
    frames_dir = os.path.join(ns.work, "frames")
    os.makedirs(frames_dir, exist_ok=True)
    title, label = settings["title"], settings["label"] or settings["title"]
    if "transcript" in settings:
        with open(os.path.join(SCENES, settings["transcript"]), encoding="utf-8") as f:
            text = f.read()
        write(out, screens.render_text(text, title, label, cols=settings["size"][0]))
        return
    snaps = run_scene(name, settings, steps, ns)
    if not snaps:
        raise SceneError(f"{name}: no `snap` step")
    for i, (grid, caption, hint, _hold) in enumerate(snaps, 1):
        still = screens.render_still(grid, title, caption, hint, label)
        write(os.path.join(frames_dir, f"{name}-{i}.svg"), still)
    if len(snaps) == 1:
        grid, caption, hint, _hold = snaps[0]
        write(out, screens.render_still(grid, title, caption, hint, label))
    else:
        write(out, screens.render_animation(snaps, title, label, settings["hold"], settings["hold-last"]))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bin", required=True)
    ap.add_argument("--project", action="append", default=[])
    ap.add_argument("--work", required=True)
    ap.add_argument("--out", default=os.path.join(HERE, "..", "..", "docs", "img"))
    ap.add_argument("--only", nargs="*")
    ns = ap.parse_args()
    ns.bin = os.path.abspath(ns.bin)
    ns.work = os.path.abspath(ns.work)
    ns.out = os.path.abspath(ns.out)
    ns.projects = {}
    for p in ns.project:
        k, _, v = p.partition("=")
        ns.projects[k] = os.path.abspath(v)
    os.makedirs(ns.work, exist_ok=True)
    os.makedirs(ns.out, exist_ok=True)
    names = ns.only or sorted(f[:-6] for f in os.listdir(SCENES) if f.endswith(".scene"))
    failed = []
    for name in names:
        print(f"{name}:", flush=True)
        t = time.time()
        try:
            make(name, ns)
        except SceneError as e:
            print(f"  FAILED: {e}", file=sys.stderr, flush=True)
            failed.append(name)
            continue
        print(f"  done in {time.time() - t:.0f} s", flush=True)
    if failed:
        print(f"failed: {' '.join(failed)}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
