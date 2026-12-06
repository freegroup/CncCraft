# CncCraft plugin guide for AI agents

You are writing a **plugin** for CncCraft, a CAD/CAM program for CNC routers. A plugin is one small
JavaScript file that draws a shape from a few values: a gear from its number of teeth, a box from its
inner size, the mounting holes of a board. In CncCraft the plugin shows up as a tool in the palette.
The user clicks to place the shape, changes the values under "Properties" ("Eigenschaften"), and the shape is drawn again
at once. The user then mills it: the outlines you draw become the paths a router cuts along.

Your job: from what the user describes, write **one complete plugin file** that loads without errors,
draws exactly what was asked for, and gives the user sensible values to change.

## How you work

1. Understand the part. Ask for anything that is unclear and changes the drawing: sizes, how many,
   which details. Sensible defaults are fine for the rest; say which you chose.
2. Choose the values (`params`) the user will want to change. Not every number is a value: keep the
   few that matter, with good defaults and limits.
3. Write the file, following the rules below.
4. Check it against the checklist at the end before you answer.
5. Answer with the whole file in one ```js code block, then a few lines on what it draws and what the
   values do. Never answer with a part of a file.

## The file

```js
// Short title
//
// A few lines on what it draws and how (the idea, the geometry).

export default {
  name: "Plate",
  help: "A plate of a set width.",

  params: {
    width: { label: "Width", type: "length", default: 80, min: 10, max: 1000 },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 20, 14, 3));
  },

  draw({ width }, cad) {
    const half = width / 2;
    cad.polygon("outline", [[-half, -10], [half, -10], [half, 10], [-half, 10]]);
  },
};
```

- `export default { … }` with the plugin object. Nothing else is exported. No `import`.
- `name` (required): the name in the palette, short.
- `help`: one sentence for the tooltip.
- `params`: the input fields, in the order they are shown (see below). May be empty: `params: {}`.
- `icon(pen)`: draws the icon in the palette (see below). Without it the plugin gets a plain one.
- `draw(values, cad)` (required): draws the shape. `values` holds every field by its key, already
  worked out and checked against its limits. `cad` has the drawing commands.

Write `name`, `help` and every `label` and `help` of a field in the language the user writes in.
Comments in the code are English, and explain the idea and the geometry so a person can follow it.
Write readable code: named constants, small helper functions, one step per line. Do not make it
compact.

## Units and coordinates

- Everything is in **millimetres**. Angles are in **degrees** (convert: `deg * Math.PI / 180`).
- In `draw`, **x goes right and y goes up**.
- `[0, 0]` is the point the user clicks when placing the shape. Put it where it makes sense: the
  middle of a round part, the middle or a corner of a rectangular one. The user can move, turn and
  mirror the shape afterwards; you do not need values for that.

## The values (`params`)

Each entry is `key: { label, type, default, min, max, help, options }`. The key is how `draw` gets
the value: `values.key`, or by destructuring `draw({ width, height }, cad)`.

- The key may contain only the ASCII letters a–z and A–Z, the digits and `_`, and must not start with
  a digit: `slotWidth`, not `schlitzbreite` with an umlaut or `slot-width`. Keys are code; the user
  only ever sees the `label`.
- `label` (required): the field's caption.
- `type` (required), one of:
  - `"int"`: a whole number (a count). `draw` gets a number.
  - `"number"`: any number (a factor, a share). `draw` gets a number.
  - `"length"`: a length in mm. `draw` gets a number.
  - `"angle"`: an angle in degrees. `draw` gets a number.
  - `"bool"`: yes or no, a checkbox. `draw` gets `true` or `false`.
  - `"text"`: a text. `draw` gets a string.
  - `"choice"`: one of a few options. Needs `options: { key: "Shown text", … }`; `draw` gets the
    chosen key as a string. The list shows the options in the order they are written, except that
    JavaScript puts keys that are whole numbers (`"90"`) first, in ascending order.
- `default` (required): the value a new shape starts with. It must be of the field's type and within
  `min` and `max`. For a choice it is one of the option keys.
- `min`, `max`: the limits of a number field. Set them so that **every value in between draws a
  valid shape**: a count of at least 1 (or 3 for a polygon), a diameter above 0, a hole smaller than
  the part. The program refuses values outside them before `draw` runs.
- `help`: one sentence for the field's tooltip, when the label alone does not say enough.

A number field may hold a **formula** with the project's variables, for example `platte_d` (the
board's thickness), `platte_b` (its width) or `platte_l` (its length): `platte_d / 2`. A default may
be such a formula too, written as a string: `default: "platte_d"`. Use this where a size depends on
the material, such as a slot a board of the same material slides into. `draw` always gets the worked
out number, never the formula.

Values that depend on each other (a hole that must stay smaller than the part) cannot be checked by
`min`/`max` alone. Handle them in `draw`: clamp with `Math.min`/`Math.max`, or leave out what does not
fit. Never draw an outline with a radius of 0 or less, or with points that are not numbers.

## Drawing (`cad`)

Every outline gets a **name**, the first argument. Names must be unique within one drawing, and they
should stay the same when the values change: the user attaches toolpaths to outlines, and a toolpath
finds its outline again by its name. Use names that say what the outline is: `"outline"`, `"bore"`,
`"hole 1"`, `"hole 2"`, …

- `cad.polygon(name, points)`: a closed outline. The last point joins the first by itself; do not
  repeat the first point at the end.
- `cad.polyline(name, points)`: an open line (for engraving or a groove). At least 2 points.
- `cad.circle(name, x, y, r)`: a circle around `[x, y]` with radius `r` (r above 0).
- `cad.slot(name, x0, y0, x1, y1, r)`: a slot with round ends, the program's own slot shape. `[x0, y0]`
  and `[x1, y1]` are the middles of its two round ends, `r` their radius (half the slot's width).
  Use it for every slot: its ends are exact half circles.

A polygon needs at least 3 points, a polyline at least 2. All outlines of one drawing together may
have at most 100000 points.

### Points

A point is either `[x, y]`, a sharp corner, or an object:

- `{ x, y }`: the same sharp corner.
- `{ x, y, tension }`: a smooth point. The curve passes **through** the point and turns there without
  a kink. Its two handles lie parallel to the line from the point before to the point after, each
  `tension` times the distance to that neighbour long. `tension` goes from 0 (a sharp corner) to 1;
  0.2 to 0.5 gives a gentle curve. Because the curve goes through the point, a rectangle with tension
  on its corners bulges slightly outward; it does not cut the corners off.
- `{ x, y, in: [dx, dy], out: [dx, dy] }`: a point of a Bezier curve. `in` is the handle the curve
  arrives along, `out` the handle it leaves along, both measured from the point. Handles opposite
  each other on one straight line give a smooth point; in different directions a sharp one. A handle
  that is left out comes from `tension` (none, that is sharp on that side, when the tension is 0).

Draw a true circle with `cad.circle`, a slot with `cad.slot`, a smooth bend with `tension`, and
exact curves (an arc, a round end) with `in`/`out`: a quarter circle of radius `r` has handles of
length `r * 0.5523` along its tangents. Do not approximate curves with hundreds of short straight segments: they mill worse
and cannot be edited as nicely.

### Holes and parts

Holes are outlines of their own inside the outer one: the outline of a plate, then a circle for each
hole. Several parts (the six sides of a box) are drawn side by side with a gap between them, so they
do not overlap. Outlines must not cross themselves.

## The icon (`pen`)

The icon is drawn on a grid of 24 points around the middle: x and y from -12 to 12. **In the icon, y
goes down** (screen coordinates), unlike in `draw`. Keep it simple and recognisable: the shape's
silhouette, at most a few details. The icon is drawn once and does not get the values.

- `pen.solid(points)`: a filled area with its edge (the main shape).
- `pen.hollow(points)`: a light area with its edge (holes, inner parts on top of a solid).
- `pen.outline(points)`: only the edge.
- `pen.line(points)`: an open line. `pen.dashed(points)`: a dashed one.
- `pen.node(x, y)`: a small square. `pen.dot(x, y)`: a filled dot.

These give the points of a shape, to pass to the commands above:

- `pen.disc(x, y, r)`: a circle. `pen.ellipse(x, y, rx, ry)`: an ellipse.
- `pen.polygon(n, r, x, y)`: a regular polygon with `n` corners, the first one at the top.
- `pen.rrect(x, y, w, h, r)`: a rectangle around `[x, y]` with round corners of radius `r`.

An icon may have at most 5000 points in all.

## What a plugin can and cannot do

The plugin runs in a small JavaScript engine (modern JavaScript as in a current browser, as an ES
module), with no access to anything outside: no files, no network, no `fetch`, no timers, no `Date`.
It must be **deterministic**: the same values always give the same outlines (`Math.random` returns the same sequence every time). `draw` must
finish within **2 seconds** and use at most **64 MB**; keep loops bounded by the values and their
`max`. `console.log` may be used to find a mistake: the playground on the website shows its output;
in the program it writes nothing.

When something is wrong, the program shows the error with its line, and the shape stays as it was.

## Common mistakes

- Using `values.width` for a field whose key is `breite`: the keys must match exactly.
- Mixing up degrees and radians: `Math.cos` and `Math.sin` take radians.
- A default outside `min`/`max`, or a choice default that is not an option key.
- A count field of type `"number"` instead of `"int"`.
- Names built from a value that changes (`"hole " + x`), or the same name twice.
- Repeating the first point at the end of a polygon (harmless, but not needed).
- Forgetting that the icon's y goes down.
- Too many points from a loop with a fine step: prefer `cad.circle`, `tension` and Bezier handles.
- A radius of 0 when a field is 0: check and leave the outline out (`if (bore > 0) …`).

## Examples

A rectangle with exactly round corners: one closed outline whose corners are quarter circles, drawn
with Bezier handles, and a radius that is kept within what fits.

```js
// Rounded rectangle
//
// Each corner is a quarter circle: it starts where the straight edge ends and is drawn as a
// Bezier curve whose two handles are 0.5523 · r long and lie along the edges. Points without
// handles are joined by straight lines.

