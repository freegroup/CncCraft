// A sign: a plate with rounded corners and holes to screw it on. A small example to copy from.
export default {
  name: "Schild",
  help: "Eine Platte mit runden Ecken und Schraublöchern.",

  params: {
    width:  { label: "Breite",         type: "length", default: 120, min: 10 },
    height: { label: "Höhe",           type: "length", default: 60,  min: 10 },
    corner: { label: "Eckradius",      type: "length", default: 10,  min: 0 },
    style:  { label: "Ecken",          type: "choice", default: "round", options: { round: "rund", cut: "schräg" } },
    holes:  { label: "Löcher",         type: "choice", default: "four",  options: { none: "keine", two: "zwei", four: "vier" } },
    hole:   { label: "Lochdurchmesser", type: "length", default: 5,   min: 0.5 },
    inset:  { label: "Randabstand",    type: "length", default: 10,  min: 0 },
    frame:  { label: "Zierrahmen",     type: "bool",   default: false },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 24, 18, 4));
    for (const x of [-8, 8]) for (const y of [-5, 5]) pen.hollow(pen.disc(x, y, 1.6));
    pen.line([[-4, 0], [4, 0]]);
  },

  draw({ width, height, corner, style, holes, hole, inset, frame }, cad) {
    const plate = (w, h, r) => {
      const radius = Math.max(0, Math.min(r, w / 2, h / 2));
      const [x, y] = [w / 2, h / 2];
      if (radius === 0) return [[-x, -y], [x, -y], [x, y], [-x, y]];
      // the handle that makes a quarter circle out of one Bezier curve
      const k = style === "round" ? radius * 0.5523 : 0;
      const corners = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
      return corners.flatMap(([sx, sy], i) => {
        const beside = [sx * (x - radius), sy * y];
        const above = [sx * x, sy * (y - radius)];
        // anticlockwise: two corners are reached along the edge beside, two along the one above
        const [from, to] = i % 2 === 0 ? [above, beside] : [beside, above];
        const toward = p => [Math.sign(sx * x - p[0]) * k, Math.sign(sy * y - p[1]) * k];
        return [
          { x: from[0], y: from[1], out: toward(from), in: [0, 0] },
          { x: to[0], y: to[1], in: toward(to), out: [0, 0] },
        ];
      });
    };

    const circle = (x, y, r) => {
      const k = r * 0.5523;
      return [
        { x: x + r, y, in: [0, -k], out: [0, k] },
        { x, y: y + r, in: [k, 0], out: [-k, 0] },
        { x: x - r, y, in: [0, k], out: [0, -k] },
        { x, y: y - r, in: [-k, 0], out: [k, 0] },
      ];
    };

    cad.polygon("plate", plate(width, height, corner));

    const [dx, dy] = [width / 2 - inset, height / 2 - inset];
    const places = { none: [], two: [[-dx, 0], [dx, 0]], four: [[-dx, -dy], [dx, -dy], [dx, dy], [-dx, dy]] };
    places[holes].forEach(([x, y], i) => cad.polygon(`hole ${i + 1}`, circle(x, y, hole / 2)));

    if (frame) {
      const gap = inset / 2;
      if (width > 2 * gap && height > 2 * gap) cad.polygon("frame", plate(width - 2 * gap, height - 2 * gap, corner - gap));
    }
  },
};
