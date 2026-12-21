//! Cartão "Estimado × real" da página Consumo (`kit/panel/ui/pages/usage.tsx:127-196`): o JSON de
//! `MoiraiRoutes::plan` em structs tipados, com o que a linha de cada unidade mostra (faixa, detalhe e nível).

use serde_json::{Map, Value};

use crate::budget::{BudgetLevel, DEFAULT_ASK_PCT, DEFAULT_WARN_PCT, MoiraiRoutes};
use crate::budget::{estimate_json, json_num, opt_num};
use crate::plan::EstimateRow;

/// Custo e estado reais de uma unidade com agente (`real` de `GET /api/moirai/plan`).
#[derive(Clone, Debug, PartialEq)]
pub struct CustoReal {
    pub cost_usd: f64,
    pub wall_min: Option<f64>,
    /// Estado do agente (`working`, `done`, ...); `None` quando o registro não diz.
    pub state: Option<String>,
    /// Fase do agente, ou o papel quando não há fase.
    pub phase: Option<String>,
}

/// Uma unidade do plano: estimativa da seção `## Estimativa` e, quando há agente, o custo real.
#[derive(Clone, Debug, PartialEq)]
pub struct UnidadeEstimada {
    pub unit: String,
    pub estimate: Option<EstimateRow>,
    pub real: Option<CustoReal>,
    /// % do p75 já gasto; `None` sem real ou sem p75.
    pub pct: Option<f64>,
    pub level: Option<BudgetLevel>,
}

/// Um plano aprovado de um registro (projeto ou `_skill`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanoEstimado {
    pub registry: String,
    pub path: String,
    /// `false` quando o plano mudou depois da aprovação (o sha gravado não bate).
    pub approved: bool,
    pub units: Vec<UnidadeEstimada>,
}

/// Resposta inteira de `GET /api/moirai/plan` (`v: 1`).
#[derive(Clone, Debug, PartialEq)]
pub struct EstimadoReal {
    pub warn_pct: f64,
    pub ask_pct: f64,
    pub plans: Vec<PlanoEstimado>,
}

/// Posições da barra de faixa, em fração (0 a 1) da mesma escala: banda p25–p75, traço da mediana e marcador do real.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometriaDaFaixa {
    pub banda_inicio: f64,
    pub banda_largura: f64,
    pub mediana: Option<f64>,
    pub real: Option<f64>,
}

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn numero(v: &Value, chave: &str) -> Option<f64> {
    v.get(chave).and_then(Value::as_f64)
}

fn nivel(v: Option<&str>) -> Option<BudgetLevel> {
    match v {
        Some("ok") => Some(BudgetLevel::Ok),
        Some("warn") => Some(BudgetLevel::Warn),
        Some("ask") => Some(BudgetLevel::Ask),
        _ => None,
    }
}

fn estimativa_de(v: &Value) -> Option<EstimateRow> {
    v.is_object().then(|| EstimateRow {
        unit: texto(v, "unit").unwrap_or_default(),
        cost_p25: numero(v, "costP25"),
        cost_median: numero(v, "costMedian"),
        cost_p75: numero(v, "costP75"),
        wall_p25: numero(v, "wallP25"),
        wall_median: numero(v, "wallMedian"),
        wall_p75: numero(v, "wallP75"),
        gate_median: numero(v, "gateMedian"),
        sample: numero(v, "sample").unwrap_or(f64::NAN),
        confidence: texto(v, "confidence").unwrap_or_default(),
        basis: texto(v, "basis").unwrap_or_default(),
    })
}

fn ou_nulo(s: &Option<String>) -> Value {
    s.as_ref().map_or(Value::Null, |s| Value::String(s.clone()))
}

impl CustoReal {
    pub fn from_value(v: &Value) -> Option<Self> {
        v.is_object().then(|| Self {
            cost_usd: numero(v, "costUsd").unwrap_or(0.0),
            wall_min: numero(v, "wallMin"),
            state: texto(v, "state"),
            phase: texto(v, "phase"),
        })
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("costUsd".into(), json_num(self.cost_usd));
        m.insert("wallMin".into(), opt_num(self.wall_min));
        m.insert("state".into(), ou_nulo(&self.state));
        m.insert("phase".into(), ou_nulo(&self.phase));
        Value::Object(m)
    }
}

/// Rótulo do nível, como o painel web (`LEVEL_UI`).
pub fn rotulo_do_nivel(level: Option<BudgetLevel>) -> &'static str {
    match level {
        Some(BudgetLevel::Warn) => "passou do p75",
        Some(BudgetLevel::Ask) => "passou muito do p75",
        _ => "dentro do estimado",
    }
}

