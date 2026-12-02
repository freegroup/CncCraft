// Wave
//
// A function drawn as a line: x runs along, y = sin(x).
// Several lines can be stacked to make a pattern.

export default {
  name: "Wellenlinie",
  help: "Eine Sinuswelle als offene Linie, zum Beispiel als Zierrand.",

  params: {
    length: { label: "Länge",   type: "length", default: 150, min: 1 },
    waves:  { label: "Wellen",  type: "number", default: 4,   min: 0.5, max: 200 },
    height: { label: "Höhe",    type: "length", default: 12,  min: 0 },
    lines:  { label: "Linien",  type: "int",    default: 1,   min: 1, max: 50 },
    gap:    { label: "Abstand", type: "length", default: 10,  min: 0, help: "zwischen den Linien" },
  },

  icon(pen) {
    const points = [];
    for (let x = -11; x <= 11; x++) {
      points.push([x, 5 * Math.sin(x / 2.2)]);
    }
    pen.line(points);
  },

  draw({ length, waves, height, lines, gap }, cad) {
    // 36 points per wave are plenty for a smooth line.
    const steps = Math.ceil(waves * 36);

    for (let line = 0; line < lines; line++) {
      // The lines are centred on the zero point.
      const baseY = (line - (lines - 1) / 2) * gap;
      const points = [];

      for (let i = 0; i <= steps; i++) {
        const t = i / steps;          // runs from 0 to 1
        const x = (t - 0.5) * length;
        const y = baseY + (height / 2) * Math.sin(t * waves * 2 * Math.PI);
        points.push([x, y]);
      }

      cad.polyline("wave " + (line + 1), points);
    }
  },
};
