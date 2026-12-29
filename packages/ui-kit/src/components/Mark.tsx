/** The sign of Linor: a classroom from above, the board and two rows of desks. */
export function Mark({ className = "size-6" }: { className?: string }) {
  return (
    <svg aria-hidden viewBox="0 0 26 26" fill="currentColor" shapeRendering="crispEdges" className={`shrink-0 ${className}`}>
      <path d="M1 2h24v5H1zM1 11h6v5H1zM10 11h6v5h-6zM19 11h6v5h-6zM1 19h6v5H1zM10 19h6v5h-6zM19 19h6v5h-6z" />
    </svg>
  );
}

/** The computers of a room in small, in rows: `true` is one that is on. */
export function Desks({ on, label, columns = 6, className = "h-2.5" }: {
  on: boolean[];
  label: string;
  columns?: number;
  /** The height of one row. */
  className?: string;
}) {
  return (
    <span role="img" aria-label={label} className="grid w-max shrink-0 gap-0.75" style={{ gridTemplateColumns: `repeat(${columns}, auto)` }}>
      {on.map((x, i) => (
        <span key={i} className={`aspect-3/2 rounded-[1px] ${className} ${x ? "bg-current" : "border border-current opacity-60"}`} />
      ))}
    </span>
  );
}
