// Row of holes
//
// A loop draws the same thing again and again.
// Every outline needs a name of its own, so the loop counts them: "hole 1", "hole 2", ...

export default {
  name: "Lochreihe",
  help: "Bohrungen in einer Reihe, gleichmäßig verteilt.",

  params: {
    count:    { label: "Anzahl",      type: "int",    default: 6,  min: 1, max: 200 },
    spacing:  { label: "Abstand",     type: "length", default: 20, min: 1 },
    diameter: { label: "Durchmesser", type: "length", default: 5,  min: 0.5 },
  },

  icon(pen) {
    pen.solid(pen.disc(-8, 0, 3));
    pen.solid(pen.disc(0, 0, 3));
    pen.solid(pen.disc(8, 0, 3));
  },

  draw({ count, spacing, diameter }, cad) {
    // The whole row is centred on the zero point.
    const rowLength = (count - 1) * spacing;
    const firstX = -rowLength / 2;

    for (let i = 0; i < count; i++) {
      const x = firstX + i * spacing;
      cad.circle("hole " + (i + 1), x, 0, diameter / 2);
    }
  },
};
