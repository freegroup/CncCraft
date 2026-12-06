// Dieter Spiral
//
// Holes along one Archimedean spiral, growing from small at the inside to big at the outside.
// The proportions are measured on the original:
// - from one hole to the next the angle turns by 3 · 360° / 37 (37 holes on 3 turns): the holes
//   of every third turn line up again a little later, and that draws the spiral arms;
// - from one hole to the next the radius grows by 0.0469 big holes;
// - the holes grow evenly from the small to the big size over the inner part, until the big ones
//   fit between their neighbours (in the original at 5.5 big holes from the middle, about a third
//   of the way out), and stay big from there on;
// - a hole is never bigger than its neighbours allow: at most 1 / 1.09 of the distance to the
//   nearest one, so holes never touch.

export default {
  name: "Dieter Spiral",
  help: "Bohrungen auf einer Spirale, innen klein und nach außen wachsend – im Stil von Dieter Rams.",

  params: {
    diameter:      { label: "Durchmesser",   type: "length", default: 100, min: 10, max: 500, help: "außen, über die Ränder der äußeren Bohrungen" },
    innerDiameter: { label: "Innen-Ø",       type: "length", default: 20,  min: 0,  help: "die freie Mitte" },
    bigHole:       { label: "Großes Loch",   type: "length", default: 4,   min: 1 },
    smallHole:     { label: "Kleines Loch",  type: "length", default: 0.5, min: 0.1 },
  },

  icon(pen) {
    const step = 3 * 2 * Math.PI / 37;
    for (let n = 0; n < 60; n++) {
      const radius = 3 + n * 0.14;
      const angle = -n * step;
      pen.solid(pen.disc(radius * Math.cos(angle), radius * Math.sin(angle), Math.min(1.3, 0.3 + n * 0.04)));
    }
  },

  draw({ diameter, innerDiameter, bigHole, smallHole }, cad) {
    if (smallHole > bigHole) {
      throw new Error("Das kleine Loch ist größer als das große");
    }
    const step = 3 * 2 * Math.PI / 37;
    const radialStep = 0.0469 * bigHole;
    // The radii of the innermost and outermost hole middles.
    const first = innerDiameter / 2 + smallHole / 2;
    const last = diameter / 2 - bigHole / 2;
    if (last <= first) {
      throw new Error("Der Innen-Ø lässt zwischen Mitte und Rand keinen Platz");
    }
    const count = Math.floor((last - first) / radialStep) + 1;
    if (count > 8000) {
      throw new Error("Zu viele Bohrungen (" + count + "): das große Loch ist zu klein für diesen Durchmesser");
    }

    // Where the holes reach their full size.
    const full = Math.min(last, Math.max(5.5 * bigHole, first + (last - first) / 3));

    const holes = [];
    for (let n = 0; n < count; n++) {
      const radius = first + n * radialStep;
      const angle = Math.PI / 2 - n * step;
      const grown = full > first ? Math.min(1, (radius - first) / (full - first)) : 1;
      holes.push({ x: radius * Math.cos(angle), y: radius * Math.sin(angle), size: smallHole + (bigHole - smallHole) * grown });
    }

    // WHY: the nearest neighbours lie a few turns away (12, 13, 25, 37 ... holes on), so looking
    // 60 holes either way finds them without comparing every pair.
    holes.forEach((hole, n) => {
      let nearest = Infinity;
      for (let k = Math.max(0, n - 60); k < Math.min(count, n + 61); k++) {
        if (k !== n) {
          nearest = Math.min(nearest, Math.hypot(holes[k].x - hole.x, holes[k].y - hole.y));
        }
      }
      const size = Math.min(hole.size, nearest / 1.09);
      cad.circle("hole " + (n + 1), hole.x, hole.y, size / 2);
    });
  },
};
