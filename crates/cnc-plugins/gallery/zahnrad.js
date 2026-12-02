// Spur gear (involute)
//
// A real gear: the flanks of its teeth are involute curves, the shape that lets
// two gears roll on each other smoothly. Two gears mesh when they have the same
// module and the same pressure angle.
//
//   pitch circle   r  = module · teeth / 2      (where two gears touch)
//   base circle    rb = r · cos(pressure angle) (where the involute starts)
//   tip circle     ra = r + module
//   root circle    rf = r − 1.25 · module
//
// Below about 17 teeth a real gear cutter would undercut the root; that is not
// drawn here.

export default {
  name: "Zahnrad (Evolvente)",
  help: "Ein Stirnrad mit Evolventenverzahnung, Bohrung und Passfedernut.",

  params: {
    teeth:         { label: "Zähne",          type: "int",    default: 24, min: 6, max: 300 },
    module:        { label: "Modul",          type: "length", default: 2,  min: 0.3, help: "Teilkreis-Ø geteilt durch die Zähnezahl" },
    pressureAngle: { label: "Eingriffswinkel", type: "angle", default: 20, min: 14.5, max: 30 },
    bore:          { label: "Bohrung-Ø",      type: "length", default: 8,  min: 0, help: "0: ohne Bohrung" },
    keyWidth:      { label: "Nutbreite",      type: "length", default: 3,  min: 0, help: "0: ohne Passfedernut" },
    keyDepth:      { label: "Nuttiefe",       type: "length", default: 1.4, min: 0 },
  },

  icon(pen) {
    const points = [];
    for (let i = 0; i < 10; i++) {
      for (const [part, radius] of [[0, 7.5], [0.15, 10.5], [0.35, 10.5], [0.5, 7.5]]) {
        const angle = (i + part) * 2 * Math.PI / 10;
        points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
      }
    }
    pen.solid(points);
    pen.hollow(pen.disc(0, 0, 3));
  },

  draw({ teeth, module, pressureAngle, bore, keyWidth, keyDepth }, cad) {
    const alpha = pressureAngle * Math.PI / 180;
    const pitchRadius = module * teeth / 2;
    const baseRadius = pitchRadius * Math.cos(alpha);
    const tipRadius = pitchRadius + module;
    const rootRadius = pitchRadius - 1.25 * module;

    // The involute function: how far the involute has turned at a given pressure angle.
    function involute(angle) {
      return Math.tan(angle) - angle;
    }

    // Half the angle a tooth covers at radius r. At the pitch circle a tooth is
    // exactly half a pitch wide; further out it gets narrower along the involute.
    function halfToothAngle(r) {
      const atRadius = Math.acos(Math.min(1, baseRadius / r));
      return Math.PI / (2 * teeth) + involute(alpha) - involute(atRadius);
    }

    function pointAt(radius, angle) {
      return [radius * Math.cos(angle), radius * Math.sin(angle)];
    }

    // The flank starts at the base circle, or at the root circle when that lies outside it.
    const flankStart = Math.max(baseRadius, rootRadius);
    const flankSteps = 8;
    const points = [];

    for (let i = 0; i < teeth; i++) {
      const middle = i * 2 * Math.PI / teeth;

      // Rising flank: from the root up to the tip.
      if (rootRadius < baseRadius) {
        points.push(pointAt(rootRadius, middle - halfToothAngle(baseRadius)));
      }
      for (let k = 0; k <= flankSteps; k++) {
        const r = flankStart + (tipRadius - flankStart) * k / flankSteps;
        points.push(pointAt(r, middle - halfToothAngle(r)));
      }

      // Falling flank: from the tip down to the root, mirrored about the tooth's middle.
      for (let k = flankSteps; k >= 0; k--) {
        const r = flankStart + (tipRadius - flankStart) * k / flankSteps;
        points.push(pointAt(r, middle + halfToothAngle(r)));
      }
      if (rootRadius < baseRadius) {
        points.push(pointAt(rootRadius, middle + halfToothAngle(baseRadius)));
      }
    }

    cad.polygon("gear", points);

    if (bore > 0) {
      cad.polygon("bore", boreWithKeyway(bore / 2, keyWidth, keyDepth));
    }
  },
};

// The bore as a list of points: a circle, with a keyway cut upwards when it has a width.
function boreWithKeyway(radius, keyWidth, keyDepth) {
  const points = [];
  const steps = 64;

  if (keyWidth <= 0 || keyWidth >= 2 * radius) {
    for (let i = 0; i < steps; i++) {
      const angle = i * 2 * Math.PI / steps;
      points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
    }
    return points;
  }

  const halfWidth = keyWidth / 2;
  const sideHeight = Math.sqrt(radius * radius - halfWidth * halfWidth);
  const top = radius + keyDepth;

  // The keyway: up the right side, across, down the left side.
  points.push([halfWidth, sideHeight]);
  points.push([halfWidth, top]);
  points.push([-halfWidth, top]);
  points.push([-halfWidth, sideHeight]);

  // Then round the circle, from the left side of the keyway back to its right side.
  const startAngle = Math.PI / 2 + Math.asin(halfWidth / radius);
  const endAngle = Math.PI / 2 - Math.asin(halfWidth / radius) + 2 * Math.PI;
  for (let i = 1; i < steps; i++) {
    const angle = startAngle + (endAngle - startAngle) * i / steps;
    points.push([radius * Math.cos(angle), radius * Math.sin(angle)]);
  }
  return points;
}
