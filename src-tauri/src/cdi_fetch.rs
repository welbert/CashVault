//! Busca da taxa CDI diária na API pública de séries temporais (SGS) do Banco
//! Central — série 12, "% ao dia útil". Única chamada HTTP de saída do app.
//! Bloqueante: chamar fora da thread de UI e SEM segurar o mutex do banco
//! (ver `commands::yields::get_yield_status`).

use chrono::NaiveDate;
use std::time::Duration;

const SGS_URL: &str = "https://api.bcb.gov.br/dados/serie/bcdata.sgs.12/dados";

#[derive(serde::Deserialize)]
struct SgsPoint {
    data: String,
    valor: String,
}

/// Converte a resposta JSON da série (`[{"data":"01/12/2026","valor":"0.050788"}, ...]`).
pub fn parse_sgs(body: &str) -> Result<Vec<(NaiveDate, f64)>, String> {
    let points: Vec<SgsPoint> = serde_json::from_str(body).map_err(|e| format!("resposta inválida da série CDI: {e}"))?;
    points
        .into_iter()
        .map(|p| {
            let date = NaiveDate::parse_from_str(&p.data, "%d/%m/%Y").map_err(|e| format!("data inválida '{}': {e}", p.data))?;
            let rate: f64 = p.valor.trim().parse().map_err(|e| format!("valor inválido '{}': {e}", p.valor))?;
            Ok((date, rate))
        })
        .collect()
}

/// Taxas publicadas entre `from` e `to` (inclusive). Intervalo sem dado nenhum
/// (a API responde 404 "Value(s) not found") vira lista vazia, não erro.
pub fn fetch_cdi(from: NaiveDate, to: NaiveDate) -> Result<Vec<(NaiveDate, f64)>, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build();
    let response = agent
        .get(SGS_URL)
        .query("formato", "json")
        .query("dataInicial", &from.format("%d/%m/%Y").to_string())
        .query("dataFinal", &to.format("%d/%m/%Y").to_string())
        .call();
    match response {
        Ok(resp) => {
            let body = resp.into_string().map_err(|e| e.to_string())?;
            parse_sgs(&body)
        }
        Err(ureq::Error::Status(404, _)) => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sgs_payload() {
        let body = r#"[{"data":"01/12/2026","valor":"0.050788"},{"data":"02/12/2026","valor":"0.050788"}]"#;
        let pts = parse_sgs(body).unwrap();
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0].0, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert!((pts[1].1 - 0.050788).abs() < 1e-12);
        assert!(parse_sgs("[]").unwrap().is_empty());
        assert!(parse_sgs("<html>").is_err());
    }

    /// Chamada real à API (rede) — só manual: `cargo test real_fetch -- --ignored`.
    #[test]
    #[ignore]
    fn real_fetch() {
        let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let pts = fetch_cdi(from, to).unwrap();
        assert!(!pts.is_empty());
        // intervalo sem dado (fim de semana) → vazio, não erro
        let sat = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let sun = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert!(fetch_cdi(sat, sun).unwrap().is_empty());
    }
}
