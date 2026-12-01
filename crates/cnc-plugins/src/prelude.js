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

globalThis.__draw = (values) => {
  const outlines = [];
  const add = (name, closed, points) => {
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
    });
  };
  const cad = Object.freeze({
    polygon: (name, points) => add(name, true, points),
    polyline: (name, points) => add(name, false, points),
  });
  __plugin.draw(values, cad);
  return JSON.stringify(outlines);
};

globalThis.__declare = () => {
  const p = __plugin;
  if (p === null || typeof p !== "object") throw new TypeError("export default { … } is missing");
  if (typeof p.draw !== "function") throw new TypeError("draw(values, cad) is missing");
  return JSON.stringify({ name: p.name, params: Object.entries(p.params ?? {}).map(([id, def]) => ({ id, ...def })) });
};
