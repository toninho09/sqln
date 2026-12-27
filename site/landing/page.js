// Plays the tapes of tapes.json: the recorded screens of real SQLN runs. A canvas draws the
// cells of each screen, so the text stays sharp and takes the colors of any theme.
// scripts/screenshots/tapes.py describes and writes the tapes.

const PRODUCTION_THEME = "ember";
const FADE = 450;
const CELL_RATIO = 0.6; // The advance of the font, in font sizes.
const LINE_RATIO = 1.32;
const SMALLEST_FONT = 10; // Below this size, a canvas shows a part of the screen.

const root = document.documentElement;
const still = matchMedia("(prefers-reduced-motion: reduce)");
const players = [];

/* Themes */

const picks = [...document.querySelectorAll("[data-pick]")];
const themes = picks.map((pick) => pick.dataset.pick);
let chosen = root.dataset.theme;
let forced = null;
let shown = chosen;
let before = chosen;
let fadeStart = -FADE;

function showTheme() {
  const next = forced ?? chosen;
  if (next === shown) return;
  before = shown;
  shown = next;
  fadeStart = still.matches ? -FADE : performance.now();
  root.dataset.theme = shown;
  for (const label of document.querySelectorAll("[data-theme-name]")) label.textContent = shown;
  for (const player of players) player.refresh();
}

function pickTheme(name) {
  chosen = name;
  forced = null;
  try {
    localStorage.setItem("sqln-theme", name);
  } catch {
    // The page works without storage: the choice lasts until a reload.
  }
  for (const pick of picks) pick.setAttribute("aria-pressed", String(pick.dataset.pick === name));
  showTheme();
}

function nextTheme() {
  pickTheme(themes[(themes.indexOf(chosen) + 1) % themes.length]);
}

/* Drawing */

function channels(hex) {
  return [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16));
}

/** The text and background colors of each style of a tape, in the middle of a fade too. */
function palette(tape, now) {
  const share = Math.min(1, (now - fadeStart) / FADE);
  const of = (theme) => (tape.colors[theme] ??= readColors(tape, theme));
  const to = of(shown);
  if (share >= 1) return to.css;
  const from = of(before);
  return to.raw.map((pair, style) =>
    pair.map((color, side) => {
      const mixed = color.map((value, i) => {
        const old = from.raw[style][side][i];
        return Math.round(old + (value - old) * share);
      });
      return `rgb(${mixed})`;
    }),
  );
}

function readColors(tape, theme) {
  const packed = tape.themes[theme] ?? Object.values(tape.themes)[0];
  const raw = [];
  for (let at = 0; at < packed.length; at += 12) {
    raw.push([channels(packed.slice(at, at + 6)), channels(packed.slice(at + 6, at + 12))]);
  }
  return { raw, css: raw.map((pair) => pair.map((color) => `rgb(${color})`)) };
}

const PLAIN = /[ -~\u00a0-\u00ff]+|[^ -~\u00a0-\u00ff]/gu;
const LINES = { "─": "lr", "│": "ud", "┌": "rd", "┐": "ld", "└": "ru", "┘": "lu",
  "├": "udr", "┤": "udl", "┬": "lrd", "┴": "lru", "┼": "lrud" };
const EIGHTHS = "▁▂▃▄▅▆▇█";
const LEFT_EIGHTHS = "▏▎▍▌▋▊▉█";

/** Draws a line, a block, or a Braille character to the edges of its cell, so a border
 * and a chart have no gaps. Returns false for another character. */
function drawShape(ctx, glyph, x, y, right, bottom) {
  const width = right - x;
  const height = bottom - y;
  if (glyph in LINES) {
    const thick = Math.max(1, Math.round(width / 9));
    const cx = x + ((width - thick) >> 1);
    const cy = y + ((height - thick) >> 1);
    for (const side of LINES[glyph]) {
      if (side === "l") ctx.fillRect(x, cy, cx + thick - x, thick);
      if (side === "r") ctx.fillRect(cx, cy, right - cx, thick);
      if (side === "u") ctx.fillRect(cx, y, thick, cy + thick - y);
      if (side === "d") ctx.fillRect(cx, cy, thick, bottom - cy);
    }
    return true;
  }
  const up = EIGHTHS.indexOf(glyph);
  if (up >= 0) {
    const tall = Math.round((height * (up + 1)) / 8);
    ctx.fillRect(x, bottom - tall, width, tall);
    return true;
  }
  const across = LEFT_EIGHTHS.indexOf(glyph);
  if (across >= 0) {
    ctx.fillRect(x, y, Math.round((width * (across + 1)) / 8), height);
    return true;
  }
  const code = glyph.codePointAt(0) - 0x2800;
  if (code >= 0 && code < 256) {
    const dot = Math.max(1, width / 4);
    // The bits of the left column, then of the right column, from top to bottom.
    [0, 1, 2, 6, 3, 4, 5, 7].forEach((bit, place) => {
      if (!(code & (1 << bit))) return;
      const column = place >> 2;
      const row = place & 3;
      ctx.fillRect(x + (width * (2 * column + 1)) / 4 - dot / 2,
        y + (height * (2 * row + 1)) / 8 - dot / 2, dot, dot);
    });
    return true;
  }
  return false;
}

