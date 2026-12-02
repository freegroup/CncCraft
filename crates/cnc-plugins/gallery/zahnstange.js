// Gear rack
//
// A rack is a gear with an endless radius: its flanks are straight lines,
// tilted by the pressure angle. It meshes with a spur gear of the same module
// and pressure angle.
//
//   pitch            p = π · module   (from one tooth to the next)
//   tooth height above the pitch line:  module
//   tooth depth below the pitch line:   1.25 · module

export default {
  name: "Zahnstange",
  help: "Eine Zahnstange, passend zu einem Evolventen-Zahnrad mit gleichem Modul.",

  params: {
    teeth:         { label: "Zähne",           type: "int",    default: 12, min: 1, max: 500 },
    module:        { label: "Modul",           type: "length", default: 2,  min: 0.3 },
    pressureAngle: { label: "Eingriffswinkel", type: "angle",  default: 20, min: 14.5, max: 30 },
    back:          { label: "Rückenhöhe",      type: "length", default: 8,  min: 1, help: "Material unter den Zähnen" },
  },

  icon(pen) {
    const points = [[-11, 8], [-11, 0]];
    for (let x = -11; x < 11; x += 5.5) {
      points.push([x + 0.8, 0], [x + 2, -5], [x + 3.5, -5], [x + 4.7, 0]);
    }
    points.push([11, 0], [11, 8]);
    pen.solid(points);
  },

  draw({ teeth, module, pressureAngle, back }, cad) {
    const pitch = Math.PI * module;
    const slope = Math.tan(pressureAngle * Math.PI / 180);

    const addendum = module;           // above the pitch line (y = 0)
    const dedendum = 1.25 * module;    // below it

    // At the pitch line a tooth is half a pitch wide; the slope narrows it
    // towards the tip and widens it towards the root.
    const halfAtTip = pitch / 4 - addendum * slope;
    const halfAtRoot = pitch / 4 + dedendum * slope;

    // The teeth along the top, from left to right, centred on the zero point.
    const top = [];
    for (let i = 0; i < teeth; i++) {
      const middle = (i - (teeth - 1) / 2) * pitch;
      top.push([middle - halfAtRoot, -dedendum]);
      top.push([middle - halfAtTip, addendum]);
      top.push([middle + halfAtTip, addendum]);
      top.push([middle + halfAtRoot, -dedendum]);
    }

    const left = -(teeth / 2) * pitch;
    const right = (teeth / 2) * pitch;
    const bottom = -dedendum - back;

    // Round the outline anticlockwise: along the bottom, up the right end,
    // back along the teeth from right to left, down the left end.
    const points = [[left, bottom], [right, bottom], [right, -dedendum]];
    for (let i = top.length - 1; i >= 0; i--) {
      points.push(top[i]);
    }
    points.push([left, -dedendum]);

    cad.polygon("rack", points);
  },
};
