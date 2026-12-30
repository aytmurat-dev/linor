import type { ReactNode } from "react";

const [INK, WHITE, SUN, BLUE, PINK, PERI] = ["#17171c", "#fff", "#ffc21a", "#2438c4", "#c4125a", "#8fa0ff"];

function Box({ x, y, w, h, fill = INK }: { x: number; y: number; w: number; h: number; fill?: string }) {
  return <rect x={x} y={y} width={w} height={h} fill={fill} />;
}

/** The monitor of the pattern of Linor. It stands on `y`; `children` are drawn in its screen of 64 x 40. */
function Pc({ x, y, size, fill, children }: { x: number; y: number; size: number; fill: string; children?: ReactNode }) {
  return (
    <g transform={`translate(${x - 46 * size} ${y - 76 * size}) scale(${size})`}>
      <path fill={INK} d="M39 64h14v7H39zM30 71h32v5H30zM8 8h76v56H8z" />
      <path fill={fill} d="M12 12h68v48H12z" />
      <g transform="translate(14 16)">{children}</g>
    </g>
  );
}

const Lamp = ({ x = 84, y = 62, w = 232 }: { x?: number; y?: number; w?: number }) => (
  <>
    <Box x={x + 34} y={0} w={5} h={y} />
    <Box x={x + w - 39} y={0} w={5} h={y} />
    <Box x={x} y={y} w={w} h={8} />
    <Box x={x} y={y + 8} w={w} h={14} fill={WHITE} />
  </>
);

const Board = () => (
  <>
    <Box x={44} y={158} w={312} h={190} />
    <Box x={54} y={168} w={292} h={170} fill={WHITE} />
    <Box x={76} y={348} w={248} h={9} />
  </>
);

const Table = ({ x, y, w, leg }: { x: number; y: number; w: number; leg: number }) => (
  <>
    <Box x={x} y={y} w={w} h={11} />
    <Box x={x + 16} y={y + 11} w={9} h={leg} />
    <Box x={x + w - 25} y={y + 11} w={9} h={leg} />
  </>
);

const Chairs = () =>
  [100, 300].map((x) => (
    <g key={x}>
      <Box x={x - 6} y={850} w={12} h={50} />
      <Box x={x - 52} y={784} w={104} h={72} fill={PINK} />
    </g>
  ));

const Lines = () => (
  <>
    <path fill={BLUE} d="M6 7h18v4H6zM12 15h30v4H12zM12 23h16v4H12zM6 31h24v4H6z" />
    <path fill={PINK} d="M28 7h14v4H28zM32 23h22v4H32z" />
  </>
);

const Hills = () => (
  <>
    <circle cx={47} cy={12} r={5.5} fill={WHITE} />
    <path fill={INK} d="M4 37l16-22 12 15 7-8 18 15z" />
  </>
);

/** Seen from the last row. */
const Room = () => (
  <>
    <Box x={0} y={560} w={400} h={340} fill={PERI} />
    <Lamp />
    <Board />
    <Box x={84} y={200} w={120} h={12} fill={BLUE} />
    <Box x={84} y={230} w={180} h={12} />
    <Box x={84} y={260} w={96} h={12} />
    <Box x={194} y={260} w={70} h={12} fill={PINK} />
    <Box x={84} y={290} w={140} h={12} />
    <Table x={24} y={506} w={352} leg={130} />
    {[SUN, WHITE, PINK].map((fill, i) => (
      <Pc key={fill} x={88 + 112 * i} y={506} size={1.05} fill={fill} />
    ))}
    <Box x={0} y={742} w={400} h={17} />
    <Pc x={100} y={742} size={2} fill={WHITE}>
      <Lines />
    </Pc>
    <Pc x={300} y={742} size={2} fill={SUN}>
      <Hills />
    </Pc>
    <Chairs />
  </>
);

/** The same room before anything is put into it. */
const Empty = () => (
  <>
    <Box x={0} y={560} w={400} h={340} fill={PERI} />
    <Lamp />
    <Board />
    <Table x={24} y={506} w={352} leg={130} />
    <Box x={0} y={742} w={400} h={17} />
    <Chairs />
  </>
);

/** Someone seen from behind: the middle of the head is on `y`. */
function Back({ x, y, r, w, h, fill }: { x: number; y: number; r: number; w: number; h: number; fill: string }) {
  const top = y + r * 0.86;
  const q = w * 0.36;
  return (
    <>
      <path
        fill={fill}
        d={`M${x - w / 2} ${top + h}V${top + q}a${q} ${q} 0 0 1 ${q}-${q}h${w - 2 * q}a${q} ${q} 0 0 1 ${q} ${q}V${top + h}z`}
      />
      <circle cx={x} cy={y} r={r} fill={INK} />
    </>
  );
}

