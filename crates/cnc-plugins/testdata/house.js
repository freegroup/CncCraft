// Several outlines. Each has a name, so it can be chosen and milled by itself.
export default {
  name: "Haus",
  help: "Ein Haus mit Tür und Fenster.",

  params: {
    width: { label: "Breite",    type: "length", default: 60, min: 30 },
    wall:  { label: "Wandhöhe",  type: "length", default: 40, min: 30 },
    roof:  { label: "Dachhöhe",  type: "length", default: 25, min: 1 },
    round: { label: "Türbogen",  type: "number", default: 0.4, min: 0, max: 1 },
  },

  icon(pen) {
    pen.solid([[-8, 10], [8, 10], [8, -1], [0, -10], [-8, -1]]);
    pen.hollow([[-3, 10], [-3, 3], [3, 3], [3, 10]]);
  },

  draw({ width, wall, roof, round }, cad) {
    const x = width / 2;

    cad.polygon("house", [
      [-x, 0],
      [x, 0],
      [x, wall],
      [0, wall + roof],
      [-x, wall],
    ]);

    // a point with a tension is round instead of sharp
    cad.polygon("door", [
      [-6, 2],
      [6, 2],
      [6, 18],
      { x: 0, y: 24, tension: round },
      [-6, 18],
    ]);

    cad.circle("window", 0, wall, 4);
  },
};
