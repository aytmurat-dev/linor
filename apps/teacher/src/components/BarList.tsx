import { Bar, BarChart, LabelList, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";

const ROWS = 10;
const ROW_PX = 28;
const NAME_MAX = 30;

const short = (name: string) => (name.length > NAME_MAX ? `${name.slice(0, NAME_MAX - 1)}…` : name);

/** The first rows of a report as bars. The table below shows the same numbers. */
export function BarList({ title, unit, rows }: {
  title: string;
  /** Name of the number. */
  unit: string;
  rows: { name: string; value: number }[];
}) {
  // Two rows may have the same name, so the place in the list is the key of a bar.
  const data = rows.slice(0, ROWS).map((r, i) => ({ ...r, key: String(i) }));
  const name = (key: unknown) => data[Number(key)]?.name ?? "";
  return (
    <figure className="mb-6 rounded-md border border-line bg-white p-4" aria-label={title}>
      <figcaption className="mb-2 text-xs text-muted">{unit}</figcaption>
      <ResponsiveContainer width="100%" height={data.length * ROW_PX}>
        <BarChart
          data={data}
          layout="vertical"
          margin={{ top: 0, right: 56, bottom: 0, left: 0 }}
          accessibilityLayer={false}
        >
          <XAxis type="number" hide domain={[0, "dataMax"]} />
          <YAxis
            type="category"
            dataKey="key"
            width={220}
            interval={0}
            tickLine={false}
            axisLine={{ stroke: "var(--color-line)" }}
            tick={{ fill: "var(--color-ink)", fontSize: 13 }}
            tickFormatter={(key) => short(name(key))}
          />
          <Tooltip
            cursor={{ fill: "var(--color-ground)" }}
            isAnimationActive={false}
            labelFormatter={name}
            contentStyle={{ borderColor: "var(--color-line)", borderRadius: 6 }}
            itemStyle={{ color: "var(--color-ink)" }}
          />
          <Bar
            dataKey="value"
            name={unit}
            fill="var(--color-accent)"
            barSize={16}
            radius={[0, 4, 4, 0]}
            isAnimationActive={false}
          >
            <LabelList dataKey="value" position="right" fill="var(--color-ink)" fontSize={13} />
          </Bar>
        </BarChart>
      </ResponsiveContainer>
    </figure>
  );
}
