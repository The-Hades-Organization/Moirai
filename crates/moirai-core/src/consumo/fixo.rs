//! Cartão "Contexto fixo" (`src/lib/usage-fixo.ts`, `usage-fixo-io.ts`): o que a primeira resposta de cada sessão
//! principal já carregava, o piso que todo turno seguinte relê. A conta é pura; `repo_de` e `partes_de` leem disco.

use std::collections::HashMap;
use std::path::Path;

use hades_core::fsx::read_text;
use serde_json::{Map, Value};

use crate::budget::json_num;
use crate::price::price_of;
use crate::transcripts::Row;

/// Grupos (repositório, papel, modelo) que o cartão lista.
pub const LIMITE_DE_GRUPOS: usize = 20;

pub const NOTA_FIXO: &str = "contexto da primeira resposta da sessão (input + cache read + cache creation); as partes em disco são estimativa por tamanho de arquivo, não tokens medidos";
pub const METODO_PISO: &str = "piso = contexto da primeira resposta × turnos da sessão × preço de leitura de cache do modelo; é um mínimo, pois o contexto só cresce e a primeira escrita de cache custa mais";

/// A primeira resposta de uma sessão principal (`Opening`, `usage-fixo.ts:25`).
#[derive(Clone, Debug, PartialEq)]
pub struct Abertura {
    pub session: String,
    pub day: String,
    pub cwd: String,
    pub model: String,
    pub ctx: f64,
    /// Turnos e custo (US$) da sessão inteira, para a conta do piso.
    pub turns: u64,
    pub cost: f64,
}

/// Uma abertura por sessão principal; sessão sem resposta com uso não entra (`openingsOf`).
pub fn aberturas(rows: &[Row]) -> Vec<Abertura> {
    let mut totais: HashMap<&str, (u64, f64)> = HashMap::new();
    for row in rows.iter().filter(|r| !r.sidechain) {
        let t = totais.entry(row.session.as_str()).or_default();
        t.0 += row.turns;
        t.1 += row.cost;
    }
    rows.iter()
        .filter(|r| !r.sidechain)
        .filter_map(|row| {
            let open = row.open.as_ref()?;
            let (turns, cost) = totais
                .get(row.session.as_str())
                .copied()
                .unwrap_or((row.turns, row.cost));
            Some(Abertura {
                session: row.session.clone(),
                day: row.day.clone(),
                cwd: row.cwd.clone(),
                model: open.model.clone(),
                ctx: open.ctx,
                turns,
                cost,
            })
        })
        .collect()
}

fn ordenados(valores: &[f64]) -> Vec<f64> {
    let mut v = valores.to_vec();
    v.sort_by(f64::total_cmp);
    v
}

/// Nearest-rank: o menor valor com ao menos `p` da amostra à esquerda (`percentile`).
pub fn percentil(valores: &[f64], p: f64) -> Option<f64> {
    if valores.is_empty() {
        return None;
    }
    let v = ordenados(valores);
    let i = ((p * v.len() as f64).ceil() as i64 - 1).clamp(0, v.len() as i64 - 1);
    Some(v[i as usize])
}

/// Mediana; nas amostras pares, a média dos dois do meio, arredondada (`median`).
pub fn mediana(valores: &[f64]) -> Option<f64> {
    if valores.is_empty() {
        return None;
    }
    let v = ordenados(valores);
    let meio = v.len() / 2;
    Some(if v.len() % 2 == 1 {
        v[meio]
    } else {
        ((v[meio - 1] + v[meio]) / 2.0).round()
    })
}

/// Sessões, mediana e p90 de um conjunto de contextos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Espalhamento {
    pub sessions: u64,
    pub median: f64,
    pub p90: f64,
}

fn espalhamento(ctxs: &[f64]) -> Option<Espalhamento> {
    Some(Espalhamento {
        sessions: ctxs.len() as u64,
        median: mediana(ctxs)?,
        p90: percentil(ctxs, 0.9)?,
    })
}

impl Espalhamento {
    fn into_map(self, m: &mut Map<String, Value>) {
        m.insert("sessions".into(), json_num(self.sessions as f64));
        m.insert("median".into(), json_num(self.median));
        m.insert("p90".into(), json_num(self.p90));
    }
}

/// Bytes em disco das partes do contexto fixo; estimativa por tamanho, não por token (`PartBytes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Partes {
    pub claude_md: Option<u64>,
    pub memory: Option<u64>,
    pub skill: Option<u64>,
    pub brief: Option<u64>,
}

impl Partes {
    /// (chave do JSON, rótulo do painel, bytes) das partes medidas, na ordem do painel (`PART_LABEL`).
    pub fn medidas(&self) -> Vec<(&'static str, &'static str, u64)> {
        [
            ("claudeMd", "CLAUDE.md (cadeia)", self.claude_md),
            ("memory", "MEMORY.md", self.memory),
            ("skill", "SKILL.md da Hades", self.skill),
            ("brief", "brief.md", self.brief),
        ]
        .into_iter()
        .filter_map(|(k, r, v)| v.map(|v| (k, r, v)))
        .collect()
    }

