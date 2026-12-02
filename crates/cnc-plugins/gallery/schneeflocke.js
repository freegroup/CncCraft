// Snowflake
//
// Recursion: a function that calls itself. The Koch curve turns every straight
// piece into four smaller ones with a bump in the middle, again and again.
// Each step ("Stufe") makes the edge finer.

export default {
  name: "Schneeflocke",
  help: "Die Koch-Schneeflocke: jede Stufe macht die Kante feiner.",

  params: {
    size:  { label: "Größe", type: "length", default: 80, min: 2 },
    depth: { label: "Stufe", type: "int",    default: 3,  min: 0, max: 6 },
  },

  icon(pen) {
    pen.solid(pen.polygon(6, 11));
    pen.hollow(pen.polygon(6, 5));
  },

  draw({ size, depth }, cad) {
    const points = [];

    // Walk from a to b, adding the points of the Koch curve on the way.
    function koch(a, b, level) {
      if (level === 0) {
        points.push(a);
        return;
      }

      // One third of the way from a to b.
      const dx = (b[0] - a[0]) / 3;
      const dy = (b[1] - a[1]) / 3;

      const first = [a[0] + dx, a[1] + dy];
      const second = [a[0] + 2 * dx, a[1] + 2 * dy];

      // The tip of the bump: the middle third turned outwards by 60°.
      const tip = [
        first[0] + dx / 2 + dy * Math.sqrt(3) / 2,
        first[1] + dy / 2 - dx * Math.sqrt(3) / 2,
      ];

      koch(a, first, level - 1);
      koch(first, tip, level - 1);
      koch(tip, second, level - 1);
      koch(second, b, level - 1);
    }

    // Start from a triangle and run the curve along each of its sides.
    const radius = size / Math.sqrt(3);
    const corners = [];
    for (let i = 0; i < 3; i++) {
      const angle = Math.PI / 2 + i * 2 * Math.PI / 3;
      corners.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }
    koch(corners[0], corners[1], depth);
    koch(corners[1], corners[2], depth);
    koch(corners[2], corners[0], depth);

    cad.polygon("snowflake", points);
  },
};