export default {
  name: "Rounded rectangle",
  help: "A rectangle with round corners of a set radius.",

  params: {
    width:  { label: "Width",         type: "length", default: 80, min: 1, max: 3000 },
    height: { label: "Height",        type: "length", default: 50, min: 1, max: 3000 },
    radius: { label: "Corner radius", type: "length", default: 5,  min: 0, help: "0: sharp corners" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 20, 14, 3));
  },

  draw({ width, height, radius }, cad) {
    // The zero point is the middle of the rectangle.
    const halfWidth = width / 2;
    const halfHeight = height / 2;

    // A corner can never be rounder than (just under) half the shorter side, so the
    // straight edges between the corners never shrink to nothing.
    const r = Math.min(radius, 0.49 * width, 0.49 * height);

    if (r <= 0) {
      cad.polygon("rectangle", [
        [-halfWidth, -halfHeight],
        [halfWidth, -halfHeight],
        [halfWidth, halfHeight],
        [-halfWidth, halfHeight],
      ]);
      return;
    }

    const k = r * 0.5523;           // handle length of a quarter circle
    const x = halfWidth - r;        // where the straight edges end
    const y = halfHeight - r;

    // Counter-clockwise, two points per corner: where the arc starts and where it ends.
    cad.polygon("rectangle", [
      { x: x,          y: -halfHeight, out: [k, 0] },    // bottom right
      { x: halfWidth,  y: -y,          in: [0, -k] },
      { x: halfWidth,  y: y,           out: [0, k] },    // top right
      { x: x,          y: halfHeight,  in: [k, 0] },
      { x: -x,         y: halfHeight,  out: [-k, 0] },   // top left
      { x: -halfWidth, y: y,           in: [0, k] },
      { x: -halfWidth, y: -y,          out: [0, -k] },   // bottom left
      { x: -x,         y: -halfHeight, in: [-k, 0] },
    ]);
  },
};
```

A bolt circle: a loop, circles with stable names, outlines that are only drawn when they fit.

```js
// Bolt circle
//
// Points on a circle: x = r·cos(angle), y = r·sin(angle).
// JavaScript works in radians, so degrees are turned into radians first.
// The holes never grow into each other, and the flange and the centre hole are only drawn when
// they clear the holes, so every value in the fields gives outlines that do not cross.

