// Clock face
//
// Marks around a circle: each mark is a small rectangle, built upright and
// then turned into place with a helper function. Every fifth mark is an hour.

export default {
  name: "Ziffernblatt",
  help: "Ein Ziffernblatt mit Stunden- und Minutenmarken und einer Bohrung für das Uhrwerk.",

  params: {
    diameter:     { label: "Durchmesser",    type: "length", default: 200, min: 40 },
    centerHole:   { label: "Bohrung-Ø",      type: "length", default: 8,   min: 0, help: "für die Achse des Uhrwerks" },
    margin:       { label: "Rand",           type: "length", default: 8,   min: 0, help: "vom Außenrand bis zu den Marken" },
    hourLength:   { label: "Stundenmarke",   type: "length", default: 16,  min: 1 },
    hourWidth:    { label: "Stundenbreite",  type: "length", default: 4,   min: 0.5 },
    minuteMarks:  { label: "Minutenmarken",  type: "bool",   default: true },
    minuteLength: { label: "Minutenmarke",   type: "length", default: 6,   min: 0.5 },
    minuteWidth:  { label: "Minutenbreite",  type: "length", default: 1.5, min: 0.3 },
    cutOut:       { label: "Außenkreis",     type: "bool",   default: true, help: "den Umriss mit ausschneiden" },
  },

  icon(pen) {
    pen.solid(pen.disc(0, 0, 11));
    for (let i = 0; i < 12; i++) {
      const angle = i * Math.PI / 6;
      pen.line([[8 * Math.cos(angle), 8 * Math.sin(angle)], [10 * Math.cos(angle), 10 * Math.sin(angle)]]);
    }
    pen.line([[0, 0], [0, -6]]);
    pen.line([[0, 0], [4, 0]]);
  },

  draw(values, cad) {
    const outerRadius = values.diameter / 2;
    const markRadius = outerRadius - values.margin;   // where every mark begins, on the outside

    // A mark of the given size at the given angle, its outer end at markRadius.
    function mark(angle, length, width) {
      const corners = [
        [markRadius - length, -width / 2],
        [markRadius, -width / 2],
        [markRadius, width / 2],
        [markRadius - length, width / 2],
      ];
      const turned = [];
      for (const [x, y] of corners) {
        turned.push([x * Math.cos(angle) - y * Math.sin(angle), x * Math.sin(angle) + y * Math.cos(angle)]);
      }
      return turned;
    }

    for (let minute = 0; minute < 60; minute++) {
      // 12 o'clock is at the top, and the clock runs clockwise.
      const angle = Math.PI / 2 - minute * 2 * Math.PI / 60;

      if (minute % 5 === 0) {
        const hour = minute / 5 === 0 ? 12 : minute / 5;
        cad.polygon("hour " + hour, mark(angle, values.hourLength, values.hourWidth));
      } else if (values.minuteMarks) {
        cad.polygon("minute " + minute, mark(angle, values.minuteLength, values.minuteWidth));
      }
    }

    if (values.centerHole > 0) {
      cad.circle("center", 0, 0, values.centerHole / 2);
    }
    if (values.cutOut) {
      cad.circle("dial", 0, 0, outerRadius);
    }
  },
};
