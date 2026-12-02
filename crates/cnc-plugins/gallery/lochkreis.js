// Bolt circle
//
// Points on a circle: x = r·cos(angle), y = r·sin(angle).
// JavaScript works in radians, so degrees are turned into radians first.

export default {
  name: "Lochkreis",
  help: "Bohrungen auf einem Kreis, zum Beispiel für einen Flansch.",

  params: {
    count:          { label: "Anzahl",          type: "int",    default: 6,  min: 1, max: 360 },
    circleDiameter: { label: "Lochkreis-Ø",     type: "length", default: 60, min: 1 },
    holeDiameter:   { label: "Bohrung-Ø",       type: "length", default: 6,  min: 0.5 },
    startAngle:     { label: "Startwinkel",     type: "angle",  default: 90 },
    flange:         { label: "Flansch-Ø",       type: "length", default: 80, min: 0, help: "0: nur die Bohrungen" },
    centerHole:     { label: "Mittelbohrung-Ø", type: "length", default: 20, min: 0 },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 11));
    for (let i = 0; i < 6; i++) {
      const angle = i * Math.PI / 3;
      pen.hollow(pen.disc(7 * Math.cos(angle), 7 * Math.sin(angle), 1.8));
    }
    pen.hollow(pen.disc(0, 0, 3));
  },

  draw({ count, circleDiameter, holeDiameter, startAngle, flange, centerHole }, cad) {
    const radius = circleDiameter / 2;
    const step = 360 / count;

    for (let i = 0; i < count; i++) {
      const degrees = startAngle + i * step;
      const radians = degrees * Math.PI / 180;
      const x = radius * Math.cos(radians);
      const y = radius * Math.sin(radians);
      cad.circle("hole " + (i + 1), x, y, holeDiameter / 2);
    }

    if (flange > 0) {
      cad.circle("flange", 0, 0, flange / 2);
    }
    if (centerHole > 0) {
      cad.circle("center", 0, 0, centerHole / 2);
    }
  },
};
