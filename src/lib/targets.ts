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
 * primeira ativa na ordem da fila de prioridade. Compra concluída nunca é principal.
 * `targets` vem de `api.targets.list` (já na ordem da fila, concluídas no fim).
 */
export function effectivePrimary(targets: Target[]): Target | null {
  const active = targets.filter((t) => !isCompleted(t));
  return active.find((t) => t.isPrimary) ?? active[0] ?? null;
}
