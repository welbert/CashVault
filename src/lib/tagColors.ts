/**
 * Paleta das tags. O banco guarda só a CHAVE (`tags.color`, validada em Rust
 * contra `db::TAG_COLORS` — manter as duas listas iguais); este módulo é o único
 * lugar que traduz a chave pra aparência.
 *
 * - Classes Tailwind (círculo do ícone, bolinha da cor) escritas por extenso
 *   pra o Tailwind v4 enxergá-las no código-fonte.
 * - `violet` usa a escala `purple-*`, e não `violet-*`: o `violet-*` do app é o
 *   destaque do tema e muda por tema (src/index.css — no tema "Escuro" ele vira
 *   ciano e se confundiria com `sky`/`teal`). Cor de tag é dado, não destaque,
 *   então fica fixa em todos os temas.
 * - `chartHex`: ÚNICA exceção permitida à regra de não usar hex em componente —
 *   o Chart.js pinta num <canvas> e não aceita classe. São os tons 500 do
 *   Tailwind, os mesmos das classes de swatch, fixos (não leem variável CSS)
 *   pelo mesmo motivo acima. Os tons 500 têm contraste suficiente tanto nos
 *   fundos escuros quanto no tema claro.
 */

export const TAG_COLOR_KEYS = ["violet", "rose", "amber", "emerald", "sky", "pink", "teal", "orange"] as const;

export type TagColor = (typeof TAG_COLOR_KEYS)[number];

export const DEFAULT_TAG_COLOR: TagColor = "violet";

/** Ícone mostrado quando a tag não tem um escolhido. */
export const DEFAULT_TAG_ICON = "🏷️";

type TagColorStyle = {
  label: string;
  /** Fundo translúcido do círculo do ícone (lê bem em tema claro e escuro). */
  circle: string;
  /** Bolinha sólida (seletor de cor, legenda). */
  swatch: string;
  chartHex: string;
};

export const TAG_COLOR_STYLES: Record<TagColor, TagColorStyle> = {
  violet: { label: "Roxo", circle: "bg-purple-500/25 ring-1 ring-purple-500/40", swatch: "bg-purple-500", chartHex: "#a855f7" },
  rose: { label: "Vermelho", circle: "bg-rose-500/25 ring-1 ring-rose-500/40", swatch: "bg-rose-500", chartHex: "#f43f5e" },
  amber: { label: "Amarelo", circle: "bg-amber-500/25 ring-1 ring-amber-500/40", swatch: "bg-amber-500", chartHex: "#f59e0b" },
  emerald: { label: "Verde", circle: "bg-emerald-500/25 ring-1 ring-emerald-500/40", swatch: "bg-emerald-500", chartHex: "#10b981" },
  sky: { label: "Azul", circle: "bg-sky-500/25 ring-1 ring-sky-500/40", swatch: "bg-sky-500", chartHex: "#0ea5e9" },
  pink: { label: "Rosa", circle: "bg-pink-500/25 ring-1 ring-pink-500/40", swatch: "bg-pink-500", chartHex: "#ec4899" },
  teal: { label: "Verde-água", circle: "bg-teal-500/25 ring-1 ring-teal-500/40", swatch: "bg-teal-500", chartHex: "#14b8a6" },
  orange: { label: "Laranja", circle: "bg-orange-500/25 ring-1 ring-orange-500/40", swatch: "bg-orange-500", chartHex: "#f97316" },
};

/** Buckets sem tag própria no gráfico ("Sem tag" e "Outros"): cinzas visíveis em tema claro e escuro. */
export const CHART_NEUTRAL_HEX = { semTag: "#94a3b8", outros: "#64748b" } as const;

/** Chave desconhecida (banco editado à mão, versão futura) cai na cor padrão em vez de quebrar. */
export function tagColorStyle(color: string | null | undefined): TagColorStyle {
  return TAG_COLOR_STYLES[(color ?? "") as TagColor] ?? TAG_COLOR_STYLES[DEFAULT_TAG_COLOR];
}

/** Ícones da janela "Escolher ícone" (lista do protótipo, sem repetidos). */
export const TAG_ICONS = [
  "🎓", "🍴", "💲", "💡", "⭐", "🧾", "🛏️", "🐾", "🏍️", "📱",
  "👕", "🛒", "💳", "🏠", "🚗", "⛽", "💊", "✈️", "🎮", "🎬",
  "🎵", "📚", "💼", "💰", "🎁", "☕", "🍕", "🛍️", "🏋️", "💻",
  "🔧", "🐶", "🧴", "🚌", "🏖️", "📈", "🔁", "💵", "🎯", "🏷️",
];
