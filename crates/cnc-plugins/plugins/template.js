// A plugin draws a shape from a few values. Everything in mm, y goes up, [0, 0] is where it is placed.
export default {
  name: "Mein Plugin",
  help: "Was es zeichnet, in einem Satz.",

  // the fields in the properties; types: int, number, length, angle, bool, text, choice
  params: {
    width:  { label: "Breite", type: "length", default: 60, min: 1 },
    height: { label: "Höhe",   type: "length", default: 40, min: 1 },
    round:  { label: "Rundung", type: "number", default: 0.2, min: 0, max: 1 },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 20, 14, 3));
  },

  // each outline has a name, so toolpaths keep to it when the values change
  draw({ width, height, round }, cad) {
    const [x, y] = [width / 2, height / 2];
    cad.polygon("outline", [
      [-x, -y],
      [x, -y],
      { x, y, tension: round },
      { x: -x, y, tension: round },
    ]);
  },
};
