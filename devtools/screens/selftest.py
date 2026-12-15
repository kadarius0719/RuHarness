"""Self-test of the picture maker: no cockpit, no network.

Run: python3 -I devtools/screens/selftest.py   (prints "selftest: all N checks pass")

Feeds a hand-written byte stream through the screen, checks the cells and
their styles, renders a still, an animation and a transcript, and checks the
SVG: it parses as XML, has no script and no outside link, and a row of box
characters became lines.
"""
import os
import re
import sys
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True  # no __pycache__ beside the scripts
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make  # noqa: E402
import screens  # noqa: E402

checks = 0


def check(cond, what):
    global checks
    checks += 1
    if not cond:
        print(f"FAIL: {what}")
        sys.exit(1)


ESC = "\x1b"
stream = (
    f"left on the main screen{ESC}[?1049h{ESC}[2J{ESC}[H"            # alternate screen, cleared
    f"{ESC}[38;5;244m┌──────┐{ESC}[0m\r\n"                            # a box: 256-colour border
    f"{ESC}[38;5;244m│{ESC}[0m{ESC}[1;38;5;81mOK{ESC}[22;39m <&>{ESC}[38;5;244m│{ESC}[0m\r\n"
    f"{ESC}[38;5;244m└──────┘{ESC}[0m"
    f"{ESC}[4;1H{ESC}[7mrev{ESC}[27m {ESC}[91mred{ESC}[39m {ESC}[100mbg{ESC}[49m "
    f"{ESC}[38;2;255;175;0mrgb{ESC}[0m {ESC}[48;5;237mpanel{ESC}[0m"
    f"{ESC}[5;1H{ESC}[2;3;4mdim{ESC}[0m 漢é █▀"                  # dim italic underline, wide, combining
    f"{ESC}[6;21H0123456789"                                           # autowraps at column 24
    f"{ESC}]0;a title{ESC}\\"                                         # OSC: skipped
)
scr = screens.Screen(8, 24)
# Fed in two halves, split inside an escape, as a pty may deliver it.
raw = stream.encode()
scr.feed_bytes(raw[:37])
scr.feed_bytes(raw[37:])
g = scr.grid

check("left on the main" not in scr.text(), "the alternate screen starts cleared")
check(scr.text().splitlines()[0] == "┌──────┐", "the box's top row")
check(g[0][0][1][0] == 244, "a 38;5;n foreground")
ok = g[1][1]
check(ok[0] == "O" and ok[1][0] == 81 and ok[1][2] is True, "bold 256-colour text")
check(g[1][3][1][2] is False and g[1][3][1][0] is None, "22 and 39 end bold and colour")
check("".join(c[0] for c in g[1][4:7]) == "<&>", "plain text kept")
check(g[3][0][1][6] is True and g[3][3][1][6] is False, "reverse on and off")
check(g[3][4][1][0] == 9, "91 is bright red (index 9)")
check(g[3][8][1][1] == 8, "100 is a bright-black background (index 8)")
check(g[3][11][1][0] == "#ffaf00", "38;2;r;g;b kept as #rrggbb")
dim = g[4][0][1]
check(dim[3] and dim[4] and dim[5], "dim, italic, underline")
check(g[4][4][0] == "漢" and g[4][5][0] == "", "a wide character takes two cells")
check(g[4][6][0] == "é", "a combining mark joins the cell before it")
check(g[4][8][0] == "█" and g[4][9][0] == "▀", "block characters")
check("".join(c[0] for c in g[5][20:24]) == "0123" and "".join(c[0] for c in g[6][0:6]) == "456789",
      "autowrap at the right edge")
scr2 = screens.Screen(3, 20)
scr2.feed(f"{ESC}[48;5;237m{ESC}[2;1H{ESC}[K")
check(scr2.grid[1][5][1][1] == 237, "an erase takes the current background")
scr2.feed(f"{ESC}[?1049h{ESC}[?1049l")
check(scr2.grid[1][5][1][1] == 237, "leaving the alternate screen restores the main one")

