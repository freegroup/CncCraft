// Dieter Spiral
//
// Holes along one Archimedean spiral, growing from small at the inside to big at the outside.
// The proportions are measured on the original:
// - from one hole to the next the angle turns by 3 · 360° / 37 (37 holes on 3 turns): the holes
//   of every third turn line up again a little later, and that draws the spiral arms;
// - the layout is measured in a unit u = (big hole + spacing) / 1.09: in the original the big
//   holes are 1.09 big holes apart from middle to middle where they first reach their full size;
// - from one hole to the next the radius grows by 0.0469 u;
// - the holes grow evenly from the small to the big size over the inner part, until the big ones
//   fit between their neighbours (at 5.5 u from the middle, in the original about a third of the
//   way out), and stay big from there on;
// - a hole is never bigger than its neighbours allow: between its edge and the nearest hole's
//   edge there is always at least the spacing. A hole that would come out smaller than the small
//   hole is left out, so no hole is ever smaller than the cutter the small hole is meant for.

export default {
  name: "Dieter Spiral",
  help: "Bohrungen auf einer Spirale, innen klein und nach außen wachsend – im Stil von Dieter Rams.",

  params: {
    diameter:      { label: "Durchmesser",   type: "length", default: 150, min: 60, max: 500, help: "außen, über die Ränder der äußeren Bohrungen" },
    innerDiameter: { label: "Innen-Ø",       type: "length", default: 30,  min: 0,  help: "die freie Mitte" },
    bigHole:       { label: "Großes Loch",   type: "length", default: 8,   min: 3 },
    smallHole:     { label: "Kleines Loch",  type: "length", default: 3,   min: 0.1, help: "das kleinste Loch: nicht kleiner als der Fräser" },
    spacing:       { label: "Abstand",       type: "length", default: 3,   min: 0,  help: "mindestens, von Lochrand zu Lochrand" },
  },

  icon(pen) {
    const step = 3 * 2 * Math.PI / 37;
    for (let n = 0; n < 60; n++) {
      const radius = 3 + n * 0.14;
      const angle = -n * step;
      pen.solid(pen.disc(radius * Math.cos(angle), radius * Math.sin(angle), Math.min(1.3, 0.3 + n * 0.04)));
    }
  },

  draw({ diameter, innerDiameter, bigHole, smallHole, spacing }, cad) {
    if (smallHole > bigHole) {
      throw new Error("Das kleine Loch ist größer als das große");
    }
    const step = 3 * 2 * Math.PI / 37;
    const unit = (bigHole + spacing) / 1.09;
    const radialStep = 0.0469 * unit;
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
    const full = Math.min(last, Math.max(5.5 * unit, first + (last - first) / 3));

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
      // WHY: a diameter of at most (distance - spacing) is a radius of half that, so the two radii
      // of neighbours add up to at most (distance - spacing): their edges stay the spacing apart.
      const size = Math.min(hole.size, nearest - spacing);
      // WHY: a hole squeezed below the small hole would be smaller than the cutter it was sized
      // for; it is left out instead.
      if (size >= smallHole - 1e-9) {
        cad.circle("hole " + (n + 1), hole.x, hole.y, size / 2);
      }
    });
  },
};
