// Calculus
//
// A rectangular vent: columns of horizontal slots, all webs equally wide.
// - The rows are spread over the height: the top slot touches the top edge, the bottom slot the
//   bottom edge, the others evenly in between.
// - The web between two columns is as wide as the web between two rows, so the grid looks even
//   (but at most two slot widths, so a tall field with few rows still leaves room for its columns).
// - The slots have round ends: a cutter as wide as the slot leaves no sharp inner corners anyway.

export default {
  name: "Calculus",
  help: "Ein rechteckiges Feld aus Spalten mit waagrechten Schlitzen, alle Stege gleich breit.",

  params: {
    width:     { label: "Breite",        type: "length", default: 80, min: 40, max: 1000 },
    height:    { label: "Höhe",          type: "length", default: 60, min: 40, max: 1000 },
    columns:   { label: "Spalten",       type: "int",    default: 4,  min: 1,  max: 8 },
    rows:      { label: "Reihen",        type: "int",    default: 10, min: 1,  max: 18 },
    slotWidth: { label: "Schlitzdicke",  type: "length", default: 3,  min: 0.5, help: "nicht dünner als der Fräser" },
  },

  icon(pen) {
    for (let column = 0; column < 4; column++) {
      for (let row = 0; row < 6; row++) {
        pen.solid(pen.rrect(-7.5 + column * 5, -7.5 + row * 3, 4, 1.5, 0.75));
      }
    }
  },

  draw({ width, height, columns, rows, slotWidth }, cad) {
    const r = slotWidth / 2;
    // From one row's middle to the next, and the web left between two rows.
    const pitch = rows > 1 ? (height - slotWidth) / (rows - 1) : 0;
    const web = rows > 1 ? pitch - slotWidth : slotWidth;
    if (rows > 1 && web <= 0) {
      throw new Error("Zu viele Reihen für diese Höhe: die Schlitze berühren sich");
    }
    // The columns share the width; between them the same web as between the rows.
    // WHY: capped at two slot widths, or a tall field with few rows would push the columns apart.
    const columnWeb = Math.min(web, 2 * slotWidth);
    const length = (width - (columns - 1) * columnWeb) / columns;
    if (length < slotWidth) {
      throw new Error("Zu viele Spalten für diese Breite: die Schlitze werden kürzer als dick");
    }
    // The middles of a slot's round ends lie half a slot width inside its ends.
    const straight = length - slotWidth;

    for (let column = 0; column < columns; column++) {
      const left = -width / 2 + column * (length + columnWeb) + r;
      const right = left + straight;
      for (let row = 0; row < rows; row++) {
        // A single row sits in the middle.
        const y = rows > 1 ? height / 2 - r - row * pitch : 0;
        cad.polygon("slot " + (column + 1) + "-" + (row + 1), [
          [left, y - r],
          [right, y - r],
          { x: right + r, y: y, tension: 0.5 },
          [right, y + r],
          [left, y + r],
          { x: left - r, y: y, tension: 0.5 },
        ]);
      }
    }
  },
};
