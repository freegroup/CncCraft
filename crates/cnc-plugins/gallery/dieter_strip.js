// Dieter Strip
//
// Horizontal slots in a circle, split by a gap down the middle, like the Braun grilles by
// Dieter Rams. You give the outer diameter and the slot width; the rest follows the original
// (measured on it):
// - the rows are two slot widths apart, so slot and web are equally wide;
// - the gap down the middle is at least 1.4 slot widths;
// - the shortest pair, at the top and the bottom, is 6.8 slot widths long (over its round ends).
//   Rows whose slots would be shorter are left out, and the gap grows until the shortest
//   remaining pair is exactly that long, so no stubby slots appear;
// - the middle of every slot's outer round end lies on one circle, so the outer ends draw the
//   circle; the outer diameter runs over the edges of those round ends.

export default {
  name: "Dieter Strip",
  help: "Waagrechte Schlitze in einem Kreis, in der Mitte geteilt – wie bei den Braun-Lautsprechern von Dieter Rams. Reihen und Längen ergeben sich aus Durchmesser und Schlitzbreite.",

  params: {
    diameter:  { label: "Durchmesser",  type: "length", default: 153, min: 50, max: 1000, help: "außen, über die runden Enden" },
    slotWidth: { label: "Schlitzbreite", type: "length", default: 3,   min: 0.5 },
  },

  icon(pen) {
    for (const y of [-8, -4, 0, 4, 8]) {
      const half = Math.sqrt(100 - y * y);
      pen.solid(pen.rrect(-(half + 1) / 2, y, half - 1, 2, 1));
      pen.solid(pen.rrect((half + 1) / 2, y, half - 1, 2, 1));
    }
  },

  draw({ diameter, slotWidth }, cad) {
    const r = slotWidth / 2;
    const pitch = 2 * slotWidth;
    // The circle the middles of the outer round ends lie on.
    const reach = (diameter - slotWidth) / 2;
    // The distance between the round-end middles of the shortest slot (6.8 widths over its ends).
    const shortest = 6.8 * slotWidth - slotWidth;
    // The middle of the inner round end with the narrowest gap (1.4 widths).
    const narrowest = 0.7 * slotWidth + r;

    // Where the outer round end of a row lies.
    const outerAt = (row) => Math.sqrt(Math.max(0, reach * reach - (row * pitch) ** 2));

    // One slot from the round-end middle a to b (a < b) at height y.
    function slot(a, b, y) {
      return [
        [a, y - r],
        [b, y - r],
        { x: b + r, y: y, tension: 0.5 },
        [b, y + r],
        [a, y + r],
        { x: a - r, y: y, tension: 0.5 },
      ];
    }

    // The most rows above (and below) the middle whose slots still reach the shortest length.
    let rows = Math.floor(reach / pitch);
    while (rows >= 0 && outerAt(rows) - narrowest < shortest) {
      rows--;
    }
    if (rows < 0) {
      throw new Error("Der Durchmesser ist zu klein für diese Schlitzbreite");
    }
    // WHY: the gap grows until the outermost pair is exactly the shortest length, as in the original.
    const inner = outerAt(rows) - shortest;

    for (let row = -rows; row <= rows; row++) {
      const y = row * pitch;
      const outer = outerAt(row);
      cad.polygon("slot " + row + " left", slot(-outer, -inner, y));
      cad.polygon("slot " + row + " right", slot(inner, outer, y));
    }
  },
};
