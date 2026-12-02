// Heart
//
// Bezier curves: a point can carry two handles, "in" and "out".
// They are written relative to the point and say from where the curve arrives
// and to where it leaves. Handles on one straight line make a smooth point,
// handles in different directions make a sharp one.

export default {
  name: "Herz",
  help: "Ein Herz aus Bezierkurven.",

  params: {
    width:     { label: "Breite", type: "length", default: 60, min: 2 },
    tipLength: { label: "Spitze", type: "number", default: 1,  min: 0.5, max: 1.6, help: "wie lang die Spitze ist" },
  },

  icon(pen) {
    pen.solid([[0, 10], [-9, 1], [-9, -5], [-5, -9], [0, -5], [5, -9], [9, -5], [9, 1]]);
  },

  draw({ width, tipLength }, cad) {
    const s = width / 2;   // all sizes below are parts of the half width

    cad.polygon("heart", [
      // The tip at the bottom: sharp, its handles reach up to either side.
      { x: 0, y: -1.1 * s * tipLength, in: [-0.55 * s, 0.6 * s], out: [0.55 * s, 0.6 * s] },

      // The right side and the top of the right lobe: smooth points.
      { x: s, y: 0.35 * s, in: [0, -0.45 * s], out: [0, 0.45 * s] },
      { x: 0.5 * s, y: 0.95 * s, in: [0.3 * s, 0], out: [-0.3 * s, 0] },

      // The dip in the middle: sharp again.
      { x: 0, y: 0.6 * s, in: [0.15 * s, 0.25 * s], out: [-0.15 * s, 0.25 * s] },

      // The left lobe, a mirror image of the right one.
      { x: -0.5 * s, y: 0.95 * s, in: [0.3 * s, 0], out: [-0.3 * s, 0] },
      { x: -s, y: 0.35 * s, in: [0, 0.45 * s], out: [0, -0.45 * s] },
    ]);
  },
};