impl UnidadeEstimada {
    pub fn from_value(v: &Value) -> Self {
        Self {
            unit: texto(v, "unit").unwrap_or_default(),
            estimate: v.get("estimate").and_then(estimativa_de),
            real: v.get("real").and_then(CustoReal::from_value),
            pct: numero(v, "pct"),
            level: nivel(v.get("level").and_then(Value::as_str)),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("unit".into(), Value::String(self.unit.clone()));
        m.insert(
            "estimate".into(),
            self.estimate.as_ref().map_or(Value::Null, estimate_json),
        );
        m.insert(
            "real".into(),
            self.real.as_ref().map_or(Value::Null, CustoReal::to_value),
        );
        m.insert("pct".into(), opt_num(self.pct));
        m.insert(
            "level".into(),
            self.level
                .map_or(Value::Null, |l| Value::String(l.as_str().into())),
        );
        Value::Object(m)
    }

    /// O agente da unidade está trabalhando agora (`real.state === 'working'`).
    pub fn trabalhando(&self) -> bool {
        self.real
            .as_ref()
            .is_some_and(|r| r.state.as_deref() == Some("working"))
    }

    /// `baixa` ou `nenhuma` quando a confiança da estimativa é fraca; as outras não aparecem.
    pub fn confianca_fraca(&self) -> Option<&str> {
        self.estimate
            .as_ref()
            .map(|e| e.confidence.as_str())
            .filter(|c| matches!(*c, "baixa" | "nenhuma"))
    }

    /// Linha de baixo da unidade: "trabalhando · <fase>" e "confiança baixa|nenhuma", juntos por " · ".
    pub fn detalhe(&self) -> Option<String> {
        let mut partes = Vec::new();
        if self.trabalhando() {
            let fase = self.real.as_ref().and_then(|r| r.phase.as_deref());
            partes.push(match fase {
                Some(f) => format!("trabalhando · {f}"),
                None => "trabalhando".to_owned(),
            });
        }
        if let Some(c) = self.confianca_fraca() {
            partes.push(format!("confiança {c}"));
        }
        (!partes.is_empty()).then(|| partes.join(" · "))
    }

    /// Posições da barra (`RangeBar`): escala até 1,5 × p75 ou até o real, se maior. `None` sem p75.
    pub fn faixa(&self) -> Option<GeometriaDaFaixa> {
        let e = self.estimate.as_ref()?;
        let p75 = e.cost_p75?;
        let real = self.real.as_ref().map(|r| r.cost_usd);
        let topo = (p75 * 1.5).max(real.unwrap_or(0.0));
        let topo = if topo > 0.0 { topo } else { 1.0 };
        let em = |v: f64| (v / topo).clamp(0.0, 1.0);
        let p25 = e.cost_p25.unwrap_or(0.0);
        Some(GeometriaDaFaixa {
            banda_inicio: em(p25),
            banda_largura: ((p75 - p25) / topo).max(0.01),
            mediana: e.cost_median.map(em),
            real: real.map(em),
        })
    }

    /// "% do p75" como o painel mostra: inteiro truncado com `%`.
    pub fn pct_texto(&self) -> Option<String> {
        self.pct.map(|p| format!("{}%", p.floor() as i64))
    }
}

impl PlanoEstimado {
    pub fn from_value(v: &Value) -> Self {
        Self {
            registry: texto(v, "registry").unwrap_or_default(),
            path: texto(v, "path").unwrap_or_default(),
            approved: v.get("approved").and_then(Value::as_bool) == Some(true),
            units: v
                .get("units")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(UnidadeEstimada::from_value)
                .collect(),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("registry".into(), Value::String(self.registry.clone()));
        m.insert("path".into(), Value::String(self.path.clone()));
        m.insert("approved".into(), Value::Bool(self.approved));
        m.insert(
            "units".into(),
            Value::Array(self.units.iter().map(UnidadeEstimada::to_value).collect()),
        );
        Value::Object(m)
    }

    /// Nome do arquivo do plano (o painel mostra só a última parte do caminho).
    pub fn arquivo(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// Unidades trabalhando agora.
    pub fn em_execucao(&self) -> usize {
        self.units.iter().filter(|u| u.trabalhando()).count()
    }
}

impl EstimadoReal {
    pub fn from_value(v: &Value) -> Self {
        Self {
            warn_pct: numero(v, "warnPct").unwrap_or(DEFAULT_WARN_PCT),
            ask_pct: numero(v, "askPct").unwrap_or(DEFAULT_ASK_PCT),
            plans: v
                .get("plans")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(PlanoEstimado::from_value)
                .collect(),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("v".into(), json_num(1.0));
        m.insert("warnPct".into(), json_num(self.warn_pct));
        m.insert("askPct".into(), json_num(self.ask_pct));
        m.insert(
            "plans".into(),
            Value::Array(self.plans.iter().map(PlanoEstimado::to_value).collect()),
        );
        Value::Object(m)
    }

    /// Só os planos com unidade: o cartão some quando não sobra nenhum.
    pub fn com_unidades(&self) -> impl Iterator<Item = &PlanoEstimado> {
        self.plans.iter().filter(|p| !p.units.is_empty())
    }

    /// Descrição do cartão, com os limiares configurados.
    pub fn descricao(&self) -> String {
        format!(
            "Traço = mediana, marcador = custo real. Avisa acima de {}% do p75; acima de {}% o orquestrador para e pergunta ao dono.",
            self.warn_pct, self.ask_pct
        )
    }
}

impl MoiraiRoutes {
    /// `plan()` já tipado: o que o cartão "Estimado × real" consome.
    pub fn estimado_real(&mut self) -> EstimadoReal {
        EstimadoReal::from_value(&self.plan())
    }
}
