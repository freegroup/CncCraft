// NEMA 23 stepper motor mount
//
// The openings for a NEMA 23 stepper motor: the four M5 screw holes on a 47.14 mm square and the
// opening for the centring collar (pilot, Ø 38.1 mm) round the shaft. The face of the motor is
// 56.4 mm square. These are the usual NEMA 23 sizes; check them against the data sheet of your motor.
// Every opening is drawn at its nominal size plus the clearance, on the diameter: cut exactly to
// size, the collar and the screws would not go in. With a slot length all openings become slots
// along x, so the motor can slide to tension a belt.

const FACE = 56.4;     // the square front of the motor
const SPACING = 47.14;  // how far apart the screw holes are, across
const SCREW = 5;     // the screw that holds the motor (M5), its nominal diameter
const PILOT = 38.1;   // the diameter of the centring collar

export default {
  name: "NEMA 23",
  help: "Bohrungen und Zentrieröffnung für einen NEMA-23-Schrittmotor, mit Spiel und auf Wunsch als Langlöcher zum Spannen.",

  params: {
    clearance: { label: "Spiel",       type: "length", default: 0.4, min: 0, max: 3, help: "so viel größer wird jede Öffnung im Durchmesser, damit Bund und Schrauben hineingehen" },
    slot:      { label: "Langloch",    type: "length", default: 0,   min: 0, max: 30, help: "so weit lässt sich der Motor in x verschieben, zum Spannen eines Riemens; 0 = runde Löcher" },
    outline:   { label: "Motorumriss", type: "bool",   default: true, help: "die Stirnfläche des Motors, zum Gravieren" },
    plate:     { label: "Plattenrand", type: "length", default: 8,   min: 0, max: 100, help: "so weit steht die Grundplatte über den Motor hinaus; 0 = keine Platte" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 16, 16, 2));
    pen.solid(pen.disc(0, 0, 4.5));
    for (const [x, y] of [[-6, -6], [6, -6], [6, 6], [-6, 6]]) {
      pen.solid(pen.disc(x, y, 1));
    }
  },

  draw({ clearance, slot, outline, plate }, cad) {
    const half = SPACING / 2;

    // An opening of diameter d round (x, y): a circle, or a slot `slot` long along x.
    function opening(name, x, y, d) {
      const r = d / 2;
      if (slot <= 0) {
        cad.circle(name, x, y, r);
        return;
      }
      const x0 = x - slot / 2;
      const x1 = x + slot / 2;
      cad.polygon(name, [
        [x0, y - r], [x1, y - r], { x: x1 + r, y: y, tension: 0.5 },
        [x1, y + r], [x0, y + r], { x: x0 - r, y: y, tension: 0.5 },
      ]);
    }

    opening("pilot", 0, 0, PILOT + clearance);
    [[-half, -half], [half, -half], [half, half], [-half, half]].forEach(([x, y], k) => {
      opening("screw " + (k + 1), x, y, SCREW + clearance);
    });

    if (outline) {
      cad.polygon("motor", square(FACE / 2, 0.15));
    }
    if (plate > 0) {
      // WHY: the plate grows with the slot, so the motor still fits on it at both ends.
      const w = FACE / 2 + plate;
      cad.polygon("plate", rectangle(w + slot / 2, w, 0.2));
    }
  },
};

// A square around the zero point; the tension rounds its corners.
function square(half, tension) {
  return rectangle(half, half, tension);
}

function rectangle(halfWidth, halfHeight, tension) {
  return [
    { x: -halfWidth, y: -halfHeight, tension: tension },
    { x: halfWidth, y: -halfHeight, tension: tension },
    { x: halfWidth, y: halfHeight, tension: tension },
    { x: -halfWidth, y: halfHeight, tension: tension },
  ];
}