class Player {
  constructor(figure, tape) {
    this.figure = figure;
    this.tape = tape;
    this.canvas = figure.querySelector("canvas");
    this.ctx = this.canvas.getContext("2d", { alpha: false });
    this.keyLabel = figure.querySelector("[data-key]");
    this.toggle = figure.querySelector("[data-toggle]");
    this.marks = [...figure.closest("section").querySelectorAll("[data-mark]")];
    this.step = 0;
    this.node = tape.play[0].node;
    this.camera = null;
    this.visible = false;
    this.paused = still.matches;
    this.driven = false;
    this.timer = 0;
    this.frame = 0;
    this.toggle?.addEventListener("click", () => this.setPaused(!this.paused));
    for (const mark of this.marks) {
      mark.addEventListener("click", () => {
        this.show(tape.marks[mark.dataset.mark]);
        this.setPaused(still.matches);
      });
    }
    // Without motion, the tape stays on its last screen.
    this.show(still.matches ? tape.play.length - 1 : 0);
    new ResizeObserver(() => this.resize()).observe(this.canvas);
    new IntersectionObserver(([entry]) => {
      this.visible = entry.isIntersecting;
      this.schedule();
      this.refresh();
    }, { rootMargin: "80px" }).observe(this.canvas);
  }

  load(tape) {
    this.tape = tape;
    this.camera = null;
    this.show(still.matches ? tape.play.length - 1 : 0);
    this.resize();
    this.schedule();
  }

  setPaused(paused) {
    this.paused = paused;
    this.driven = false;
    if (this.toggle) this.toggle.textContent = paused ? "Play" : "Pause";
    this.schedule();
  }

  schedule() {
    clearTimeout(this.timer);
    if (!this.visible || this.paused || this.driven) return;
    this.timer = setTimeout(() => {
      this.show((this.step + 1) % this.tape.play.length);
      this.schedule();
    }, this.tape.play[this.step].hold);
  }

  show(step) {
    this.step = step;
    const { node, key, focus } = this.tape.play[step];
    this.go(node, key, focus);
    const passed = Object.entries(this.tape.marks).filter(([, at]) => at <= step);
    const current = passed.sort((a, b) => b[1] - a[1])[0]?.[0];
    for (const mark of this.marks) {
      mark.setAttribute("aria-current", String(mark.dataset.mark === current));
    }
  }

  go(node, key, focus) {
    this.node = node;
    this.focus = focus ?? this.focus;
    if (this.keyLabel) {
      this.keyLabel.textContent = key ? keyName(key) : "";
      this.keyLabel.hidden = !key;
    }
    this.figure.dispatchEvent(new CustomEvent("screen"));
    this.refresh();
  }

  resize() {
    const ratio = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(this.canvas.clientWidth * ratio);
    this.canvas.height = Math.round(this.canvas.clientHeight * ratio);
    this.camera = null;
    this.paint(performance.now());
  }

  /** The place that the canvas shows: the font size in pixels, and its first cell. */
  target() {
    const { columns, lines } = this.tape;
    const ratio = window.devicePixelRatio || 1;
    const { width, height } = this.canvas;
    const whole = Math.min(width / columns / CELL_RATIO, height / lines / LINE_RATIO);
    let size = whole;
    if (whole < SMALLEST_FONT * ratio || this.figure.dataset.view === "follow") {
      size = Math.max(whole, (this.canvas.clientWidth < 480 ? 12 : 14) * ratio);
    }
    const across = width / size / CELL_RATIO;
    const down = height / size / LINE_RATIO;
    const [x, y, w, h] = this.focus ?? [0, 0, columns, lines];
    // A part that is wider than the canvas starts at its left edge.
    const start = (at, length, space, limit) => {
      const place = length > space ? at : at + length / 2 - space / 2;
      return limit <= space ? (limit - space) / 2 : Math.max(0, Math.floor(Math.min(place, limit - space)));
    };
    return { size, x: start(x, w, across, columns), y: start(y, h, down, lines) };
  }

