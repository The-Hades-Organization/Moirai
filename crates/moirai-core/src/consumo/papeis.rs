//! Papel de cada sessão e os cartões que dependem dele: "Orquestrador: acompanhamento × decisão"
//! (`followupSplit`, `src/lib/usage.ts:515`) e "Sessões reaproveitadas × novas" (`reuseOf`, `usage.ts:597`).

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use hades_core::fsx::list_dir;
use hades_core::work::read_json;
use serde_json::{Map, Value};

use crate::budget::{Registry, json_num};
use crate::transcripts::{Row, parse_ts_ms};

/// Papel do orquestrador (sessão no clone principal).
pub const PAPEL_ORQUESTRADOR: &str = "orchestrator";
/// Sessão fora de clone e de worktree de agente.
pub const PAPEL_INTERATIVA: &str = "interactive";
/// Worktree do herdr sem registro de agente.
pub const PAPEL_NAO_REGISTRADO: &str = "agente-nao-registrado";

/// O que o Consumo usa do registro de um agente (`<orch>/agents/<nome>.json`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegistroAgente {
    pub name: String,
    pub worktree: String,
    /// `role` do registro; vazio vira `impl` na classificação.
    pub role: String,
    pub pr: Option<Value>,
    /// Quantas fases a sessão recebeu depois da primeira (`/clear`).
    pub clears: f64,
    pub reopened_after_done: bool,
    pub done_at: Option<String>,
}

impl RegistroAgente {
    pub fn from_value(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        let name = s("name");
        if name.is_empty() {
            return None;
        }
        let clears = match v.get("clears") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(t)) => crate::jsnum::js_number(t).unwrap_or(0.0),
            _ => 0.0,
        };
        Some(Self {
            name: name.to_owned(),
            worktree: s("worktree").to_owned(),
            role: s("role").to_owned(),
            pr: v.get("pr").filter(|p| !p.is_null()).cloned(),
            clears,
            reopened_after_done: v.get("reopenedAfterDone") == Some(&Value::Bool(true)),
            done_at: Some(s("doneAt").to_owned()).filter(|d| !d.is_empty()),
        })
    }
}

/// Registros de agentes dos registros (projeto e `_skill`), em ordem de nome de arquivo.
pub fn agentes_dos_registros(registros: &[Registry]) -> Vec<RegistroAgente> {
    let mut saida = Vec::new();
    for r in registros {
        let dir = r.orch.join("agents");
        let mut arquivos: Vec<String> = list_dir(&dir)
            .into_iter()
            .filter(|f| f.ends_with(".json"))
            .collect();
        arquivos.sort();
        for f in arquivos {
            if let Some(a) = read_json(&dir.join(f))
                .map(Value::Object)
                .as_ref()
                .and_then(RegistroAgente::from_value)
            {
                saida.push(a);
            }
        }
    }
    saida
}

/// Caminho absoluto, sem `.`/`..` e sem barra no fim (`normDir`, `src/lib/worktree-scope.ts:6`); vazio continua vazio.
pub fn normalizar_dir(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let p = Path::new(path);
    let base = if p.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    };
    let mut out = PathBuf::from("/");
    for c in base.components().chain(p.components()) {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
            _ => {}
        }
    }
    out.to_string_lossy().into_owned()
}

/// `filho` é `pai` ou está abaixo dele, por componente de caminho (`containsDir`, `worktree-scope.ts:11`).
pub fn contem_dir(pai: &str, filho: &str) -> bool {
    let (p, c) = (normalizar_dir(pai), normalizar_dir(filho));
    if p.is_empty() || c.is_empty() {
        return false;
    }
    c == p || c.starts_with(&if p == "/" { p.clone() } else { format!("{p}/") })
}

/// O agente de worktree mais longo que contém `cwd`; empate fica com o primeiro (`mostSpecific`).
pub fn mais_especifico<'a>(cwd: &str, agentes: &'a [RegistroAgente]) -> Option<&'a RegistroAgente> {
    let mut melhor: Option<&RegistroAgente> = None;
    let mut tamanho = 0usize;
    for a in agentes {
        let caminho = normalizar_dir(&a.worktree);
        if !contem_dir(&caminho, cwd) || (melhor.is_some() && caminho.len() <= tamanho) {
            continue;
        }
        melhor = Some(a);
        tamanho = caminho.len();
    }
    melhor
}

/// `<dir>/.git`: `Some(true)` = pasta (clone principal), `Some(false)` = arquivo (worktree), `None` = não existe.
pub fn git_kind(dir: &Path) -> Option<bool> {
    std::fs::metadata(dir.join(".git")).ok().map(|m| m.is_dir())
}

