import { Target, TargetKind } from "./api";

/** Ícones da janela de meta/compra (lista do protótipo de Metas & Compras). */
export const TARGET_ICONS = [
  "🏦", "📱", "💻", "🚗", "🏠", "✈️", "🎓", "🎮", "👟",
  "🛋️", "🎧", "💍", "📷", "🏍️", "🎁", "💰", "🏖️", "⌚",
];

export function defaultTargetIcon(kind: TargetKind): string {
  return kind === "goal" ? "🎯" : "🛒";
}

export function targetIcon(t: Pick<Target, "icon" | "kind">): string {
  return t.icon || defaultTargetIcon(t.kind);
}

export function isCompleted(t: Target): boolean {
  return t.completedAt !== null;
}

/**
 * A meta/compra que o Dashboard mostra: a marcada com ★; sem nenhuma marcada, a
 * ativa cadastrada primeiro (menor `id`). Compra concluída nunca é principal.
 */
export function effectivePrimary(targets: Target[]): Target | null {
  const active = targets.filter((t) => !isCompleted(t));
  const marked = active.find((t) => t.isPrimary);
  if (marked) return marked;
  return active.reduce<Target | null>((first, t) => (first === null || t.id < first.id ? t : first), null);
}
