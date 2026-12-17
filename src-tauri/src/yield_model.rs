//! Modelo genérico de rendimento do caixa ("regra de rendimento") — funções puras,
//! sem banco nem rede, testadas abaixo. Os valores da regra (% do CDI, carência,
//! retroativo) são configuração do perfil (`yield_settings`), nada aqui é de uma
//! instituição específica.
//!
//! Como a conta modelada funciona:
//! - Cada entrada (`in`) vira um "lote" com data própria; a carência é contada POR
//!   LOTE, em dias corridos.
//! - Saídas consomem o dinheiro mais antigo primeiro (FIFO).
//! - O que sai antes de completar a carência não rende nada (o rendimento pendente
//!   da parte consumida é descartado, proporcionalmente).
//! - Um lote que completa a carência recebe, no dia do vencimento (depósito +
//!   `grace_days`), todo o rendimento pendente do período de carência se a regra
//!   for retroativa (senão esse pendente é descartado); a partir daí rende todo dia útil.
//!
//! Decisões de modelagem:
//! - **Dia do depósito conta**: o rendimento do dia útil `d` incide sobre o saldo
//!   de FIM do dia `d` (depois das movimentações do dia). Dinheiro que entra em `d`
//!   rende a taxa de `d`; dinheiro que sai em `d` não rende a taxa de `d`.
//! - **Mesmo dia**: entradas são processadas antes das saídas.
//! - **Vencimento antes das movimentações**: um lote vence no início do dia
//!   `depósito + grace_days` — uma saída nesse dia já encontra o lote maduro (com o
//!   retroativo creditado). Com `grace_days = 0` o lote nasce maduro.
//! - **Déficit**: se as saídas passarem de todos os lotes, o excesso vira um
//!   déficit que as próximas entradas quitam primeiro (a parte que quita o déficit
//!   não cria lote).
//! - **Sem capitalização do não confirmado**: o rendimento calculado aqui não vira
//!   lote; só o rendimento confirmado (uma transação `in` real) entra como lote normal.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug)]
pub struct YieldRule {
    /// Percentual do CDI (100 = 100% do CDI).
    pub cdi_pct: f64,
    /// Carência em dias corridos por lote (0 = sem carência).
    pub grace_days: i64,
    /// Se true, o pendente da carência é creditado no vencimento; se false, é descartado.
    pub retroactive: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Movement {
    pub date: NaiveDate,
    pub inflow: bool,
    pub amount: f64,
}

/// Taxas diárias do CDI (% ao dia útil, como a série 12 do SGS publica), por data.
/// Só dias úteis aparecem na série. Ver `rate_on` para o tratamento de datas sem taxa.
#[derive(Clone, Debug, Default)]
pub struct RateTable {
    pub known: BTreeMap<NaiveDate, f64>,
}

impl RateTable {
    pub fn new(known: BTreeMap<NaiveDate, f64>) -> Self {
        Self { known }
    }

    /// `(taxa em %, estimada?)` para o dia `d`; `None` = dia sem rendimento.
    /// - Data presente na série → taxa publicada.
    /// - Data entre a primeira e a última publicada mas ausente → não é dia útil.
    /// - Data depois da última publicada (hoje, resto do mês, ou falha de rede) →
    ///   se for dia útil pelo calendário (`is_business_day`), usa a última taxa
    ///   conhecida, marcada como estimada.
    /// - Data antes da primeira publicada (cache sem esse trecho) → mesma ideia,
    ///   com a primeira taxa conhecida.
    /// - Sem nenhuma taxa conhecida → dia útil sem taxa (estimado, rende 0).
    pub fn rate_on(&self, d: NaiveDate) -> (Option<f64>, bool) {
        if let Some(r) = self.known.get(&d) {
            return (Some(*r), false);
        }
        let (Some((first_d, first_r)), Some((last_d, last_r))) =
            (self.known.iter().next(), self.known.iter().next_back())
        else {
            return (None, is_business_day(d));
        };
        if d > *last_d {
            return if is_business_day(d) { (Some(*last_r), true) } else { (None, false) };
        }
        if d < *first_d {
            return if is_business_day(d) { (Some(*first_r), true) } else { (None, false) };
        }
        (None, false)
    }
}

/// Domingo de Páscoa (algoritmo anônimo gregoriano / Meeus).
pub fn easter_sunday(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).expect("data de Páscoa válida")
}

