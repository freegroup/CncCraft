// Vent
//
// A helper function draws one slot; a loop puts several of them side by side.
// Splitting the work into small, named functions keeps a plugin easy to read.

export default {
  name: "Lüftungsgitter",
  help: "Parallele Langlöcher mit runden Enden, in einer Platte mit runden Ecken.",

  params: {
    slots:      { label: "Schlitze",      type: "int",    default: 8,  min: 1, max: 200 },
    slotLength: { label: "Schlitzlänge",  type: "length", default: 60, min: 2 },
    slotWidth:  { label: "Schlitzbreite", type: "length", default: 5,  min: 0.5 },
    web:        { label: "Steg",          type: "length", default: 4,  min: 0.5 },
    margin:     { label: "Rand",          type: "length", default: 10, min: 0, help: "0: ohne Platte" },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, -6, 18, 3.5, 1.7));
    pen.solid(pen.rrect(0, 0, 18, 3.5, 1.7));
    pen.solid(pen.rrect(0, 6, 18, 3.5, 1.7));
  },

  draw({ slots, slotLength, slotWidth, web, margin }, cad) {
    const radius = slotWidth / 2;
    const halfStraight = Math.max(0, slotLength / 2 - radius);

    // One slot around the height y: straight sides, round ends.
    function slot(y) {
      return [
        [-halfStraight, y - radius],
        [halfStraight, y - radius],
        { x: halfStraight + radius, y: y, tension: 0.5 },
        [halfStraight, y + radius],
        [-halfStraight, y + radius],
        { x: -halfStraight - radius, y: y, tension: 0.5 },
      ];
    }

    // The slots, centred on the zero point.
    const pitch = slotWidth + web;
    const firstY = -((slots - 1) * pitch) / 2;
    for (let i = 0; i < slots; i++) {
      cad.polygon("slot " + (i + 1), slot(firstY + i * pitch));
    }

    // The plate around them.
    if (margin > 0) {
      const x = slotLength / 2 + margin;
      const y = (slots * pitch - web) / 2 + margin;
      cad.polygon("plate", [
        { x: -x, y: -y, tension: 0.15 },
        { x: x, y: -y, tension: 0.15 },
        { x: x, y: y, tension: 0.15 },
        { x: -x, y: y, tension: 0.15 },
      ]);
    }
  },
};
