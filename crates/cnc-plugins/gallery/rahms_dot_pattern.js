// Dieter Rams
//
// Holes in rings around a middle hole, like the speakers Dieter Rams designed for Braun.
// You give the outer diameter and the hole size; the rest is worked out:
// - the spacing (hole middle to hole middle) comes out near 2.5 hole diameters, the look of the
//   Braun grilles, and is then stretched a little so the outer ring's holes touch the outer
//   diameter exactly;
// - ring k lies k spacings from the middle, so neighbouring rings are one spacing apart;
// - every ring starts at 0° and, from the second ring on, holds a multiple of 4 holes: then a hole
//   lies on the horizontal and on the vertical axis of every ring, and the holes form a straight
//   cross through the middle, as in the original. The multiple of 4 is the one nearest to the
//   ring's circumference in spacings (2π · k), so neighbours on a ring stay 0.94 to 1.05 spacings
//   apart: 6, 12, 20, 24, 32, 36, 44, ... holes. The first ring has 6 (4 would leave gaps, 8 would
//   crowd), so it has holes on the horizontal axis only, as in the original.

export default {
  name: "Dieter Rams",
  help: "Bohrungen in Ringen um eine Mitte, alle im gleichen Abstand – wie bei den Braun-Lautsprechern von Dieter Rams. Ringe und Abstand ergeben sich aus Durchmesser und Bohrung.",

  params: {
    diameter:     { label: "Durchmesser", type: "length", default: 100, min: 10, max: 1000, help: "außen, über die Ränder der äußersten Bohrungen" },
    holeDiameter: { label: "Bohrung-Ø",   type: "length", default: 3,   min: 0.5 },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 1.5));
    for (let i = 0; i < 6; i++) {
      const angle = i * Math.PI / 3;
      pen.solid(pen.disc(5 * Math.cos(angle), 5 * Math.sin(angle), 1.5));
    }
    for (let i = 0; i < 12; i++) {
      const angle = i * Math.PI / 6;
      pen.solid(pen.disc(10 * Math.cos(angle), 10 * Math.sin(angle), 1.5));
    }
  },

  draw({ diameter, holeDiameter }, cad) {
    const radius = holeDiameter / 2;
    if (holeDiameter > diameter) {
      throw new Error("Die Bohrung ist größer als der Durchmesser");
    }

    // From the middle hole's middle to the outer ring's middle.
    const reach = diameter / 2 - radius;
    // As many rings as fit at about 2.5 hole diameters apart (at most 60, so a huge field with
    // tiny holes stays a pattern you can mill and not hundreds of thousands of holes).
    const rings = Math.min(60, Math.round(reach / (2.5 * holeDiameter)));

    cad.circle("hole 0", 0, 0, radius);
    if (rings < 1) {
      return; // only room for the middle hole
    }
    const spacing = reach / rings;

    for (let ring = 1; ring <= rings; ring++) {
      const ringRadius = ring * spacing;
      // WHY: a multiple of 4 keeps a hole on both axes (the cross); the first ring is the exception.
      const count = ring === 1 ? 6 : 4 * Math.round(2 * Math.PI * ring / 4);
      const step = 2 * Math.PI / count;
      for (let i = 0; i < count; i++) {
        const angle = i * step;
        cad.circle("hole " + ring + "-" + (i + 1), ringRadius * Math.cos(angle), ringRadius * Math.sin(angle), radius);
      }
    }
  },
};
