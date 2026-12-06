// Dense
//
// A square of diagonal bars that fade from thin to thick, measured on the original:
// - the square is split into cells; every cell holds one bar along its diagonal from the lower left
//   to the upper right, cut off at the cell's edges (so a thick bar becomes a hexagon);
// - how thick a bar is depends only on how far its cell is from the upper right corner, counted in
//   cells as the smaller of the distance to the top and to the right: the thickness steps evenly
//   from thin at the top and right edge to thick in the lower left corner, which draws an L;
// - in the original the bars touch at the cell corners; here they keep the spacing there, and the
//   thickest bars keep it to the neighbouring rows too, so every web can be milled.

export default {
  name: "Dense",
  help: "Ein Quadrat aus diagonalen Balken, die von oben rechts nach unten links von dünn zu dick werden.",

  params: {
    size:    { label: "Größe",        type: "length", default: 300, min: 100, max: 1000, help: "Seitenlänge des Quadrats" },
    cells:   { label: "Zellen",       type: "int",    default: 10,  min: 2,  max: 30,  help: "je Seite" },
    thin:    { label: "Dünnster Strich", type: "length", default: 3,  min: 0.5, help: "oben und rechts: nicht dünner als der Fräser" },
    thick:   { label: "Dickster Strich", type: "length", default: 18, min: 3,   help: "unten links; höchstens so dick, dass der Abstand zur nächsten Reihe bleibt" },
    spacing: { label: "Abstand",      type: "length", default: 3,   min: 0.5, help: "mindestens, zwischen den Balken" },
  },

  icon(pen) {
    for (let j = 0; j < 5; j++) {
      for (let i = 0; i < 5; i++) {
        const level = Math.min(j, 4 - i);
        const x = -10 + i * 4;
        const y = 6 - j * 4;
        pen.line([[x + 0.4, y + 0.4], [x + 3.6, y + 3.6]]);
        if (level > 1) {
          pen.line([[x + 0.4, y + 1.4], [x + 2.6, y + 3.6]]);
          pen.line([[x + 1.4, y + 0.4], [x + 3.6, y + 2.6]]);
        }
      }
    }
  },

  draw({ size, cells, thin, thick, spacing }, cad) {
    const cell = size / cells;
    // The bars of neighbouring rows lie one cell / √2 apart, measured across them.
    const room = cell / Math.SQRT2 - spacing;
    if (thin > room) {
      throw new Error("Die Zellen sind zu klein: der dünnste Strich darf hier höchstens " + room.toFixed(1) + " mm sein");
    }
    if (thin > thick) {
      throw new Error("Der dünnste Strich ist dicker als der dickste");
    }
    // WHY: the thickest bar would swallow the web to the next row; it is held to what leaves the spacing.
    const thickest = Math.min(thick, room);
    // WHY: each bar ends this far inside its cell's corners, so two bars meeting at a corner keep
    // the spacing (2 · inset · √2) between them.
    const inset = spacing / (2 * Math.SQRT2);

    for (let row = 0; row < cells; row++) {
      for (let column = 0; column < cells; column++) {
        const level = Math.min(row, cells - 1 - column);
        const width = thin + (thickest - thin) * level / (cells - 1);
        // How far the bar's edges reach along the cell's sides from the diagonal.
        const reach = width * Math.SQRT2 / 2;
        // The cell, inset at its corners; its lower left corner in millimetres.
        const x0 = -size / 2 + column * cell;
        const y0 = size / 2 - (row + 1) * cell;
        const lo = inset;
        const hi = cell - inset;
        cad.polygon("bar " + (row + 1) + "-" + (column + 1), [
          [x0 + lo, y0 + lo],
          [x0 + Math.min(hi, lo + reach), y0 + lo],
          [x0 + hi, y0 + Math.max(lo, hi - reach)],
          [x0 + hi, y0 + hi],
          [x0 + Math.max(lo, hi - reach), y0 + hi],
          [x0 + lo, y0 + Math.min(hi, lo + reach)],
        ]);
      }
    }
  },
};