/** A lesson goes on: the teacher at the board and two students. */
const Busy = () => (
  <>
    <Box x={0} y={540} w={420} h={302} fill={PERI} />
    <Lamp x={88} y={50} w={244} />
    <Box x={34} y={132} w={270} h={190} />
    <Box x={44} y={142} w={250} h={170} fill={WHITE} />
    <Box x={66} y={322} w={206} h={9} />
    <Box x={72} y={174} w={104} h={12} fill={BLUE} />
    <Box x={72} y={204} w={140} h={12} />
    <Box x={72} y={234} w={84} h={12} />
    <Box x={72} y={264} w={116} h={12} />
    <path fill="none" stroke={PINK} strokeWidth={24} d="M326 300L238 246" />
    <Box x={312} y={470} w={28} h={110} />
    <Box x={352} y={470} w={28} h={110} />
    <Back x={346} y={226} r={29} w={92} h={234} fill={PINK} />
    <Table x={24} y={480} w={372} leg={130} />
    {[SUN, WHITE, SUN].map((fill, i) => (
      <Pc key={i} x={92 + 118 * i} y={480} size={1.02} fill={fill} />
    ))}
    <Box x={0} y={716} w={420} h={16} />
    <Pc x={106} y={716} size={2} fill={WHITE}>
      <path fill={BLUE} d="M6 7h18v4H6zM12 15h30v4H12zM12 23h16v4H12z" />
      <path fill={PINK} d="M28 7h14v4H28zM46 15h12v4H46z" />
    </Pc>
    <Pc x={314} y={716} size={2} fill={SUN}>
      <path fill={INK} d="M6 7h24v4H6zM6 15h16v4H6zM12 23h16v4H12z" />
      <path fill={WHITE} d="M34 7h20v4H34zM26 15h28v4H26z" />
    </Pc>
    <Back x={106} y={706} r={36} w={132} h={130} fill={WHITE} />
    <Back x={314} y={706} r={36} w={132} h={130} fill={BLUE} />
  </>
);

/** A student with a bag walks to the right; the feet are on `y`. */
const Walker = ({ x, y, size, body, bag }: { x: number; y: number; size: number; body: string; bag: string }) => (
  <g transform={`translate(${x} ${y}) scale(${size})`}>
    <path fill="none" stroke={INK} strokeWidth={20} strokeLinejoin="round" d="M-6 -96L-34 -10H-18M6 -96L30 -10H48" />
    <path fill={bag} d="M-62 -186a16 16 0 0 1 16-16h22v84h-38z" />
    <path fill={body} d="M-34 -178a34 34 0 0 1 68 0v90h-68z" />
    <circle cx={4} cy={-242} r={28} fill={INK} />
  </g>
);

/** The class comes in. */
const Class = () => (
  <>
    <Box x={0} y={560} w={400} h={340} fill={PERI} />
    <Lamp />
    <Box x={58} y={186} w={176} h={374} />
    <Box x={70} y={198} w={152} h={362} fill={SUN} />
    <path fill={PINK} d="M58 186L-14 150V640L58 560z" />
    <Box x={34} y={380} w={12} h={34} />
    <Walker x={146} y={560} size={0.92} body={BLUE} bag={WHITE} />
    <Walker x={232} y={612} size={1.06} body={PERI} bag={INK} />
    <Walker x={336} y={664} size={1.2} body={WHITE} bag={SUN} />
    <Box x={0} y={832} w={400} h={17} />
    <Pc x={100} y={832} size={1.75} fill={WHITE}>
      <Lines />
    </Pc>
    <Pc x={300} y={832} size={1.75} fill={SUN}>
      <Hills />
    </Pc>
  </>
);

const Locked = ({ x, y, size, fill }: { x: number; y: number; size: number; fill: string }) => {
  const ink = fill === PINK ? WHITE : INK;
  return (
    <Pc x={x} y={y} size={size} fill={fill}>
      <path fill="none" stroke={ink} strokeWidth={4.5} d="M25 18v-5a7 7 0 0 1 14 0v5" />
      <Box x={20} y={17} w={24} h={18} fill={ink} />
      <Box x={30.5} y={22} w={3} h={8} fill={fill} />
    </Pc>
  );
};

/** The computer of the teacher has gone out, and the students are still locked. */
const Broken = () => (
  <>
    <Box x={0} y={470} w={400} h={430} fill={PERI} />
    <Lamp />
    <Table x={16} y={290} w={368} leg={96} />
    <Table x={16} y={478} w={368} leg={110} />
    {[SUN, WHITE, SUN].map((fill, i) => (
      <Locked key={i} x={88 + 112 * i} y={290} size={1.05} fill={fill} />
    ))}
    {[WHITE, PINK, WHITE].map((fill, i) => (
      <Locked key={i} x={84 + 116 * i} y={478} size={1.3} fill={fill} />
    ))}
    <Box x={0} y={812} w={400} h={17} />
    <Pc x={148} y={812} size={2.9} fill={INK} />
    <path fill="#3b3b45" d="M61 646h62l-62 78z" />
    <path fill="none" stroke={INK} strokeWidth={7} d="M185 806h87c26 0 30-14 30-34v-22" />
    <path fill={PINK} d="M282 712h40v26a14 14 0 0 1-14 14h-12a14 14 0 0 1-14-14z" />
    <Box x={290} y={694} w={6} h={18} />
    <Box x={308} y={694} w={6} h={18} />
  </>
);

const SCENES = {
  room: [Room, "0 0 400 900"],
  empty: [Empty, "0 0 400 900"],
  busy: [Busy, "0 0 420 842"],
  class: [Class, "0 0 400 900"],
  broken: [Broken, "0 0 400 900"],
} as const;

/** A computer room, drawn for one of the pages before the lesson. Only for the eye. */
export function RoomPicture({ scene }: { scene: keyof typeof SCENES }) {
  const [Scene, box] = SCENES[scene];
  return (
    <svg aria-hidden viewBox={box} preserveAspectRatio="xMidYMid slice" className="block size-full bg-link">
      <Scene />
    </svg>
  );
}
