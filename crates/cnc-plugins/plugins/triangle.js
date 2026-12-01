// A polygon is a list of points [x, y]. y goes up, [0, 0] is where the shape is placed.
export default {
  name: "Dreieck",
  help: "Ein Dreieck mit einem Loch in der Mitte.",

  params: {
    width:  { label: "Breite", type: "length", default: 60, min: 5 },
    height: { label: "Höhe",   type: "length", default: 50, min: 5 },
    hole:   { label: "Loch",   type: "length", default: 10, min: 1 },
  },

  icon(pen) {
    pen.solid([[-10, 8], [10, 8], [0, -10]]);
    pen.hollow(pen.disc(0, 2, 3));
  },

  draw({ width, height, hole }, cad) {
    cad.polygon("triangle", [
      [-width / 2, 0],
      [width / 2, 0],
      [0, height],
    ]);
    cad.circle("hole", 0, height / 3, hole / 2);
  },
};