    pub fn vazia(&self) -> bool {
        self.medidas().is_empty()
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        for (k, _, v) in self.medidas() {
            m.insert(k.into(), json_num(v as f64));
        }
        Value::Object(m)
    }

    /// "CLAUDE.md (cadeia) 3,2 KB · MEMORY.md 1,0 KB" como o painel escreve.
    pub fn texto(&self) -> String {
        self.medidas()
            .into_iter()
            .map(|(_, r, v)| format!("{r} {}", kb(v)))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Bytes em KB com uma casa e vírgula.
pub fn kb(bytes: u64) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0).replace('.', ",")
}

/// Contexto fixo por (repositório, papel, modelo).
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoFixo {
    pub repo: String,
    pub role: String,
    pub model: String,
    pub spread: Espalhamento,
    /// Partes medidas na pasta da sessão mais recente do grupo.
    pub parts: Option<Partes>,
}

/// Mediana e p90 de um dia.
#[derive(Clone, Debug, PartialEq)]
pub struct DiaFixo {
    pub day: String,
    pub spread: Espalhamento,
}

/// Quanto do custo vem só do piso (contexto fixo relido a cada turno ao preço de leitura de cache).
#[derive(Clone, Debug, PartialEq)]
pub struct PisoFixo {
    pub sessions: u64,
    pub turns: u64,
    pub floor_cost: f64,
    pub cost: f64,
    /// `floor_cost / cost` em %; `None` sem custo.
    pub share: Option<f64>,
}

/// O bloco "Contexto fixo" (`FixedContext`).
#[derive(Clone, Debug, PartialEq)]
pub struct ContextoFixo {
    pub spread: Espalhamento,
    pub by_day: Vec<DiaFixo>,
    pub groups: Vec<GrupoFixo>,
    pub floor: PisoFixo,
}

impl ContextoFixo {
    /// Maior mediana diária: a referência (traço) do medidor por dia.
    pub fn pico_diario(&self) -> f64 {
        self.by_day
            .iter()
            .map(|d| d.spread.median)
            .fold(1.0, f64::max)
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        self.spread.into_map(&mut m);
        m.insert("note".into(), Value::String(NOTA_FIXO.into()));
        let dias = self
            .by_day
            .iter()
            .map(|d| {
                let mut o = Map::new();
                o.insert("day".into(), Value::String(d.day.clone()));
                d.spread.into_map(&mut o);
                Value::Object(o)
            })
            .collect();
        m.insert("byDay".into(), Value::Array(dias));
        let grupos = self
            .groups
            .iter()
            .map(|g| {
                let mut o = Map::new();
                o.insert("repo".into(), Value::String(g.repo.clone()));
                o.insert("role".into(), Value::String(g.role.clone()));
                o.insert("model".into(), Value::String(g.model.clone()));
                g.spread.into_map(&mut o);
                if let Some(p) = g.parts {
                    o.insert("parts".into(), p.to_value());
                }
                Value::Object(o)
            })
            .collect();
        m.insert("groups".into(), Value::Array(grupos));
        let f = &self.floor;
        let mut o = Map::new();
        o.insert("sessions".into(), json_num(f.sessions as f64));
        o.insert("turns".into(), json_num(f.turns as f64));
        o.insert("floorCost".into(), json_num(f.floor_cost));
        o.insert("cost".into(), json_num(f.cost));
        if let Some(s) = f.share {
            o.insert("share".into(), json_num(s));
        }
        o.insert("method".into(), Value::String(METODO_PISO.into()));
        m.insert("floor".into(), Value::Object(o));
        Value::Object(m)
    }
}

/// (cwd, papel) → partes em disco.
pub type PartesDe<'a> = dyn Fn(&str, &str) -> Option<Partes> + 'a;

/// O que a conta pede de fora: papel e repositório da pasta, e as partes em disco (opcional).
pub struct EntradasFixo<'a> {
    pub papel_de: &'a dyn Fn(&str) -> String,
    pub repo_de: &'a dyn Fn(&str) -> String,
    pub partes_de: Option<&'a PartesDe<'a>>,
}

fn piso(aberturas: &[Abertura]) -> PisoFixo {
    let (mut floor_cost, mut cost, mut turns) = (0.0, 0.0, 0u64);
    for o in aberturas {
        cost += o.cost;
        turns += o.turns;
        if let Some([_, _, leitura]) = price_of(&o.model) {
            floor_cost += o.ctx * o.turns as f64 * leitura / 1e6;
        }
    }
    PisoFixo {
        sessions: aberturas.len() as u64,
        turns,
        floor_cost,
        cost,
        share: (cost > 0.0).then(|| 100.0 * floor_cost / cost),
    }
}

