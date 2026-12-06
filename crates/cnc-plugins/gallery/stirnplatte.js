// End plate for an aluminium extrusion
//
// A plate screwed onto the end of a 20-series aluminium extrusion (2020, 2040, 4040, 2060, …).
// Such a profile is built of 20 × 20 mm cells, and every cell has a core bore of 4.2 mm in its
// middle, into which an M5 thread is cut at the end. So the holes lie on a 20 mm grid, 10 mm in
// from the profile's edge: one for a 2020, two 20 mm apart for a 2040, four on a square for a 4040.
// Larger profiles such as a 4040 often have a big middle bore as well; it is not screwed into and
// is left out. The holes are M5 plus the clearance; the plate is the profile's face plus a rim.

const CELL = 20;   // the grid of the 20 series
const SCREW = 5;   // M5, into the threaded core bore

export default {
  name: "Stirnplatte",
  help: "Eine Platte für die Stirnseite eines Aluprofils der 20er-Serie (2020, 2040, 4040 …): M5-Löcher im 20-mm-Raster auf den Kernbohrungen.",

  params: {
    columns:   { label: "Breite",     type: "int",    default: 2,   min: 1, max: 8, help: "in 20 mm: 1 für 20, 2 für 40, 3 für 60 …" },
    rows:      { label: "Höhe",       type: "int",    default: 1,   min: 1, max: 8, help: "in 20 mm: 2040 ist 2 × 1, 4040 ist 2 × 2" },
    clearance: { label: "Spiel",      type: "length", default: 0.4, min: 0, max: 3, help: "so viel größer werden die Löcher im Durchmesser" },
    rim:       { label: "Rand",       type: "length", default: 0,   min: 0, max: 100, help: "so weit steht die Platte über das Profil hinaus" },
    corner:    { label: "Eckradius",  type: "length", default: 1,   min: 0, max: 20 },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 20, 11, 1.5));
    pen.hollow(pen.disc(-5, 0, 1.8));
    pen.hollow(pen.disc(5, 0, 1.8));
  },

  draw({ columns, rows, clearance, rim, corner }, cad) {
    const halfW = columns * CELL / 2 + rim;
    const halfH = rows * CELL / 2 + rim;
    // WHY: a radius of the full half height would make two corners meet in one point
    const r = Math.min(corner, 0.99 * Math.min(halfW, halfH));

    for (let row = 0; row < rows; row++) {
      for (let column = 0; column < columns; column++) {
        const x = (column - (columns - 1) / 2) * CELL;
        const y = ((rows - 1) / 2 - row) * CELL;
        cad.circle("hole " + (row + 1) + "-" + (column + 1), x, y, (SCREW + clearance) / 2);
      }
    }

    // The plate, its corners exact quarter circles.
    if (r <= 0) {
      cad.polygon("plate", [[-halfW, -halfH], [halfW, -halfH], [halfW, halfH], [-halfW, halfH]]);
      return;
    }
    const k = r * 0.5522847498;
    cad.polygon("plate", [
      { x: -halfW + r, y: -halfH, in: [-k, 0] }, { x: halfW - r, y: -halfH, out: [k, 0] },
      { x: halfW, y: -halfH + r, in: [0, -k] }, { x: halfW, y: halfH - r, out: [0, k] },
      { x: halfW - r, y: halfH, in: [k, 0] }, { x: -halfW + r, y: halfH, out: [-k, 0] },
      { x: -halfW, y: halfH - r, in: [0, k] }, { x: -halfW, y: -halfH + r, out: [0, -k] },
    ]);
  },
};
