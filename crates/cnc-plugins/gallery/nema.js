// NEMA stepper motor mount
//
// The openings for a NEMA stepper motor: the four screw holes on a square and the opening for the
// centring collar (pilot) round the shaft. Sizes after the usual NEMA frame sizes:
// - face: the square front of the motor;
// - spacing: how far apart the screw holes are, across;
// - screw: the screw that holds the motor (its nominal diameter);
// - pilot: the diameter of the centring collar.
// Every opening is drawn at its nominal size plus the clearance, on the diameter: cut exactly to
// size, the collar and the screws would not go in. With a slot length all openings become slots
// along x, so the motor can slide to tension a belt.

const MOTORS = {
  nema14: { face: 35.2, spacing: 26,    screw: 3, pilot: 22 },
  nema17: { face: 42.3, spacing: 31,    screw: 3, pilot: 22 },
  nema23: { face: 56.4, spacing: 47.14, screw: 5, pilot: 38.1 },
  nema24: { face: 60,   spacing: 47.14, screw: 5, pilot: 38.1 },
  nema34: { face: 86,   spacing: 69.6,  screw: 5, pilot: 73 },
};

export default {
  name: "NEMA-Motor",
  help: "Bohrungen und Zentrieröffnung für einen NEMA-Schrittmotor (14, 17, 23, 24, 34), mit Spiel und auf Wunsch als Langlöcher zum Spannen.",

  params: {
    motor:     { label: "Motor",          type: "choice", default: "nema17",
                 options: { nema14: "NEMA 14", nema17: "NEMA 17", nema23: "NEMA 23", nema24: "NEMA 24", nema34: "NEMA 34" } },
    clearance: { label: "Spiel",          type: "length", default: 0.4, min: 0, max: 3, help: "so viel größer wird jede Öffnung im Durchmesser, damit Bund und Schrauben hineingehen" },
    slot:      { label: "Langloch",       type: "length", default: 0,   min: 0, max: 30, help: "so weit lässt sich der Motor in x verschieben, zum Spannen eines Riemens; 0 = runde Löcher" },
    outline:   { label: "Motorumriss",    type: "bool",   default: true, help: "die Stirnfläche des Motors, zum Gravieren" },
    plate:     { label: "Plattenrand",    type: "length", default: 8,   min: 0, max: 100, help: "so weit steht die Grundplatte über den Motor hinaus; 0 = keine Platte" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 16, 16, 2));
    pen.solid(pen.disc(0, 0, 4.5));
    for (const [x, y] of [[-6, -6], [6, -6], [6, 6], [-6, 6]]) {
      pen.solid(pen.disc(x, y, 1));
    }
  },

  draw({ motor, clearance, slot, outline, plate }, cad) {
    const m = MOTORS[motor];
    const half = m.spacing / 2;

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

    opening("pilot", 0, 0, m.pilot + clearance);
    [[-half, -half], [half, -half], [half, half], [-half, half]].forEach(([x, y], k) => {
      opening("screw " + (k + 1), x, y, m.screw + clearance);
    });

    if (outline) {
      cad.polygon("motor", square(m.face / 2, 0.15));
    }
    if (plate > 0) {
      // WHY: the plate grows with the slot, so the motor still fits on it at both ends.
      const w = m.face / 2 + plate;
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
