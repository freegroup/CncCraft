// Pinwheel
//
// Horizontal and vertical slots with round ends laid like a pinwheel around round holes, after a
// perforated sheet. The field is made of blocks of 3 × 3 cells: a round hole in the middle cell
// and four slots of two cells each around it, turning one way – top and bottom lie flat, left and
// right stand up. Blocks side by side give the woven look.
// - A cell is one hole plus the spacing; the round holes are as wide as the slots.
// - A slot covers two cells, less the spacing, so every web is the spacing wide.

export default {
  name: "Windrad",
  help: "Waagrechte und senkrechte Schlitze, die sich wie ein Windrad um runde Löcher legen – wie ein gelochtes Blech.",

  params: {
    columns: { label: "Blöcke quer",  type: "int",    default: 4, min: 1, max: 30, help: "je 3 Felder" },
    rows:    { label: "Blöcke hoch",  type: "int",    default: 4, min: 1, max: 30, help: "je 3 Felder" },
    hole:    { label: "Loch-Ø",       type: "length", default: 8, min: 0.5, help: "auch die Schlitzbreite: nicht kleiner als der Fräser" },
    spacing: { label: "Abstand",      type: "length", default: 3, min: 0.5, help: "Steg zwischen allen Löchern" },
  },

  icon(pen) {
    const c = 3.4;
    pen.solid(pen.disc(0, 0, 1.3));
    pen.solid(pen.rrect(-c / 2, -c, 2 * c - 0.8, 2.6, 1.3));
    pen.solid(pen.rrect(c / 2, c, 2 * c - 0.8, 2.6, 1.3));
    pen.solid(pen.rrect(c, -c / 2, 2.6, 2 * c - 0.8, 1.3));
    pen.solid(pen.rrect(-c, c / 2, 2.6, 2 * c - 0.8, 1.3));
  },

  draw({ columns, rows, hole, spacing }, cad) {
    const cell = hole + spacing;
    const r = hole / 2;
    // The middle of cell (i, j) of the whole field, centred, with j counted from the top.
    const across = 3 * columns;
    const down = 3 * rows;
    const at = (i, j) => [(i - (across - 1) / 2) * cell, ((down - 1) / 2 - j) * cell];

    // A slot with round ends between the middles of two neighbouring cells.
    function slot(name, a, b) {
      const [x0, y0] = at(a[0], a[1]);
      const [x1, y1] = at(b[0], b[1]);
      const flat = y0 === y1;
      const lo = flat ? [Math.min(x0, x1), y0] : [x0, Math.min(y0, y1)];
      const hi = flat ? [Math.max(x0, x1), y0] : [x0, Math.max(y0, y1)];
      cad.polygon(name, flat
        ? [[lo[0], lo[1] - r], [hi[0], hi[1] - r], { x: hi[0] + r, y: hi[1], tension: 0.5 },
           [hi[0], hi[1] + r], [lo[0], lo[1] + r], { x: lo[0] - r, y: lo[1], tension: 0.5 }]
        : [[lo[0] + r, lo[1]], [hi[0] + r, hi[1]], { x: hi[0], y: hi[1] + r, tension: 0.5 },
           [hi[0] - r, hi[1]], [lo[0] - r, lo[1]], { x: lo[0], y: lo[1] - r, tension: 0.5 }]);
    }

    for (let by = 0; by < rows; by++) {
      for (let bx = 0; bx < columns; bx++) {
        const i = 3 * bx;
        const j = 3 * by;
        const name = "block " + (by + 1) + "-" + (bx + 1);
        const [mx, my] = at(i + 1, j + 1);
        cad.circle(name + " hole", mx, my, r);
        // The four slots turning around the hole: top, right, bottom, left.
        slot(name + " top", [i, j], [i + 1, j]);
        slot(name + " right", [i + 2, j], [i + 2, j + 1]);
        slot(name + " bottom", [i + 1, j + 2], [i + 2, j + 2]);
        slot(name + " left", [i, j + 1], [i, j + 2]);
      }
    }
  },
};