  refresh() {
    if (this.visible && !this.frame) {
      this.frame = requestAnimationFrame((now) => {
        this.frame = 0;
        this.paint(now);
      });
    }
  }

  paint(now) {
    if (!this.canvas.width) return;
    const target = this.target();
    let moving = false;
    if (!this.camera || still.matches) {
      this.camera = target;
    } else {
      for (const axis of ["x", "y"]) {
        const rest = target[axis] - this.camera[axis];
        moving ||= Math.abs(rest) > 0.02;
        this.camera[axis] = Math.abs(rest) > 0.02 ? this.camera[axis] + rest * 0.14 : target[axis];
      }
    }
    this.draw(palette(this.tape, now));
    if (moving || now - fadeStart < FADE) this.refresh();
  }

  draw(colors) {
    const { ctx, canvas, tape } = this;
    const { size, x: left, y: top } = this.camera;
    const cell = size * CELL_RATIO;
    const line = size * LINE_RATIO;
    const { rows, cursor } = tape.nodes[this.node];
    ctx.fillStyle = getComputedStyle(root).getPropertyValue("--base");
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.textBaseline = "alphabetic";
    ctx.textRendering = "geometricPrecision";
    const place = (column) => Math.round((column - left) * cell);
    rows.forEach((id, row) => {
      const y = Math.round((row - top) * line);
      const bottom = Math.round((row + 1 - top) * line);
      if (bottom <= 0 || y >= canvas.height) return;
      const [text, runs] = tape.rows[id];
      let column = 0;
      for (let at = 0; at < runs.length; at += 2) {
        const x = place(column);
        column += runs[at];
        ctx.fillStyle = colors[runs[at + 1]][1];
        ctx.fillRect(x, y, place(column) - x, bottom - y);
      }
      column = 0;
      for (let at = 0; at < runs.length; at += 2) {
        const style = runs[at + 1];
        const flags = tape.flags[style];
        const part = text.slice(column, column + runs[at]);
        ctx.fillStyle = colors[style][0];
        ctx.font = `${flags & 1 ? 700 : 400} ${size}px "SQLN Mono", monospace`;
        const baseline = y + (bottom - y) * 0.77;
        for (const piece of part.matchAll(PLAIN)) {
          if (!piece[0].trim()) continue;
          const from = column + piece.index;
          if (drawShape(ctx, piece[0], place(from), y, place(from + 1), bottom)) continue;
          ctx.fillText(piece[0], (from - left) * cell, baseline);
        }
        if (flags & 2) {
          const x = place(column);
          const thick = Math.max(1, Math.round(size / 14));
          ctx.fillRect(x, bottom - 2 * thick, place(column + runs[at]) - x, thick);
        }
        column += runs[at];
      }
    });
    if (cursor) {
      ctx.fillStyle = getComputedStyle(root).getPropertyValue("--accent");
      const y = Math.round((cursor[1] - top) * line);
      ctx.fillRect(place(cursor[0]), y, Math.max(2, Math.round(cell / 5)), Math.round(line));
    }
  }
}

/* Keys */

const NAMES = { up: "↑", down: "↓", left: "←", right: "→", esc: "Esc", enter: "Enter",
  tab: "Tab", backtab: "Shift+Tab", ctrl_space: "Ctrl+Space", " ": "Space" };

function keyName(key) {
  return key.split(/(?<=.) /).map((part) => {
    if (/^\^.$/.test(part)) return `Ctrl+${part[1].toUpperCase()}`;
    return NAMES[part] ?? (/^f\d+$/.test(part) ? part.toUpperCase() : part);
  }).join(" ");
}

/** The name in a tape of the key of an event, or null for a key that no tape has. */
function tapeKey(event) {
  if (event.altKey || event.metaKey) return null;
  if (event.key.startsWith("Arrow")) return event.key.slice(5).toLowerCase();
  if (event.key === "Escape") return "esc";
  if (event.key.length > 1) return event.key.toLowerCase();
  return event.ctrlKey ? `^${event.key.toLowerCase()}` : event.key;
}

