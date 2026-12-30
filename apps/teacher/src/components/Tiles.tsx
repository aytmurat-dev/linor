const [WIDTH, HEIGHT, LARGEST] = [132, 48, 20];
/** The height of a tile and the gaps, as parts of its width. */
const [TALL, GAP_X, GAP_Y] = [0.68, 0.26, 0.245];

/** The largest tiles of which `count` fit into the box. */
export function fit(count: number): { columns: number; width: number } {
  let best = { columns: 1, width: 0 };
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    const width = Math.min(
      LARGEST,
      WIDTH / (columns + (columns - 1) * GAP_X),
      HEIGHT / (rows * TALL + (rows - 1) * GAP_Y),
    );
    if (width > best.width + 1e-6) best = { columns, width };
  }
  return best;
}

/** The computers of a room, the green ones are on. All of them always fit one small box. */
export function Tiles({ on, count }: { on: number; count: number }) {
  const { columns, width } = fit(count);
  const height = width * TALL;
  const line = Math.max(0.8, Math.min(1.4, width * 0.09));
  return (
    <svg aria-hidden viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="block h-12 w-33 shrink-0" preserveAspectRatio="xMinYMid">
      {Array.from({ length: count }, (_, i) => {
        const x = (i % columns) * width * (1 + GAP_X);
        const y = Math.floor(i / columns) * width * (TALL + GAP_Y);
        return i < on ? (
          <rect key={i} x={x} y={y} width={width} height={height} className="fill-green group-hover:fill-white" />
        ) : (
          <rect
            key={i}
            x={x + line / 2}
            y={y + line / 2}
            width={width - line}
            height={height - line}
            fill="none"
            stroke="currentColor"
            strokeWidth={line}
            opacity={0.45}
          />
        );
      })}
    </svg>
  );
}
