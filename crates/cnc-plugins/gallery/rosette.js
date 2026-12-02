// Rose
//
// A curve from a formula: the rose r = cos(k · angle).
// For every angle the formula gives a distance from the middle.

export default {
  name: "Rosette",
  help: "Eine Rosenkurve mit wählbarer Zahl an Blättern, zum Gravieren.",

  params: {
    petals:   { label: "Blätter",     type: "int",    default: 5,  min: 1, max: 40, help: "eine gerade Zahl gibt doppelt so viele" },
    diameter: { label: "Durchmesser", type: "length", default: 70, min: 2 },
  },

  icon(pen) {
    const points = [];
    for (let angle = 0; angle < Math.PI; angle += 0.05) {
      const radius = 11 * Math.cos(3 * angle);
      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }
    pen.line(points);
  },

  draw({ petals, diameter }, cad) {
    // With an odd number the curve is complete after half a turn,
    // with an even number it needs a whole turn.
    let fullAngle = 2 * Math.PI;
    if (petals % 2 === 1) {
      fullAngle = Math.PI;
    }

    const steps = petals * 60;
    const points = [];
    for (let i = 0; i < steps; i++) {
      const angle = (i / steps) * fullAngle;
      const radius = (diameter / 2) * Math.cos(petals * angle);
      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }

    cad.polygon("rose", points);
  },
};
