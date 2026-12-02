// Star
//
// A star is a polygon whose corners take turns between two radii:
// tip, valley, tip, valley, ...

export default {
  name: "Stern",
  help: "Ein Stern mit einstellbarer Zackenzahl und Tiefe.",

  params: {
    tips:          { label: "Zacken",       type: "int",    default: 5,  min: 3, max: 100 },
    outerDiameter: { label: "Außen-Ø",      type: "length", default: 70, min: 2 },
    innerDiameter: { label: "Innen-Ø",      type: "length", default: 30, min: 1 },
    roundTips:     { label: "Spitzen rund", type: "bool",   default: false },
  },

  icon(pen) {
    const points = [];
    for (let i = 0; i < 10; i++) {
      const radius = i % 2 === 0 ? 11 : 5;
      const angle = i * Math.PI / 5 - Math.PI / 2;
      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }
    pen.solid(points);
  },

  draw({ tips, outerDiameter, innerDiameter, roundTips }, cad) {
    const corners = [];

    // Twice as many corners as tips: every even one is a tip, every odd one a valley.
    for (let i = 0; i < tips * 2; i++) {
      const isTip = i % 2 === 0;
      const radius = isTip ? outerDiameter / 2 : innerDiameter / 2;

      // Start at the top (90°) and go round.
      const angle = Math.PI / 2 + i * Math.PI / tips;

      let tension = 0;
      if (isTip && roundTips) {
        tension = 0.25;
      }

      corners.push({ x: radius * Math.cos(angle), y: radius * Math.sin(angle), tension: tension });
    }

    cad.polygon("star", corners);
  },
};