/// Papel e agente de uma pasta de sessão (`Classified`, `usage.ts:252`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classificado {
    pub papel: String,
    pub nome: Option<String>,
}

/// `cwd` e as pastas acima dele, como `Path(cwd).parents` (o vazio é `.`).
fn cadeia(cwd: &str) -> Vec<String> {
    let mut atual = if cwd.is_empty() {
        ".".to_owned()
    } else {
        let t = cwd.trim_end_matches('/');
        if t.is_empty() {
            "/".to_owned()
        } else {
            t.to_owned()
        }
    };
    let mut saida = vec![atual.clone()];
    while atual != "." && atual != "/" {
        atual = match atual.rfind('/') {
            Some(0) => "/".to_owned(),
            Some(i) => atual[..i].to_owned(),
            None => ".".to_owned(),
        };
        saida.push(atual.clone());
    }
    saida
}

/// `classify` (`usage.ts:266`): agente registrado pela worktree; worktree do herdr sem registro; clone principal é
/// orquestrador e o resto é sessão interativa.
pub fn classificar(
    cwd: &str,
    agentes: &[RegistroAgente],
    e_git: &dyn Fn(&Path) -> Option<bool>,
) -> Classificado {
    if let Some(a) = mais_especifico(cwd, agentes) {
        let papel = if a.role.is_empty() {
            "impl"
        } else {
            a.role.as_str()
        };
        return Classificado {
            papel: papel.to_owned(),
            nome: Some(a.name.clone()),
        };
    }
    if cwd.contains("/.herdr/worktrees/") {
        let nome = cwd
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default();
        return Classificado {
            papel: PAPEL_NAO_REGISTRADO.to_owned(),
            nome: Some(nome.to_owned()),
        };
    }
    for dir in cadeia(cwd) {
        if let Some(clone) = e_git(Path::new(&dir)) {
            let papel = if clone {
                PAPEL_ORQUESTRADOR
            } else {
                PAPEL_INTERATIVA
            };
            return Classificado {
                papel: papel.to_owned(),
                nome: None,
            };
        }
    }
    Classificado {
        papel: PAPEL_INTERATIVA.to_owned(),
        nome: None,
    }
}

/// Classificação com memória por `cwd`: o Consumo classifica as mesmas pastas muitas vezes.
pub struct Classificador<'a> {
    agentes: &'a [RegistroAgente],
    e_git: &'a dyn Fn(&Path) -> Option<bool>,
    memo: std::cell::RefCell<HashMap<String, Classificado>>,
}

impl<'a> Classificador<'a> {
    pub fn new(agentes: &'a [RegistroAgente], e_git: &'a dyn Fn(&Path) -> Option<bool>) -> Self {
        Self {
            agentes,
            e_git,
            memo: std::cell::RefCell::new(HashMap::new()),
        }
    }

    pub fn classificar(&self, cwd: &str) -> Classificado {
        if let Some(c) = self.memo.borrow().get(cwd) {
            return c.clone();
        }
        let c = classificar(cwd, self.agentes, self.e_git);
        self.memo.borrow_mut().insert(cwd.to_owned(), c.clone());
        c
    }

    pub fn agentes(&self) -> &'a [RegistroAgente] {
        self.agentes
    }
}

/// Turnos, contexto médio (tokens) e custo (US$) de um grupo de turnos.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrupoDeTurnos {
    pub turns: u64,
    pub ctx_avg: u64,
    pub cost: f64,
}

impl GrupoDeTurnos {
    fn de(turns: u64, ctx_sum: f64, cost: f64) -> Self {
        Self {
            turns,
            ctx_avg: if turns == 0 {
                0
            } else {
                (ctx_sum / turns as f64).trunc() as u64
            },
            cost,
        }
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("turns".into(), json_num(self.turns as f64));
        m.insert("ctxAvg".into(), json_num(self.ctx_avg as f64));
        m.insert("cost".into(), json_num(arred(self.cost, 2)));
        Value::Object(m)
    }
}

pub(crate) fn arred(v: f64, casas: i32) -> f64 {
    let f = 10f64.powi(casas);
    (v * f).round() / f
}

/// Turnos do orquestrador: acompanhamento (despertar de wait/watch, leitura de pane, agent list/status) × decisão e
/// escrita (`followupSplit`, `usage.ts:515`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acompanhamento {
    pub follow: GrupoDeTurnos,
    pub decision: GrupoDeTurnos,
}

impl Acompanhamento {
    pub fn turnos(&self) -> u64 {
        self.follow.turns + self.decision.turns
    }

