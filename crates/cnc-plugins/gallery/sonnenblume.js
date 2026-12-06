// Sunflower
//
// Holes laid out like the seeds of a sunflower (Vogel's model): hole n sits at the radius
// c · √(n + ½) and turns on by the golden angle, 360° · (3 − √5) / 2 ≈ 137.5°, from the one before.
// Because the golden angle is as far from any fraction as an angle can be, no two holes ever line up
// and the holes fill the disc evenly; the eye sees two families of spirals running against each other.
// The holes are big in the middle and shrink evenly towards the edge.
//
// The nearest two holes of this layout are 1.546 · c apart (the first and the second, in the middle).
// So c is chosen as (big hole + spacing) / 1.546: then even two big holes keep the spacing, and no
// hole anywhere has to be shrunk or left out to fit.

export default {
  name: "Sonnenblume",
  help: "Bohrungen wie die Kerne einer Sonnenblume, im goldenen Winkel angeordnet: in der Mitte groß, zum Rand hin kleiner.",

  params: {
    diameter:  { label: "Durchmesser",  type: "length", default: 150, min: 40, max: 500, help: "außen, über die Ränder der äußeren Bohrungen" },
    bigHole:   { label: "Großes Loch",  type: "length", default: 10,  min: 3,  help: "in der Mitte" },
    smallHole: { label: "Kleines Loch", type: "length", default: 3,   min: 0.5, help: "am Rand: nicht kleiner als der Fräser" },
    spacing:   { label: "Abstand",      type: "length", default: 3,   min: 0,  help: "mindestens, von Lochrand zu Lochrand" },
  },

  icon(pen) {
    const golden = Math.PI * (3 - Math.sqrt(5));
    for (let n = 0; n < 40; n++) {
      const radius = 1.7 * Math.sqrt(n + 0.5);
      pen.solid(pen.disc(radius * Math.cos(n * golden), radius * Math.sin(n * golden), 1.5 - n * 0.022));
    }
  },

  draw({ diameter, bigHole, smallHole, spacing }, cad) {
    if (smallHole > bigHole) {
      throw new Error("Das kleine Loch ist größer als das große");
    }
    const golden = Math.PI * (3 - Math.sqrt(5));
    const c = (bigHole + spacing) / 1.546;
    // The radius of the outermost hole middle: its edge, a small hole, touches the diameter.
    const reach = diameter / 2 - smallHole / 2;
    // The most holes whose middle still lies within that radius: c · √(n + ½) ≤ reach.
    const count = Math.floor((reach / c) ** 2 - 0.5) + 1;
    if (count < 1) {
      throw new Error("Der Durchmesser ist zu klein für dieses Loch");
    }
    if (count > 8000) {
      throw new Error("Zu viele Bohrungen (" + count + "): das große Loch ist zu klein für diesen Durchmesser");
    }

    for (let n = 0; n < count; n++) {
      const radius = c * Math.sqrt(n + 0.5);
      const angle = n * golden;
      // Big in the middle, small at the edge, evenly in between.
      const size = bigHole + (smallHole - bigHole) * Math.min(1, radius / reach);
      cad.circle("hole " + (n + 1), radius * Math.cos(angle), radius * Math.sin(angle), size / 2);
    }
  },
};
