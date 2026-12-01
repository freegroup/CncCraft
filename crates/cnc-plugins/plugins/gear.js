// A loop draws what repeats. The teeth are straight: a decoration, not a gear for a machine.
export default {
  name: "Zahnrad",
  help: "Ein Zahnrad mit geraden Zähnen und einer Bohrung.",

  params: {
    teeth:    { label: "Zähne",       type: "int",    default: 12, min: 4, max: 100 },
    diameter: { label: "Durchmesser", type: "length", default: 60, min: 10 },
    depth:    { label: "Zahnhöhe",    type: "length", default: 6,  min: 0.5 },
    bore:     { label: "Bohrung",     type: "length", default: 8,  min: 1 },
  },

  icon(pen) {
    const points = [];
    for (let i = 0; i < 8; i++) {
      for (const [turn, r] of [[0, 7], [0.2, 10], [0.5, 10], [0.7, 7]]) {
        const a = (i + turn) / 8 * 2 * Math.PI;
        points.push([r * Math.cos(a), r * Math.sin(a)]);
      }
    }
    pen.solid(points);
    pen.hollow(pen.disc(0, 0, 3));
  },

  draw({ teeth, diameter, depth, bore }, cad) {
    const outer = diameter / 2;
    const inner = outer - depth;
    const points = [];

    for (let i = 0; i < teeth; i++) {
      // each tooth: up, along the top, down again (in parts of the way to the next tooth)
      for (const [turn, r] of [[0, inner], [0.2, outer], [0.5, outer], [0.7, inner]]) {
        const angle = (i + turn) / teeth * 2 * Math.PI;
        points.push([r * Math.cos(angle), r * Math.sin(angle)]);
      }
    }

    cad.polygon("gear", points);
    cad.circle("bore", 0, 0, bore / 2);
  },
};
