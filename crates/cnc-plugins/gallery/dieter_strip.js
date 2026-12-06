// Dieter Strip
//
// Horizontal slots in a circle, split by a gap down the middle, like the Braun grilles by
// Dieter Rams. You give the outer diameter and the slot width; the rest follows the original
// (measured on it):
// - the rows are two slot widths apart, so slot and web are equally wide;
// - the gap down the middle is 1.4 slot widths;
// - the middle of every slot's outer round end lies on one circle, so the outer ends draw the
//   circle; the outer diameter runs over the edges of those round ends.

export default {
  name: "Dieter Strip",
  help: "Waagrechte Schlitze in einem Kreis, in der Mitte geteilt – wie bei den Braun-Lautsprechern von Dieter Rams. Reihen und Längen ergeben sich aus Durchmesser und Schlitzbreite.",

  params: {
    diameter:  { label: "Durchmesser",  type: "length", default: 150, min: 20, max: 1000, help: "außen, über die runden Enden" },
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
    const gap = 1.4 * slotWidth;
    // The circle the middles of the outer round ends lie on.
    const reach = (diameter - slotWidth) / 2;
    // The middle of the inner round end, the same in every row.
    const inner = gap / 2 + r;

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

    const rows = Math.floor(reach / pitch);
    let drawn = 0;
    for (let row = -rows; row <= rows; row++) {
      const y = row * pitch;
      const outer = Math.sqrt(reach * reach - y * y);
      // WHY: near the top and bottom the circle may leave no room between gap and circle.
      if (outer <= inner) {
        continue;
      }
      cad.polygon("slot " + row + " left", slot(-outer, -inner, y));
      cad.polygon("slot " + row + " right", slot(inner, outer, y));
      drawn += 2;
    }
    if (drawn === 0) {
      throw new Error("Die Schlitze sind zu breit für diesen Durchmesser");
    }
  },
};
