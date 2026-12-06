// Donut
//
// A halftone ring: holes on a square grid, whose size depends only on how far they are from the
// middle. Measured on the original:
// - the grid is centred on a grid point;
// - the holes are biggest halfway between the inner and the outer edge and shrink towards both,
//   following half a sine wave: small at the inner edge, big in the middle of the ring, small at
//   the outer edge again;
// - inside the inner diameter and outside the outer one there are no holes.
// The grid is one big hole plus the spacing: then even two big holes side by side keep the spacing,
// and no hole has to be shrunk or left out to fit.

export default {
  name: "Donut",
  help: "Ein Ring aus Bohrungen im Raster, wie ein Rasterbild: in der Mitte des Rings groß, zum inneren und äußeren Rand hin kleiner.",

  params: {
    diameter:      { label: "Durchmesser",  type: "length", default: 180, min: 100, max: 500, help: "außen, über die Ränder der äußersten Bohrungen" },
    innerDiameter: { label: "Innen-Ø",      type: "length", default: 55,  min: 0,  help: "das Loch des Donuts, bis zu den Rändern der innersten Bohrungen" },
    bigHole:       { label: "Großes Loch",  type: "length", default: 10,  min: 3,  help: "in der Mitte des Rings" },
    smallHole:     { label: "Kleines Loch", type: "length", default: 3,   min: 0.5, help: "an den Rändern: nicht kleiner als der Fräser" },
    spacing:       { label: "Abstand",      type: "length", default: 3,   min: 0,  help: "mindestens, von Lochrand zu Lochrand" },
  },

  icon(pen) {
    for (let i = -5; i <= 5; i++) {
      for (let j = -5; j <= 5; j++) {
        const t = (Math.hypot(i, j) - 1.8) / 3.6;
        if (t >= 0 && t <= 1) {
          pen.solid(pen.disc(i * 2.1, j * 2.1, 0.3 + 0.75 * Math.sin(Math.PI * t)));
        }
      }
    }
  },

  draw({ diameter, innerDiameter, bigHole, smallHole, spacing }, cad) {
    if (smallHole > bigHole) {
      throw new Error("Das kleine Loch ist größer als das große");
    }
    const pitch = bigHole + spacing;
    // The radii between which the hole middles lie: the small holes at both edges just touch the
    // inner and the outer diameter.
    const inner = innerDiameter / 2 + smallHole / 2;
    const outer = diameter / 2 - smallHole / 2;
    if (outer - inner < pitch) {
      throw new Error("Der Ring ist schmaler als ein Rasterschritt: Innen-Ø kleiner oder Durchmesser größer wählen");
    }
    const steps = Math.floor(outer / pitch);
    if ((2 * steps + 1) ** 2 > 40000) {
      throw new Error("Das Raster ist zu fein für diesen Durchmesser: das große Loch größer wählen");
    }

    for (let row = -steps; row <= steps; row++) {
      for (let column = -steps; column <= steps; column++) {
        const x = column * pitch;
        const y = row * pitch;
        const t = (Math.hypot(x, y) - inner) / (outer - inner);
        if (t < 0 || t > 1) {
          continue;
        }
        // Half a sine wave: small at both edges, big in the middle of the ring.
        const size = smallHole + (bigHole - smallHole) * Math.sin(Math.PI * t);
        cad.circle("hole " + row + "/" + column, x, y, size / 2);
      }
    }
  },
};
