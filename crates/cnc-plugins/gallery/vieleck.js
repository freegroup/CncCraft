// Regular polygon
//
// A polygon with n equal sides: n corners, evenly spread on a circle.
// The points are collected in a list first, then drawn as one outline.

export default {
  name: "Vieleck",
  help: "Ein regelmäßiges Vieleck mit beliebig vielen Ecken.",

  params: {
    sides:     { label: "Ecken",       type: "int",    default: 6,  min: 3, max: 200 },
    diameter:  { label: "Durchmesser", type: "length", default: 60, min: 1, help: "über die Ecken gemessen" },
    rotation:  { label: "Drehung",     type: "angle",  default: 90 },
    roundness: { label: "Rundung",     type: "number", default: 0,  min: 0, max: 1 },
  },

  icon(pen) {
    pen.solid(pen.polygon(6, 11));
  },

  draw({ sides, diameter, rotation, roundness }, cad) {
    const radius = diameter / 2;
    const corners = [];

    for (let i = 0; i < sides; i++) {
      const degrees = rotation + i * 360 / sides;
      const radians = degrees * Math.PI / 180;
      corners.push({
        x: radius * Math.cos(radians),
        y: radius * Math.sin(radians),
        tension: roundness * 0.4,
      });
    }

    cad.polygon("polygon", corners);
  },
};