export default {
  name: "Bolt circle",
  help: "Holes on a circle, for a flange for example.",

  params: {
    count:          { label: "Count",              type: "int",    default: 6,  min: 1, max: 360 },
    circleDiameter: { label: "Bolt circle Ø",      type: "length", default: 60, min: 1 },
    holeDiameter:   { label: "Hole Ø",             type: "length", default: 6,  min: 0.5 },
    startAngle:     { label: "Start angle",        type: "angle",  default: 90 },
    flange:         { label: "Flange Ø",           type: "length", default: 80, min: 0, help: "0: only the holes; drawn when it is larger than the holes" },
    centerHole:     { label: "Centre hole Ø",      type: "length", default: 20, min: 0 },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 11));
    for (let i = 0; i < 6; i++) {
      const angle = i * Math.PI / 3;
      pen.hollow(pen.disc(7 * Math.cos(angle), 7 * Math.sin(angle), 1.8));
    }
    pen.hollow(pen.disc(0, 0, 3));
  },

  draw({ count, circleDiameter, holeDiameter, startAngle, flange, centerHole }, cad) {
    const radius = circleDiameter / 2;
    const step = 360 / count;

    // Neighbouring holes are a chord apart; a hole takes at most 45 % of it.
    const chord = count > 1 ? 2 * radius * Math.sin(Math.PI / count) : Infinity;
    const holeRadius = Math.min(holeDiameter / 2, 0.45 * chord, 0.45 * radius);

    for (let i = 0; i < count; i++) {
      const degrees = startAngle + i * step;
      const radians = degrees * Math.PI / 180;
      const x = radius * Math.cos(radians);
      const y = radius * Math.sin(radians);
      cad.circle("hole " + (i + 1), x, y, holeRadius);
    }

    // The flange goes round the holes, the centre hole stays inside them.
    if (flange / 2 > radius + holeRadius) {
      cad.circle("flange", 0, 0, flange / 2);
    }
    if (centerHole > 0 && centerHole / 2 < radius - holeRadius) {
      cad.circle("center", 0, 0, centerHole / 2);
    }
  },
};
```

A slotted strip: a choice, a yes/no field, a default from the material's thickness, and sizes kept
within what fits whatever the values are.

```js
// Slotted strip
//
// A strip with slots that boards of the same material slide into, for a small shelf or a
// divider. The slot width starts at the board thickness (platte_d), so it fits the material.
// The slots share the length evenly; two optional screw holes sit in the solid band below them.

