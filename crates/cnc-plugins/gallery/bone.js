// Bone
//
// Bones of two round ends and a slim waist, lying flat and standing up in turns, so they hook into
// each other. Measured on the original:
// - the round ends sit on a grid, on every other point (like the black squares of a chessboard);
//   the grid step is 0.91 end diameters, so neighbouring ends keep 0.3 end diameters apart;
// - a bone joins two ends two steps apart; its waist sits on the free grid point between them;
// - flat and standing bones swap every two steps across and down, so every end belongs to exactly
//   one bone;
// - the waist is a circular arc on each side that runs smoothly into both round ends.
// At the edge of the field a bone whose other end would lie outside stays a single round hole, as
// in the original.

// Grid step in end diameters, as measured (60.7 px step, 66.8 px ends).
const STEP = 0.91;

export default {
  name: "Bone",
  help: "Knochen aus zwei runden Enden und einer schlanken Taille, abwechselnd liegend und stehend, die ineinander greifen. Am Rand bleiben einzelne Löcher.",

  params: {
    width:  { label: "Breite",       type: "length", default: 125, min: 40, max: 1000 },
    height: { label: "Höhe",         type: "length", default: 125, min: 40, max: 1000 },
    end:    { label: "Enden-Ø",      type: "length", default: 12,  min: 5,  max: 60, help: "Durchmesser der runden Enden; Raster und Stege folgen daraus wie im Original" },
    waist:  { label: "Taille",       type: "length", default: 3,   min: 1,  max: 8,  help: "die dünnste Stelle: nicht schmaler als der Fräser" },
  },

  icon(pen) {
    const s = 3.4;
    for (let c = -2; c <= 2; c++) {
      for (let r = -2; r <= 2; r++) {
        if ((c + r) % 2 === 0) {
          pen.solid(pen.disc(c * s, r * s, 1.5));
        }
      }
    }
    for (const [c, r, flat] of [[-1, -2, true], [1, -2, false], [-1, 0, false], [1, 0, true], [-1, 2, true], [1, 2, false]]) {
      pen.solid(flat ? pen.rrect(c * s, r * s, 2 * s, 0.9, 0.4) : pen.rrect(c * s, r * s, 0.9, 2 * s, 0.4));
    }
  },

  draw({ width, height, end, waist }, cad) {
    const a = end / 2;
    const h = waist / 2;
    const p = STEP * end;
    if (waist >= end) {
      throw new Error("Die Taille ist nicht schmaler als die Enden");
    }
    if (p - a - h <= 0) {
      throw new Error("Die Taille ist zu breit: sie stößt an die Nachbarn");
    }
    const columns = Math.floor((width - end) / p + 1e-9) + 1;
    const rows = Math.floor((height - end) / p + 1e-9) + 1;
    if (columns < 1 || rows < 1) {
      throw new Error("Das Feld ist kleiner als ein Ende");
    }
    // A grid point in millimetres, centred, row 0 at the top, y pointing up.
    const at = (c, r) => [(c - (columns - 1) / 2) * p, ((rows - 1) / 2 - r) * p];
    const inField = (c, r) => c >= 0 && c < columns && r >= 0 && r < rows;

    // The arcs along each side of the waist: circles of radius R, touching both round ends.
    const R = (p * p + h * h - a * a) / (2 * (a - h));

    // A bone around its waist at (mx, my); flat lies along x, otherwise along y.
    function bone(name, mx, my, flat) {
      // Built lying along x, then turned a quarter if it stands.
      const place = flat ? ([x, y]) => [mx + x, my + y] : ([x, y]) => [mx - y, my + x];
      const turn = flat ? ([x, y]) => [x, y] : ([x, y]) => [-y, x];
      const segments = [];
      // Cubic Bezier pieces of the arc around (cx, cy), radius r, from angle `from` by `sweep`.
      function arc(cx, cy, r, from, sweep) {
        const n = Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9);
        const step = sweep / n;
        const k = 4 / 3 * Math.tan(step / 4) * r;
        for (let i = 0; i < n; i++) {
          const t0 = from + i * step;
          const t1 = t0 + step;
          segments.push({
            start: [cx + r * Math.cos(t0), cy + r * Math.sin(t0)],
            out: [-k * Math.sin(t0), k * Math.cos(t0)],
            into: [k * Math.sin(t1), -k * Math.cos(t1)],
          });
        }
      }
      // Where the round end at (±p, 0) meets the upper waist arc around (0, h + R).
      const touch = Math.atan2(h + R, p);
      // Right end, counter-clockwise from the lower to the upper waist arc.
      arc(p, 0, a, -(Math.PI - touch), 2 * (Math.PI - touch));
      // Upper waist arc, from the right end to the left one (clockwise round its middle).
      arc(0, h + R, R, -touch, -(Math.PI - 2 * touch));
      // Left end, from the upper to the lower waist arc.
      arc(-p, 0, a, touch, 2 * (Math.PI - touch));
      // Lower waist arc, from the left end to the right one.
      arc(0, -(h + R), R, Math.PI - touch, -(Math.PI - 2 * touch));
      cad.polygon(name, segments.map((s, i) => {
        const before = segments[(i + segments.length - 1) % segments.length];
        const [x, y] = place(s.start);
        return { x: x, y: y, in: turn(before.into), out: turn(s.out) };
      }));
    }

    let dots = 0;
    let bones = 0;
    // Waists sit on odd columns and even rows; one step beyond the field on each side, so the
    // bones half outside still leave their inner end as a single hole.
    for (let r = 0; r <= rows; r += 2) {
      for (let c = -1; c <= columns; c += 2) {
        const flat = (((c - r) % 4) + 4) % 4 === 1;
        const ends = flat ? [[c - 1, r], [c + 1, r]] : [[c, r - 1], [c, r + 1]];
        const inside = ends.filter(([i, j]) => inField(i, j));
        if (inside.length === 2) {
          const [x, y] = at(c, r);
          bone("bone " + (++bones), x, y, flat);
        } else if (inside.length === 1) {
          const [x, y] = at(inside[0][0], inside[0][1]);
          cad.circle("hole " + (++dots), x, y, a);
        }
      }
    }
  },
};
