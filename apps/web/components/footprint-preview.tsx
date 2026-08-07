/* Footprint thumbnail on a project card.
   Carries over the behaviour of `footprints_to_mini_points` from the desktop
   version: every building is mapped with one shared scale, so they keep their
   relative position and size. */

type Point = [number, number];

const PAD = 14;

export function FootprintPreview({
  footprints,
  width = 250,
  height = 120,
}: {
  footprints: Point[][];
  width?: number;
  height?: number;
}) {
  const all = footprints.flat();
  if (all.length === 0) return <svg width="100%" height={height} aria-hidden />;

  const xs = all.map((p) => p[0]);
  const ys = all.map((p) => p[1]);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const minY = Math.min(...ys);
  const maxY = Math.max(...ys);

  const spanX = Math.max(maxX - minX, 1e-9);
  const spanY = Math.max(maxY - minY, 1e-9);
  // One scale for both axes → the shape is not distorted.
  const scale = Math.min((width - 2 * PAD) / spanX, (height - 2 * PAD) / spanY);

  const offX = (width - spanX * scale) / 2;
  const offY = (height - spanY * scale) / 2;

  // Y points up in the model and down on the canvas.
  const project = ([x, y]: Point): string =>
    `${(x - minX) * scale + offX},${height - ((y - minY) * scale + offY)}`;

  return (
    <svg
      width="100%"
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="xMidYMid meet"
      aria-hidden
    >
      {footprints.map((fp, i) => (
        <polygon
          key={i}
          points={fp.map(project).join(' ')}
          fill="var(--accentSoft)"
          stroke="var(--eave)"
          strokeWidth="1.6"
          strokeLinejoin="round"
        />
      ))}
    </svg>
  );
}
