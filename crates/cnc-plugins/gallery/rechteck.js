// Rectangle
//
// The simplest plugin there is: one closed outline with four corners.
// A corner can be a plain point [x, y], or an object { x, y, tension }:
// the tension rounds the corner off (0 = sharp, 1 = as round as it gets).

export default {
  name: "Rechteck",
  help: "Ein Rechteck, auf Wunsch mit runden Ecken.",

  params: {
    width:     { label: "Breite",  type: "length", default: 80, min: 1 },
    height:    { label: "Höhe",    type: "length", default: 50, min: 1 },
    roundness: { label: "Rundung", type: "number", default: 0,  min: 0, max: 1, help: "0 eckig, 1 ganz rund" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 20, 14, 3));
  },

  draw({ width, height, roundness }, cad) {
    // The zero point is the middle of the rectangle.
    const halfWidth = width / 2;
    const halfHeight = height / 2;

    // Every corner gets the same tension.
    const tension = roundness * 0.5;

    cad.polygon("rectangle", [
      { x: -halfWidth, y: -halfHeight, tension: tension },
      { x:  halfWidth, y: -halfHeight, tension: tension },
      { x:  halfWidth, y:  halfHeight, tension: tension },
      { x: -halfWidth, y:  halfHeight, tension: tension },
    ]);
  },
};
