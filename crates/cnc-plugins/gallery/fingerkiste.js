// Box with finger joints
//
// Where two boards meet, their edges are cut into fingers that interlock.
// Along every joint the two boards take turns: segment 0 belongs to one board,
// segment 1 to the other, and so on. The number of segments is always odd, so
// both ends of a joint look the same.
//
// The small squares at the corners of the box belong to the front and the back:
// the other boards leave them out.
//
// Every board is drawn as its outer rectangle, then each edge is cut in by the
// material thickness wherever the segment belongs to the neighbour.
//
// Tip: a round cutter cannot cut the sharp inner corners of the fingers. Add
// "ears" (Ohr) to those corners in CncCraft before you mill it.

export default {
  name: "Kiste mit Fingerzinken",
  help: "Eine Kiste mit Fingerzinken an allen Kanten, flach ausgelegt zum Ausschneiden.",

  params: {
    width:     { label: "Innenbreite",    type: "length", default: 120, min: 20 },
    depth:     { label: "Innentiefe",     type: "length", default: 80,  min: 20 },
    height:    { label: "Innenhöhe",      type: "length", default: 60,  min: 20 },
    thickness: { label: "Materialstärke", type: "length", default: "platte_d", min: 1 },
    finger:    { label: "Fingerbreite",   type: "length", default: 12,  min: 2, help: "ungefähr; sie wird je Kante angepasst" },
    lid:       { label: "Deckel",         type: "bool",   default: false },
    gap:       { label: "Abstand",        type: "length", default: 10,  min: 0, help: "zwischen den Teilen" },
  },

  icon(pen) {
    pen.solid([[-10, -10], [-4, -10], [-4, -7], [2, -7], [2, -10], [8, -10], [8, 10], [-10, 10]]);
    pen.line([[-10, -4], [8, -4]]);
  },

  draw({ width, depth, height, thickness, finger, lid, gap }, cad) {
    const t = thickness;

    // The outer size of the box.
    const sizeX = width + 2 * t;
    const sizeY = depth + 2 * t;
    let sizeZ = height + t;
    if (lid) {
      sizeZ += t;
    }

    // How an edge of a board meets its neighbour:
    //   "free"  – no neighbour, the edge stays straight
    //   "even"  – this board has the segments 0, 2, 4, ...
    //   "odd"   – this board has the segments 1, 3, 5, ...
    const top = lid ? "odd" : "free";
    const lidEdge = lid ? "even" : "free";

    // Every board: its name, its size, whether it owns the corner squares,
    // and its edges in the order bottom, right, top, left. Two rows of boards.
    const rows = [
      [
        { name: "front", w: sizeX, h: sizeZ, corners: true, edges: ["odd", "even", top, "even"] },
        { name: "back",  w: sizeX, h: sizeZ, corners: true, edges: ["odd", "even", top, "even"] },
      ],
      [
        { name: "left",   w: sizeY, h: sizeZ, corners: false, edges: ["odd", "odd", top, "odd"] },
        { name: "right",  w: sizeY, h: sizeZ, corners: false, edges: ["odd", "odd", top, "odd"] },
        { name: "bottom", w: sizeX, h: sizeY, corners: false, edges: ["even", "even", "even", "even"] },
      ],
    ];
    if (lid) {
      rows[0].push({ name: "lid", w: sizeX, h: sizeY, corners: false, edges: [lidEdge, lidEdge, lidEdge, lidEdge] });
    }

    // Lay the rows out from the bottom up, and each row from left to right.
    let y = 0;
    for (const row of rows) {
      let x = 0;
      let rowHeight = 0;
      for (const board of row) {
        cad.polygon(board.name, outline(board, t, finger, x, y));
        x += board.w + gap;
        rowHeight = Math.max(rowHeight, board.h);
      }
      y += rowHeight + gap;
    }
  },
};

// How deep (0 or t) the edge is cut in, piece by piece, as a list of [from, to, depth].
function edgeProfile(length, kind, ownsCorners, t, finger) {
  const cornerDepth = ownsCorners ? 0 : t;
  const pieces = [];

  // The middle part between the two corner squares is split into an odd
  // number of segments, each about one finger wide.
  const middle = length - 2 * t;
  let count = Math.max(1, Math.floor(middle / finger));
  if (count % 2 === 0) {
    count -= 1;
  }
  const segment = middle / count;

  for (let i = 0; i < count; i++) {
    let depth = 0;
    if (kind === "even" && i % 2 === 1) {
      depth = t;
    }
    if (kind === "odd" && i % 2 === 0) {
      depth = t;
    }
    pieces.push([t + i * segment, t + (i + 1) * segment, depth]);
  }

  return { cornerDepth: cornerDepth, pieces: pieces };
}

// The outline of one board, moved right by offsetX and up by offsetY.
function outline(board, t, finger, offsetX, offsetY) {
  const w = board.w;
  const h = board.h;

  // The four edges, walked anticlockwise. "inward" points into the board.
  const edges = [
    { start: [0, 0], along: [1, 0],  inward: [0, 1],  length: w },  // bottom
    { start: [w, 0], along: [0, 1],  inward: [-1, 0], length: h },  // right
    { start: [w, h], along: [-1, 0], inward: [0, -1], length: w },  // top
    { start: [0, h], along: [0, -1], inward: [1, 0],  length: h },  // left
  ];

  const points = [];
  function add(edge, position, depth) {
    const x = edge.start[0] + edge.along[0] * position + edge.inward[0] * depth;
    const y = edge.start[1] + edge.along[1] * position + edge.inward[1] * depth;
    const last = points[points.length - 1];
    // leave out a point that repeats the one before
    if (!last || Math.abs(last[0] - offsetX - x) > 1e-9 || Math.abs(last[1] - offsetY - y) > 1e-9) {
      points.push([offsetX + x, offsetY + y]);
    }
  }

  for (let i = 0; i < 4; i++) {
    const edge = edges[i];
    const profile = edgeProfile(edge.length, board.edges[i], board.corners, t, finger);
    const c = profile.cornerDepth;

    // The corner at the start: a board that owns it goes right to the edge.
    if (c === 0) {
      add(edge, 0, 0);
    }
    add(edge, t, c);

    // The fingers, or a straight edge when there is no neighbour.
    if (board.edges[i] === "free") {
      add(edge, t, 0);
      add(edge, edge.length - t, 0);
    } else {
      for (const [from, to, depth] of profile.pieces) {
        add(edge, from, depth);
        add(edge, to, depth);
      }
    }

    // The corner at the end.
    add(edge, edge.length - t, c);
  }

  // The last point may repeat the first one; the outline closes by itself.
  const first = points[0];
  const last = points[points.length - 1];
  if (Math.abs(first[0] - last[0]) < 1e-9 && Math.abs(first[1] - last[1]) < 1e-9) {
    points.pop();
  }
  return points;
}
