// Checks the plugin runtime of the website (tools/docs_assets/plugins/runtime.js) in Node, with a
// small stand-in for the browser's Worker and DOM: every plugin of the gallery declares itself and
// draws with its defaults, formulas are worked out, an error names its line, a circle comes out round,
// and the finger joints of the box fit.
//
//   node tools/check_plugin_runtime.js

"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.join(__dirname, "..");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
let failures = 0;
function check(ok, what) {
  if (!ok) {
    failures++;
    console.log("FAIL " + what);
  }
}

// A Worker that runs its script in a fresh context of its own, as the browser does.
class FakeWorker {
  constructor(url) {
    const quiet = () => {};
    this.context = vm.createContext({ console: { log: quiet, info: quiet, warn: quiet, error: quiet, debug: quiet } });
    this.context.self = this.context;
    this.context.self.postMessage = (data) => setTimeout(() => this.onmessage && this.onmessage({ data }), 0);
    vm.runInContext(FakeWorker.sources[url], this.context);
  }
  postMessage(data) {
    setTimeout(() => {
      try {
        this.context.onmessage({ data });
      } catch (error) {
        console.log("worker crashed", error);
      }
    }, 0);
  }
  terminate() {}
}
FakeWorker.sources = {};

const sandbox = {
  console, setTimeout, clearTimeout, Promise,
  Blob: class { constructor(parts) { this.text = parts.join(""); } },
  URL: { createObjectURL: (blob) => { const url = "blob:" + Object.keys(FakeWorker.sources).length; FakeWorker.sources[url] = blob.text; return url; } },
  Worker: FakeWorker,
  document: { documentElement: { lang: "de" } },
};
sandbox.window = sandbox;
vm.createContext(sandbox);
sandbox.PLUGIN_PRELUDE = read("crates/cnc-plugins/src/prelude.js");
vm.runInContext(read("tools/docs_assets/plugins/runtime.js"), sandbox);
const runtime = sandbox.PluginRuntime;
const board = { platte_b: 300, platte_l: 200, platte_d: 18 };

