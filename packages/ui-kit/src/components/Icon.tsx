const PATHS = {
  room: "M3 5h18v11H3zM8 20h8M12 16v4",
  web: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c3.5 3 3.5 15 0 18M12 3c-3.5 3-3.5 15 0 18",
  apps: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM16.5 13v7M13 16.5h7",
  poll: "M5 20v-7M12 20V4M19 20v-11",
  exam: "M6 3h9l4 4v14H6zM9 13l2 2 4-4",
  log: "M5 4h14v16H5zM9 9h6M9 13h6",
  settings: "M9.53 5.45L9.58 2.09L14.42 2.09L14.47 5.45L16.44 6.59L19.37 4.95L21.79 9.15L18.91 10.86L18.91 13.14L21.79 14.85L19.37 19.05L16.44 17.41L14.47 18.55L14.42 21.91L9.58 21.91L9.53 18.55L7.56 17.41L4.63 19.05L2.21 14.85L5.09 13.14L5.09 10.86L2.21 9.15L4.63 4.95L7.56 6.59zM12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6",
  admin: "M12 2.5l8 3v6.5c0 5-4 8-8 9.5c-4-1.5-8-4.5-8-9.5V5.5zM12 7.5a2.3 2.3 0 1 0 0 4.6a2.3 2.3 0 0 0 0-4.6M8.2 16.8c.6-1.7 2-2.5 3.8-2.5s3.2.8 3.8 2.5",
  lock: "M5 11h14v9H5zM8 11V8a4 4 0 0 1 8 0v3",
  unlock: "M5 11h14v9H5zM8 11V8a4 4 0 0 1 7.5-2",
  show: "M3 4h18v12H3zM12 13V8M9 10.5L12 7.5 15 10.5M8 20h8",
  mic: "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3M6 11a6 6 0 0 0 12 0M12 17v4",
  message: "M4 5h16v11H10l-5 4v-4H4zM8 9h8M8 12h5",
  site: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
  run: "M7 4l12 8-12 8z",
  send: "M12 15V4M8 8l4-4 4 4M4 14v6h16v-6",
  collect: "M12 4v11M8 11l4 4 4-4M4 14v6h16v-6",
  mute: "M4 9h4l5-4v14l-5-4H4zM17 9.5l4 5M21 9.5l-4 5",
  erase: "M9 6h12v12H9l-6-6zM12.5 9.5l5 5M17.5 9.5l-5 5",
  power: "M12 3v9M7 6.5a8 8 0 1 0 10 0",
  leave: "M13 4H5v16h8M10 12h11M17 8l4 4-4 4",
  grid: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  map: "M8 4h8M4 9h6v4H4zM14 9h6v4h-6zM4 16h6v4H4zM14 16h6v4h-6z",
  hand: "M8 13V5.5a1.5 1.5 0 0 1 3 0V11V4a1.5 1.5 0 0 1 3 0v7V6a1.5 1.5 0 0 1 3 0v8a6 6 0 0 1-6 6c-3 0-4.5-1.5-6-4l-1.5-3a1.5 1.5 0 0 1 2.5-1.5z",
  person: "M4 20c0-4 3.5-6 8-6s8 2 8 6M12 4a4 4 0 1 0 0 8a4 4 0 0 0 0-8",
  restore: "M4 12a8 8 0 1 0 3-6M4 4v5h5",
  down: "M6 9l6 6 6-6",
  right: "M9 6l6 6-6 6",
  left: "M15 6l-6 6 6 6",
  x: "M6 6l12 12M18 6L6 18",
  check: "M5 12.5l4.5 4.5L19 7.5",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  search: "M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 0 0 0-13M15.5 15.5L20 20",
  eye: "M2 12c3-5 6.5-7 10-7s7 2 10 7c-3 5-6.5 7-10 7s-7-2-10-7M12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6",
  file: "M6 3h8l4 4v14H6zM14 3v4h4",
  folder: "M3 6h7l2 2h9v11H3z",
  trash: "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13",
  edit: "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
  key: "M8 11a4 4 0 1 0 0 8a4 4 0 0 0 0-8M11 12l8-8M16 7l3 3",
  clock: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M12 7v5l3.5 2",
  usb: "M8 10h8v11H8zM10 10V4h4v6M11.5 7h1",
  refresh: "M20 12a8 8 0 1 1-2.5-5.8M20 3v5h-5",
  warn: "M12 4l9 16H3zM12 10v5M12 17.2v.6",
  cursor: "M5 4l14 7-6 2-2 6z",
  snow: "M12 3v18M4 7.5l16 9M20 7.5l-16 9",
  print: "M7 9V4h10v5M7 17H4V9h16v8h-3M7 14h10v6H7z",
  back: "M20 12H5M11 6l-6 6 6 6",
  go: "M4 12h15M13 6l6 6-6 6",
  ban: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M6 6l12 12",
  sound: "M4 9h4l5-4v14l-5-4H4zM16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11",
  shield: "M12 3l8 3v6c0 5-4 8-8 9c-4-1-8-4-8-9V6zM8.5 12l2.5 2.5 4.5-5",
  wifi: "M3 9c5-5 13-5 18 0M6.5 12.5c3-3 8-3 11 0M10 16c1-1 3-1 4 0M12 19v.6",
  list: "M4 6h16M4 12h16M4 18h10",
  seat: "M4 5h7v6H4zM13 5h7v6h-7zM4 14h7v6H4zM15 17l2 2 4-4",
  history: "M4 12a8 8 0 1 0 3-6M4 4v5h5M12 8v4.5l3 2",
  fit: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5M9 9h6v6H9z",
  sort: "M4 7h10M4 12h7M4 17h4M18 5v14M15 16l3 3 3-3",
  up: "M6 15l6-6 6 6",
  whole: "M2 3h20v15H2zM8 22h8M8.5 6l7.5 3.7-3.2 1.1-1.1 3.2z",
  full: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
  small: "M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5",
  picture: "M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 5M15.5 8.5v.6",
  report: "M4 20h16M7 16v-5M12 16V6M17 16v-8",
  window: "M3 4h18v16H3zM3 9h18",
  video: "M3 5h18v14H3zM10 9l5 3-5 3z",
  audio: "M6.5 15.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5M17.5 13.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5M9 18V6l11-2v12",
  doc: "M5 3h9l5 5v13H5zM14 3v5h5M9 13h6M9 17h6",
  table: "M3 4h18v16H3zM3 9.5h18M3 14.8h18M9.5 9.5V20",
  slide: "M3 4h18v12H3zM12 16v4M8 20h8M8 12v-1M12 12V8M16 12v-2",
  code: "M8 7l-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14",
  chat: "M4 4h16v12h-8l-5 4v-4H4z",
  game: "M7 6h10l4 12h-4l-2-3H9l-2 3H3zM8 10.5h3M9.5 9v3M15.5 10.5h.1",
} as const;

export type IconName = keyof typeof PATHS;

/** A picture beside a text: the text says the same. */
export function Icon({ name, className = "size-5" }: { name: IconName; className?: string }) {
  return (
    <svg
      aria-hidden
      viewBox="0 0 24 24"
      className={`shrink-0 ${className}`}
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="square"
      strokeLinejoin="miter"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
