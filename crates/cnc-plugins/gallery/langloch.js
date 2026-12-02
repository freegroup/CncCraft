// Slot
//
// Two straight sides and two half circles. A corner with tension 0.5 between
// two straight pieces at right angles gives a smooth round end.
// A small helper turns every point by the chosen angle.

export default {
  name: "Langloch",
  help: "Ein Langloch mit runden Enden, zum Beispiel für eine verstellbare Schraube.",

  params: {
    length: { label: "Länge",  type: "length", default: 60, min: 1, help: "von Ende zu Ende" },
    width:  { label: "Breite", type: "length", default: 8,  min: 0.5 },
    angle:  { label: "Winkel", type: "angle",  default: 0 },
  },

  icon(pen) {
    pen.solid(pen.rrect(0, 0, 22, 8, 4));
  },

  draw({ length, width, angle }, cad) {
    const radius = width / 2;
    const halfStraight = Math.max(0, length / 2 - radius);
    const radians = angle * Math.PI / 180;

    // Turn a point about the zero point by the chosen angle.
    function turned(x, y, tension) {
      return {
        x: x * Math.cos(radians) - y * Math.sin(radians),
        y: x * Math.sin(radians) + y * Math.cos(radians),
        tension: tension,
      };
    }

    cad.polygon("slot", [
      turned(-halfStraight, -radius, 0),
      turned(halfStraight, -radius, 0),
      turned(halfStraight + radius, 0, 0.5),   // the right end
      turned(halfStraight, radius, 0),
      turned(-halfStraight, radius, 0),
      turned(-halfStraight - radius, 0, 0.5),  // the left end
    ]);
  },
};