async function main() {
  // formulas
  check(runtime.calculate("platte_d / 2", board) === 9, "platte_d / 2");
  check(runtime.calculate("2*(15+7,5)", board) === 45, "a decimal comma and brackets");
  check(runtime.calculate("platte_b - 2 * platte_d - 4", board) === 260, "minus, and times before minus");
  check(runtime.calculate("platte_b / 3 / 2", board) === 50, "divided from left to right");
  check(runtime.calculate("-{platte_b} + 1", board) === -299, "a name in braces");
  let refused = false;
  try { runtime.calculate("breite + 1", board); } catch (e) { refused = true; }
  check(refused, "an unknown name is refused");

  // a choice keeps its options in the plugin's order, and every option draws
  {
    const source = 'export default { name: "C", params: { look: { label: "L", type: "choice", default: "z", options: { z: "Z", a: "A", m: "M" } } }, draw(v, cad) { cad.circle(v.look, 0, 0, 5); } };';
    const declared = await runtime.declare(source);
    check(declared.params[0].options.map(([key]) => key).join() === "z,a,m", "a choice keeps the order it is written in");
    for (const [key] of declared.params[0].options) {
      const outlines = await runtime.draw(source, runtime.workedOut(declared.params, { look: key }, board));
      check(outlines[0].name === key, "the choice " + key + " draws");
    }
    let refused = false;
    try { runtime.workedOut(declared.params, { look: "q" }, board); await runtime.draw(source, { look: "q" }); } catch (e) { refused = true; }
    check(refused, "a choice that is not there is refused");
  }

  // every plugin in the guide for AI agents (agent.md) runs in the browser too, as it does in the program
  const guide = read("crates/cnc-plugins/agent.md");
  const examples = guide.split("```js\n").slice(1).map((rest) => rest.split("```")[0]).filter((code) => code.includes("export default"));
  check(examples.length >= 4, "agent.md has its examples");
  for (const [i, source] of examples.entries()) {
    try {
      const declared = await runtime.declare(source);
      const outlines = await runtime.draw(source, runtime.workedOut(declared.params, {}, board));
      check(outlines.length > 0 && runtime.bounds(outlines), "agent.md example " + (i + 1) + " (" + declared.name + ") draws something");
    } catch (error) {
      check(false, "agent.md example " + (i + 1) + ": " + (error.message || error));
    }
  }

  // every plugin of the gallery
  const dir = path.join(root, "crates/cnc-plugins/gallery");
  for (const file of fs.readdirSync(dir).filter((f) => f.endsWith(".js")).sort()) {
    const source = fs.readFileSync(path.join(dir, file), "utf8");
    try {
      const declared = await runtime.declare(source);
      const values = runtime.workedOut(declared.params, {}, board);
      const outlines = await runtime.draw(source, values);
      check(outlines.length > 0 && runtime.bounds(outlines), file + " draws something");
      for (const p of declared.params) {
        if (p.default === "platte_d") check(values[p.id] === 18, file + ": platte_d becomes 18");
      }
    } catch (error) {
      check(false, file + ": " + (error.message || error) + (error.line ? " (line " + error.line + ")" : ""));
    }
  }

  // a circle is round, an error names its line
  const circle = 'export default { name: "C", params: {}, draw(v, cad) {\n  cad.circle("c", 0, 0, 10);\n} };';
  const box = runtime.bounds(await runtime.draw(circle, {}));
  check(Math.abs(box.hi[0] - 10) < 0.01 && Math.abs(box.lo[1] + 10) < 0.01, "a circle has radius 10: " + JSON.stringify(box));
  const broken = 'export default { name: "B", params: {}, draw(v, cad) {\n\n  cad.polygon("x", nothing);\n} };';
  try {
    await runtime.draw(broken, {});
    check(false, "a broken plugin fails");
  } catch (error) {
    check(error.line === 3, "the error is on line 3, not " + error.line);
  }

  // what a plugin writes to the console comes back, with its line
  const talking = 'export default { name: "T", params: {}, draw(v, cad) {\n  console.log("width", 12, { a: 1 });\n  console.warn("careful");\n  cad.circle("c", 0, 0, 1);\n} };';
  const said = (await runtime.draw(talking, {})).logs;
  check(said.length === 2 && said[0].text === 'width 12 {"a":1}' && said[0].line === 2 && said[1].kind === "warn" && said[1].line === 3, "the console: " + JSON.stringify(said));
  try {
    await runtime.draw('export default { name: "E", params: {}, draw(v, cad) {\n  console.log("before");\n  nothing();\n} };', {});
  } catch (error) {
    check(error.logs.length === 1 && error.logs[0].text === "before", "what was written before an error comes back too");
  }

  // the finger joints: along every joint the two boards take turns exactly
  const finger = vm.createContext({});
  vm.runInContext(fs.readFileSync(path.join(dir, "fingerkiste.js"), "utf8").replace(/\bexport\s+default\b/, "globalThis.plugin ="), finger);
  for (const length of [120, 157.3, 40]) {
    const even = finger.edgeProfile(length, "even", false, 6, 15).pieces;
    const odd = finger.edgeProfile(length, "odd", true, 6, 15).pieces;
    check(even.length % 2 === 1 && even.length === odd.length, "an odd number of segments on " + length);
    check(even.every((p, i) => p[0] === odd[i][0] && p[1] === odd[i][1] && p[2] + odd[i][2] === 6), "the two edges fit on " + length);
  }
  const lid = await runtime.draw(read("crates/cnc-plugins/gallery/fingerkiste.js"), runtime.workedOut((await runtime.declare(read("crates/cnc-plugins/gallery/fingerkiste.js"))).params, { lid: true }, board));
  for (const outline of lid) check(simple(outline.points.map((p) => p.pos)), outline.name + " does not cross itself");

  console.log(failures ? failures + " failed" : "all plugin runtime checks passed");
  process.exitCode = failures ? 1 : 0;
}

// Whether a polygon crosses itself (two edges that do not share a corner meet).
function simple(points) {
  const n = points.length;
  const cross = (a, b, c) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  for (let i = 0; i < n; i++) {
    for (let j = i + 2; j < n; j++) {
      if (i === 0 && j === n - 1) continue;
      const [a, b, c, d] = [points[i], points[(i + 1) % n], points[j], points[(j + 1) % n]];
      if (cross(a, b, c) * cross(a, b, d) < 0 && cross(c, d, a) * cross(c, d, b) < 0) return false;
    }
  }
  return true;
}

main();
