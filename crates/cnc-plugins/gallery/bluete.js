// Blossom
//
// Holes in rings around an empty middle, big inside and shrinking towards the edge, with a
// six-fold symmetry. Measured on the original:
// - ring k holds 6 · k holes (6, 12, 18, ...): the arc between two holes stays nearly the same
//   on every ring, so the holes are evenly spread;
// - every second ring is turned by half a step: then every ring has a hole at 30°, 90°, 150° ...,
//   and these line up into six straight rays from the middle;
// - the holes shrink evenly from ring to ring, from the big hole on the first ring to the small one
//   on the last, and the last ring lies exactly on the outer circle.
// The rings are one pitch apart, at least big hole plus spacing: then even the big holes on the
// first ring (six of them, one pitch apart on a ring of one pitch) keep the spacing. The pitch is
// stretched a little so the outer ring touches the diameter.

export default {
  name: "Blüte",
  help: "Bohrungen in Ringen mit sechsfacher Symmetrie, innen groß und zum Rand hin kleiner; der äußere Ring liegt genau auf dem Durchmesser.",

  params: {
    diameter:  { label: "Durchmesser",  type: "length", default: 150, min: 40, max: 500, help: "außen, über die Ränder der äußeren Bohrungen" },
    bigHole:   { label: "Großes Loch",  type: "length", default: 10,  min: 3,  help: "auf dem innersten Ring" },
    smallHole: { label: "Kleines Loch", type: "length", default: 3,   min: 0.5, help: "auf dem äußersten Ring: nicht kleiner als der Fräser" },
    spacing:   { label: "Abstand",      type: "length", default: 3,   min: 0,  help: "mindestens, von Lochrand zu Lochrand" },
  },

  icon(pen) {
    for (let ring = 1; ring <= 3; ring++) {
      const count = 6 * ring;
      const step = 2 * Math.PI / count;
      for (let i = 0; i < count; i++) {
        const angle = (ring % 2) * step / 2 + i * step;
        pen.solid(pen.disc(3.6 * ring * Math.cos(angle), 3.6 * ring * Math.sin(angle), 1.9 - ring * 0.4));
      }
    }
  },

  draw({ diameter, bigHole, smallHole, spacing }, cad) {
    if (smallHole > bigHole) {
      throw new Error("Das kleine Loch ist größer als das große");
    }
    // The radius of the outer ring's hole middles: its small holes touch the diameter.
    const reach = diameter / 2 - smallHole / 2;
    // As many rings as fit one pitch (big hole plus spacing) apart, then stretched to fit exactly.
    const rings = Math.floor(reach / (bigHole + spacing));
    if (rings < 1) {
      throw new Error("Der Durchmesser ist zu klein für dieses Loch");
    }
    if (rings > 100) {
      throw new Error("Zu viele Ringe (" + rings + "): das große Loch ist zu klein für diesen Durchmesser");
    }
    // WHY: a single ring holds big holes, so it is the big hole that must touch the diameter.
    const pitch = rings === 1 ? diameter / 2 - bigHole / 2 : reach / rings;

    for (let ring = 1; ring <= rings; ring++) {
      const count = 6 * ring;
      const step = 2 * Math.PI / count;
      // WHY: half a step on every second ring puts a hole at 30°, 90° ... on every ring (the rays).
      const start = (ring % 2) * step / 2;
      const size = rings === 1 ? bigHole : bigHole + (smallHole - bigHole) * (ring - 1) / (rings - 1);
      for (let i = 0; i < count; i++) {
        const angle = start + i * step;
        cad.circle("hole " + ring + "-" + (i + 1), ring * pitch * Math.cos(angle), ring * pitch * Math.sin(angle), size / 2);
      }
    }
  },
};
