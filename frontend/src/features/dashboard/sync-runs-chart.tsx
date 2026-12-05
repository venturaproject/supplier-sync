import { Bar, BarChart, CartesianGrid, Cell, ResponsiveContainer, Tooltip as ChartTooltip, XAxis, YAxis } from "recharts";
import { t } from "../../i18n";

type ChartRun = {
  id: string;
  source_id: string;
  status: "running" | "succeeded" | "failed";
  started_at: string;
  fetched_count: number;
  label: string;
  sourceName: string;
};

function RunChartTooltip({ active, payload }: {
  active?: boolean;
  payload?: Array<{ payload: ChartRun; value?: number }>;
}) {
  const run = payload?.[0]?.payload;
  if (!active || !run) return null;
  const statusColor = run.status === "succeeded" ? "bg-emerald-500" : run.status === "failed" ? "bg-orange-500" : "bg-indigo-500";
  return <div className="grid min-w-40 gap-1.5 rounded-lg border border-zinc-200 bg-white px-3 py-2 text-xs text-zinc-900 shadow-xl dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
    <strong>{run.sourceName}</strong>
    <span className="text-zinc-500 dark:text-zinc-400">{new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(run.started_at))}</span>
    <span>{t("widget.tooltipProducts", { count: String(run.fetched_count) })}</span>
    <span className="flex items-center gap-1.5"><i className={`size-2 rounded-full ${statusColor}`} />{t(`sync.${run.status}` as const)}</span>
  </div>;
}

export function SyncRunsChart({ data }: { data: ChartRun[] }) {
  return <ResponsiveContainer width="100%" height="100%">
    <BarChart accessibilityLayer data={data} margin={{ top: 8, right: 8, bottom: 0, left: 0 }}>
      <CartesianGrid vertical={false} stroke="#e4e4e7" strokeDasharray="4 4" />
      <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={10} interval="preserveStartEnd" tick={{ fill: "#71717a", fontSize: 13, fontFamily: "Manrope, system-ui, sans-serif" }} />
      <YAxis allowDecimals={false} width={52} tickLine={false} axisLine={false} tickMargin={8} tickCount={5} domain={[0, "auto"]} tick={{ fill: "#71717a", fontSize: 13, fontFamily: "Manrope, system-ui, sans-serif" }} />
      <ChartTooltip cursor={{ fill: "rgba(113, 113, 122, 0.08)" }} content={<RunChartTooltip />} />
      <Bar dataKey="fetched_count" name={t("sync.products")} fill="#52b788" radius={[5, 5, 0, 0]} maxBarSize={48}>
        {data.map((run) => <Cell key={run.id} fill="#52b788" />)}
      </Bar>
    </BarChart>
  </ResponsiveContainer>;
}
