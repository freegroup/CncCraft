// Honeycomb
//
// A pattern: one small shape (a hexagon) repeated on a grid.
// Every second row is shifted by half a cell, and only cells that fit
// completely inside the frame are drawn.

export default {
  name: "Wabenmuster",
  help: "Sechseckige Löcher in Wabenform, zum Beispiel für ein Lüftungsgitter.",

  params: {
    width:     { label: "Breite",  type: "length", default: 120, min: 10 },
    height:    { label: "Höhe",    type: "length", default: 80,  min: 10 },
    cell:      { label: "Wabe-Ø",  type: "length", default: 12,  min: 2, help: "über die Ecken gemessen" },
    web:       { label: "Steg",    type: "length", default: 3,   min: 0.5 },
    drawFrame: { label: "Rahmen",  type: "bool",   default: true },
  },

  icon(pen) {
    pen.solid(pen.polygon(6, 5, -6, -4));
    pen.solid(pen.polygon(6, 5, 6, -4));
    pen.solid(pen.polygon(6, 5, 0, 6));
  },

  draw({ width, height, cell, web, drawFrame }, cad) {
    const radius = cell / 2;                         // middle to corner
    const halfFlat = radius * Math.sqrt(3) / 2;      // middle to a flat side

    // Distance between two cell middles, side by side and row to row.
    const stepX = 2 * halfFlat + web;
    const stepY = stepX * Math.sqrt(3) / 2;

    function hexagon(cx, cy) {
      const corners = [];
      for (let i = 0; i < 6; i++) {
        const angle = Math.PI / 2 + i * Math.PI / 3;
        corners.push([cx + radius * Math.cos(angle), cy + radius * Math.sin(angle)]);
      }
      return corners;
    }

    // A cell fits when it keeps one web's width from the edge.
    function fits(cx, cy) {
      const fitsAcross = Math.abs(cx) + halfFlat + web <= width / 2;
      const fitsUp = Math.abs(cy) + radius + web <= height / 2;
      return fitsAcross && fitsUp;
    }

    const rows = Math.ceil(height / stepY);
    const columns = Math.ceil(width / stepX);
    let number = 0;

    for (let row = -rows; row <= rows; row++) {
      const shift = row % 2 === 0 ? 0 : stepX / 2;
      for (let column = -columns; column <= columns; column++) {
        const cx = column * stepX + shift;
        const cy = row * stepY;
        if (fits(cx, cy)) {
          number++;
          cad.polygon("cell " + number, hexagon(cx, cy));
        }
      }
    }

    if (drawFrame) {
      const x = width / 2;
      const y = height / 2;
      cad.polygon("frame", [[-x, -y], [x, -y], [x, y], [-x, y]]);
    }
  },
};
