// The plugin runtime of the website: runs a CncCraft plugin in the browser exactly as the program
// does, and draws what it makes.
//
// The plugin runs in a Web Worker with the program's own prelude (prelude.js, the same file the
// program uses): fresh for every run, with no clock and a fixed random seed, and stopped after two
// seconds. What it draws is checked by the same rules as in the program and turned into SVG with
// the same Bezier handles.
//
// Everything is in window.PluginRuntime.

(function () {
  "use strict";

  const TIME_LIMIT_MS = 2000;
  const MAX_POINTS = 100000;

  // ---------------------------------------------------------------------------------------------
  // Running a plugin

  // The worker: it evaluates the prelude, then the plugin, then asks it to declare itself or to draw.
  // "export default" becomes an assignment, so the plugin runs as a plain script; its lines stay
  // where they are, so an error names the right line. What the plugin writes to the console is
  // kept, with its line, and sent back with the answer.
  const WORKER_SOURCE = `
    const logs = [];
    const shown = (value) => {
      if (typeof value === "string") return value;
      try { return JSON.stringify(value); } catch (error) { return String(value); }
    };
    for (const kind of ["log", "info", "warn", "error", "debug"]) {
      console[kind] = (...args) => {
        const match = /plugin\\.js:(\\d+)/.exec(String(new Error().stack || ""));
        if (logs.length < 500) logs.push({ kind: kind, line: match ? Number(match[1]) : null, text: args.map(shown).join(" ") });
      };
    }
    self.onmessage = (event) => {
      const { prelude, source, call, values } = event.data;
      try {
        (0, eval)(prelude);
        const script = '"use strict"; ' + source.replace(/\\bexport\\s+default\\b/, "globalThis.__plugin =") + "\\n//# sourceURL=plugin.js";
        (0, eval)(script);
        const result = call === "declare" ? __declare() : __draw(values);
        self.postMessage({ ok: true, result: result, logs: logs });
      } catch (error) {
        const stack = String((error && error.stack) || "");
        const match = /plugin\\.js:(\\d+)/.exec(stack);
        self.postMessage({ ok: false, message: String((error && error.message) || error), line: match ? Number(match[1]) : null, logs: logs });
      }
    };
  `;

  let workerUrl = null;

  // Run `call` ("declare" or "draw") on the plugin `source`. Resolves to { value, logs }: its JSON
  // answer, parsed, and what it wrote to the console; rejects with { message, line, logs } when the
  // plugin fails or takes too long.
  function run(source, call, values) {
    if (!workerUrl) {
      workerUrl = URL.createObjectURL(new Blob([WORKER_SOURCE], { type: "text/javascript" }));
    }
    return new Promise((resolve, reject) => {
      const worker = new Worker(workerUrl);
      const timer = setTimeout(() => {
        worker.terminate();
        reject({ message: text("tooLong"), line: null, logs: [] });
      }, TIME_LIMIT_MS);
      worker.onmessage = (event) => {
        clearTimeout(timer);
        worker.terminate();
        if (event.data.ok) {
          resolve({ value: JSON.parse(event.data.result), logs: event.data.logs });
        } else {
          reject({ message: event.data.message, line: event.data.line, logs: event.data.logs });
        }
      };
      worker.postMessage({ prelude: window.PLUGIN_PRELUDE, source: source, call: call, values: values });
    });
  }

  // ---------------------------------------------------------------------------------------------
  // What a plugin declares: its name and its fields, checked as the program checks them.

  const KINDS = ["int", "number", "length", "angle", "bool", "text", "choice"];

  function isNumberKind(kind) {
    return kind === "int" || kind === "number" || kind === "length" || kind === "angle";
  }

  // The plugin's name, help, icon and fields, and what it wrote to the console (`logs`).
  async function declare(source) {
    const answer = await run(source, "declare");
    const declared = answer.value;
    const name = typeof declared.name === "string" ? declared.name.trim() : "";
    if (!name) {
      throw { message: text("noName"), line: null };
    }
    const params = declared.params.map(checkParam);
    return { name: name, help: declared.help || "", icon: declared.icon, params: params, logs: answer.logs };
  }

  function checkParam(param) {
    const wrong = (what) => ({ message: text("field") + " „" + param.id + "“: " + what, line: null });
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(param.id)) {
      throw wrong(text("badId"));
    }
    for (const key of ["label", "type", "default"]) {
      if (param[key] === undefined || param[key] === null) {
        throw wrong("„" + key + "“ " + text("missing"));
      }
    }
    if (!KINDS.includes(param.type)) {
      throw wrong(text("badType"));
    }
    // a choice's options come as [key, text] pairs, in the plugin's order
    if (param.type === "choice" && !(Array.isArray(param.options) && param.options.length)) {
      throw wrong(text("noOptions"));
    }
    return param;
  }

  // ---------------------------------------------------------------------------------------------
  // Values: what the fields hold (a number, or a formula like "platte_d / 2"), worked out to what
  // the plugin is given.

  // Work out a formula: numbers (also with a decimal comma), names of the board, + - * / and brackets.
  function calculate(formula, board) {
    const tokens = String(formula).replace(/,/g, ".").match(/\d+(?:\.\d*)?|\.\d+|[A-Za-z_][A-Za-z0-9_]*|\{[^}]*\}|[-+*/()]|\S/g) || [];
    let position = 0;

    function peek() {
      return tokens[position];
    }
    function next() {
      return tokens[position++];
    }

    function sum() {
      let value = product();
      while (peek() === "+" || peek() === "-") {
        value = next() === "+" ? value + product() : value - product();
      }
      return value;
    }
    function product() {
      let value = factor();
      while (peek() === "*" || peek() === "/") {
        value = next() === "*" ? value * factor() : value / factor();
      }
      return value;
    }
    function factor() {
      const token = next();
      if (token === "-") return -factor();
      if (token === "+") return factor();
      if (token === "(") {
        const value = sum();
        if (next() !== ")") throw new Error(text("badFormula"));
        return value;
      }
      if (token !== undefined && /^[\d.]/.test(token)) return Number(token);
      if (token !== undefined && /^[A-Za-z_{]/.test(token)) {
        const name = token.replace(/[{}]/g, "").trim();
        if (!(name in board)) throw new Error(text("unknownName") + " " + name);
        return board[name];
      }
      throw new Error(text("badFormula"));
    }

    const value = sum();
    if (position !== tokens.length || !Number.isFinite(value)) {
      throw new Error(text("badFormula"));
    }
    return value;
  }

  // The values to draw with: each field's value (or its default), formulas worked out, checked.
  function workedOut(params, values, board) {
    const out = {};
    for (const param of params) {
      let value = param.id in values ? values[param.id] : param.default;
      try {
        if (isNumberKind(param.type) && typeof value === "string") {
          value = calculate(value, board);
          if (param.type === "int" && Math.abs(value - Math.round(value)) < 1e-9) value = Math.round(value);
        }
        checkValue(param, value);
      } catch (error) {
        throw { message: text("field") + " „" + param.label + "“: " + (error.message || error), line: null, field: param.id };
      }
      out[param.id] = value;
    }
    return out;
  }

  function checkValue(param, value) {
    if (isNumberKind(param.type)) {
      if (typeof value !== "number" || !Number.isFinite(value)) throw new Error(text("notNumber"));
      if (param.type === "int" && !Number.isInteger(value)) throw new Error(text("notWhole"));
      if (param.min !== undefined && value < param.min) throw new Error(text("atLeast") + " " + param.min);
      if (param.max !== undefined && value > param.max) throw new Error(text("atMost") + " " + param.max);
    } else if (param.type === "bool") {
      if (typeof value !== "boolean") throw new Error(text("badValue"));
    } else if (param.type === "choice") {
      if (!param.options.some(([key]) => key === value)) throw new Error(text("noSuchChoice"));
    } else if (typeof value !== "string") {
      throw new Error(text("badValue"));
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Drawing: run the plugin, check what it drew as the program does.

  // What the plugin draws; the list also carries what it wrote to the console (`outlines.logs`).
  async function draw(source, values) {
    const answer = await run(source, "draw", values);
    const outlines = answer.value;
    outlines.logs = answer.logs;
    let total = 0;
    const names = new Set();
    for (const outline of outlines) {
      total += outline.points.length;
      if (names.has(outline.name)) {
        throw { message: text("twice") + " „" + outline.name + "“", line: null };
      }
      names.add(outline.name);

      // A polygon whose last point repeats the first one: the first one is enough.
      const points = outline.points;
      if (outline.closed && points.length > 1) {
        const first = points[0].pos;
        const last = points[points.length - 1].pos;
        if (first[0] === last[0] && first[1] === last[1]) {
          const dropped = points.pop();
          if (!points[0].into) points[0].into = dropped.into;
        }
      }
      const least = outline.closed ? 3 : 2;
      if (points.length < least) {
        throw { message: "„" + outline.name + "“ " + text("needsPoints") + " " + least, line: null };
      }
      for (const point of points) {
        if (!(point.tension >= 0 && point.tension <= 1)) {
          throw { message: "„" + outline.name + "“: " + text("tension"), line: null };
        }
      }
    }
    if (total > MAX_POINTS) {
      throw { message: text("tooManyPoints"), line: null };
    }
    return outlines;
  }

  // ---------------------------------------------------------------------------------------------
  // Turning outlines into SVG, with the same handles as the program (shape_edit, generated.rs).

  // The handles of point i: given ones, or made from its tension along the way from the point
  // before to the point after.
  function handles(outline, i) {
    const points = outline.points;
    const n = points.length;
    const v = points[i];
    const hard = v.tension === 0 && !v.into && !v.out;
    if (hard) {
      return { into: v.pos, out: v.pos };
    }
    let before = i > 0 ? i - 1 : i;
    let after = i + 1 < n ? i + 1 : i;
    if (outline.closed) {
      before = (i + n - 1) % n;
      after = (i + 1) % n;
    }
    const prev = points[before].pos;
    const next = points[after].pos;
    const way = [next[0] - prev[0], next[1] - prev[1]];
    const length = Math.max(Math.hypot(way[0], way[1]), 1e-12);
    const arm = (to, sign) => {
      const a = (sign * v.tension * Math.hypot(to[0] - v.pos[0], to[1] - v.pos[1])) / length;
      return [way[0] * a, way[1] * a];
    };
    const into = v.into || arm(prev, -1);
    const out = v.out || arm(next, 1);
    return { into: [v.pos[0] + into[0], v.pos[1] + into[1]], out: [v.pos[0] + out[0], v.pos[1] + out[1]] };
  }

  // The outline of a slot (the program's own form): two straight sides and two half circles round
  // the middles of its ends, each half circle as two quarters.
  function slotPieces(outline) {
    const r = outline.radius;
    const [a, b] = [outline.points[0].pos, outline.points[outline.points.length - 1].pos];
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const d = length > 1e-12 ? [(b[0] - a[0]) / length, (b[1] - a[1]) / length] : [1, 0];
    const n = [-d[1], d[0]];
    const at = (p, u, v) => [p[0] + d[0] * u + n[0] * v, p[1] + d[1] * u + n[1] * v];
    const k = r * 0.5522847498;
    const line = (p, q) => [p, p, q, q];
    return [
      line(at(a, 0, -r), at(b, 0, -r)),
      [at(b, 0, -r), at(b, k, -r), at(b, r, -k), at(b, r, 0)],
      [at(b, r, 0), at(b, r, k), at(b, k, r), at(b, 0, r)],
      line(at(b, 0, r), at(a, 0, r)),
      [at(a, 0, r), at(a, -k, r), at(a, -r, k), at(a, -r, 0)],
      [at(a, -r, 0), at(a, -r, -k), at(a, -k, -r), at(a, 0, -r)],
    ];
  }

  // The pieces of an outline: [from, handle out, handle in, to] for every curve.
  function pieces(outline) {
    if (outline.radius) return slotPieces(outline);
    const points = outline.points;
    const n = points.length;
    const h = points.map((_, i) => handles(outline, i));
    const out = [];
    const count = outline.closed ? n : n - 1;
    for (let i = 0; i < count; i++) {
      const j = (i + 1) % n;
      out.push([points[i].pos, h[i].out, h[j].into, points[j].pos]);
    }
    return out;
  }

  function bezier(p0, p1, p2, p3, t) {
    const u = 1 - t;
    return [
      u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
      u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1],
    ];
  }

  // The bounds of everything drawn, the curves sampled along their way.
  function bounds(outlines) {
    let lo = [Infinity, Infinity];
    let hi = [-Infinity, -Infinity];
    for (const outline of outlines) {
      for (const [a, b, c, d] of pieces(outline)) {
        for (let k = 0; k <= 16; k++) {
          const p = bezier(a, b, c, d, k / 16);
          lo = [Math.min(lo[0], p[0]), Math.min(lo[1], p[1])];
          hi = [Math.max(hi[0], p[0]), Math.max(hi[1], p[1])];
        }
      }
    }
    if (!Number.isFinite(lo[0])) return null;
    return { lo: lo, hi: hi };
  }

  // An SVG path for an outline. SVG counts y downwards, the drawing upwards: y is turned round.
  function pathData(outline) {
    const f = (p) => p[0].toFixed(3) + " " + (-p[1]).toFixed(3);
    const parts = pieces(outline);
    let d = "M " + f(parts[0][0]);
    for (const [, b, c, to] of parts) {
      d += " C " + f(b) + " " + f(c) + " " + f(to);
    }
    return outline.closed || outline.radius ? d + " Z" : d;
  }

  // An <svg> showing `outlines` on a millimetre grid, fitted into its box. With `origin` the zero
  // point is always in view and marked, so moving the drawing in the code shows.
  function svg(outlines, options) {
    const settings = Object.assign({ grid: true, names: true, origin: false }, options || {});
    const box = bounds(outlines) || { lo: [-10, -10], hi: [10, 10] };
    if (settings.origin) {
      box.lo = [Math.min(box.lo[0], 0), Math.min(box.lo[1], 0)];
      box.hi = [Math.max(box.hi[0], 0), Math.max(box.hi[1], 0)];
    }
    const width = Math.max(box.hi[0] - box.lo[0], 1);
    const height = Math.max(box.hi[1] - box.lo[1], 1);
    const margin = Math.max(width, height) * 0.06;
    const view = [box.lo[0] - margin, -box.hi[1] - margin, width + 2 * margin, height + 2 * margin];

    const ns = "http://www.w3.org/2000/svg";
    const root = document.createElementNS(ns, "svg");
    root.setAttribute("viewBox", view.join(" "));
    root.setAttribute("class", "plugin-svg");
    root.setAttribute("preserveAspectRatio", "xMidYMid meet");

    if (settings.grid) {
      // grid lines every 10 mm (every 100 mm on large drawings), the zero point marked
      const step = Math.max(width, height) > 600 ? 100 : 10;
      const grid = document.createElementNS(ns, "path");
      let d = "";
      for (let x = Math.ceil(view[0] / step) * step; x <= view[0] + view[2]; x += step) d += "M " + x + " " + view[1] + " V " + (view[1] + view[3]) + " ";
      for (let y = Math.ceil(view[1] / step) * step; y <= view[1] + view[3]; y += step) d += "M " + view[0] + " " + y + " H " + (view[0] + view[2]) + " ";
      grid.setAttribute("d", d);
      grid.setAttribute("class", "plugin-grid");
      root.appendChild(grid);
      const axes = document.createElementNS(ns, "path");
      axes.setAttribute("d", "M " + view[0] + " 0 H " + (view[0] + view[2]) + " M 0 " + view[1] + " V " + (view[1] + view[3]));
      axes.setAttribute("class", "plugin-axes");
      root.appendChild(axes);
    }

    if (settings.origin) {
      // a small cross with a ring: where the shape is placed in CncCraft
      const size = Math.max(width, height) * 0.04;
      const mark = document.createElementNS(ns, "path");
      mark.setAttribute("d", "M " + -size + " 0 H " + size + " M 0 " + -size + " V " + size);
      mark.setAttribute("class", "plugin-origin");
      const ring = document.createElementNS(ns, "circle");
      ring.setAttribute("r", size * 0.45);
      ring.setAttribute("class", "plugin-origin");
      const title = document.createElementNS(ns, "title");
      title.textContent = "[0, 0]";
      ring.appendChild(title);
      root.appendChild(mark);
      root.appendChild(ring);
    }

    for (const outline of outlines) {
      const path = document.createElementNS(ns, "path");
      path.setAttribute("d", pathData(outline));
      path.setAttribute("class", outline.closed || outline.radius ? "plugin-outline closed" : "plugin-outline open");
      if (settings.names) {
        const title = document.createElementNS(ns, "title");
        title.textContent = outline.name;
        path.appendChild(title);
      }
      root.appendChild(path);
    }
    root.dataset.width = width.toFixed(1);
    root.dataset.height = height.toFixed(1);
    return root;
  }

  // ---------------------------------------------------------------------------------------------
  // Texts, in the language of the page.

  const TEXTS = {
    de: {
      tooLong: "Das Plugin braucht zu lange und wurde abgebrochen",
      noName: "„name“ fehlt",
      field: "Feld",
      badId: "der Name darf nur aus Buchstaben, Ziffern und _ bestehen",
      missing: "fehlt",
      badType: "diesen Typ gibt es nicht",
      noOptions: "eine Auswahl braucht „options“",
      badFormula: "ungültige Formel",
      unknownName: "Unbekannte Variable:",
      notNumber: "eine Zahl wird erwartet",
      notWhole: "eine ganze Zahl wird erwartet",
      atLeast: "mindestens",
      atMost: "höchstens",
      badValue: "der Wert passt nicht zum Typ",
      noSuchChoice: "diese Auswahl gibt es nicht",
      twice: "Der Name kommt zweimal vor:",
      needsPoints: "braucht mindestens so viele Punkte:",
      tension: "die Spannung liegt nicht zwischen 0 und 1",
      tooManyPoints: "Das Plugin zeichnet zu viele Punkte (höchstens 100 000)",
    },
    en: {
      tooLong: "The plugin takes too long and was stopped",
      noName: "“name” is missing",
      field: "Field",
      badId: "the name may only hold letters, digits and _",
      missing: "is missing",
      badType: "there is no such type",
      noOptions: "a choice needs “options”",
      badFormula: "not a valid formula",
      unknownName: "Unknown variable:",
      notNumber: "a number is expected",
      notWhole: "a whole number is expected",
      atLeast: "at least",
      atMost: "at most",
      badValue: "the value does not fit the type",
      noSuchChoice: "there is no such choice",
      twice: "This name is used twice:",
      needsPoints: "needs at least this many points:",
      tension: "the tension is not between 0 and 1",
      tooManyPoints: "The plugin draws too many points (at most 100,000)",
    },
  };

  function language() {
    return document.documentElement.lang === "de" ? "de" : "en";
  }

  function text(key) {
    return TEXTS[language()][key] || key;
  }

  window.PluginRuntime = {
    declare: declare,
    draw: draw,
    workedOut: workedOut,
    calculate: calculate,
    isNumberKind: isNumberKind,
    svg: svg,
    bounds: bounds,
    language: language,
  };
})();
