// Dieter Rams
//
// Hole patterns in the style of the speakers and radios Dieter Rams designed for Braun.
// In every pattern each hole keeps the same distance to its neighbours (the spacing:
// hole plus web, so holes never touch):
// - "rings": ring k lies k spacings from the middle hole. On a ring, two neighbours span the
//   angle 360° / n and the straight line between them (the chord) is 2 · radius · sin(180° / n).
//   We take the most holes n for which that chord is still one spacing: 6, 12, 18, ... holes,
//   so every hole's nearest neighbour is 1 to 1.05 spacings away.
// - "offset": rows half a spacing apart sideways, √3/2 spacings apart in height. Here all six
//   neighbours are exactly one spacing away. Only the holes inside the round field are kept.
// - "grid": straight rows and columns in a square field.

export default {
  name: "Dieter Rams",
  help: "Lochmuster im Stil der Braun-Lautsprecher von Dieter Rams: Ringe, versetzt oder Raster, alle Bohrungen im gleichen Abstand.",

  params: {
    pattern:      { label: "Muster",     type: "choice", default: "rings",
                    options: { rings: "Ringe", offset: "versetzt", grid: "Raster" } },
    size:         { label: "Größe",      type: "int",    default: 8,   min: 1,   max: 30, help: "Bohrungen von der Mitte bis zum Rand" },
    holeDiameter: { label: "Bohrung-Ø",  type: "length", default: 3,   min: 0.5 },
    web:          { label: "Steg",       type: "length", default: 2.5, min: 0.5, help: "Material zwischen zwei Bohrungen" },
    margin:       { label: "Rand",       type: "length", default: 12,  min: 0,   help: "0: nur die Bohrungen" },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 1.5));
    for (let i = 0; i < 6; i++) {
      const angle = i * Math.PI / 3;
      pen.solid(pen.disc(5 * Math.cos(angle), 5 * Math.sin(angle), 1.5));
    }
    for (let i = 0; i < 12; i++) {
      const angle = (i + 0.5) * Math.PI / 6;
      pen.solid(pen.disc(10 * Math.cos(angle), 10 * Math.sin(angle), 1.5));
    }
  },

  draw({ pattern, size, holeDiameter, web, margin }, cad) {
    // The distance from one hole's middle to the next.
    const spacing = holeDiameter + web;
    const radius = holeDiameter / 2;

    if (pattern === "rings") {
      cad.circle("hole 0", 0, 0, radius);
      for (let ring = 1; ring <= size; ring++) {
        const ringRadius = ring * spacing;
        // The most holes whose chord is still one spacing (the tiny extra keeps 6 on the
        // first ring, where the chord is exactly one spacing).
        const count = Math.floor(Math.PI / Math.asin(1 / (2 * ring)) + 1e-9);
        const step = 2 * Math.PI / count;
        // Every second ring turns by half a step, so the holes don't line up in spokes.
        const start = (ring % 2) * step / 2;
        for (let i = 0; i < count; i++) {
          const angle = start + i * step;
          cad.circle("hole " + ring + "-" + (i + 1), ringRadius * Math.cos(angle), ringRadius * Math.sin(angle), radius);
        }
      }
    } else if (pattern === "offset") {
      const rowHeight = spacing * Math.sqrt(3) / 2;
      const fieldRadius = size * spacing + 1e-9;
      const rows = Math.floor(fieldRadius / rowHeight);
      for (let row = -rows; row <= rows; row++) {
        // Every second row is shifted by half a spacing.
        const shift = Math.abs(row) % 2 === 1 ? spacing / 2 : 0;
        for (let column = -size - 1; column <= size; column++) {
          const x = column * spacing + shift;
          const y = row * rowHeight;
          if (Math.hypot(x, y) <= fieldRadius) {
            cad.circle("hole " + row + "/" + column, x, y, radius);
          }
        }
      }
    } else {
      for (let row = -size; row <= size; row++) {
        for (let column = -size; column <= size; column++) {
          cad.circle("hole " + row + "/" + column, column * spacing, row * spacing, radius);
        }
      }
    }

    // A square plate with round corners around the field.
    if (margin > 0) {
      const half = size * spacing + radius + margin;
      cad.polygon("plate", [
        { x: -half, y: -half, tension: 0.15 },
        { x: half, y: -half, tension: 0.15 },
        { x: half, y: half, tension: 0.15 },
        { x: -half, y: half, tension: 0.15 },
      ]);
    }
  },
};
