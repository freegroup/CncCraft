// The simplest plugin: one value, one shape.
export default {
  name: "Kreis",
  help: "Ein Kreis mit einem Durchmesser.",

  params: {
    diameter: { label: "Durchmesser", type: "length", default: 40, min: 1 },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 9));
    pen.dot(0, 0);
  },

  draw({ diameter }, cad) {
    cad.circle("circle", 0, 0, diameter / 2);
  },
};
