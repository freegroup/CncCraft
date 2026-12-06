// Morse
//
// Slanted rows of slots with round ends inside a circle, every row broken into pieces of random
// length, like dashes and dots of Morse code (seen on the vent of a machine housing).
// - The rows are one slot width plus the spacing apart, and turned by the angle.
// - Along a row, pieces between 1.5 and 8 slot widths long follow each other with a gap of one to
//   two spacings; a piece that would leave too short a rest before the circle runs on to the circle.
// - The middles of the outer round ends lie on the circle, so the pieces draw it.
// - The seed picks the random lengths: the same seed always gives the same grille, another seed
//   another one.

export default {
  name: "Morse",
  help: "Schräge Reihen aus Schlitzen in einem Kreis, zufällig unterbrochen wie Morsezeichen. Der Seed wählt die Aufteilung, der Winkel die Neigung.",

  params: {
    diameter:  { label: "Durchmesser",   type: "length", default: 120, min: 30, max: 500, help: "außen, über die runden Enden" },
    slotWidth: { label: "Schlitzbreite", type: "length", default: 6,   min: 0.5, help: "nicht schmaler als der Fräser" },
    spacing:   { label: "Abstand",       type: "length", default: 4,   min: 0.5, help: "mindestens, zwischen den Reihen und zwischen den Stücken" },
    angle:     { label: "Winkel",        type: "angle",  default: 35 },
    seed:      { label: "Seed",          type: "int",    default: 1,   min: 1, max: 9999, help: "eine andere Zahl gibt eine andere Aufteilung" },
  },

  icon(pen) {
    const rows = [[-8, [[-3, 3]]], [-4, [[-8, -2], [1, 8]]], [0, [[-9, -6], [-3, 4], [7, 9]]], [4, [[-8, 1], [4, 8]]], [8, [[-3, 3]]]];
    const turn = -Math.PI / 5;
    for (const [v, pieces] of rows) {
      for (const [a, b] of pieces) {
        const u = (a + b) / 2;
        pen.solid(pen.rrect(u * Math.cos(turn) - v * Math.sin(turn), u * Math.sin(turn) + v * Math.cos(turn), b - a + 2, 2.2, 1.1));
      }
    }
  },

  draw({ diameter, slotWidth, spacing, angle, seed }, cad) {
    const r = slotWidth / 2;
    const pitch = slotWidth + spacing;
    // The circle the middles of the outer round ends lie on.
    const reach = (diameter - slotWidth) / 2;
    if (reach <= 0) {
      throw new Error("Der Durchmesser ist kleiner als ein Schlitz");
    }
    const turn = angle * Math.PI / 180;
    const cos = Math.cos(turn);
    const sin = Math.sin(turn);

    // A small random number generator (mulberry32): the same seed gives the same numbers.
    let state = seed >>> 0;
    function random() {
      state = (state + 0x6d2b79f5) >>> 0;
      let t = state;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    }

    // A point along the row (u) and across it (v), turned by the angle.
    const at = (u, v) => [u * cos - v * sin, u * sin + v * cos];
    const round = (u, v) => {
      const [x, y] = at(u, v);
      return { x: x, y: y, tension: 0.5 };
    };

    // One slot between the round-end middles a and b (a <= b) on the row at v.
    function slot(name, a, b, v) {
      cad.polygon(name, [
        at(a, v - r),
        at(b, v - r),
        round(b + r, v),
        at(b, v + r),
        at(a, v + r),
        round(a - r, v),
      ]);
    }

    // Between round-end middles: 0.5 to 7 slot widths (1.5 to 8 widths over the ends).
    const shortest = 0.5 * slotWidth;
    const longest = 7 * slotWidth;
    const rows = Math.floor(reach / pitch);
    for (let row = -rows; row <= rows; row++) {
      const v = row * pitch;
      const half = Math.sqrt(reach * reach - v * v);
      let start = -half;
      let piece = 1;
      while (start <= half) {
        let end = start + shortest + random() * (longest - shortest);
        const gap = spacing * (1 + random());
        // WHY: a rest too short for a piece of its own would leave a stub at the circle; the piece
        // runs on to the circle instead.
        if (end + slotWidth + gap + shortest > half) {
          end = half;
        }
        slot("slot " + row + "-" + piece, start, end, v);
        piece++;
        start = end + slotWidth + gap;
      }
    }
  },
};
