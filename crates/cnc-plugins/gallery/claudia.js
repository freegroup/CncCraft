// Claudia
//
// A fixed motif of dots, slanted slots and one X, measured on the original. Everything sits on a
// grid of 8 × 8 points (only the points whose column plus row is even are used): the dots on grid
// points, the slots from one grid point to the next diagonal one, the X around a grid point with
// its four arms reaching the diagonal neighbours. The elements grow from small dots on the left to
// wide slots and the X on the right.
//
// The motif has no free parts: it is scaled as a whole, so the X grows with it and all proportions
// stay as in the original. The smallest dot is 0.44 grid steps, so at the default size of 80 mm it
// is 4.5 mm; below about 53 mm it gets smaller than a 3 mm cutter.

// Sizes in grid steps, as measured (the grid step is 22.5 px in the original).
const DOTS = [
  // [column, row (from the top), diameter]
  [0, 0, 0.444], [2, 0, 0.444], [4, 0, 0.8], [6, 0, 0.8],
  [1, 1, 0.667],
  [0, 2, 0.667], [2, 2, 0.8],
  [1, 3, 0.8], [3, 3, 0.8],
  [0, 4, 0.444],
  [1, 5, 0.8],
  [0, 6, 0.444], [4, 6, 0.8],
  [1, 7, 0.667], [7, 7, 0.667],
];
const SLOTS = [
  // [column, row, column, row, width]: the middles of the two round ends
  [3, 1, 4, 2, 0.978],
  [2, 4, 3, 5, 0.8],
  [4, 4, 5, 5, 0.978],
  [6, 4, 7, 5, 0.978],
  [2, 6, 3, 7, 0.556],
  [5, 7, 6, 6, 0.978],
];
// The X: its middle, and the width of its arms; each arm reaches one diagonal grid point.
const CROSS = [6, 2, 1.111];

export default {
  name: "Claudia",
  help: "Ein festes Motiv aus Punkten, schrägen Schlitzen und einem X. Es wird als Ganzes skaliert, damit das X mitwächst.",

  params: {
    size: { label: "Größe", type: "length", default: 80, min: 20, max: 1000, help: "Breite des Motivs; das kleinste Loch ist 1/18 davon – unter 53 mm kleiner als ein 3-mm-Fräser" },
  },

  icon(pen) {
    for (const [c, r, d] of DOTS) {
      pen.solid(pen.disc((c - 3.5) * 2.6, (r - 3.5) * 2.6, d * 1.3));
    }
    for (const [c0, r0, c1, r1] of SLOTS) {
      pen.line([[(c0 - 3.5) * 2.6, (r0 - 3.5) * 2.6], [(c1 - 3.5) * 2.6, (r1 - 3.5) * 2.6]]);
    }
    const [c, r] = CROSS;
    pen.line([[(c - 4.5) * 2.6, (r - 4.5) * 2.6], [(c - 2.5) * 2.6, (r - 2.5) * 2.6]]);
    pen.line([[(c - 2.5) * 2.6, (r - 4.5) * 2.6], [(c - 4.5) * 2.6, (r - 2.5) * 2.6]]);
  },

  draw({ size }, cad) {
    // The motif's outline in grid steps, to scale it to the size and centre it.
    let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
    const take = (c, r, half) => {
      left = Math.min(left, c - half);
      right = Math.max(right, c + half);
      top = Math.min(top, r - half);
      bottom = Math.max(bottom, r + half);
    };
    for (const [c, r, d] of DOTS) take(c, r, d / 2);
    for (const [c0, r0, c1, r1, w] of SLOTS) {
      take(c0, r0, w / 2);
      take(c1, r1, w / 2);
    }
    const [cc, cr, cw] = CROSS;
    take(cc - 1, cr - 1, cw / 2);
    take(cc + 1, cr + 1, cw / 2);

    const step = size / (right - left);
    const midC = (left + right) / 2;
    const midR = (top + bottom) / 2;
    // A grid point in millimetres, centred, with y pointing up.
    const at = (c, r) => [(c - midC) * step, (midR - r) * step];

    DOTS.forEach(([c, r, d], k) => {
      const [x, y] = at(c, r);
      cad.circle("dot " + (k + 1), x, y, d * step / 2);
    });

    // A slot with round ends between the points p and q, w wide.
    SLOTS.forEach(([c0, r0, c1, r1, w], k) => {
      const p = at(c0, r0);
      const q = at(c1, r1);
      const len = Math.hypot(q[0] - p[0], q[1] - p[1]);
      const d = [(q[0] - p[0]) / len, (q[1] - p[1]) / len];
      const n = [-d[1], d[0]];
      const h = w * step / 2;
      cad.polygon("slot " + (k + 1), [
        [p[0] + n[0] * h, p[1] + n[1] * h],
        [q[0] + n[0] * h, q[1] + n[1] * h],
        { x: q[0] + d[0] * h, y: q[1] + d[1] * h, tension: 0.5 },
        [q[0] - n[0] * h, q[1] - n[1] * h],
        [p[0] - n[0] * h, p[1] - n[1] * h],
        { x: p[0] - d[0] * h, y: p[1] - d[1] * h, tension: 0.5 },
      ]);
    });

    // WHY: the X is one outline, not two crossing slots, so it is milled as one hole.
    const [mx, my] = at(cc, cr);
    const h = cw * step / 2;
    const arm = Math.SQRT2 * step;
    const outline = [];
    for (let k = 0; k < 4; k++) {
      // The arm pointing at 45° + k · 90°, with its sides and round end.
      const a = Math.PI / 4 + k * Math.PI / 2;
      const d = [Math.cos(a), Math.sin(a)];
      const n = [-d[1], d[0]];
      outline.push([mx + d[0] * arm - n[0] * h, my + d[1] * arm - n[1] * h]);
      outline.push({ x: mx + d[0] * (arm + h), y: my + d[1] * (arm + h), tension: 0.5 });
      outline.push([mx + d[0] * arm + n[0] * h, my + d[1] * arm + n[1] * h]);
      // The inner corner between this arm and the next.
      outline.push([mx + (d[0] + n[0]) * h, my + (d[1] + n[1]) * h]);
    }
    cad.polygon("X", outline);
  },
};
