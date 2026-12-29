import { useMemo, type CSSProperties } from "react";

/** What is on the screens of a lesson, in a box of 64 x 40. The first path is the drawing, the second its accent. */
const SCENES: { a?: string; b?: string; line?: string; width?: number; dot?: [number, number, number] }[] = [
  { a: "M6 7h18v4H6zM12 15h30v4H12zM12 23h16v4H12zM6 31h24v4H6z", b: "M28 7h14v4H28zM32 23h22v4H32z" },
  { a: "M8 22h9v13H8zM21 14h9v21h-9zM47 10h9v25h-9z", b: "M34 5h9v30h-9z" },
  { a: "M7 6h23v12H7zM34 6h23v12H34zM7 22h23v12H7z", b: "M34 22h23v12H34z" },
  { a: "M20 18h24v17H20z", line: "M25 19v-5a7 7 0 0 1 14 0v5", width: 4 },
  { a: "M23 4l22 17-10 1.5 5 10-5.5 2.5-5-10-6.5 7z" },
  { a: "M24 7l22 13-22 13z" },
  { a: "M12 5h40v23H28l-9 8v-8h-7z", b: "M20 14h5v5h-5zM30 14h5v5h-5zM40 14h5v5h-5z" },
  { line: "M18 20l10 10 19-20", width: 6 },
  { a: "M4 37l16-22 12 15 7-8 18 15z", dot: [47, 12, 5.5] },
  { a: "M6 5h52v7H6zM33 17h25v4H33zM33 25h18v4H33z", b: "M6 16h22v19H6z" },
  { a: "M29 30h6v6h-6z", line: "M24 13c1-10 17-9 16 0c-.5 6-8 6-8 12", width: 5.5 },
  { a: "M10 15h5v10h-5zM19 9h5v22h-5zM37 7h5v26h-5zM46 13h5v14h-5z", b: "M28 4h5v32h-5z" },
];

const [INK, WHITE, SUN, BLUE, PINK, GREEN] = ["#17171c", "#fff", "#ffc21a", "#2438c4", "#c4125a", "#00704a"];
/** The ground, the cases, and the screens: [screen, drawing, accent]. */
const TONES = {
  blue: { ground: BLUE, body: INK, faces: [[WHITE, BLUE, PINK], [SUN, INK, WHITE], [WHITE, INK, SUN], ["#8fa0ff", INK, WHITE], [PINK, WHITE, SUN]] },
  green: { ground: GREEN, body: INK, faces: [[WHITE, GREEN, PINK], [SUN, INK, WHITE], [WHITE, INK, BLUE], ["#7ccba8", INK, WHITE], [BLUE, WHITE, SUN]] },
  yellow: { ground: SUN, body: INK, faces: [[WHITE, INK, PINK], [WHITE, BLUE, INK], [PINK, WHITE, SUN], [BLUE, WHITE, SUN], ["#ffe08a", INK, PINK]] },
  ink: { ground: INK, body: "#3a3a44", faces: [[WHITE, INK, PINK], [SUN, INK, WHITE], [BLUE, WHITE, SUN], [PINK, WHITE, SUN], [GREEN, WHITE, SUN]] },
} as const;

const U = 92;
const V = 86;

/** The same pattern at every start: the numbers follow from the seed. */
function numbers(seed: number) {
  let n = seed;
  return () => (n = (n * 1664525 + 1013904223) % 4294967296) / 4294967296;
}

function place(columns: number, rows: number, seed: number, faces: number) {
  const next = numbers(seed);
  next();
  next();
  const taken = new Set<string>();
  const cells: { x: number; y: number; size: 1 | 2 }[] = [];
  for (let y = 0; y < rows; y++)
    for (let x = 0; x < columns; x++) {
      if (taken.has(`${x},${y}`)) continue;
      const near = cells.some((c) => c.size === 2 && Math.abs(c.x - x) < 3 && Math.abs(c.y - y) < 3);
      const big = next() < 0.16 && x + 1 < columns && y + 1 < rows && !near && !taken.has(`${x + 1},${y}`);
      const size = big ? 2 : 1;
      for (let i = 0; i < size; i++) for (let j = 0; j < size; j++) taken.add(`${x + i},${y + j}`);
      cells.push({ x, y, size });
    }
  let last: number[] = [];
  let tone = -1;
  return cells.map((cell) => {
    // No picture stands beside itself.
    let scene = Math.floor(next() * SCENES.length);
    while (last.includes(scene)) scene = (scene + 1) % SCENES.length;
    last = [...last.slice(-3), scene];
    const other = Math.floor(next() * faces);
    tone = other === tone ? (other + 1) % faces : other;
    return { ...cell, scene, tone };
  });
}

/** The pattern of Linor: a room of screens, each with one thing from a lesson. Only for the eye. */
export function Screens({ tone, columns = 6, rows = 12, seed = 11, className = "size-full" }: {
  tone: keyof typeof TONES;
  columns?: number;
  rows?: number;
  seed?: number;
  className?: string;
}) {
  const { ground, body, faces } = TONES[tone];
  const cells = useMemo(() => place(columns, rows, seed, faces.length), [columns, rows, seed, faces.length]);
  return (
    <svg
      aria-hidden
      viewBox={`0 0 ${columns * U} ${rows * V}`}
      preserveAspectRatio="xMinYMin slice"
      className={`block ${className}`}
      style={{ background: ground }}
    >
      {cells.map(({ x, y, size, scene, tone: i }) => {
        const [screen, drawing, accent] = faces[i]!;
        const { a, b, line, width, dot } = SCENES[scene]!;
        const lit: CSSProperties = { animation: `lit .5s ${Math.round((x * 0.7 + y) * 70)}ms backwards` };
        return (
          <g key={`${x},${y}`} transform={`translate(${x * U} ${y * V}) scale(${size})`}>
            <path fill={body} d="M39 64h14v7H39zM30 71h32v5H30zM8 8h76v56H8z" />
            <g style={lit}>
              <path fill={screen} d="M12 12h68v48H12z" />
              <g transform="translate(14 16)">
                {line && <path fill="none" stroke={drawing} strokeWidth={width} d={line} />}
                {a && <path fill={drawing} d={a} />}
                {b && <path fill={accent} d={b} />}
                {dot && <circle cx={dot[0]} cy={dot[1]} r={dot[2]} fill={accent} />}
              </g>
            </g>
          </g>
        );
      })}
    </svg>
  );
}
