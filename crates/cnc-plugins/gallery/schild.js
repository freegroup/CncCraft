// Sign
//
// The other kinds of fields: "choice" offers a list, "bool" a tick box.
// The drawing asks for their values with plain if statements.

export default {
  name: "Schild",
  help: "Eine Platte mit runden oder schrägen Ecken und Schraublöchern.",

  params: {
    width:   { label: "Breite",          type: "length", default: 120, min: 20 },
    height:  { label: "Höhe",            type: "length", default: 60,  min: 20 },
    corners: { label: "Ecken",           type: "choice", default: "round",
               options: { round: "rund", chamfer: "schräg", sharp: "eckig" } },
    holes:   { label: "Löcher",          type: "choice", default: "four",
               options: { none: "keine", two: "zwei", four: "vier" } },
    hole:    { label: "Lochdurchmesser", type: "length", default: 5,  min: 1 },
    inset:   { label: "Randabstand",     type: "length", default: 10, min: 3 },
    frame:   { label: "Zierrahmen",      type: "bool",   default: false },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 24, 16, 3));
    pen.hollow(pen.disc(-8, -4, 1.5));
    pen.hollow(pen.disc(8, -4, 1.5));
    pen.hollow(pen.disc(-8, 4, 1.5));
    pen.hollow(pen.disc(8, 4, 1.5));
  },

  draw({ width, height, corners, holes, hole, inset, frame }, cad) {
    const x = width / 2;
    const y = height / 2;

    // The plate itself.
    if (corners === "chamfer") {
      const cut = Math.min(8, x / 2, y / 2);
      cad.polygon("plate", [
        [-x + cut, -y], [x - cut, -y], [x, -y + cut], [x, y - cut],
        [x - cut, y], [-x + cut, y], [-x, y - cut], [-x, -y + cut],
      ]);
    } else {
      const tension = corners === "round" ? 0.25 : 0;
      cad.polygon("plate", [
        { x: -x, y: -y, tension: tension },
        { x: x, y: -y, tension: tension },
        { x: x, y: y, tension: tension },
        { x: -x, y: y, tension: tension },
      ]);
    }

    // The screw holes, inset from the edge.
    const hx = x - inset;
    const hy = y - inset;
    if (holes === "two") {
      cad.circle("hole left", -hx, 0, hole / 2);
      cad.circle("hole right", hx, 0, hole / 2);
    }
    if (holes === "four") {
      cad.circle("hole 1", -hx, -hy, hole / 2);
      cad.circle("hole 2", hx, -hy, hole / 2);
      cad.circle("hole 3", hx, hy, hole / 2);
      cad.circle("hole 4", -hx, hy, hole / 2);
    }

    // A thin frame inside the holes, to engrave.
    if (frame) {
      const fx = hx - hole;
      const fy = hy - hole;
      if (fx > 0 && fy > 0) {
        cad.polygon("frame", [[-fx, -fy], [fx, -fy], [fx, fy], [-fx, fy]]);
      }
    }
  },
};
