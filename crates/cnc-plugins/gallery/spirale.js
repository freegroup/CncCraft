// Spiral
//
// cad.polyline draws an OPEN line (cad.polygon closes it).
// Many small steps along the curve make it look smooth.

export default {
  name: "Spirale",
  help: "Eine archimedische Spirale als offene Linie, zum Gravieren.",

  params: {
    turns:         { label: "Windungen", type: "number", default: 5, min: 0.5, max: 50 },
    pitch:         { label: "Abstand",   type: "length", default: 6, min: 0.5, help: "von einer Windung zur nächsten" },
    innerDiameter: { label: "Innen-Ø",   type: "length", default: 4, min: 0 },
  },

  icon(pen) {
    const points = [];
    for (let angle = 0; angle < 6 * Math.PI; angle += 0.2) {
      const radius = 1 + angle * 0.55;
      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }
    pen.line(points);
  },

  draw({ turns, pitch, innerDiameter }, cad) {
    // 72 points per turn: one every 5 degrees.
    const steps = Math.ceil(turns * 72);
    const points = [];

    for (let i = 0; i <= steps; i++) {
      const angle = (i / steps) * turns * 2 * Math.PI;

      // The radius grows by one pitch per full turn.
      const radius = innerDiameter / 2 + pitch * angle / (2 * Math.PI);

      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }

    cad.polyline("spiral", points);
  },
};
