"""The picture maker's library: a terminal screen with every cell's style, a
driver that runs the cockpit in a pty, and the SVG renderers.

Plain Python 3 standard library. Three parts:

- Screen: a small VT interpreter. Every cell keeps its character and its full
  style (foreground, background, bold, dim, italic, underline, reverse). It
  follows devtools/cockpit-drive/cockpit.py's rules for characters (the same
  width function: wide characters take two cells, the second one empty) and
  adds what that driver does not need: autowrap, the alternate screen,
  scrolling, saved cursors, and combining marks kept on the cell before them
  (cockpit.py drops them).
- Cockpit: runs a program in a pty of a given size, feeds its output to a
  Screen, sends keys, and waits for text or for the screen to settle.
- render_still / render_animation / render_text: SVG in a terminal window.
  Columns line up whatever the viewer's monospace font: every run of text is
  placed at its cell and given an exact textLength. Box-drawing characters are
  drawn as lines meeting at cell edges, block characters as rectangles.
"""
import codecs
import fcntl
import os
import pty
import select
import signal
import struct
import termios
import time
import unicodedata

# ---------------------------------------------------------------- the screen

# A style: (fg, bg, bold, dim, italic, underline, reverse). A colour is None
# (the terminal's default), an int 0-255 (the 256-colour table) or "#rrggbb".
PLAIN = (None, None, False, False, False, False, False)


def width(ch):
    """Cells a character takes: cockpit.py's rule (combining 0, wide 2)."""
    if unicodedata.combining(ch):
        return 0
    return 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1


def _colour_args(parts, i):
    """A 38/48 colour starting at parts[i] (the 38 or 48); (colour, next i)."""
    if i + 1 < len(parts) and parts[i + 1] == "5" and i + 2 < len(parts):
        try:
            return int(parts[i + 2]) & 255, i + 3
        except ValueError:
            return None, i + 3
    if i + 1 < len(parts) and parts[i + 1] == "2" and i + 4 < len(parts):
        try:
            r, g, b = (int(x or 0) & 255 for x in parts[i + 2:i + 5])
        except ValueError:
            return None, i + 5
        return f"#{r:02x}{g:02x}{b:02x}", i + 5
    return None, len(parts)


