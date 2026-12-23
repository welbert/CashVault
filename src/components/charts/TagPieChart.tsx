import { ArcElement, Chart as ChartJS, Tooltip } from "chart.js";
import { Doughnut } from "react-chartjs-2";
import { TagAmount } from "../../lib/api";
import { fmt } from "../../lib/format";
import { CHART_NEUTRAL_HEX, tagColorStyle } from "../../lib/tagColors";
import { themeColor } from "../../theme";

ChartJS.register(ArcElement, Tooltip);

/** Cor da tag (lib/tagColors.ts); "Sem tag" e "Outros" (sem cor própria) ficam em cinza. */
function colorFor(d: TagAmount) {
  if (d.color == null) return d.label === "Sem tag" ? CHART_NEUTRAL_HEX.semTag : CHART_NEUTRAL_HEX.outros;
  return tagColorStyle(d.color).chartHex;
}

// Espaço no centro do donut é curto (~70px úteis) — valores grandes viram
// "R$ 12,3k" em vez de quebrar "R$ 12.345,67" ao meio.
function fmtCompact(n: number): string {
  if (n >= 1_000_000) return `R$ ${(n / 1_000_000).toFixed(1).replace(".", ",")}mi`;
  if (n >= 10_000) return `R$ ${(n / 1000).toFixed(1).replace(".", ",")}k`;
  return fmt(n);
}

type Props = {
  data: TagAmount[];
  /** Total do centro; padrão = soma das fatias (lançamento com N tags conta em cada uma). */
  total?: number;
  emptyText?: string;
  /** Modo clicável (Movimentações): fatia/legenda alternam a seleção daquele índice. */
  onToggle?: (index: number) => void;
  /** Com alguma selecionada, as demais ficam apagadas. */
  isSelected?: (index: number) => boolean;
};

export function TagPieChart({ data, total: totalProp, emptyText = "Nenhum lançamento no período.", onToggle, isSelected }: Props) {
  if (data.length === 0) {
    return <div className="flex h-[190px] items-center justify-center text-center text-sm text-theme-4">{emptyText}</div>;
  }

  const sliceSum = data.reduce((sum, d) => sum + d.total, 0);
  const total = totalProp ?? sliceSum;
  const anySelected = !!isSelected && data.some((_, i) => isSelected(i));
  const dimmed = (i: number) => anySelected && !isSelected?.(i);
  // hex de 6 dígitos + "40" = 25% de opacidade (as cores vêm de tagColors.ts, sempre #rrggbb)
  const colors = data.map((d, i) => (dimmed(i) ? `${colorFor(d)}40` : colorFor(d)));
  // Fatias da mesma cor (várias tags com a cor padrão) ficam separadas por um traço na cor do card.
  const separator = themeColor("--theme-surface", "#131316");

  return (
    <div>
      <div className="relative mx-auto h-[150px] w-[150px]">
        <Doughnut
          data={{
            labels: data.map((d) => d.label),
            datasets: [{ data: data.map((d) => d.total), backgroundColor: colors, borderColor: separator, borderWidth: data.length > 1 ? 2 : 0 }],
          }}
          options={{
            cutout: "62%",
            onClick: onToggle
              ? (_evt, elements) => {
                  if (elements.length > 0) onToggle(elements[0].index);
                }
              : undefined,
            onHover: onToggle
              ? (evt, elements) => {
                  const target = evt.native?.target as HTMLElement | undefined;
                  if (target) target.style.cursor = elements.length > 0 ? "pointer" : "default";
                }
              : undefined,
            animation: { duration: 250 },
            plugins: {
              legend: { display: false },
              tooltip: {
                callbacks: {
                  label: (ctx) => {
                    const value = ctx.parsed as number;
                    const pct = sliceSum > 0 ? (value / sliceSum) * 100 : 0;
                    return ` ${ctx.label}: ${fmt(value)} (${pct.toFixed(0)}%)`;
                  },
                },
              },
            },
          }}
        />
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-3 text-center">
          <div className="font-mono text-xs font-bold leading-tight text-theme-1">{fmtCompact(total)}</div>
          <div className="mt-0.5 font-mono text-[9px] uppercase tracking-widest text-theme-3">total</div>
        </div>
      </div>
      <div className="mt-4 flex flex-col gap-1.5">
        {data.map((d, i) =>
          onToggle ? (
            <button
              key={`${i}-${d.label}`}
              type="button"
              onClick={() => onToggle(i)}
              aria-pressed={!!isSelected?.(i)}
              title={isSelected?.(i) ? "Tirar do filtro" : "Filtrar a lista por esta tag"}
              className={`-mx-2 flex items-center justify-between gap-2 rounded-lg px-2 py-1 text-left text-xs transition-colors hover:bg-theme-hover ${
                isSelected?.(i) ? "bg-theme-hover" : ""
              } ${dimmed(i) ? "opacity-60" : ""}`}
            >
              <span className="flex min-w-0 items-center gap-1.5 text-theme-3">
                <i className="h-2 w-2 shrink-0 rounded-full" style={{ backgroundColor: colorFor(d) }} />
                {d.icon && <span aria-hidden="true">{d.icon}</span>}
                <span className="truncate">{d.label}</span>
              </span>
              <span className="flex shrink-0 items-baseline gap-1.5">
                <span className="font-mono font-semibold text-theme-1">{fmt(d.total)}</span>
                <span className="w-8 text-right font-mono text-[10px] text-theme-4">{sliceSum > 0 ? Math.round((d.total / sliceSum) * 100) : 0}%</span>
              </span>
            </button>
          ) : (
            <div key={`${i}-${d.label}`} className="flex items-center justify-between text-xs">
              <span className="flex items-center gap-1.5 text-theme-3">
                <i className="h-2 w-2 shrink-0 rounded-full" style={{ backgroundColor: colors[i] }} />
                {d.icon && <span aria-hidden="true">{d.icon}</span>}
                {d.label}
              </span>
              <span className="font-mono font-semibold text-theme-1">{fmt(d.total)}</span>
            </div>
          ),
        )}
      </div>
    </div>
  );
}
