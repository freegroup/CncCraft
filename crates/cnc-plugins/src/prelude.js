"use strict";
// Nothing that differs from run to run: the same values always give the same outlines.
delete globalThis.Date;
delete globalThis.performance;
{
  let seed = 1;
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// A console that says nothing: what a plugin writes there to find a mistake (the playground on the
// website shows it) does no harm in the program.
if (typeof globalThis.console === "undefined") {
  const quiet = () => {};
  globalThis.console = Object.freeze({ log: quiet, info: quiet, warn: quiet, error: quiet, debug: quiet });
}

globalThis.__draw = (values) => {
  const outlines = [];
  const add = (name, closed, points, radius) => {
    if (typeof name !== "string" || name === "") throw new TypeError("the first argument is the outline's name");
    if (!Array.isArray(points)) throw new TypeError(`"${name}": the points are a list`);
    const number = (v, what) => {
      if (typeof v !== "number" || !Number.isFinite(v)) throw new TypeError(`"${name}": ${what} is not a number (${v})`);
      return v;
    };
    const pair = (p, what) => {
      if (!Array.isArray(p) || p.length !== 2) throw new TypeError(`"${name}": ${what} is not [x, y]`);
      return [number(p[0], `${what} x`), number(p[1], `${what} y`)];
    };
    outlines.push({
      name,
      closed,
      points: points.map((p, i) => {
        const what = `point ${i + 1}`;
        if (Array.isArray(p)) return { pos: pair(p, what), tension: 0, into: null, out: null };
        if (p === null || typeof p !== "object") throw new TypeError(`"${name}": ${what} is not a point`);
        return {
          pos: [number(p.x, `${what} x`), number(p.y, `${what} y`)],
          tension: p.tension === undefined ? 0 : number(p.tension, `${what} tension`),
          into: p.in === undefined ? null : pair(p.in, `${what} in`),
          out: p.out === undefined ? null : pair(p.out, `${what} out`),
        };
      }),
      ...(radius === undefined ? {} : { radius }),
    });
  };
  const cad = Object.freeze({
    polygon: (name, points) => add(name, true, points),
    polyline: (name, points) => add(name, false, points),
    circle: (name, x, y, r) => {
      if (!(r > 0)) throw new TypeError(`"${name}": the radius is not above zero (${r})`);
      // four Bezier curves, each a quarter; this handle is the closest to a circle there is
      const k = r * 0.5522847498;
      add(name, true, [
        { x: x + r, y, in: [0, -k], out: [0, k] },
        { x, y: y + r, in: [k, 0], out: [-k, 0] },
        { x: x - r, y, in: [0, k], out: [0, -k] },
        { x, y: y - r, in: [-k, 0], out: [k, 0] },
      ]);
    },
    // the program's own slot: the line between the middles of its round ends, and their radius
    slot: (name, x0, y0, x1, y1, r) => {
      if (!(r > 0 && Number.isFinite(r))) throw new TypeError(`"${name}": the radius is not above zero (${r})`);
      // a slot no longer than it is wide has no line to sweep along: it is a round hole
      if (x0 === x1 && y0 === y1) return cad.circle(name, x0, y0, r);
      add(name, false, [[x0, y0], [x1, y1]], r);
    },
  });
  __plugin.draw(values, cad);
  return JSON.stringify(outlines);
};

// The pen an icon is drawn with: the same as the program's own icons, on a grid of 24 points.
globalThis.__icon = () => {
  const strokes = [];
  const draw = kind => points => strokes.push({
    kind,
    points: points.map(([x, y]) => {
      if (!Number.isFinite(x) || !Number.isFinite(y)) throw new TypeError(`icon: a point is not a number (${x}, ${y})`);
      return [x, y];
    }),
  });
  const round = (n, point) => Array.from({ length: n }, (_, i) => point((i / n) * 2 * Math.PI));
  const solid = draw("solid");
  const pen = Object.freeze({
    solid,
    hollow: draw("hollow"),
    outline: draw("outline"),
    line: draw("line"),
    dashed: draw("dashed"),
    node: (x, y) => draw("node")([[x, y]]),
    dot: (x, y) => solid(pen.disc(x, y, 2.3)),
    disc: (x, y, r) => round(32, a => [x + r * Math.cos(a), y + r * Math.sin(a)]),
    ellipse: (x, y, rx, ry) => round(40, a => [x + rx * Math.cos(a), y + ry * Math.sin(a)]),
    polygon: (n, r, x = 0, y = 0) => round(n, a => [x + r * Math.sin(a), y - r * Math.cos(a)]),
    rrect: (x, y, w, h, r) => {
      const [hw, hh] = [w / 2 - r, h / 2 - r];
      return [[hw, -hh, -0.5], [hw, hh, 0], [-hw, hh, 0.5], [-hw, -hh, 1]].flatMap(([cx, cy, from]) =>
        Array.from({ length: 6 }, (_, i) => (from + i / 10) * Math.PI).map(a => [x + cx + r * Math.cos(a), y + cy + r * Math.sin(a)]));
    },
  });
  if (typeof __plugin.icon === "function") __plugin.icon(pen);
  // without an icon of its own: a puzzle piece's plain cousin, a square with a knob
  else { pen.solid(pen.rrect(-1, 2, 16, 16, 2)); pen.hollow(pen.disc(7, -6, 4)); }
  return strokes;
};

globalThis.__declare = () => {
  const p = __plugin;
  if (p === null || typeof p !== "object") throw new TypeError("export default { … } is missing");
  if (typeof p.draw !== "function") throw new TypeError("draw(values, cad) is missing");
  // a choice's options as [key, text] pairs: a list keeps the order they come in, which JSON
  // objects read elsewhere need not (JavaScript itself puts whole-number keys first, ascending)
  const pairs = (options) => (options !== null && typeof options === "object" && !Array.isArray(options) ? Object.entries(options) : options);
  const field = ([id, def]) => (def !== null && typeof def === "object" && "options" in def ? { id, ...def, options: pairs(def.options) } : { id, ...def });
  return JSON.stringify({ name: p.name, help: p.help, icon: __icon(), params: Object.entries(p.params ?? {}).map(field) });
};