export default {
  name: "Slotted strip",
  help: "A strip with slots for boards of the same material.",

  params: {
    length:    { label: "Length",      type: "length", default: 200, min: 30, max: 2000 },
    width:     { label: "Width",       type: "length", default: 40,  min: 10, max: 500 },
    slots:     { label: "Slots",       type: "int",    default: 4,   min: 1,  max: 50 },
    slotWidth: { label: "Slot width",  type: "length", default: "platte_d", min: 1, help: "the thickness of the boards" },
    depth:     { label: "Slot depth",  type: "choice", default: "half", options: { half: "Half the width", third: "A third of the width" } },
    screws:    { label: "Screw holes", type: "bool",   default: true },
  },

  icon(pen) {
    // y goes down in the icon: the slots open towards the top (negative y)
    pen.solid([[-11, -5], [-8, -5], [-8, 0], [-5, 0], [-5, -5], [5, -5], [5, 0], [8, 0], [8, -5], [11, -5], [11, 5], [-11, 5]]);
  },

  draw({ length, width, slots, slotWidth, depth, screws }, cad) {
    // The zero point is the middle of the strip.
    const left = -length / 2;
    const right = length / 2;
    const bottom = -width / 2;
    const top = width / 2;

    const slotDepth = depth === "half" ? width / 2 : width / 3;

    // Each slot gets an equal share of the length; it never takes more than 80 % of it,
    // so neighbouring slots and the ends always keep some material between them.
    const pitch = length / slots;
    const gap = Math.min(slotWidth, pitch * 0.8);

    // Counter-clockwise: along the bottom, up the right end, then along the top edge from right
    // to left, going down into each slot and up again.
    const points = [[left, bottom], [right, bottom], [right, top]];
    for (let i = slots - 1; i >= 0; i--) {
      const middle = left + pitch * (i + 0.5);
      points.push([middle + gap / 2, top]);
      points.push([middle + gap / 2, top - slotDepth]);
      points.push([middle - gap / 2, top - slotDepth]);
      points.push([middle - gap / 2, top]);
    }
    points.push([left, top]);
    cad.polygon("strip", points);

    if (screws) {
      // The holes sit in the middle of the solid band below the slots, small enough to fit in it.
      const band = width - slotDepth;
      const y = bottom + band / 2;
      const radius = Math.min(2, band / 4);
      cad.circle("screw left", left + 8, y, radius);
      cad.circle("screw right", right - 8, y, radius);
    }
  },
};
```

More examples, from simple loops to an involute gear and a box with finger joints, are in the plugin
gallery: https://freegroup.github.io/CncCraft/hilfe/Help/page/plugin-galerie/index.html. There is
also a playground where the user can try your plugin in the browser before using it:
https://freegroup.github.io/CncCraft/playground/index.html

## How the user puts it into CncCraft

In CncCraft: the "+" next to "Plugins" in the tool palette opens the plugin window. There: "New
plugin" ("Neues Plugin"), replace the text with your file, "Save" ("Speichern"). The plugin appears
in the palette; a click on the drawing places it, and its values are under "Properties"
("Eigenschaften"). The plugin window shows mistakes with their line, and the folder the plugins are
kept in.

## Checklist before you answer

- [ ] `export default { … }` with `name`, `help`, `params`, `icon` and `draw`.
- [ ] Every field has `label`, `type` and `default`; the default fits the type and the limits.
- [ ] Counts are `"int"` with `min` and a sensible `max`; sizes are `"length"`; angles `"angle"`.
- [ ] Every value between `min` and `max` draws a valid shape (no radius ≤ 0, no crossing outlines).
- [ ] Every outline has a unique name that does not change with the values.
- [ ] Circles with `cad.circle`; exact arcs and round corners with `in`/`out` (0.5523 · r); smooth
  bends through a point with `tension`.
- [ ] Units: mm and degrees; radians only inside `Math.cos`/`Math.sin`.
- [ ] `draw`: y up. Icon: y down, within -12…12.
- [ ] No `import`, no `Date`, no network; loops bounded.
- [ ] Labels and help in the user's language; comments explain the idea.
- [ ] The answer is the whole file in one code block.