/** Gives the first terminal to the visitor: each key goes to the screen that SQLN showed. */
function drive(player) {
  const { figure, canvas, tape } = player;
  const bar = document.querySelector("[data-keys]");
  const hint = document.querySelector("[data-hint]");
  const waiting = hint.textContent;
  const take = () => {
    clearTimeout(player.timer);
    player.driven = true;
    if (player.toggle) player.toggle.textContent = "Play";
    hint.textContent = "You have the keyboard. Esc on this screen gives it back to the page.";
  };
  const release = () => {
    canvas.blur();
    hint.textContent = waiting;
  };
  const press = (key) => {
    const next = tape.nodes[player.node].keys[key];
    if (next === undefined) return false;
    take();
    player.go(next, key);
    return true;
  };
  // Outside of a recorded branch, the first key goes to the results.
  const enter = () => {
    take();
    if (!Object.keys(tape.nodes[player.node].keys).length) player.show(tape.marks.ready);
    player.driven = true;
    draw();
  };
  const draw = () => {
    const keys = tape.nodes[player.node].keys;
    bar.replaceChildren(...Object.keys(keys).map((key) => {
      const button = document.createElement("button");
      const cap = document.createElement("kbd");
      cap.textContent = keyName(key);
      button.append(cap, ` ${tape.labels[key] ?? ""}`);
      button.addEventListener("click", () => press(key));
      return button;
    }));
  };
  figure.addEventListener("screen", draw);
  canvas.addEventListener("pointerdown", enter);
  canvas.addEventListener("focus", enter);
  canvas.addEventListener("blur", () => { hint.textContent = waiting; });
  canvas.addEventListener("keydown", (event) => {
    let key = tapeKey(event);
    if (key === null || event.key === "Tab") return;
    // A browser closes the tab with Ctrl+W, so the second key of a chord is enough.
    const chord = Object.keys(tape.nodes[player.node].keys).find((name) => name === `^w ${key}`);
    key = chord ?? key;
    if (press(key)) {
      event.preventDefault();
    } else if (key === "esc") {
      release();
    }
    event.stopPropagation();
  });
  draw();
}

/* Page */

function followSections() {
  const sections = [...document.querySelectorAll("[data-mode]")];
  const mode = document.querySelector("[data-mode-name]");
  let current = sections[0];
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      current = entry.target;
      mode.textContent = current.dataset.mode;
      forced = current.id === "production" ? PRODUCTION_THEME : null;
      showTheme();
      for (const link of document.querySelectorAll("header nav a")) {
        const here = link.hash === `#${current.id}` || link.dataset.also?.split(" ").includes(current.id);
        link.toggleAttribute("aria-current", Boolean(here));
      }
    }
  }, { rootMargin: "-50% 0px -50% 0px" });
  for (const section of sections) observer.observe(section);
  return (step) => {
    const next = sections[sections.indexOf(current) + step];
    next?.scrollIntoView({ behavior: still.matches ? "auto" : "smooth" });
  };
}

function start() {
  const move = followSections();
  document.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key === "j") move(1);
    else if (event.key === "k") move(-1);
    else if (event.key === "t") nextTheme();
    else if (event.key === "d") location.href = "docs/GETTING_STARTED.html";
  });
  for (const pick of picks) {
    pick.setAttribute("aria-pressed", String(pick.dataset.pick === chosen));
    pick.addEventListener("click", () => pickTheme(pick.dataset.pick));
  }
  document.querySelector("[data-next-theme]").addEventListener("click", nextTheme);
  for (const label of document.querySelectorAll("[data-theme-name]")) label.textContent = shown;
  for (const button of document.querySelectorAll("[data-copy]")) {
    button.addEventListener("click", async () => {
      const text = button.parentElement.querySelector("code").textContent;
      try {
        await navigator.clipboard.writeText(text);
        button.textContent = "Copied";
      } catch {
        button.textContent = "Select the text";
      }
      setTimeout(() => { button.textContent = "Copy"; }, 1600);
    });
  }
}

async function loadTapes() {
  const [reply] = await Promise.all([
    fetch("landing/tapes.json"),
    document.fonts.load('400 14px "SQLN Mono"'),
    document.fonts.load('700 14px "SQLN Mono"'),
  ]);
  if (!reply.ok) throw new Error(`tapes.json: ${reply.status}`);
  const tapes = await reply.json();
  for (const tape of Object.values(tapes)) tape.colors = {};
  for (const figure of document.querySelectorAll("[data-tape]")) {
    players.push(new Player(figure, tapes[figure.dataset.tape]));
  }
  drive(players[0]);
  const databases = players.find((player) => player.figure.closest("#databases"));
  const choices = [...document.querySelectorAll("[data-database]")];
  for (const choice of choices) {
    choice.addEventListener("click", () => {
      for (const other of choices) other.setAttribute("aria-pressed", String(other === choice));
      databases.load(tapes[choice.dataset.database]);
    });
  }
}

start();
loadTapes().catch((error) => {
  // The text stays, and the picture for a browser without scripts takes the place of the tapes.
  console.error("The tapes did not load.", error);
  root.classList.add("no-tapes");
  const hero = document.querySelector("[data-tape=hero]");
  hero.innerHTML = hero.querySelector("noscript").textContent;
});