class Screen:
    """A grid of cells, each [char, style]; fed text with escapes."""

    def __init__(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.main = self._blank_grid()
        self.alt = None
        self.grid = self.main
        self.r = self.c = 0
        self.wrap_next = False
        self.style = list(PLAIN)
        self.saved = (0, 0, tuple(PLAIN))
        self.top, self.bottom = 0, rows - 1
        self.pending = ""
        self.answers = []  # bytes the terminal owes the program (cursor reports)
        self.decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")

    # -- grid helpers
    def _blank_row(self, style=PLAIN):
        bg = style[1]
        return [[" ", (None, bg, False, False, False, False, False)] for _ in range(self.cols)]

    def _blank_grid(self):
        return [self._blank_row() for _ in range(self.rows)]

    def _erase(self, y, x0, x1):
        bg = self.style[1]
        for x in range(max(x0, 0), min(x1, self.cols)):
            self.grid[y][x] = [" ", (None, bg, False, False, False, False, False)]

    def _scroll_up(self, n=1):
        for _ in range(n):
            del self.grid[self.top]
            self.grid.insert(self.bottom, self._blank_row(tuple(self.style)))

    def _scroll_down(self, n=1):
        for _ in range(n):
            del self.grid[self.bottom]
            self.grid.insert(self.top, self._blank_row(tuple(self.style)))

    def _newline(self):
        if self.r == self.bottom:
            self._scroll_up()
        else:
            self.r = min(self.r + 1, self.rows - 1)

    # -- public
    def feed_bytes(self, data):
        self.feed(self.decoder.decode(data))

    def feed(self, text):
        self.pending = self._feed(self.pending + text)

    def text(self):
        """The screen as plain lines (no trailing spaces)."""
        return "\n".join("".join(ch for ch, _ in row).rstrip() for row in self.grid)

    def snapshot(self):
        """A copy of the cells: rows of (char, style)."""
        return [[(ch, st) for ch, st in row] for row in self.grid]

    # -- the interpreter
    def _sgr(self, params):
        parts = params.replace(":", ";").split(";") if params else ["0"]
        s = self.style
        i = 0
        while i < len(parts):
            p = parts[i] or "0"
            if p in ("38", "48", "58"):
                col, i = _colour_args(parts, i)
                if p == "38":
                    s[0] = col
                elif p == "48":
                    s[1] = col
                continue
            try:
                n = int(p)
            except ValueError:
                i += 1
                continue
            if n == 0:
                s[:] = list(PLAIN)
            elif n == 1:
                s[2] = True
            elif n == 2:
                s[3] = True
            elif n == 3:
                s[4] = True
            elif n in (4, 21):
                s[5] = True
            elif n == 7:
                s[6] = True
            elif n == 22:
                s[2] = s[3] = False
            elif n == 23:
                s[4] = False
            elif n == 24:
                s[5] = False
            elif n == 27:
                s[6] = False
            elif 30 <= n <= 37:
                s[0] = n - 30
            elif n == 39:
                s[0] = None
            elif 40 <= n <= 47:
                s[1] = n - 40
            elif n == 49:
                s[1] = None
            elif 90 <= n <= 97:
                s[0] = n - 90 + 8
            elif 100 <= n <= 107:
                s[1] = n - 100 + 8
            i += 1

    def _private_mode(self, params, on):
        for p in params.lstrip("?").split(";"):
            if p in ("1049", "1047", "47"):
                if on and self.alt is None:
                    if p == "1049":
                        self.saved = (self.r, self.c, tuple(self.style))
                    self.alt = self._blank_grid()
                    self.grid = self.alt
                elif not on and self.alt is not None:
                    self.alt = None
                    self.grid = self.main
                    if p == "1049":
                        self.r, self.c, st = self.saved
                        self.style = list(st)

    def _csi(self, params, fin):
        if params.startswith("?"):
            if fin in "hl":
                self._private_mode(params, fin == "h")
            return
        if params[:1] in (">", "<", "=") or fin in "qp":
            return
        nums = [int(x) if x.isdigit() else 0 for x in params.split(";")] if params else []

        def num(k, d):
            return nums[k] if k < len(nums) and nums[k] > 0 else d
        rows, cols = self.rows, self.cols
        if fin != "m":
            self.wrap_next = False
        if fin in "Hf":
            self.r = min(num(0, 1) - 1, rows - 1)
            self.c = min(num(1, 1) - 1, cols - 1)
        elif fin == "A":
            self.r = max(self.r - num(0, 1), 0)
        elif fin in "Be":
            self.r = min(self.r + num(0, 1), rows - 1)
        elif fin in "Ca":
            self.c = min(self.c + num(0, 1), cols - 1)
        elif fin == "D":
            self.c = max(self.c - num(0, 1), 0)
        elif fin == "E":
            self.r, self.c = min(self.r + num(0, 1), rows - 1), 0
        elif fin == "F":
            self.r, self.c = max(self.r - num(0, 1), 0), 0
        elif fin in "G`":
            self.c = min(num(0, 1) - 1, cols - 1)
        elif fin == "d":
            self.r = min(num(0, 1) - 1, rows - 1)
        elif fin == "J":
            mode = nums[0] if nums else 0
            if mode in (2, 3):
                for y in range(rows):
                    self._erase(y, 0, cols)
            elif mode == 0:
                self._erase(self.r, self.c, cols)
                for y in range(self.r + 1, rows):
                    self._erase(y, 0, cols)
            elif mode == 1:
                for y in range(self.r):
                    self._erase(y, 0, cols)
                self._erase(self.r, 0, self.c + 1)
        elif fin == "K":
            mode = nums[0] if nums else 0
            if mode == 0:
                self._erase(self.r, self.c, cols)
            elif mode == 1:
                self._erase(self.r, 0, self.c + 1)
            else:
                self._erase(self.r, 0, cols)
        elif fin == "X":
            self._erase(self.r, self.c, self.c + num(0, 1))
        elif fin == "@":
            row = self.grid[self.r]
            for _ in range(num(0, 1)):
                row.insert(self.c, [" ", (None, self.style[1], False, False, False, False, False)])
                row.pop()
        elif fin == "P":
            row = self.grid[self.r]
            for _ in range(num(0, 1)):
                if self.c < len(row):
                    row.pop(self.c)
                    row.append([" ", (None, self.style[1], False, False, False, False, False)])
        elif fin in "LM" and self.top <= self.r <= self.bottom:
            old_top = self.top
            self.top = self.r
            (self._scroll_down if fin == "L" else self._scroll_up)(num(0, 1))
            self.top = old_top
        elif fin == "S":
            self._scroll_up(num(0, 1))
        elif fin == "T":
            self._scroll_down(num(0, 1))
        elif fin == "r":
            self.top = num(0, 1) - 1
            self.bottom = min(num(1, rows), rows) - 1
            self.r = self.c = 0
        elif fin == "m":
            self._sgr(params)
        elif fin == "n" and nums[:1] == [6]:
            self.answers.append(f"\x1b[{self.r + 1};{self.c + 1}R".encode())
        elif fin == "s":
            self.saved = (self.r, self.c, tuple(self.style))
        elif fin == "u":
            self.r, self.c, st = self.saved
            self.style = list(st)

    def _put(self, ch):
        w = width(ch)
        if w == 0:
            # A combining mark joins the character before it.
            x = self.c - 1 if not self.wrap_next else self.c
            y = self.r
            while x > 0 and self.grid[y][x][0] == "":
                x -= 1
            if 0 <= x < self.cols:
                self.grid[y][x][0] += ch
            return
        if self.wrap_next or (w == 2 and self.c == self.cols - 1):
            self.wrap_next = False
            self.c = 0
            self._newline()
        st = tuple(self.style)
        self.grid[self.r][self.c] = [ch, st]
        if w == 2 and self.c + 1 < self.cols:
            self.grid[self.r][self.c + 1] = ["", st]
        if self.c + w >= self.cols:
            self.c = self.cols - 1
            self.wrap_next = True
        else:
            self.c += w

    def _feed(self, text):
        i, n = 0, len(text)
        while i < n:
            ch = text[i]
            if ch == "\x1b":
                if i + 1 >= n:
                    return text[i:]
                nx = text[i + 1]
                if nx == "[":
                    j = i + 2
                    while j < n and not ("@" <= text[j] <= "~"):
                        j += 1
                    if j >= n:
                        return text[i:]
                    self._csi(text[i + 2:j], text[j])
                    i = j + 1
                    continue
                if nx in "]PX^_":
                    # OSC, DCS and the rest: skip to BEL or ST.
                    j = i + 2
                    while j < n and text[j] != "\x07" and not (
                            text[j] == "\x1b" and j + 1 < n and text[j + 1] == "\\"):
                        j += 1
                    if j >= n:
                        return text[i:]
                    i = j + (1 if text[j] == "\x07" else 2)
                    continue
                if nx in "()*+#":
                    if i + 2 >= n:
                        return text[i:]
                    i += 3
                    continue
                if nx == "7":
                    self.saved = (self.r, self.c, tuple(self.style))
                elif nx == "8":
                    self.r, self.c, st = self.saved
                    self.style = list(st)
                elif nx == "M":
                    if self.r == self.top:
                        self._scroll_down()
                    else:
                        self.r = max(self.r - 1, 0)
                elif nx == "D":
                    self._newline()
                elif nx == "E":
                    self.c = 0
                    self._newline()
                elif nx == "c":
                    self.__init__(self.rows, self.cols)
                i += 2
                continue
            if ch == "\r":
                self.c = 0
                self.wrap_next = False
            elif ch in "\n\x0b\x0c":
                self.wrap_next = False
                self._newline()
            elif ch == "\b":
                self.wrap_next = False
                self.c = max(self.c - 1, 0)
            elif ch == "\t":
                self.c = min((self.c // 8 + 1) * 8, self.cols - 1)
            elif ord(ch) < 32 or ord(ch) == 127:
                pass
            else:
                self._put(ch)
            i += 1
        return ""


# ---------------------------------------------------------------- the driver

KEYS = {
    "Up": b"\x1b[A", "Down": b"\x1b[B", "Right": b"\x1b[C", "Left": b"\x1b[D",
    "Enter": b"\r", "Tab": b"\t", "BackTab": b"\x1b[Z", "Esc": b"\x1b",
    "Backspace": b"\x7f", "PageDown": b"\x1b[6~", "PageUp": b"\x1b[5~",
    "Home": b"\x1b[H", "End": b"\x1b[F", "Space": b" ",
}


class Cockpit:
    """A program in a pty of rows x cols, its output on a Screen."""

    def __init__(self, argv, rows, cols, cwd, env, raw_path=None):
        self.screen = Screen(rows, cols)
        self.raw = open(raw_path, "ab") if raw_path else None
        self.alive = True
        pid, fd = pty.fork()
        if pid == 0:
            try:
                os.chdir(cwd)
                os.execvpe(argv[0], argv, env)
            finally:
                os._exit(127)
        self.pid, self.fd = pid, fd
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.changed_at = time.time()

    def pump(self, seconds):
        """Read output for up to `seconds`; True when anything came."""
        end = time.time() + seconds
        got = False
        while self.alive:
            left = end - time.time()
            if left <= 0:
                break
            ready, _, _ = select.select([self.fd], [], [], left)
            if not ready:
                break
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                data = b""
            if not data:
                self.alive = False
                break
            if self.raw:
                self.raw.write(data)
            self.screen.feed_bytes(data)
            for a in self.screen.answers:
                os.write(self.fd, a)
            self.screen.answers.clear()
            self.changed_at = time.time()
            got = True
        return got

    def settle(self, quiet=0.8, timeout=30.0):
        """Wait until nothing has come for `quiet` seconds."""
        end = time.time() + timeout
        while time.time() < end and self.alive:
            self.pump(0.1)
            if time.time() - self.changed_at >= quiet:
                return True
        return not self.alive

    def wait(self, texts=(), gone=(), timeout=30.0, quiet=0.8):
        """Wait until every text is on screen and none of `gone` is, then
        settle. False on a timeout."""
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.1)
            screen = self.screen.text()
            if all(t in screen for t in texts) and not any(g in screen for g in gone):
                self.settle(quiet, max(end - time.time(), quiet + 1))
                screen = self.screen.text()
                if all(t in screen for t in texts) and not any(g in screen for g in gone):
                    return True
            if not self.alive:
                break
        return False

    def send(self, data):
        if self.alive:
            os.write(self.fd, data)

    def key(self, name, times=1):
        seq = KEYS.get(name, name.encode())
        for _ in range(times):
            self.send(seq)
            self.pump(0.08)

    def type(self, text):
        self.send(text.encode())
        self.pump(0.05)

    def close(self):
        if self.alive:
            try:
                os.kill(self.pid, signal.SIGHUP)
            except ProcessLookupError:
                pass
            end = time.time() + 5
            while self.alive and time.time() < end:
                self.pump(0.1)
        try:
            os.close(self.fd)
        except OSError:
            pass
        for _ in range(50):
            try:
                done, _ = os.waitpid(self.pid, os.WNOHANG)
            except ChildProcessError:
                break
            if done:
                break
            time.sleep(0.1)
        else:
            try:
                os.kill(self.pid, signal.SIGKILL)
                os.waitpid(self.pid, 0)
            except (ProcessLookupError, ChildProcessError):
                pass
        if self.raw:
            self.raw.close()


# ---------------------------------------------------------------- colours

# The cockpit's dark theme was designed against a #1e1e1e page
# (crates/harness-tui/src/theme.rs, Theme::backgrounds); its text has no
# colour of its own, so the terminal's foreground: a light grey.
DEFAULT_FG = "#d0d0d0"
DEFAULT_BG = "#1e1e1e"
_BASE16 = ["#000000", "#cd0000", "#00cd00", "#cdcd00", "#0000ee", "#cd00cd", "#00cdcd", "#e5e5e5",
           "#7f7f7f", "#ff0000", "#00ff00", "#ffff00", "#5c5cff", "#ff00ff", "#00ffff", "#ffffff"]
_LEVELS = [0, 95, 135, 175, 215, 255]


def rgb(colour, default):
    """A colour as #rrggbb: the xterm 256-colour table for an index."""
    if colour is None:
        return default
    if isinstance(colour, str):
        return colour
    n = colour
    if n < 16:
        return _BASE16[n]
    if n < 232:
        n -= 16
        return "#%02x%02x%02x" % (_LEVELS[n // 36], _LEVELS[n // 6 % 6], _LEVELS[n % 6])
    g = 8 + 10 * (n - 232)
    return "#%02x%02x%02x" % (g, g, g)


def cell_colours(style):
    """(fg, bg) as #rrggbb after reverse video; bg None when the page's."""
    fg, bg, *_rest, reverse = style
    if reverse:
        return rgb(bg, DEFAULT_BG), rgb(fg, DEFAULT_FG)
    return rgb(fg, DEFAULT_FG), (None if bg is None else rgb(bg, DEFAULT_BG))


# ---------------------------------------------------------------- box drawing

# Arms (up, right, down, left) of each box-drawing shape, in the same order
# in every weight: ─ │ ┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼ ╴ ╵ ╶ ╷
_SHAPES = [(0, 1, 0, 1), (1, 0, 1, 0), (0, 1, 1, 0), (0, 0, 1, 1), (1, 1, 0, 0), (1, 0, 0, 1),
           (1, 1, 1, 0), (1, 0, 1, 1), (0, 1, 1, 1), (1, 1, 0, 1), (1, 1, 1, 1),
           (0, 0, 0, 1), (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0)]
BOX = {}
for _weight, _chars in ((1, "─│┌┐└┘├┤┬┴┼╴╵╶╷"), (2, "━┃┏┓┗┛┣┫┳┻╋╸╹╺╻"), (3, "═║╔╗╚╝╠╣╦╩╬")):
    for _ch, _arms in zip(_chars, _SHAPES):
        BOX[_ch] = tuple(a * _weight for a in _arms)
# Rounded corners: light arms, drawn with an arc.
ARCS = {"╭": (0, 1, 1, 0), "╮": (0, 0, 1, 1), "╯": (1, 0, 0, 1), "╰": (1, 1, 0, 0)}

# Block characters: rectangles (x, y, w, h) in eighths of a cell, and an
# opacity for the shades.
BLOCKS = {"█": [(0, 0, 8, 8)], "▀": [(0, 0, 8, 4)], "▔": [(0, 0, 8, 1)], "▕": [(7, 0, 1, 8)],
          "▐": [(4, 0, 4, 8)],
          "▖": [(0, 4, 4, 4)], "▗": [(4, 4, 4, 4)], "▘": [(0, 0, 4, 4)], "▝": [(4, 0, 4, 4)],
          "▙": [(0, 0, 4, 8), (4, 4, 4, 4)], "▚": [(0, 0, 4, 4), (4, 4, 4, 4)],
          "▛": [(0, 0, 8, 4), (0, 4, 4, 4)], "▜": [(0, 0, 8, 4), (4, 4, 4, 4)],
          "▞": [(4, 0, 4, 4), (0, 4, 4, 4)], "▟": [(4, 0, 4, 8), (0, 4, 4, 4)]}
for _i, _ch in enumerate("▁▂▃▄▅▆▇"):
    BLOCKS[_ch] = [(0, 8 - (_i + 1), 8, _i + 1)]
for _i, _ch in enumerate("▏▎▍▌▋▊▉"):
    BLOCKS[_ch] = [(0, 0, _i + 1, 8)]
SHADES = {"░": 0.25, "▒": 0.5, "▓": 0.75}

# ---------------------------------------------------------------- SVG

CW, CH = 8.4, 18.0          # a cell: 0.6em wide at 14px, 18px tall
FONT_SIZE = 14
PAD = 12                    # around the cells
TITLE_H = 30                # the window's title bar
CAPTION_H = 44              # the caption bar under the window
FONT = 'ui-monospace, SFMono-Regular, Menlo, Consolas, "DejaVu Sans Mono", monospace'
SANS = '-apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif'
CHROME = "#2d2d2d"          # the title and caption bars
EDGE = "#4a4a4a"
LINE_W = {1: 1.2, 2: 2.4}
DOUBLE_GAP = 1.6


def num(v):
    """A coordinate, short."""
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def esc(text):
    return (text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
            .replace('"', "&quot;"))


class _Classes:
    """CSS classes for the text styles, so each <text> says only a short name."""

    def __init__(self):
        self.fills = {}

    def fill(self, colour):
        if colour not in self.fills:
            self.fills[colour] = f"c{len(self.fills)}"
        return self.fills[colour]

    def css(self):
        out = [f".{name}{{fill:{colour}}}" for colour, name in self.fills.items()]
        out.append(".b{font-weight:700}.i{font-style:italic}.d{opacity:.6}")
        return "".join(out)


def _merge(segments):
    """Merge touching segments [(fixed, a, b)] on the same line."""
    out = []
    for fixed, a, b in sorted(segments):
        if out and out[-1][0] == fixed and a <= out[-1][2] + 0.01:
            out[-1][2] = max(out[-1][2], b)
        else:
            out.append([fixed, a, b])
    return out


def cells_svg(grid, x0, y0, classes):
    """The cells of one screen as SVG elements, its top-left at (x0, y0)."""
    rows = len(grid)
    parts = []
    # Backgrounds: one rectangle per run of the same colour.
    for y in range(rows):
        row = grid[y]
        x = 0
        while x < len(row):
            _fg, bg = cell_colours(row[x][1])
            start = x
            while x < len(row) and cell_colours(row[x][1])[1] == bg:
                x += 1
            if bg is not None:
                parts.append(f'<rect x="{num(x0 + start * CW)}" y="{num(y0 + y * CH)}" '
                             f'width="{num((x - start) * CW)}" height="{num(CH)}" fill="{bg}"/>')
    # Box lines and blocks.
    hseg, vseg, arcs, blocks = {}, {}, [], []
    for y in range(rows):
        for x, (ch, st) in enumerate(grid[y]):
            if ch in BOX or ch in ARCS or ch in BLOCKS or ch in SHADES:
                fg, _bg = cell_colours(st)
                left, top = x0 + x * CW, y0 + y * CH
                cx, cy = left + CW / 2, top + CH / 2
                if ch in BLOCKS:
                    for bx, by, bw, bh in BLOCKS[ch]:
                        blocks.append((fg, 1, left + bx * CW / 8, top + by * CH / 8, bw * CW / 8, bh * CH / 8))
                    continue
                if ch in SHADES:
                    blocks.append((fg, SHADES[ch], left, top, CW, CH))
                    continue
                if ch in ARCS:
                    arcs.append((fg, ch, left, top, cx, cy))
                    continue
                up, right, down, left_arm = BOX[ch]
                for weight, line, fixed, a, b in (
                        (right, hseg, cy, cx, left + CW), (left_arm, hseg, cy, left, cx),
                        (up, vseg, cx, top, cy), (down, vseg, cx, cy, top + CH)):
                    if not weight:
                        continue
                    if weight == 3:
                        for off in (-DOUBLE_GAP, DOUBLE_GAP):
                            line.setdefault((fg, 1), []).append((fixed + off, a, b))
                    else:
                        line.setdefault((fg, weight), []).append((fixed, a, b))
    paths = {}
    for (fg, weight), segs in hseg.items():
        paths.setdefault((fg, weight), []).extend(
            f"M{num(a)} {num(f)}H{num(b)}" for f, a, b in _merge(segs))
    for (fg, weight), segs in vseg.items():
        paths.setdefault((fg, weight), []).extend(
            f"M{num(f)} {num(a)}V{num(b)}" for f, a, b in _merge(segs))
    r = min(CW, CH) / 2
    for fg, ch, left, top, cx, cy in arcs:
        if ch == "╭":
            d = f"M{num(left + CW)} {num(cy)}H{num(cx + r)}A{num(r)} {num(r)} 0 0 0 {num(cx)} {num(cy + r)}V{num(top + CH)}"
        elif ch == "╮":
            d = f"M{num(left)} {num(cy)}H{num(cx - r)}A{num(r)} {num(r)} 0 0 1 {num(cx)} {num(cy + r)}V{num(top + CH)}"
        elif ch == "╯":
            d = f"M{num(left)} {num(cy)}H{num(cx - r)}A{num(r)} {num(r)} 0 0 0 {num(cx)} {num(cy - r)}V{num(top)}"
        else:
            d = f"M{num(left + CW)} {num(cy)}H{num(cx + r)}A{num(r)} {num(r)} 0 0 1 {num(cx)} {num(cy - r)}V{num(top)}"
        paths.setdefault((fg, 1), []).append(d)
    for (fg, weight), ds in paths.items():
        parts.append(f'<path d="{"".join(ds)}" stroke="{fg}" stroke-width="{num(LINE_W[weight])}" '
                     f'stroke-linecap="square" fill="none"/>')
    for fg, opacity, bx, by, bw, bh in blocks:
        op = "" if opacity == 1 else f' fill-opacity="{opacity}"'
        parts.append(f'<rect x="{num(bx)}" y="{num(by)}" width="{num(bw)}" height="{num(bh)}" fill="{fg}"{op}/>')
    # Text: runs of the same style; a symbol outside the usual fonts' range
    # stands alone, so a wider fallback glyph cannot push its neighbours.
    for y in range(rows):
        row = grid[y]
        baseline = y0 + y * CH + CH * 0.74
        runs = []  # [start, cells, text, key, alone]; text None: a drawn cell
        for x, (ch, st) in enumerate(row):
            last = runs[-1] if runs else None
            joins = last is not None and last[0] + last[1] == x
            if ch == "":
                # The second cell of a wide character: its run's.
                if joins:
                    last[1] += 1
                continue
            if ch in BOX or ch in ARCS or ch in BLOCKS or ch in SHADES:
                runs.append([x, 1, None, None, True])
                continue
            if ch == " ":
                if joins and last[2] is not None and not last[4]:
                    last[1] += 1
                    last[2] += " "
                continue
            fg, _bg = cell_colours(st)
            key = (fg, st[2], st[3], st[4], st[5])
            alone = ord(ch[0]) >= 0x2190
            if joins and last[2] is not None and not last[4] and not alone and last[3] == key:
                last[1] += 1
                last[2] += ch
            else:
                runs.append([x, 1, ch, key, alone])
        for run in runs:
            if run[2] is None:
                continue
            start, cells, text, key = run[0], run[1], run[2], run[3]
            stripped = text.rstrip(" ")
            cells -= len(text) - len(stripped)
            lead = len(stripped) - len(stripped.lstrip(" "))
            text, start, cells = stripped[lead:], start + lead, cells - lead
            if not text:
                continue
            fg, bold, dim, italic, underline = key
            cls = [classes.fill(fg)] + (["b"] if bold else []) + (["i"] if italic else []) + (["d"] if dim else [])
            x = x0 + start * CW
            parts.append(f'<text x="{num(x)}" y="{num(baseline)}" textLength="{num(cells * CW)}" '
                         f'lengthAdjust="spacingAndGlyphs" class="{" ".join(cls)}">{esc(text)}</text>')
            if underline:
                parts.append(f'<rect x="{num(x)}" y="{num(y0 + y * CH + CH - 3)}" width="{num(cells * CW)}" '
                             f'height="1" fill="{fg}"/>')
    return "\n".join(parts)


def _window(cols, rows, title, caption_bar):
    """The window's size and its chrome (drawn under the cells)."""
    w = cols * CW + 2 * PAD
    term_h = rows * CH + 2 * PAD
    h = TITLE_H + term_h + (CAPTION_H if caption_bar else 0)
    r = 10
    chrome = [
        f'<rect x="0.5" y="0.5" width="{num(w - 1)}" height="{num(h - 1)}" rx="{r}" fill="{CHROME}" stroke="{EDGE}"/>',
        f'<rect x="1" y="{TITLE_H}" width="{num(w - 2)}" height="{num(term_h)}" fill="{DEFAULT_BG}"/>',
    ]
    if not caption_bar:
        # Round the page's bottom corners: redraw them over the chrome.
        chrome[1] = (f'<path d="M1 {TITLE_H}H{num(w - 1)}V{num(h - r)}A{r - 1} {r - 1} 0 0 1 {num(w - r)} {num(h - 1)}'
                     f'H{r}A{r - 1} {r - 1} 0 0 1 1 {num(h - r)}Z" fill="{DEFAULT_BG}"/>')
    for i, colour in enumerate(("#ff5f57", "#febc2e", "#28c840")):
        chrome.append(f'<circle cx="{18 + i * 20}" cy="{TITLE_H / 2}" r="6" fill="{colour}"/>')
    chrome.append(f'<text x="{num(w / 2)}" y="{num(TITLE_H / 2 + 4.5)}" text-anchor="middle" '
                  f'class="s" font-size="13" fill="#a8a8a8">{esc(title)}</text>')
    return w, h, "\n".join(chrome)


def _svg(w, h, body, css, label):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {num(w)} {num(h)}" '
            f'width="{num(w)}" height="{num(h)}" role="img" aria-label="{esc(label)}" xml:space="preserve">\n'
            f'<style>text{{font-family:{FONT};font-size:{FONT_SIZE}px;white-space:pre}}.s{{font-family:{SANS}}}{css}</style>\n'
            f'{body}\n</svg>\n')


def _caption(w, y, caption, hint, index=None, total=None):
    """The caption bar's contents: words on the left, the key on the right,
    and a dot per frame."""
    out = []
    mid = y + CAPTION_H / 2
    out.append(f'<text x="{PAD + 4}" y="{num(mid + 5)}" class="s" font-size="15" '
               f'font-weight="600" fill="#e8e8e8" style="white-space:pre">{esc(caption)}</text>')
    right = w - PAD - 4
    if total:
        for i in range(total):
            cx = right - (total - 1 - i) * 12 - 3
            fill = "#5fd7ff" if i == index else "#5a5a5a"
            out.append(f'<circle cx="{num(cx)}" cy="{num(mid)}" r="3.5" fill="{fill}"/>')
        right -= total * 12 + 10
    if hint:
        kw = max(len(hint) * 7.4 + 14, 26)
        out.append(f'<rect x="{num(right - kw)}" y="{num(mid - 11)}" width="{num(kw)}" height="22" rx="5" '
                   f'fill="#1e1e1e" stroke="#6a6a6a"/>')
        out.append(f'<text x="{num(right - kw / 2)}" y="{num(mid + 4.5)}" text-anchor="middle" font-size="12.5" '
                   f'fill="#d0d0d0">{esc(hint)}</text>')
        out.append(f'<text x="{num(right - kw - 8)}" y="{num(mid + 4.5)}" text-anchor="end" class="s" '
                   f'font-size="12.5" fill="#9a9a9a">key</text>')
    return "\n".join(out)


def render_still(grid, title, caption=None, hint=None, label=None):
    """One screen as an SVG terminal window."""
    rows, cols = len(grid), len(grid[0])
    classes = _Classes()
    w, h, chrome = _window(cols, rows, title, caption is not None)
    body = [chrome, cells_svg(grid, PAD, TITLE_H + PAD, classes)]
    if caption is not None:
        body.append(_caption(w, h - CAPTION_H, caption, hint))
    return _svg(w, h, "\n".join(body), classes.css(), label or caption or title)


def render_animation(frames, title, label, hold=2.5, hold_last=None):
    """Several screens, shown in turn and looped by CSS keyframes.

    frames: [(grid, caption, hint, hold or None)], every grid the same size.
    A frame's own hold, else `hold` seconds; the last one `hold_last`, else
    twice `hold`.
    """
    rows, cols = len(frames[0][0]), len(frames[0][0][0])
    classes = _Classes()
    w, h, chrome = _window(cols, rows, title, True)
    holds = [f[3] or hold for f in frames]
    if frames[-1][3] is None:
        holds[-1] = hold_last or 2 * hold   # the last frame stays longer
    total = sum(holds)
    css = [f".fr{{opacity:0;animation-duration:{num(total)}s;animation-iteration-count:infinite;"
           f"animation-timing-function:steps(1,end)}}#fr0{{opacity:1}}"
           "@media (prefers-reduced-motion:reduce){.fr{animation:none}}"]
    groups = []
    at = 0.0
    n = len(frames)
    for i, (grid, caption, hint, _h) in enumerate(frames):
        s, e = at / total * 100, (at + holds[i]) / total * 100
        at += holds[i]
        if i == 0:
            keys = f"0%{{opacity:1}}{num(e)}%{{opacity:0}}100%{{opacity:0}}"
        elif i == n - 1:
            keys = f"0%{{opacity:0}}{num(s)}%{{opacity:1}}100%{{opacity:1}}"
        else:
            keys = f"0%{{opacity:0}}{num(s)}%{{opacity:1}}{num(e)}%{{opacity:0}}100%{{opacity:0}}"
        css.append(f"#fr{i}{{animation-name:k{i}}}@keyframes k{i}{{{keys}}}")
        inner = [f'<rect x="1" y="{TITLE_H}" width="{num(w - 2)}" height="{num(rows * CH + 2 * PAD)}" fill="{DEFAULT_BG}"/>',
                 cells_svg(grid, PAD, TITLE_H + PAD, classes),
                 _caption(w, h - CAPTION_H, caption, hint, i, n)]
        groups.append(f'<g id="fr{i}" class="fr">\n' + "\n".join(inner) + "\n</g>")
    return _svg(w, h, chrome + "\n" + "\n".join(groups), "".join(css) + classes.css(), label)


# Styles for the plain-text pictures (the dark theme's own colours).
PROMPT = (114, None, True, False, False, False, False)     # good: green
COMMAND = (None, None, True, False, False, False, False)
GOOD = (114, None, True, False, False, False, False)
NOTE = (250, None, False, False, True, False, False)        # muted, italic


def transcript_grid(text, cols=None, rows=None):
    """A transcript as cells. Each line: `$ command`, `+ a good result`,
    `~ a note` (muted: what was left out), else output as printed.
    Tabs stop every 8 columns."""
    lines = []
    for raw in text.splitlines():
        if raw.startswith("$ "):
            lines.append([("$ ", PROMPT), (raw[2:].expandtabs(8), COMMAND)])
        elif raw.startswith("+ "):
            lines.append([(raw[2:].expandtabs(8), GOOD)])
        elif raw.startswith("~ "):
            lines.append([(raw[2:].expandtabs(8), NOTE)])
        else:
            lines.append([(raw.expandtabs(8), PLAIN)])
    width_needed = max((sum(len(t) for t, _ in l) for l in lines), default=1)
    cols = cols or width_needed
    rows = rows or len(lines)
    grid = [[(" ", PLAIN) for _ in range(cols)] for _ in range(rows)]
    for y, parts in enumerate(lines[:rows]):
        x = 0
        for t, st in parts:
            for ch in t:
                if x < cols:
                    grid[y][x] = (ch, st)
                x += 1
    return grid


def render_text(text, title, label, cols=None):
    """A transcript as a still in the same window."""
    return render_still(transcript_grid(text, cols), title, label=label)
