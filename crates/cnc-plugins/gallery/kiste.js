// Box (butt joints)
//
// Several parts, laid out flat next to each other, ready to be cut out.
// The thickness of the material defaults to the board's: "platte_d" is a
// project variable, worked out before the plugin sees it.
//
// How the parts go together: the front and back cover the whole width, the
// sides sit between them, and the bottom sits inside all four walls.

export default {
  name: "Kiste",
  help: "Eine Kiste aus stumpf gestoßenen Brettern, flach ausgelegt zum Ausschneiden.",

  params: {
    width:     { label: "Innenbreite", type: "length", default: 120, min: 10 },
    depth:     { label: "Innentiefe",  type: "length", default: 80,  min: 10 },
    height:    { label: "Innenhöhe",   type: "length", default: 60,  min: 10 },
    thickness: { label: "Materialstärke", type: "length", default: "platte_d", min: 1 },
    lid:       { label: "Deckel",      type: "bool",   default: false },
    gap:       { label: "Abstand",     type: "length", default: 10,  min: 0, help: "zwischen den Teilen" },
  },

  icon(pen) {
    pen.solid([[-10, -2], [2, -2], [2, 10], [-10, 10]]);
    pen.hollow([[-10, -2], [-4, -8], [8, -8], [2, -2]]);
    pen.hollow([[2, -2], [8, -8], [8, 4], [2, 10]]);
  },

  draw({ width, depth, height, thickness, lid, gap }, cad) {
    const t = thickness;

    // Every part as [name, width, height], in two rows.
    const rows = [
      [["front", width + 2 * t, height + t], ["back", width + 2 * t, height + t]],
      [["left", depth, height + t], ["right", depth, height + t], ["bottom", width, depth]],
    ];
    if (lid) {
      rows[0].push(["lid", width + 2 * t, depth + 2 * t]);
    }

    // Lay the rows out from the bottom up, and each row from left to right.
    let y = 0;
    for (const row of rows) {
      let x = 0;
      let rowHeight = 0;
      for (const [name, partWidth, partHeight] of row) {
        cad.polygon(name, [
          [x, y],
          [x + partWidth, y],
          [x + partWidth, y + partHeight],
          [x, y + partHeight],
        ]);
        x += partWidth + gap;
        rowHeight = Math.max(rowHeight, partHeight);
      }
      y += rowHeight + gap;
    }
  },
};