check(screens.rgb(81, "") == "#5fd7ff", "xterm colour 81")
check(screens.rgb(237, "") == "#3a3a3a", "xterm grey 237")
check(screens.rgb(9, "") == "#ff0000", "xterm bright red")
fg, bg = screens.cell_colours((81, None, False, False, False, False, True))
check((fg, bg) == (screens.DEFAULT_BG, "#5fd7ff"), "reverse swaps the colours")


def parse_svg(svg, what):
    try:
        root = ET.fromstring(svg)
    except ET.ParseError as e:
        check(False, f"{what} parses as XML: {e}")
    check(root.tag == "{http://www.w3.org/2000/svg}svg", f"{what} is an SVG")
    check("<script" not in svg.lower(), f"{what} has no script")
    check(not re.search(r'href\s*=\s*"(?!#)', svg), f"{what} links nothing outside")
    check("foreignObject" not in svg, f"{what} has no foreignObject")
    vb = root.get("viewBox").split()
    check(root.get("width") == vb[2] and root.get("height") == vb[3], f"{what}: size matches viewBox")
    return root


svg = screens.render_still(scr.snapshot(), "a test", label="test")
root = parse_svg(svg, "the still")
ns = "{http://www.w3.org/2000/svg}"
texts = ["".join(t.itertext()) for t in root.iter(ns + "text")]
check(not any(ch in t for t in texts for ch in "┌─┐│└┘█▀"), "no box or block character left as text")
check("<&>" in "".join(texts) and "&lt;&amp;&gt;" in svg, "text escaped for XML")
# The box's top row: one horizontal line from the corner's middle to the
# other corner's middle, across all six cells between them.
y_top = screens.num(screens.TITLE_H + screens.PAD + screens.CH / 2)
x_a = screens.num(screens.PAD + screens.CW / 2)
x_b = screens.num(screens.PAD + 7 * screens.CW + screens.CW / 2)
paths = " ".join(p.get("d") for p in root.iter(ns + "path"))
check(f"M{x_a} {y_top}H{x_b}" in paths, "a row of box characters became one line")
for t in root.iter(ns + "text"):
    if t.get("textLength"):
        check(float(t.get("textLength")) > 0, "every run has a textLength")
check(all("textLength" in t.attrib and t.get("lengthAdjust") == "spacingAndGlyphs"
          for t in root.iter(ns + "text") if t.get("class", "").startswith("c")),
      "every cell run is placed with an exact length, glyphs and spacing adjusted")
rects = [r for r in root.iter(ns + "rect") if r.get("fill") == "#3a3a3a"]
check(any(abs(float(r.get("width")) - 5 * screens.CW) < 0.01 for r in rects), "a background run is one rectangle")

anim = screens.render_animation([(scr.snapshot(), "1 · one", None, None),
                                 (scr.snapshot(), "2 · two", "Space", None)],
                                "a test", "test", hold=2.0, hold_last=4.0)
parse_svg(anim, "the animation")
check("@keyframes k0" in anim and "@keyframes k1" in anim, "one keyframes rule per frame")
check("animation-duration:6s" in anim, "holds add up (2 + 4 s)")
check("2 · two" in anim and ">Space<" in anim, "captions and the key hint")

text = "$ make\n+ same output\n~ a note\n\tindented"
tgrid = screens.transcript_grid(text)
check(tgrid[0][0][0] == "$" and tgrid[0][2][1][2] is True, "a command is bold")
check(tgrid[3][8][0] == "i", "a tab stops at column 8")
parse_svg(screens.render_text(text, "t", "t"), "the transcript")

try:
    make.check_private("a path " + os.path.expanduser("~") + "/x", "test")
    check(False, "the privacy guard refuses the home folder")
except make.SceneError:
    check(True, "the privacy guard refuses the home folder")

print(f"selftest: all {checks} checks pass")