/// Feriados nacionais que não são dia útil para o CDI: fixos (Confraternização,
/// Tiradentes, Trabalho, Independência, N. Sra. Aparecida, Finados, Proclamação da
/// República, Consciência Negra — nacional desde 2024 —, Natal) e os móveis
/// baseados na Páscoa (Carnaval segunda e terça, Sexta-feira Santa, Corpus Christi).
pub fn is_national_holiday(d: NaiveDate) -> bool {
    let fixed = matches!(
        (d.month(), d.day()),
        (1, 1) | (4, 21) | (5, 1) | (9, 7) | (10, 12) | (11, 2) | (11, 15) | (12, 25)
    );
    if fixed || (d.month() == 11 && d.day() == 20 && d.year() >= 2024) {
        return true;
    }
    let easter = easter_sunday(d.year());
    [-48, -47, -2, 60].iter().any(|off| easter + Duration::days(*off) == d)
}

pub fn is_business_day(d: NaiveDate) -> bool {
    !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) && !is_national_holiday(d)
}

struct Lot {
    remaining: f64,
    matures_on: NaiveDate,
    mature: bool,
    pending: f64,
}

#[derive(Debug, Default)]
pub struct SimResult {
    /// Rendimento reconhecido por (ano, mês) da data de reconhecimento.
    pub recognized_by_month: BTreeMap<(i32, u32), f64>,
    /// Meses em que algum dia (até o fim do mês) usou taxa estimada.
    pub estimated_months: std::collections::BTreeSet<(i32, u32)>,
    /// Pendente (ainda em carência) no fim da simulação.
    pub pending_at_end: f64,
    /// true se algum dia simulado usou taxa estimada.
    pub estimated: bool,
}

impl SimResult {
    pub fn recognized(&self, year: i32, month: u32) -> f64 {
        self.recognized_by_month.get(&(year, month)).copied().unwrap_or(0.0)
    }
    pub fn is_estimated(&self, year: i32, month: u32) -> bool {
        self.estimated_months.iter().any(|(y, m)| (*y, *m) <= (year, month))
    }
}

const EPS: f64 = 1e-9;

