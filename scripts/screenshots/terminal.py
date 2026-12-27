"""Runs SQLN in a pseudo-terminal and draws the screen of that terminal into a PNG file."""

import copy
import fcntl
import hashlib
import os
import pty
import re
import select
import signal
import struct
import termios
import time
from pathlib import Path

import pyte
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont, PngImagePlugin

SIZE = 26
LINE = 34
PAD = 16
BACKGROUND = (27, 29, 35)
FOREGROUND = (170, 176, 190)
NAMED = dict(
    black="000000", red="cd3131", green="0dbc79", brown="e5e510",
    blue="2472c8", magenta="bc3fbc", cyan="11a8cd", white="e5e5e5",
)
KEYS = dict(
    enter="\r", esc="\x1b", tab="\t", backtab="\x1b[Z", up="\x1b[A", down="\x1b[B",
    right="\x1b[C", left="\x1b[D", f1="\x1bOP", f2="\x1bOQ", f5="\x1b[15~",
    ctrl_space="\x00",
)
# Texts that change with the clock. Each image shows the fixed text, so a new run changes
# only the images of the screens that changed. A fixed text has the length of the match.
CLOCK = (
    # The duration of a run, such as 0.005s.
    (re.compile(r"\d+\.\d{3}s"), lambda found: re.sub(r"\d", "0", found[0])[:-2] + "1s"),
    # The duration of a message, such as 0.124 ms.
    (re.compile(r"\d+\.\d+ ms"), lambda found: re.sub(r"\d", "0", found[0])),
    # The date and time in the name of an export file.
    (re.compile(r"\d{4}-\d{2}-\d{2}-\d{4}(?=\.)"), lambda found: "2026-01-01-1200"),
    # The timestamp of a Kafka message, which the broker sets at the arrival.
    (re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z"),
     lambda found: "2026-01-01T00:00:00.000Z"),
    # The port of a local fixture, such as the AI completion server.
    (re.compile(r"127\.0\.0\.1:\d+"), lambda found: "127.0.0.1:45583"),
    # The age of a time cell, with the spaces before it, because its length changes.
    (re.compile(r" *\d+ \w+ ago(?= · no zone)"), lambda found: "12 mo ago".rjust(len(found[0]))),
    # The short identifier of an MCP session, and the age of its request.
    (re.compile(r"\b[0-9a-f]{8}(?= · requested|\])"), lambda found: "4f2a9c1e"),
    (re.compile(r"requested \d+s ago *"), lambda found: "requested 2s ago".ljust(len(found[0]))),
    # The working folder of a scenario, so no image shows a home path.
    (re.compile(r"/[\w.@~-]+(?:/[\w.@~-]+)*/target/screenshots/work/[^/\s]+/demo"),
     lambda found: "/path/to/project"),
)
# A screen is complete when SQLN writes nothing for this time. The time is longer than
# the 400 ms after which the editor shows a syntax warning.
QUIET = 0.6
# The time between two keys. SQLN must read an Esc alone, not as a part of the next key.
KEY_QUIET = 0.15
# The longest wait for a text or for a complete screen.
LIMIT = 20
MAIN_FONT = "JetBrainsMonoNLNerdFontMono-{}.ttf"
# The folders of the main font, in order. SCREENSHOT_FONT_DIR comes first when set.
MAIN_FONT_DIRS = ("~/Library/Fonts", "~/.local/share/fonts", "~/.fonts", "/usr/share/fonts")
# Fonts for the symbols that the main font does not have: the fonts of macOS, then the
# fonts of Linux. A missing one is skipped. SCREENSHOT_OTHER_FONTS replaces the list with
# paths separated by ":".
OTHER_FONTS = (
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Supplemental/STIXTwoMath.otf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansSymbols-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansMath-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMath-Regular.ttf",
)


def load(path):
    """Returns the font and the characters that it has."""
    if not os.path.exists(path):
        raise SystemExit(f"The font {path} is missing. See scripts/screenshots/README.md.")
    return ImageFont.truetype(path, SIZE), TTFont(path, fontNumber=0, lazy=True).getBestCmap()


