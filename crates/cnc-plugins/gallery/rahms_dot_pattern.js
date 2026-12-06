// Dieter Rams
//
// Holes in rings around a middle hole, like the speakers Dieter Rams designed for Braun.
// Every hole keeps the same distance to its neighbours:
// - ring k lies k spacings from the middle, so neighbouring rings are one spacing apart;
// - on a ring, two neighbours span the angle 360° / n, and the straight line between them
//   (the chord) is 2 · radius · sin(180° / n). We take the most holes n for which that chord
//   is still one spacing: 6, 12, 18, ... holes, so every hole's nearest neighbour is
//   1 to 1.05 spacings away.

export default {
  name: "Dieter Rams",
  help: "Bohrungen in Ringen um eine Mitte, alle im gleichen Abstand – wie bei den Braun-Lautsprechern von Dieter Rams.",

  params: {
    rings:        { label: "Ringe",     type: "int",    default: 8,   min: 1,   max: 30 },
    spacing:      { label: "Abstand",   type: "length", default: 5.5, min: 1,   help: "von Bohrungsmitte zu Bohrungsmitte" },
    holeDiameter: { label: "Bohrung-Ø", type: "length", default: 3,   min: 0.5 },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 1.5));
    for (let i = 0; i < 6; i++) {
      const angle = i * Math.PI / 3;
      pen.solid(pen.disc(5 * Math.cos(angle), 5 * Math.sin(angle), 1.5));
    }
    for (let i = 0; i < 12; i++) {
      const angle = (i + 0.5) * Math.PI / 6;
      pen.solid(pen.disc(10 * Math.cos(angle), 10 * Math.sin(angle), 1.5));
    }
  },

  draw({ rings, spacing, holeDiameter }, cad) {
    const radius = holeDiameter / 2;

    cad.circle("hole 0", 0, 0, radius);
    for (let ring = 1; ring <= rings; ring++) {
      const ringRadius = ring * spacing;
      // The most holes whose chord is still one spacing (the tiny extra keeps 6 on the
      // first ring, where the chord is exactly one spacing).
      const count = Math.floor(Math.PI / Math.asin(1 / (2 * ring)) + 1e-9);
      const step = 2 * Math.PI / count;
      // Every second ring turns by half a step, so the holes don't line up in spokes.
      const start = (ring % 2) * step / 2;
      for (let i = 0; i < count; i++) {
        const angle = start + i * step;
        cad.circle("hole " + ring + "-" + (i + 1), ringRadius * Math.cos(angle), ringRadius * Math.sin(angle), radius);
      }
    }
  },
};
