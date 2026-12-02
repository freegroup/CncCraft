// Raspberry Pi mounting holes
//
// Data from a drawing: the hole positions come from the official mechanical
// drawings of the Raspberry Pi boards, measured from the board's lower left
// corner. A table (an object of objects) keeps such data in one place.

const BOARDS = {
  // Raspberry Pi 5, 4 Model B, 3 Model B and B+
  model_b: { width: 85, height: 56, holes: [[3.5, 3.5], [61.5, 3.5], [3.5, 52.5], [61.5, 52.5]] },
  // Raspberry Pi 3 Model A+
  model_a: { width: 65, height: 56, holes: [[3.5, 3.5], [61.5, 3.5], [3.5, 52.5], [61.5, 52.5]] },
  // Raspberry Pi Zero, Zero W and Zero 2 W
  zero:    { width: 65, height: 30, holes: [[3.5, 3.5], [61.5, 3.5], [3.5, 26.5], [61.5, 26.5]] },
};

export default {
  name: "Raspberry Pi",
  help: "Die Befestigungslöcher eines Raspberry Pi, auf Wunsch mit Umriss und Grundplatte.",

  params: {
    board:        { label: "Modell",       type: "choice", default: "model_b",
                    options: { model_b: "Pi 5 / 4 / 3 B", model_a: "Pi 3 A+", zero: "Pi Zero" } },
    holeDiameter: { label: "Bohrung-Ø",    type: "length", default: 2.7, min: 0.5, help: "2,7 für M2,5" },
    outline:      { label: "Platinenumriss", type: "bool", default: true, help: "zum Gravieren" },
    plateMargin:  { label: "Plattenrand",  type: "length", default: 10, min: 0, help: "0: ohne Grundplatte" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 22, 15, 2));
    pen.hollow(pen.disc(-8, -4.5, 1.5));
    pen.hollow(pen.disc(5, -4.5, 1.5));
    pen.hollow(pen.disc(-8, 4.5, 1.5));
    pen.hollow(pen.disc(5, 4.5, 1.5));
  },

  draw({ board, holeDiameter, outline, plateMargin }, cad) {
    const b = BOARDS[board];

    // Put the middle of the board on the zero point.
    const left = -b.width / 2;
    const bottom = -b.height / 2;

    for (let i = 0; i < b.holes.length; i++) {
      const [x, y] = b.holes[i];
      cad.circle("hole " + (i + 1), left + x, bottom + y, holeDiameter / 2);
    }

    // The boards have corners rounded with 3 mm.
    if (outline) {
      cad.polygon("board", roundedRectangle(b.width / 2, b.height / 2, 3));
    }
    if (plateMargin > 0) {
      cad.polygon("plate", roundedRectangle(b.width / 2 + plateMargin, b.height / 2 + plateMargin, 3 + plateMargin));
    }
  },
};

// A rectangle around the zero point whose corners are quarter circles of the given radius.
// Each corner is two points with a Bezier handle that makes the quarter circle.
function roundedRectangle(halfWidth, halfHeight, radius) {
  const r = Math.min(radius, halfWidth, halfHeight);
  const k = r * 0.5523;   // the handle length that turns a Bezier curve into a quarter circle
  const x = halfWidth;
  const y = halfHeight;
  return [
    { x: -x + r, y: -y, in: [-k, 0], out: [0, 0] },
    { x: x - r, y: -y, in: [0, 0], out: [k, 0] },
    { x: x, y: -y + r, in: [0, -k], out: [0, 0] },
    { x: x, y: y - r, in: [0, 0], out: [0, k] },
    { x: x - r, y: y, in: [k, 0], out: [0, 0] },
    { x: -x + r, y: y, in: [0, 0], out: [-k, 0] },
    { x: -x, y: y - r, in: [0, k], out: [0, 0] },
    { x: -x, y: -y + r, in: [0, 0], out: [0, -k] },
  ];
}
