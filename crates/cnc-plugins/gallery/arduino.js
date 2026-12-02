// Arduino mounting holes
//
// The hole positions of the Arduino UNO and Mega 2560, from the official board
// files. They are given there in thousandths of an inch (mil); a small helper
// turns them into millimetres. The board outline is drawn as a plain rectangle.

const MIL = 0.0254;   // one thousandth of an inch, in mm

const BOARDS = {
  uno:  { width: 2700, height: 2100, holes: [[550, 100], [600, 2000], [2600, 300], [2600, 1400]] },
  mega: { width: 4000, height: 2100, holes: [[550, 100], [600, 2000], [2600, 300], [2600, 1400], [3550, 2000], [3800, 100]] },
};

export default {
  name: "Arduino",
  help: "Die Befestigungslöcher eines Arduino UNO oder Mega 2560, mit Umriss und Grundplatte.",

  params: {
    board:        { label: "Modell",         type: "choice", default: "uno",
                    options: { uno: "UNO", mega: "Mega 2560" } },
    holeDiameter: { label: "Bohrung-Ø",      type: "length", default: 3.2, min: 0.5, help: "3,2 für M3" },
    outline:      { label: "Platinenumriss", type: "bool",   default: true, help: "vereinfacht, zum Gravieren" },
    plateMargin:  { label: "Plattenrand",    type: "length", default: 10,   min: 0, help: "0: ohne Grundplatte" },
  },

  icon(pen) {
    pen.solid([[-11, -7], [11, -7], [11, 7], [-11, 7]]);
    pen.hollow(pen.disc(-6, -5, 1.4));
    pen.hollow(pen.disc(-5, 5, 1.4));
    pen.hollow(pen.disc(9, -3, 1.4));
    pen.hollow(pen.disc(9, 3, 1.4));
  },

  draw({ board, holeDiameter, outline, plateMargin }, cad) {
    const b = BOARDS[board];
    const width = b.width * MIL;
    const height = b.height * MIL;

    // Put the middle of the board on the zero point.
    const left = -width / 2;
    const bottom = -height / 2;

    for (let i = 0; i < b.holes.length; i++) {
      const [x, y] = b.holes[i];
      cad.circle("hole " + (i + 1), left + x * MIL, bottom + y * MIL, holeDiameter / 2);
    }

    if (outline) {
      cad.polygon("board", rectangle(width / 2, height / 2, 0));
    }
    if (plateMargin > 0) {
      cad.polygon("plate", rectangle(width / 2 + plateMargin, height / 2 + plateMargin, 0.2));
    }
  },
};

// A rectangle around the zero point; the tension rounds its corners.
function rectangle(halfWidth, halfHeight, tension) {
  return [
    { x: -halfWidth, y: -halfHeight, tension: tension },
    { x: halfWidth, y: -halfHeight, tension: tension },
    { x: halfWidth, y: halfHeight, tension: tension },
    { x: -halfWidth, y: halfHeight, tension: tension },
  ];
}