/// Simula os lotes de `base_balance` + `movements` (qualquer ordem; só os com data
/// ≤ `end` contam) dia a dia até `end` (inclusive), acumulando rendimento só a
/// partir de `accrual_start` — antes disso só roda o FIFO, sem taxa. Para saber o
/// reconhecido de um mês M basta `accrual_start = início de M − grace_days`: um
/// lote depositado antes disso vence antes de M.
pub fn simulate(
    base_balance: f64,
    movements: &[Movement],
    rates: &RateTable,
    rule: YieldRule,
    accrual_start: NaiveDate,
    end: NaiveDate,
) -> SimResult {
    let mut moves: Vec<Movement> = movements.iter().copied().filter(|m| m.date <= end && m.amount > 0.0).collect();
    // entradas antes das saídas no mesmo dia
    moves.sort_by(|a, b| a.date.cmp(&b.date).then(b.inflow.cmp(&a.inflow)));

    let grace = rule.grace_days.max(0);
    let daily_factor = rule.cdi_pct / 100.0 / 100.0;
    let mut lots: VecDeque<Lot> = VecDeque::new();
    let mut deficit = 0.0_f64;
    let mut result = SimResult::default();

    if base_balance > EPS {
        lots.push_back(Lot { remaining: base_balance, matures_on: NaiveDate::MIN, mature: true, pending: 0.0 });
    } else if base_balance < -EPS {
        deficit = -base_balance;
    }

    let start = moves.first().map(|m| m.date.min(accrual_start)).unwrap_or(accrual_start);
    let mut idx = 0;
    let mut d = start;
    while d <= end {
        let ym = (d.year(), d.month());
        // 1) vencimentos no início do dia
        for lot in lots.iter_mut().filter(|l| !l.mature && l.matures_on <= d) {
            lot.mature = true;
            if rule.retroactive && lot.pending > 0.0 {
                *result.recognized_by_month.entry(ym).or_insert(0.0) += lot.pending;
            }
            lot.pending = 0.0;
        }
        // 2) movimentações do dia (entradas primeiro, já ordenado)
        while idx < moves.len() && moves[idx].date == d {
            let m = moves[idx];
            idx += 1;
            if m.inflow {
                let repay = m.amount.min(deficit);
                deficit -= repay;
                let rest = m.amount - repay;
                if rest > EPS {
                    lots.push_back(Lot { remaining: rest, matures_on: d + Duration::days(grace), mature: grace == 0, pending: 0.0 });
                }
            } else {
                let mut need = m.amount;
                while need > EPS {
                    let Some(front) = lots.front_mut() else { break };
                    if front.remaining <= need + EPS {
                        need -= front.remaining;
                        lots.pop_front(); // pendente do lote inteiro some junto
                    } else {
                        let after = front.remaining - need;
                        front.pending *= after / front.remaining;
                        front.remaining = after;
                        need = 0.0;
                    }
                }
                if need > EPS {
                    deficit += need;
                }
            }
        }
        // 3) rendimento do dia sobre o saldo de fim de dia
        if d >= accrual_start {
            let (rate, estimated) = rates.rate_on(d);
            if estimated {
                result.estimated = true;
                result.estimated_months.insert(ym);
            }
            if let Some(r) = rate {
                let daily = r * daily_factor;
                for lot in lots.iter_mut() {
                    let gain = lot.remaining * daily;
                    if lot.mature {
                        *result.recognized_by_month.entry(ym).or_insert(0.0) += gain;
                    } else {
                        lot.pending += gain;
                    }
                }
            }
        }
        d += Duration::days(1);
    }

    result.pending_at_end = lots.iter().filter(|l| !l.mature).map(|l| l.pending).sum();
    result
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn inn(date: &str, amount: f64) -> Movement {
        Movement { date: d(date), inflow: true, amount }
    }
    fn out(date: &str, amount: f64) -> Movement {
        Movement { date: d(date), inflow: false, amount }
    }
    /// Taxa fixa de 1% em todo dia útil de [from, to] — conta fácil.
    fn flat_rates(from: &str, to: &str, rate: f64) -> RateTable {
        let mut map = BTreeMap::new();
        let mut cur = d(from);
        while cur <= d(to) {
            if is_business_day(cur) {
                map.insert(cur, rate);
            }
            cur += Duration::days(1);
        }
        RateTable::new(map)
    }
    fn business_days(from: &str, to: &str) -> f64 {
        let mut n = 0;
        let mut cur = d(from);
        while cur <= d(to) {
            if is_business_day(cur) {
                n += 1;
            }
            cur += Duration::days(1);
        }
        n as f64
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }
    const RULE30: YieldRule = YieldRule { cdi_pct: 100.0, grace_days: 30, retroactive: true };

    #[test]
    fn easter_and_holidays() {
        assert_eq!(easter_sunday(2024), d("2024-03-31"));
        assert_eq!(easter_sunday(2025), d("2025-04-20"));
        assert_eq!(easter_sunday(2026), d("2026-04-05"));
        // 2026: Carnaval 16-17/02, Sexta-feira Santa 03/04, Corpus Christi 04/06
        for h in ["2026-02-16", "2026-02-17", "2026-04-03", "2026-06-04", "2026-01-01", "2026-04-21", "2026-09-07", "2026-11-20", "2026-12-25"] {
            assert!(is_national_holiday(d(h)), "{h} devia ser feriado");
            assert!(!is_business_day(d(h)));
        }
        assert!(!is_national_holiday(d("2023-11-20")), "Consciência Negra só é nacional desde 2024");
        assert!(is_business_day(d("2026-02-18"))); // quarta de cinzas conta como útil aqui
        assert!(!is_business_day(d("2026-12-19"))); // sábado
        assert!(is_business_day(d("2026-12-16")));
    }

    #[test]
    fn rate_table_fallbacks() {
        let rt = RateTable::new(BTreeMap::from([(d("2026-12-14"), 0.05), (d("2026-12-15"), 0.06)]));
        assert_eq!(rt.rate_on(d("2026-12-15")), (Some(0.06), false));
        assert_eq!(rt.rate_on(d("2026-12-16")), (Some(0.06), true)); // ainda não publicado
        assert_eq!(rt.rate_on(d("2026-12-19")), (None, false)); // sábado
        assert_eq!(rt.rate_on(d("2026-12-25")), (None, false)); // Natal
        assert_eq!(rt.rate_on(d("2026-12-11")), (Some(0.05), true)); // antes do cache
        assert_eq!(RateTable::default().rate_on(d("2026-12-16")), (None, true));
    }

    #[test]
    fn fifo_consumes_oldest_first() {
        // dois depósitos; a saída come o primeiro inteiro e parte do segundo.
        let moves = [inn("2026-01-05", 100.0), inn("2026-01-20", 100.0), out("2026-01-25", 150.0)];
        let rates = flat_rates("2026-01-01", "2026-03-31", 1.0);
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-03-31"));
        // sobra 50 do lote de 20/01: pendente de 20/01..24/01 com 100, depois 50 até 18/02 (vencimento).
        let pend = 100.0 * 0.01 * business_days("2026-01-20", "2026-01-24") * 0.5 + 50.0 * 0.01 * business_days("2026-01-25", "2026-02-18");
        let feb_after = 50.0 * 0.01 * business_days("2026-02-19", "2026-02-28");
        assert!(close(r.recognized(2026, 1), 0.0));
        assert!(close(r.recognized(2026, 2), pend + feb_after), "{} vs {}", r.recognized(2026, 2), pend + feb_after);
    }

    #[test]
    fn maturity_credits_retroactive_on_grace_plus_one() {
        let moves = [inn("2026-01-05", 1000.0)];
        let rates = flat_rates("2026-01-01", "2026-02-28", 0.05);
        // vence em 04/02 (05/01 + 30); dia do depósito conta.
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-03"));
        assert!(close(r.recognized(2026, 1), 0.0));
        assert!(close(r.recognized(2026, 2), 0.0));
        let pend = 1000.0 * 0.0005 * business_days("2026-01-05", "2026-02-03");
        assert!(close(r.pending_at_end, pend));
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-04"));
        assert!(close(r.recognized(2026, 2), pend + 1000.0 * 0.0005), "retroativo + o próprio dia 04/02");
        assert!(close(r.pending_at_end, 0.0));

        let no_retro = YieldRule { retroactive: false, ..RULE30 };
        let r = simulate(0.0, &moves, &rates, no_retro, d("2025-12-01"), d("2026-02-04"));
        assert!(close(r.recognized(2026, 2), 1000.0 * 0.0005), "sem retroativo só rende a partir do vencimento");
    }

    #[test]
    fn partial_withdrawal_before_maturity_loses_pending() {
        let moves = [inn("2026-01-05", 1000.0), out("2026-01-15", 400.0)];
        let rates = flat_rates("2026-01-01", "2026-02-28", 0.05);
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-04"));
        let before = 1000.0 * 0.0005 * business_days("2026-01-05", "2026-01-14") * 0.6;
        let after = 600.0 * 0.0005 * business_days("2026-01-15", "2026-02-03");
        assert!(close(r.recognized(2026, 2), before + after + 600.0 * 0.0005));

        // saída total antes do vencimento: nada rende.
        let moves = [inn("2026-01-05", 1000.0), out("2026-01-15", 1000.0)];
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-28"));
        assert!(close(r.recognized(2026, 1) + r.recognized(2026, 2), 0.0));
    }

    #[test]
    fn withdrawal_after_maturity_keeps_recognized() {
        let moves = [inn("2026-01-05", 1000.0), out("2026-02-10", 1000.0)];
        let rates = flat_rates("2026-01-01", "2026-02-28", 0.05);
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-28"));
        let expected = 1000.0 * 0.0005 * business_days("2026-01-05", "2026-02-09");
        assert!(close(r.recognized(2026, 2), expected));
        // saída no próprio dia do vencimento ainda leva o retroativo
        let moves = [inn("2026-01-05", 1000.0), out("2026-02-04", 1000.0)];
        let r = simulate(0.0, &moves, &rates, RULE30, d("2025-12-01"), d("2026-02-28"));
        assert!(close(r.recognized(2026, 2), 1000.0 * 0.0005 * business_days("2026-01-05", "2026-02-03")));
    }

    #[test]
    fn deficit_is_repaid_before_new_lot() {
        let no_grace = YieldRule { grace_days: 0, ..RULE30 };
        let rates = flat_rates("2026-03-01", "2026-03-31", 1.0);
        // base 100, saída 300 → déficit 200; entrada 500 → quita 200, lote de 300.
        let moves = [out("2026-03-02", 300.0), inn("2026-03-03", 500.0)];
        let r = simulate(100.0, &moves, &rates, no_grace, d("2026-03-01"), d("2026-03-03"));
        // 02/03 saldo 0 (rende 0); 03/03 lote de 300 rende 1%.
        assert!(close(r.recognized(2026, 3), 3.0), "{}", r.recognized(2026, 3));
        // base negativa também é déficit
        let r = simulate(-50.0, &[inn("2026-03-03", 150.0)], &rates, no_grace, d("2026-03-01"), d("2026-03-03"));
        assert!(close(r.recognized(2026, 3), 1.0));
    }

    #[test]
    fn grace_zero_and_base_balance_accrue_daily() {
        let no_grace = YieldRule { grace_days: 0, ..RULE30 };
        let rates = flat_rates("2026-03-01", "2026-03-31", 0.05);
        let r = simulate(0.0, &[inn("2026-03-10", 1000.0)], &rates, no_grace, d("2026-03-01"), d("2026-03-31"));
        assert!(close(r.recognized(2026, 3), 1000.0 * 0.0005 * business_days("2026-03-10", "2026-03-31")));
        assert!(close(r.pending_at_end, 0.0));
        // base_balance já passou da carência, mesmo com grace 30
        let r = simulate(1000.0, &[], &rates, RULE30, d("2026-03-01"), d("2026-03-31"));
        assert!(close(r.recognized(2026, 3), 1000.0 * 0.0005 * business_days("2026-03-01", "2026-03-31")));
        // 110% do CDI
        let r = simulate(1000.0, &[], &rates, YieldRule { cdi_pct: 110.0, ..RULE30 }, d("2026-03-01"), d("2026-03-31"));
        assert!(close(r.recognized(2026, 3), 1.1 * 1000.0 * 0.0005 * business_days("2026-03-01", "2026-03-31")));
    }

    #[test]
    fn month_recognized_vs_pending_and_future_ignored() {
        // base madura + depósito do meio do mês ainda em carência no fim do mês
        // + parcela futura (depois de `end`) que não pode contar.
        let rates = flat_rates("2026-11-01", "2026-12-31", 0.05);
        let moves = [inn("2026-12-10", 500.0), out("2027-01-10", 1000.0)];
        let r = simulate(1000.0, &moves, &rates, RULE30, d("2026-11-01"), d("2026-12-31"));
        assert!(close(r.recognized(2026, 12), 1000.0 * 0.0005 * business_days("2026-12-01", "2026-12-31")));
        assert!(close(r.pending_at_end, 500.0 * 0.0005 * business_days("2026-12-10", "2026-12-31")));
        assert!(!r.estimated);
        // depois da última taxa conhecida → estimado
        let r = simulate(1000.0, &moves, &rates, RULE30, d("2026-11-01"), d("2027-01-05"));
        assert!(r.estimated && r.is_estimated(2027, 1) && !r.is_estimated(2026, 12));
    }
}
