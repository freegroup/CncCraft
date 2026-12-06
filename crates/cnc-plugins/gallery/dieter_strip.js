// Dieter Strip
//
// Horizontal slots in a circle, split by a gap down the middle, like the Braun grilles by
// Dieter Rams. You give the outer diameter and the least slot width; everything keeps the
// proportions measured on the original:
// - the rows are two slot widths apart, so slot and web are equally wide;
// - the gap down the middle is 1.4 slot widths;
// - the shortest pair, at the top and the bottom, is 6.8 slot widths long over its round ends;
// - the middle of every slot's outer round end lies on one circle, so the outer ends draw it.
// With m rows above the middle, the outermost round-end middle lies 7 widths out and 2m widths up,
// so the circle's radius is width · √(7² + (2m)²). The original has m = 12: the 7-24-25 triangle,
// a radius of 25 and a diameter of 51 slot widths. For a given diameter we take the most rows whose slot
// width is still at least the one asked for, and widen the slots a little so it all fits exactly.

export default {
  name: "Dieter Strip",
  help: "Waagrechte Schlitze in einem Kreis, in der Mitte geteilt – wie bei den Braun-Lautsprechern von Dieter Rams. Reihen, Breite und Längen ergeben sich aus Durchmesser und Mindest-Schlitzbreite, in den Verhältnissen des Originals.",

  params: {
    diameter:  { label: "Durchmesser",  type: "length", default: 150, min: 50, max: 1000, help: "außen, über die runden Enden" },
    slotWidth: { label: "Schlitzbreite", type: "length", default: 3,   min: 0.5, help: "mindestens: sie wird etwas breiter, damit alles aufgeht" },
  },

  icon(pen) {
    for (const y of [-8, -4, 0, 4, 8]) {
      const half = Math.sqrt(100 - y * y);
      pen.solid(pen.rrect(-(half + 1) / 2, y, half - 1, 2, 1));
      pen.solid(pen.rrect((half + 1) / 2, y, half - 1, 2, 1));
    }
  },

  draw({ diameter, slotWidth: wanted }, cad) {
    // The width that makes m rows above the middle fit the diameter exactly.
    const widthFor = (m) => diameter / (1 + 2 * Math.sqrt(49 + 4 * m * m));

    // The most rows whose slots are still at least as wide as asked for (more rows, narrower slots).
    if (widthFor(0) < wanted) {
      throw new Error("Der Durchmesser ist zu klein: er muss mindestens 15 Schlitzbreiten groß sein");
    }
    let rows = 0;
    while (widthFor(rows + 1) >= wanted) {
      rows++;
    }
    const w = widthFor(rows);
    const r = w / 2;
    const pitch = 2 * w;
    // The circle the middles of the outer round ends lie on, and the inner round-end middle.
    const reach = (diameter - w) / 2;
    const inner = 0.7 * w + r;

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

    for (let row = -rows; row <= rows; row++) {
      const y = row * pitch;
      const outer = Math.sqrt(reach * reach - y * y);
      cad.polygon("slot " + row + " left", slot(-outer, -inner, y));
      cad.polygon("slot " + row + " right", slot(inner, outer, y));
    }
  },
};
