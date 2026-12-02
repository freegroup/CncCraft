// Grid of holes
//
// Two loops, one inside the other, make a grid: rows times columns.
// With "offset" every second row moves by half a spacing.

export default {
  name: "Lochraster",
  help: "Ein Raster aus Bohrungen, Spalten mal Reihen.",

  params: {
    columns:  { label: "Spalten",     type: "int",    default: 5,  min: 1, max: 100 },
    rows:     { label: "Reihen",      type: "int",    default: 4,  min: 1, max: 100 },
    spacing:  { label: "Abstand",     type: "length", default: 15, min: 1 },
    diameter: { label: "Durchmesser", type: "length", default: 4,  min: 0.5 },
    offset:   { label: "Versetzt",    type: "bool",   default: false, help: "jede zweite Reihe um einen halben Abstand verschoben" },
  },

  icon(pen) {
    for (const x of [-7, 0, 7]) {
      pen.solid(pen.disc(x, -6, 2.4));
      pen.solid(pen.disc(x, 6, 2.4));
    }
  },

  draw({ columns, rows, spacing, diameter, offset }, cad) {
    // Centre the grid on the zero point.
    const firstX = -((columns - 1) * spacing) / 2;
    const firstY = -((rows - 1) * spacing) / 2;

    for (let row = 0; row < rows; row++) {
      // Every second row (1, 3, 5, ...) may be shifted.
      let shift = 0;
      if (offset && row % 2 === 1) {
        shift = spacing / 2;
      }

      for (let column = 0; column < columns; column++) {
        const x = firstX + column * spacing + shift;
        const y = firstY + row * spacing;
        cad.circle("hole " + (row + 1) + "-" + (column + 1), x, y, diameter / 2);
      }
    }
  },
};
