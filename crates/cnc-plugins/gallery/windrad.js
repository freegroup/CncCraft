// Pinwheel
//
// Groups of five round holes forming a plus, with four slots turning around each plus like a
// pinwheel, after a perforated sheet. On a grid of square cells:
// - a plus takes its middle cell and the four cells beside it;
// - each slot takes two cells: it starts at a corner cell of the plus and leads away from it, one
//   per corner, turning round the plus (one lies flat, the next stands up, and so on);
// - plus and slots fill the grid without a gap and repeat every 3 cells across and 2 down, or
//   2 back and 3 down: 13 cells, 5 holes and 4 slots, per repeat. That lattice is what makes the
//   sheet look turned, though every slot lies straight.
// A cell is one hole plus the spacing, so every web is the spacing wide. Everything that fits into
// the field completely is drawn.

// One repeat, in cells: the plus, and the slots as [from cell, to cell].
const PLUS = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]];
const SLOTS = [
  [[1, 1], [1, 2]],
  [[-1, 1], [-2, 1]],
  [[-1, -1], [-1, -2]],
  [[1, -1], [2, -1]],
];

export default {
  name: "Windrad",
  help: "Je fünf runde Löcher bilden ein Plus, vier Schlitze drehen sich wie ein Windrad darum – wie ein gelochtes Blech.",

  params: {
    width:   { label: "Breite",  type: "length", default: 150, min: 40, max: 1000 },
    height:  { label: "Höhe",    type: "length", default: 150, min: 40, max: 1000 },
    hole:    { label: "Loch-Ø",  type: "length", default: 8,   min: 3,  help: "auch die Schlitzbreite: nicht kleiner als der Fräser" },
    spacing: { label: "Abstand", type: "length", default: 3,   min: 0.5, help: "Steg zwischen allen Löchern" },
  },

  icon(pen) {
    const c = 3.6;
    for (const [i, j] of PLUS) {
      pen.solid(pen.disc(i * c, j * c, 1.3));
    }
    for (const [[i0, j0], [i1, j1]] of SLOTS) {
      const w = i0 === i1 ? 2.6 : c + 2.6;
      const h = i0 === i1 ? c + 2.6 : 2.6;
      pen.solid(pen.rrect((i0 + i1) / 2 * c, (j0 + j1) / 2 * c, w, h, 1.3));
    }
  },

  draw({ width, height, hole, spacing }, cad) {
    const cell = hole + spacing;
    const r = hole / 2;
    const halfW = width / 2;
    const halfH = height / 2;
    // Whether a stretch from (x0, y0) to (x1, y1), r around, lies in the field.
    const inside = (x0, y0, x1, y1) =>
      Math.min(x0, x1) - r >= -halfW - 1e-9 && Math.max(x0, x1) + r <= halfW + 1e-9 &&
      Math.min(y0, y1) - r >= -halfH - 1e-9 && Math.max(y0, y1) + r <= halfH + 1e-9;

    // Enough repeats to cover the field: the lattice steps are (3, 2) and (-2, 3) cells.
    const reach = Math.ceil(Math.max(width, height) / cell / 3) + 2;
    let drawn = 0;
    for (let a = -reach; a <= reach; a++) {
      for (let b = -reach; b <= reach; b++) {
        const ci = 3 * a - 2 * b;
        const cj = 2 * a + 3 * b;
        const name = "group " + a + "/" + b;
        PLUS.forEach(([i, j], k) => {
          const x = (ci + i) * cell;
          const y = (cj + j) * cell;
          if (inside(x, y, x, y)) {
            cad.circle(name + " hole " + (k + 1), x, y, r);
            drawn++;
          }
        });
        SLOTS.forEach(([[i0, j0], [i1, j1]], k) => {
          const x0 = (ci + Math.min(i0, i1)) * cell;
          const x1 = (ci + Math.max(i0, i1)) * cell;
          const y0 = (cj + Math.min(j0, j1)) * cell;
          const y1 = (cj + Math.max(j0, j1)) * cell;
          if (!inside(x0, y0, x1, y1)) {
            return;
          }
          const flat = y0 === y1;
          cad.polygon(name + " slot " + (k + 1), flat
            ? [[x0, y0 - r], [x1, y0 - r], { x: x1 + r, y: y0, tension: 0.5 },
               [x1, y0 + r], [x0, y0 + r], { x: x0 - r, y: y0, tension: 0.5 }]
            : [[x0 + r, y0], [x0 + r, y1], { x: x0, y: y1 + r, tension: 0.5 },
               [x0 - r, y1], [x0 - r, y0], { x: x0, y: y0 - r, tension: 0.5 }]);
          drawn++;
        });
      }
    }
    if (drawn === 0) {
      throw new Error("Das Feld ist zu klein für dieses Loch");
    }
  },
};
