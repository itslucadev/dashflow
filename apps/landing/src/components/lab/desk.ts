// The desk the Studio Display stands on, in centimetres, seen by a camera at the height of the display's centre.
// Sizes from Apple's data sheet: 62.3 x 36.2 cm panel, 47.8 cm tall on its stand, 59.7 x 33.6 cm picture.
const SCALE = 20;
const CAMERA = 150;
const EYE = 29.7;

export type Point = [number, number];

/** x from the middle, height above the desk, z towards the viewer (0 = the display's glass). */
export const project = (x: number, height: number, z: number): Point => {
  const near = CAMERA / (CAMERA - z);

  return [623 + x * near * SCALE, 362 + (EYE - height) * near * SCALE];
};

const line = (points: Point[]) =>
  `M${points.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join("L")}Z`;

/** A rounded rectangle lying on a surface, as an SVG path. `radii`: back left, back right, front right, front left. */
export const plate = (
  [left, right]: Point,
  [back, front]: Point,
  height: (z: number) => number,
  radii: [number, number, number, number]
) => {
  const corners: [number, number, number, number][] = [
    [left, back, 1, 1],
    [right, back, -1, 1],
    [right, front, -1, -1],
    [left, front, 1, -1],
  ];

  const points = corners.flatMap(([x, z, dx, dz], corner) => {
    const r = radii[corner];

    return Array.from({ length: 9 }, (_, i) => {
      const angle = Math.PI + (corner * Math.PI) / 2 + (i * Math.PI) / 16;
      const at = z + dz * r + Math.sin(angle) * r;

      return project(x + dx * r + Math.cos(angle) * r, height(at), at);
    });
  });

  return line(points);
};
