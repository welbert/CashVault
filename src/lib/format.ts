/**
 * Sinal de um valor em R$ decidido em centavos: somas REAL do SQLite deixam resíduo
 * de ponto flutuante (0,10 + 0,20 − 0,30 ≈ 5,5e-17), que não pode virar "positivo"/"negativo".
 */
export function centsSign(n: number): -1 | 0 | 1 {
  const cents = Math.round(n * 100);
  return cents > 0 ? 1 : cents < 0 ? -1 : 0;
}

export function fmt(n: number): string {
  // resíduo que arredonda pra 0 centavo não pode sair como "R$ -0,00"
  if (centsSign(n) === 0) n = 0;
  return "R$ " + n.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

/**
 * Data de calendário LOCAL em ISO ("2026-12-22"). Nunca usar `toISOString()` pra isso:
 * ele é UTC, e no Brasil (UTC−3) vira o dia seguinte depois das 21h.
 */
export function localIsoDate(d: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/**
 * Carimbo do SQLite (`created_at`/`updated_at`/`completed_at` = `datetime('now')`, UTC sem fuso,
 * ex.: "2026-12-16 14:03:00") mostrado no horário local. Todo carimbo exibido na tela passa por aqui.
 */
export function fmtSqliteUtc(value: string): string {
  const d = new Date(value.replace(" ", "T") + "Z");
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

export function fmtDate(iso: string): string {
  const [, m, d] = iso.split("-");
  return `${d}/${m}`;
}

export function fmtPct(n: number): string {
  const sign = n >= 0 ? "+" : "";
  return `${sign}${Math.round(n)}%`;
}

/**
 * Moeda abreviada pra espaços estreitos (ex.: células do card "Resultado mensal"):
 * "R$ 850", "R$ 1,9k", "R$ 123k", "R$ 1,2mi", "−R$ 345". Sem centavos — usar
 * junto de um `title` com `fmt()` pro valor cheio.
 */
export function fmtShort(n: number): string {
  const abs = Math.abs(n);
  // sem "−" quando o valor exibido arredonda pra zero (nunca "−R$ 0")
  const sign = n < 0 && Math.round(abs) >= 1 ? "−" : "";
  const dec1 = (v: number) => v.toFixed(1).replace(".", ",").replace(/,0$/, "");
  let body: string;
  if (abs >= 1_000_000) body = `${dec1(abs / 1_000_000)}mi`;
  else if (abs >= 9_999.5) body = `${Math.round(abs / 1000)}k`;
  else if (abs >= 999.5) body = `${dec1(abs / 1000)}k`;
  else body = `${Math.round(abs)}`;
  return `${sign}R$ ${body}`;
}

/** "outubro de 2028" — mês por extenso + ano, pt-BR. `month` é 1..12 e pode passar de 12 (rola o ano). */
export function fmtMonthYear(year: number, month: number): string {
  return new Date(year, month - 1, 1).toLocaleDateString("pt-BR", { month: "long", year: "numeric" });
}