    /// % dos turnos do grupo, arredondado; `None` sem turno.
    pub fn pct(&self, grupo: &GrupoDeTurnos) -> Option<u64> {
        let total = self.turnos();
        (total > 0).then(|| (100.0 * grupo.turns as f64 / total as f64).round() as u64)
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("follow".into(), self.follow.to_value());
        m.insert("decision".into(), self.decision.to_value());
        Value::Object(m)
    }
}

/// Soma das linhas de sessão principal do orquestrador; `None` quando nenhum turno é de acompanhamento (o painel
/// esconde o cartão).
pub fn acompanhamento(rows: &[Row], papel_de: &dyn Fn(&str) -> String) -> Option<Acompanhamento> {
    let (mut turns, mut ctx, mut cost) = (0u64, 0.0, 0.0);
    let (mut f_turns, mut f_ctx, mut f_cost) = (0u64, 0.0, 0.0);
    for row in rows.iter().filter(|r| !r.sidechain) {
        if papel_de(&row.cwd) != PAPEL_ORQUESTRADOR {
            continue;
        }
        turns += row.turns;
        ctx += row.ctx_sum;
        cost += row.cost;
        f_turns += row.follow_turns.unwrap_or(0);
        f_ctx += row.follow_ctx_sum.unwrap_or(0.0);
        f_cost += row.follow_cost.unwrap_or(0.0);
    }
    (f_turns > 0).then(|| Acompanhamento {
        follow: GrupoDeTurnos::de(f_turns, f_ctx, f_cost),
        decision: GrupoDeTurnos::de(turns.saturating_sub(f_turns), ctx - f_ctx, cost - f_cost),
    })
}

/// `agentReused` (`usage.ts:461`): mais de uma fase, reaberto depois do DONE ou atividade depois do `doneAt`.
pub fn agente_reaproveitado(registro: Option<&RegistroAgente>, ultimo_ms: f64) -> bool {
    let Some(r) = registro else {
        return false;
    };
    if r.clears > 0.0 || r.reopened_after_done {
        return true;
    }
    let done = r.done_at.as_deref().map_or(0.0, parse_ts_ms);
    let done = if done.is_nan() { 0.0 } else { done };
    done > 0.0 && ultimo_ms > done
}

/// Unidades, sessões, turnos e custo de um lado da comparação.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BaldeDeSessoes {
    pub units: u64,
    pub sessions: u64,
    pub turns: u64,
    pub cost: f64,
}

impl BaldeDeSessoes {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("units".into(), json_num(self.units as f64));
        m.insert("sessions".into(), json_num(self.sessions as f64));
        m.insert("cost".into(), json_num(arred(self.cost, 2)));
        m.insert("turns".into(), json_num(self.turns as f64));
        Value::Object(m)
    }
}

/// Sessões reaproveitadas × novas (medida do auto-dismiss).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reaproveitamento {
    pub reused: BaldeDeSessoes,
    pub fresh: BaldeDeSessoes,
}

impl Reaproveitamento {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("reused".into(), self.reused.to_value());
        m.insert("fresh".into(), self.fresh.to_value());
        Value::Object(m)
    }
}

#[derive(Default)]
struct PorAgente {
    sessoes: HashSet<String>,
    turns: u64,
    cost: f64,
    ultimo_ms: f64,
}

/// `reuseOf` (`usage.ts:597`) sobre as linhas dos agentes nomeados; sem agente nomeado na janela, `None`.
pub fn reaproveitamento(rows: &[Row], classificador: &Classificador) -> Option<Reaproveitamento> {
    let mut por_nome: indexmap::IndexMap<String, PorAgente> = indexmap::IndexMap::new();
    for row in rows {
        let Some(nome) = classificador
            .classificar(&row.cwd)
            .nome
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let a = por_nome.entry(nome).or_default();
        a.turns += row.turns;
        a.cost += row.cost;
        if !row.sidechain {
            a.sessoes.insert(row.session.clone());
        }
        let ms = parse_ts_ms(&row.last);
        a.ultimo_ms = a.ultimo_ms.max(if ms.is_nan() { 0.0 } else { ms });
    }
    if por_nome.is_empty() {
        return None;
    }
    let (mut reused, mut fresh) = (BaldeDeSessoes::default(), BaldeDeSessoes::default());
    for (nome, a) in &por_nome {
        let registro = classificador
            .agentes()
            .iter()
            .rev()
            .find(|r| &r.name == nome);
        let balde = if agente_reaproveitado(registro, a.ultimo_ms) {
            &mut reused
        } else {
            &mut fresh
        };
        balde.units += 1;
        balde.sessions += a.sessoes.len() as u64;
        balde.turns += a.turns;
        balde.cost += a.cost;
    }
    Some(Reaproveitamento { reused, fresh })
}
