// Honeycomb area
//
// Fills a rectangle (centred at [0, 0]) with hexagonal cells and cuts the cells at its border,
// so the pattern covers the whole area, for a grille that is set into a larger part.
//
// The hexagons lie flat (straight edges at the top and bottom); their "diameter" is the distance
// between two parallel edges. Neighbouring cells keep the web width between them in every
// direction: straight up, and diagonally, where the centres are 30° off the horizontal.
// A cell that crosses the border is clipped against it, one border line after the other
// (Sutherland–Hodgman), so each piece stays a clean, closed outline.

export default {
  name: "Wabenfläche",
  help: "Eine Fläche voller Waben mit einstellbarem Steg; am Rand werden die Waben abgeschnitten.",

  params: {
    width:        { label: "Breite",           type: "length", default: 120, min: 5, max: 3000 },
    height:       { label: "Höhe",             type: "length", default: 80,  min: 5, max: 3000 },
    cellDiameter: { label: "Wabendurchmesser", type: "length", default: 16,  min: 2, max: 1000, help: "Abstand zweier gegenüberliegender Kanten einer Wabe" },
    webWidth:     { label: "Stegbreite",       type: "length", default: 3,   min: 0, max: 200,  help: "Material zwischen zwei Waben; 0: Waben stoßen aneinander" },
  },

  icon(pen) {
    // the area's frame, and flat hexagons as in the drawing (corners left and right)
    pen.outline(pen.rrect(0, 0, 22, 16, 0.5));
    for (const [x, y] of [[-6.5, -3], [-6.5, 3], [0, 0], [6.5, -3], [6.5, 3]]) {
      const hexagon = [];
      for (let k = 0; k < 6; k++) {
        hexagon.push([x + 2.7 * Math.cos(k * Math.PI / 3), y + 2.7 * Math.sin(k * Math.PI / 3)]);
      }
      pen.hollow(hexagon);
    }
  },

  draw({ width, height, cellDiameter, webWidth }, cad) {
    const halfWidth = width / 2;
    const halfHeight = height / 2;

    // A flat hexagon: its corners lie on a circle of radius r, its parallel edges are √3 · r apart.
    const r = cellDiameter / Math.sqrt(3);
    const fullArea = 1.5 * Math.sqrt(3) * r * r;

    // From one cell to the next: straight up by one cell plus a web; one column to the side and
    // half a row up, so that along that diagonal the gap is one web too.
    const rowStep = Math.sqrt(3) * r + webWidth;
    const colStep = 1.5 * r + webWidth * Math.sqrt(3) / 2;

    // The columns and rows that can touch the rectangle, counted from the middle.
    const cols = Math.ceil((halfWidth + r) / colStep);
    const rows = Math.ceil((halfHeight + rowStep) / rowStep);

    // Too many cells would be more than a drawing can hold: say so instead of drawing a part.
    const MAX_CELLS = 10000;
    const cells = (2 * cols + 1) * (2 * rows + 1);
    if (cells > MAX_CELLS) {
      throw new Error(`etwa ${cells} Waben, höchstens ${MAX_CELLS}: größere Waben oder eine kleinere Fläche wählen`);
    }

    // Keep the part of `polygon` on one side of a border line: `axis` 0 is x, 1 is y; `limit` is
    // where the line lies; `keepBelow` keeps what is less than the limit.
    function clip(polygon, axis, limit, keepBelow) {
      const inside = (p) => (keepBelow ? p[axis] <= limit : p[axis] >= limit);
      const crossing = (a, b) => {
        const t = (limit - a[axis]) / (b[axis] - a[axis]);
        return [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
      };
      const kept = [];
      for (let i = 0; i < polygon.length; i++) {
        const current = polygon[i];
        const previous = polygon[(i + polygon.length - 1) % polygon.length];
        if (inside(current) !== inside(previous)) {
          kept.push(crossing(previous, current));
        }
        if (inside(current)) {
          kept.push(current);
        }
      }
      return kept;
    }

    // A corner that lies right on a border line comes out twice in a row: keep it once.
    function withoutRepeats(polygon) {
      const same = (a, b) => Math.abs(a[0] - b[0]) < 1e-9 && Math.abs(a[1] - b[1]) < 1e-9;
      return polygon.filter((p, i) => !same(p, polygon[(i + 1) % polygon.length]));
    }

    function area(polygon) {
      let twice = 0;
      for (let i = 0; i < polygon.length; i++) {
        const [x1, y1] = polygon[i];
        const [x2, y2] = polygon[(i + 1) % polygon.length];
        twice += x1 * y2 - x2 * y1;
      }
      return Math.abs(twice) / 2;
    }

    for (let col = -cols; col <= cols; col++) {
      // every second column sits half a row higher
      const shift = Math.abs(col % 2) === 1 ? rowStep / 2 : 0;
      for (let row = -rows; row <= rows; row++) {
        const cx = col * colStep;
        const cy = row * rowStep + shift;

        let cell = [];
        for (let k = 0; k < 6; k++) {
          const angle = k * Math.PI / 3;
          cell.push([cx + r * Math.cos(angle), cy + r * Math.sin(angle)]);
        }
        cell = clip(cell, 0, -halfWidth, false);
        cell = clip(cell, 0, halfWidth, true);
        cell = clip(cell, 1, -halfHeight, false);
        cell = withoutRepeats(clip(cell, 1, halfHeight, true));

        // A sliver at the border is too small to mill: leave it out. A sliver is under 5 % of a
        // whole cell, and under 5 % of the area too (one huge cell may be all there is).
        if (cell.length >= 3 && area(cell) >= 0.05 * Math.min(fullArea, width * height)) {
          // named after its place in the grid, so it keeps its name when the size changes
          cad.polygon(`cell ${col} ${row}`, cell);
        }
      }
    }
  },
};
