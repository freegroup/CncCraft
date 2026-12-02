// Ring
//
// cad.circle(name, x, y, radius) draws a true circle.
// Two circles around the same middle make a ring.

export default {
  name: "Ring",
  help: "Eine Scheibe mit einem Loch in der Mitte.",

  params: {
    outer: { label: "Außendurchmesser", type: "length", default: 60, min: 2 },
    inner: { label: "Innendurchmesser", type: "length", default: 30, min: 0, help: "0 für eine volle Scheibe" },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 10));
    pen.hollow(pen.disc(0, 0, 5));
  },

  draw({ outer, inner }, cad) {
    cad.circle("outside", 0, 0, outer / 2);

    // The hole only makes sense when it is smaller than the disc.
    if (inner > 0 && inner < outer) {
      cad.circle("hole", 0, 0, inner / 2);
    }
  },
};