def main_font(style):
    """Returns the path of a style of the main font: the first folder that has it, at any
    depth."""
    name = MAIN_FONT.format(style)
    folders = [os.environ.get("SCREENSHOT_FONT_DIR", ""), *MAIN_FONT_DIRS]
    for folder in filter(None, folders):
        folder = os.path.expanduser(folder)
        if os.path.exists(os.path.join(folder, name)):
            return os.path.join(folder, name)
        for root, _, files in os.walk(folder):
            if name in files:
                return os.path.join(root, name)
    raise SystemExit(
        f"The font {name} is in none of {', '.join(filter(None, folders))}. "
        "See scripts/screenshots/README.md."
    )


def other_fonts():
    """Returns the paths of the fonts for the other symbols that exist."""
    chosen = os.environ.get("SCREENSHOT_OTHER_FONTS")
    paths = chosen.split(":") if chosen else OTHER_FONTS
    return [path for path in paths if path and (chosen or os.path.exists(path))]


class Painter:
    def __init__(self):
        self.regular = load(main_font("Regular"))
        self.bold = load(main_font("Bold"))
        self.others = [load(path) for path in other_fonts()]
        self.width = int(round(self.regular[0].getlength("M")))

    def font(self, glyph, bold):
        first = self.bold if bold else self.regular
        for font, characters in [first, *self.others]:
            if ord(glyph[0]) in characters:
                return font
        raise SystemExit(
            f"No font has the character U+{ord(glyph[0]):04X}. "
            "Add a font with SCREENSHOT_OTHER_FONTS. See scripts/screenshots/README.md."
        )

    def draw(self, screen, path):
        size = (screen.columns * self.width + 2 * PAD, screen.lines * LINE + 2 * PAD)
        image = Image.new("RGB", size, BACKGROUND)
        draw = ImageDraw.Draw(image)
        for row in range(screen.lines):
            for column in range(screen.columns):
                cell = screen.buffer[row][column]
                fg, bg = color(cell.fg, FOREGROUND), color(cell.bg, BACKGROUND)
                if cell.reverse:
                    fg, bg = bg, fg
                x, y = PAD + column * self.width, PAD + row * LINE
                right, bottom = x + self.width - 1, y + LINE - 1
                draw.rectangle([x, y, right, bottom], fill=bg)
                glyph = cell.data
                # Lines fill the whole cell, so a border has no gaps.
                if glyph in ("│", "┃"):
                    middle = x + self.width // 2
                    draw.rectangle([middle - 1, y, middle, bottom], fill=fg)
                    continue
                if glyph == "─":
                    draw.rectangle([x, y + LINE // 2 - 1, right, y + LINE // 2], fill=fg)
                    continue
                if glyph.strip():
                    draw.text((x, y + 2), glyph, font=self.font(glyph, cell.bold), fill=fg)
                if cell.underscore:
                    draw.line([x, bottom - 3, right, bottom - 3], fill=fg, width=2)
        info = PngImagePlugin.PngInfo()
        info.add_text(SIGNATURE, signature(screen))
        image.quantize(256).save(path, optimize=True, pnginfo=info)


# The PNG text key of the screen signature.
SIGNATURE = "sqln-screen"


def signature(screen):
    """Returns a hash of the cells of the screen: their text, colors, and styles. Two
    systems with other fonts draw the same screen with other pixels, and the same hash."""
    digest = hashlib.sha256(f"{screen.columns}x{screen.lines}".encode())
    for row in range(screen.lines):
        for column in range(screen.columns):
            cell = screen.buffer[row][column]
            fields = (cell.data, cell.fg, cell.bg, cell.bold, cell.reverse, cell.underscore)
            digest.update(repr(fields).encode())
    return digest.hexdigest()


def screen_of(path):
    """Returns the screen signature of an image, or None for an image without one."""
    with Image.open(path) as image:
        return image.text.get(SIGNATURE) if hasattr(image, "text") else None


def fix_clock(screen):
    """Returns a copy of the screen with fixed texts in place of those of `CLOCK`.

    The screen itself stays as it is: SQLN draws only the cells that it changes, so a
    fixed text would stay on the next screens.
    """
    screen = copy.copy(screen)
    screen.buffer = {row: copy.copy(screen.buffer[row]) for row in range(screen.lines)}
    for row in range(screen.lines):
        cells = screen.buffer[row]
        for pattern, fixed in CLOCK:
            # One character for each cell, so a position of the text is a column.
            # The line reads the cells again, because a fix can change their length.
            line = "".join(cells[column].data[:1] or " " for column in range(screen.columns))
            for found in pattern.finditer(line):
                text = fixed(found)
                for column, character in enumerate(text, found.start()):
                    cells[column] = cells[column]._replace(data=character)
                # A fix that is shorter than the match leaves the old cells behind.
                for column in range(found.start() + len(text), found.end()):
                    cells[column] = cells[column]._replace(data=" ")
    return screen


def color(value, default):
    if value == "default":
        return default
    value = NAMED.get(value, value)
    try:
        return tuple(int(value[i : i + 2], 16) for i in (0, 2, 4))
    except ValueError:
        return default


class Terminal:
    """One run of SQLN in `folder`, with `env` as its whole environment.

    `command` runs a command without the interface instead: the arguments of SQLN after
    a shell prompt that shows the command line. The process ends, and `read` returns
    false after that.
    """

    # The name of the last image of the process, for the message of a failure.
    last_shot = None

    def __init__(self, binary, folder, env, painter, output, rows, columns, command=None):
        self.painter, self.output = painter, output
        self.ended = False
        self.screen = pyte.Screen(columns, rows)
        self.stream = pyte.ByteStream(self.screen)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            # The size before the exec, so SQLN reads the final size at its start.
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
            os.chdir(folder)
            if command:
                line = " ".join(["sqln", *command])
                os.execve(
                    "/bin/sh",
                    ["sh", "-c", 'echo "$ ' + line + '"; exec "$@"', "sh",
                     str(binary), *command],
                    env,
                )
            os.execve(binary, [str(binary)], env)
        self.screen.write_process_input = lambda data: os.write(self.fd, data.encode())
        if not command:
            self.until("EXPLORER")

    def read(self, seconds):
        """Reads the output of SQLN for `seconds` at most. Returns false without output."""
        if self.ended:
            return False
        ready, _, _ = select.select([self.fd], [], [], seconds)
        if not ready:
            return False
        try:
            data = os.read(self.fd, 65536)
        except OSError:
            data = b""
        # SQLN asks for the device attributes of the terminal.
        if b"\x1b[c" in data:
            os.write(self.fd, b"\x1b[?62;c")
        if data:
            self.stream.feed(data)
            return True
        self.ended = True
        return False

    def settle(self, quiet=QUIET):
        """Waits until SQLN writes nothing for `quiet` seconds."""
        end = time.time() + LIMIT
        while self.read(quiet):
            if time.time() > end:
                self.fail(f"The screen still changes after {LIMIT} seconds.")

    def until(self, text, *, quiet=True):
        """Waits for `text`. Also waits for a quiet screen by default."""
        end = time.time() + LIMIT
        while text not in self.text():
            if time.time() > end:
                self.fail(f"The screen does not show {text!r}.")
            self.read(0.05)
        if quiet:
            self.settle()

    def fail(self, reason):
        raise SystemExit(f"{reason}\n{self.text()}")

    def key(self, *keys, quiet=True):
        """Sends each key: a name of `KEYS`, `^x` for Ctrl+X, or one character."""
        for index, key in enumerate(keys):
            if len(key) == 2 and key.startswith("^"):
                text = chr(ord(key[1].lower()) - 96)
            else:
                text = KEYS.get(key, key)
            os.write(self.fd, text.encode())
            if quiet or index + 1 < len(keys):
                self.settle(KEY_QUIET)
        if quiet:
            self.settle()

    def paste(self, text):
        text = text.replace("\n", "\r")
        os.write(self.fd, f"\x1b[200~{text}\x1b[201~".encode())
        self.settle()

    def text(self):
        return "\n".join(self.screen.display)

    def shot(self, name, expect, *, quiet=True):
        """Writes `name`.png when the screen shows `expect`."""
        self.until(expect, quiet=quiet)
        self.painter.draw(fix_clock(self.screen), Path(self.output) / f"{name}.png")
        Terminal.last_shot = name
        print(name, flush=True)

    def close(self):
        if not self.ended:
            os.kill(self.pid, signal.SIGKILL)
        # First the terminal: on macOS, a process with output that nobody read cannot end.
        os.close(self.fd)
        os.waitpid(self.pid, 0)
