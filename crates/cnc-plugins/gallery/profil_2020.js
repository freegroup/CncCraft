// Aluminium extrusion 2020, cross-section
//
// The end face of a 20 × 20 mm aluminium extrusion with a T-slot of 6 mm (type B) on each side:
// - outside 20 × 20 mm, the corners rounded with 1 mm;
// - each slot opens 6.2 mm wide through a lip 1.8 mm thick, and widens behind it to 11 mm;
// - from there its sides run in at 45° down to the core, 5.7 mm below the face;
// - the core has a bore of 4.2 mm, the core hole for an M5 thread in the end.
// These are the usual sizes; the inside differs by a few tenths between makers, so check them
// against your own extrusion before cutting anything that has to fit it. The outline is one closed
// contour with the four slots as notches in it, the bore a circle of its own.

const HALF = 10;        // half the outside
const CORNER = 1;       // radius of the outer corners
const OPENING = 3.1;    // half the slot's opening
const LIP = 1.8;        // thickness of the lip either side of the opening
const INSIDE = 5.5;     // half the slot's width behind the lip
const STRAIGHT = 1;     // how far the slot's side runs straight down behind the lip
const DEPTH = 5.7;      // from the face to the bottom of the slot
const BORE = 4.2;       // the bore in the core

export default {
  name: "Aluprofil 2020",
  help: "Die Stirnseite eines Aluprofils 20 × 20 mit Nut 6, zum Gravieren oder als Vorlage. Innenmaße typisch – gegen das eigene Profil prüfen.",

  params: {
    bore: { label: "Kernbohrung", type: "bool", default: true, help: "Ø 4,2 mm, das Kernloch für ein M5-Gewinde" },
  },

  icon(pen) {
    const s = 0.8;
    const side = [[-10, 10], [-3.1, 10], [-3.1, 8.2], [-5.5, 8.2], [-5.5, 7.2], [-2.6, 4.3], [2.6, 4.3], [5.5, 7.2], [5.5, 8.2], [3.1, 8.2], [3.1, 10]];
    const points = [];
    for (let k = 0; k < 4; k++) {
      for (const [x, y] of side) {
        // y points down in the icon; a quarter turn per side
        const [a, b] = k === 0 ? [x, y] : k === 1 ? [y, -x] : k === 2 ? [-x, -y] : [-y, x];
        points.push([a * s, -b * s]);
      }
    }
    pen.solid(points);
    pen.hollow(pen.disc(0, 0, 1.7));
  },

  draw({ bore }, cad) {
    const k = CORNER * 0.5522847498;
    const face = HALF;
    const under = HALF - LIP;
    const bottom = HALF - DEPTH;
    // The bottom of the slot ends where the 45° sides reach it.
    const floor = INSIDE - (under - STRAIGHT - bottom);
    // One side, the top one, from its left corner to its right one, going right.
    const side = [
      { x: -HALF + CORNER, y: face, in: [-k, 0] },
      [-OPENING, face],
      [-OPENING, under],
      [-INSIDE, under],
      [-INSIDE, under - STRAIGHT],
      [-floor, bottom],
      [floor, bottom],
      [INSIDE, under - STRAIGHT],
      [INSIDE, under],
      [OPENING, under],
      [OPENING, face],
      { x: HALF - CORNER, y: face, out: [k, 0] },
    ];
    // The other sides: the same, turned a quarter clockwise each time.
    const turn = ([x, y]) => [y, -x];
    const outline = [];
    let current = side;
    for (let q = 0; q < 4; q++) {
      outline.push(...current);
      current = current.map((p) => {
        if (Array.isArray(p)) return turn(p);
        const [x, y] = turn([p.x, p.y]);
        const turned = { x: x, y: y };
        if (p.in) turned.in = turn(p.in);
        if (p.out) turned.out = turn(p.out);
        return turned;
      });
    }
    cad.polygon("profile", outline);
    if (bore) {
      cad.circle("bore", 0, 0, BORE / 2);
    }
  },
};