/// `buildFixedContext` (`usage-fixo.ts:141`); `None` quando nenhuma sessão da janela tem primeira resposta medida.
pub fn contexto_fixo(rows: &[Row], entradas: &EntradasFixo) -> Option<ContextoFixo> {
    let lista = aberturas(rows);
    let geral = espalhamento(&lista.iter().map(|o| o.ctx).collect::<Vec<_>>())?;
    let mut grupos: indexmap::IndexMap<(String, String, String), Vec<&Abertura>> =
        indexmap::IndexMap::new();
    let mut dias: indexmap::IndexMap<String, Vec<f64>> = indexmap::IndexMap::new();
    for o in &lista {
        let papel = (entradas.papel_de)(&o.cwd);
        let repo = (entradas.repo_de)(&o.cwd);
        grupos
            .entry((repo, papel, o.model.clone()))
            .or_default()
            .push(o);
        dias.entry(o.day.clone()).or_default().push(o.ctx);
    }
    let mut listados: Vec<GrupoFixo> = grupos
        .into_iter()
        .filter_map(|((repo, role, model), itens)| {
            let spread = espalhamento(&itens.iter().map(|o| o.ctx).collect::<Vec<_>>())?;
            let recente = itens
                .iter()
                .copied()
                .reduce(|a, b| if b.day >= a.day { b } else { a })?;
            let parts = entradas
                .partes_de
                .and_then(|f| f(&recente.cwd, &role))
                .filter(|p| !p.vazia());
            Some(GrupoFixo {
                repo,
                role,
                model,
                spread,
                parts,
            })
        })
        .collect();
    listados.sort_by(|a, b| {
        b.spread
            .sessions
            .cmp(&a.spread.sessions)
            .then(b.spread.median.total_cmp(&a.spread.median))
    });
    listados.truncate(LIMITE_DE_GRUPOS);
    let mut by_day: Vec<DiaFixo> = dias
        .into_iter()
        .filter_map(|(day, ctxs)| {
            Some(DiaFixo {
                day,
                spread: espalhamento(&ctxs)?,
            })
        })
        .collect();
    by_day.sort_by(|a, b| a.day.cmp(&b.day));
    Some(ContextoFixo {
        spread: geral,
        by_day,
        groups: listados,
        floor: piso(&lista),
    })
}

/// Repositório da pasta: a raiz do clone principal, mesmo de dentro de um worktree (`repoOf`, `usage-fixo-io.ts:33`).
pub fn repo_de(cwd: &str) -> String {
    let base = |d: &str| {
        d.rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let limpo = cwd.trim_end_matches('/');
    let mut dir = if limpo.is_empty() {
        "/".to_owned()
    } else {
        limpo.to_owned()
    };
    loop {
        let marca = Path::new(&dir).join(".git");
        if let Ok(meta) = std::fs::metadata(&marca) {
            if meta.is_dir() {
                return base(&dir).unwrap_or(dir);
            }
            let texto = read_text(&marca).unwrap_or_default();
            let clone = texto
                .lines()
                .find_map(|l| l.strip_prefix("gitdir:"))
                .map(str::trim)
                .and_then(|p| p.split("/.git/worktrees/").next())
                .filter(|c| !c.is_empty())
                .map(str::to_owned);
            let alvo = clone.unwrap_or_else(|| dir.clone());
            return base(&alvo).unwrap_or(alvo);
        }
        let acima = match dir.rfind('/') {
            Some(0) | None => "/".to_owned(),
            Some(i) => dir[..i].to_owned(),
        };
        if acima == dir {
            return base(limpo).unwrap_or_else(|| cwd.to_owned());
        }
        dir = acima;
    }
}

fn tamanho(caminho: &Path) -> Option<u64> {
    std::fs::metadata(caminho)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
}

/// Bytes em disco do que a sessão carrega de fixo (`partsOf`, `usage-fixo-io.ts:56`): cadeia de CLAUDE.md (mais o do
/// `~/.claude`), MEMORY.md do projeto, SKILL.md da Hades (fora da sessão interativa) e o brief.md do agente.
pub fn partes_de(cwd: &str, papel: &str, home: &Path, skill_dir: &Path) -> Option<Partes> {
    let mut claude_md = tamanho(&home.join(".claude").join("CLAUDE.md")).unwrap_or(0);
    let limpo = cwd.trim_end_matches('/');
    let mut dir = Path::new(if limpo.is_empty() { "/" } else { limpo });
    loop {
        claude_md += tamanho(&dir.join("CLAUDE.md")).unwrap_or(0);
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
    let slug: String = limpo
        .chars()
        .map(|c| if c == '/' || c == '.' { '-' } else { c })
        .collect();
    let partes = Partes {
        claude_md: (claude_md > 0).then_some(claude_md),
        memory: tamanho(
            &home
                .join(".claude")
                .join("projects")
                .join(slug)
                .join("memory")
                .join("MEMORY.md"),
        ),
        skill: (papel != super::papeis::PAPEL_INTERATIVA)
            .then(|| tamanho(&skill_dir.join("SKILL.md")))
            .flatten(),
        brief: tamanho(
            &Path::new(limpo)
                .join(".design-sync-reports")
                .join("brief.md"),
        ),
    };
    (!partes.vazia()).then_some(partes)
}
