//! Dados dos cartões da página Consumo que vêm da Moirai, sem interface, para o app e o painel do Hades reusarem
//! (`kit/panel/ui/pages/usage.tsx`): "Estimado × real", "Orquestrador: acompanhamento × decisão", "Contexto fixo"
//! e "Sessões reaproveitadas × novas". Cada struct tem `to_value` com as chaves do JSON do painel web.

pub mod estimado;
pub mod fixo;
pub mod papeis;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hades_core::registry::iso_from_epoch;
use serde_json::{Map, Value};

pub use estimado::{
    CustoReal, EstimadoReal, GeometriaDaFaixa, PlanoEstimado, UnidadeEstimada, rotulo_do_nivel,
};
pub use fixo::{
    Abertura, ContextoFixo, DiaFixo, EntradasFixo, Espalhamento, GrupoFixo, Partes, PartesDe,
    PisoFixo, aberturas, contexto_fixo, kb, mediana, partes_de, percentil, repo_de,
};
pub use papeis::{
    Acompanhamento, BaldeDeSessoes, Classificado, Classificador, GrupoDeTurnos, Reaproveitamento,
    RegistroAgente, acompanhamento, agente_reaproveitado, agentes_dos_registros, classificar,
    contem_dir, git_kind, reaproveitamento,
};

use crate::budget::{Registry, json_num};
use crate::transcripts::{GuardRules, Row, parse_file, transcripts_in};

/// Os três cartões que saem dos transcripts, para uma janela de `dias`.
#[derive(Clone, Debug, PartialEq)]
pub struct CartoesDoConsumo {
    pub dias: u32,
    /// `None`: o orquestrador não teve turno de acompanhamento (cartão some).
    pub acompanhamento: Option<Acompanhamento>,
    /// `None`: nenhuma sessão com primeira resposta medida (cartão some).
    pub contexto_fixo: Option<ContextoFixo>,
    /// `None`: nenhum agente nomeado na janela (cartão some).
    pub reaproveitamento: Option<Reaproveitamento>,
}

impl CartoesDoConsumo {
    /// JSON com as chaves do relatório do `hades usage` (`days`, `byRole[orchestrator].followup`, `fixedContext`,
    /// `reuse`), achatado: `followup` fica no topo.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("days".into(), json_num(f64::from(self.dias)));
        if let Some(a) = &self.acompanhamento {
            m.insert("followup".into(), a.to_value());
        }
        if let Some(f) = &self.contexto_fixo {
            m.insert("fixedContext".into(), f.to_value());
        }
        if let Some(r) = &self.reaproveitamento {
            m.insert("reuse".into(), r.to_value());
        }
        Value::Object(m)
    }
}

/// O que a conta precisa além das linhas: agentes registrados, a regra de git e o disco das partes.
pub struct Fontes<'a> {
    pub agentes: &'a [RegistroAgente],
    pub e_git: &'a dyn Fn(&Path) -> Option<bool>,
    pub repo_de: &'a dyn Fn(&str) -> String,
    /// (cwd, papel) → partes em disco; `None` não mede.
    pub partes_de: Option<&'a PartesDe<'a>>,
}

/// Os três cartões a partir das linhas da janela. Puro quando as fontes são puras.
pub fn cartoes(rows: &[Row], dias: u32, fontes: &Fontes) -> CartoesDoConsumo {
    let classificador = Classificador::new(fontes.agentes, fontes.e_git);
    let papel_de = |cwd: &str| classificador.classificar(cwd).papel;
    CartoesDoConsumo {
        dias,
        acompanhamento: acompanhamento(rows, &papel_de),
        contexto_fixo: contexto_fixo(
            rows,
            &EntradasFixo {
                papel_de: &papel_de,
                repo_de: fontes.repo_de,
                partes_de: fontes.partes_de,
            },
        ),
        reaproveitamento: reaproveitamento(rows, &classificador),
    }
}

type Chave = (u64, i128);

/// Linhas por transcript, chaveadas por tamanho e mtime: quem relê a cada poucos segundos só reparseia o que mudou.
#[derive(Default)]
pub struct CacheDeLinhas {
    arquivos: HashMap<PathBuf, (Chave, Vec<Row>)>,
}

fn chave(meta: &fs::Metadata) -> Chave {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i128);
    (meta.len(), mtime)
}

/// Dia `AAAA-MM-DD` de `dias` atrás (contando hoje como o último), de um relógio em ms.
pub fn dia_inicial(agora_ms: f64, dias: u32) -> String {
    let s = (agora_ms / 1000.0).floor() as i64 - i64::from(dias) * 86_400;
    iso_from_epoch(s)[..10].to_owned()
}

impl CacheDeLinhas {
    /// Linhas (sessão, subagente?, dia) dos transcripts de `projects_dir` do dia `desde` em diante (`collectRows`,
    /// `src/commands/usage.ts:124`): arquivo modificado antes de `desde` nem é lido.
    pub fn linhas(&mut self, projects_dir: &Path, regras: &GuardRules, desde: &str) -> Vec<Row> {
        let mut vistos = HashMap::new();
        let mut saida = Vec::new();
        for path in transcripts_in(projects_dir) {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let k = chave(&meta);
            if iso_from_epoch((k.1 / 1_000_000_000) as i64)[..10] < *desde {
                continue;
            }
            let rows = match self.arquivos.remove(&path) {
                Some((antes, rows)) if antes == k => rows,
                _ => parse_file(&path, regras),
            };
            saida.extend(rows.iter().filter(|r| r.day.as_str() >= desde).cloned());
            vistos.insert(path, (k, rows));
        }
        self.arquivos = vistos;
        saida
    }
}

/// Leitura completa para o app ou o painel: agentes dos registros, linhas da janela e os três cartões. Faz IO; rode
/// fora da thread da UI.
pub struct LeituraDoConsumo<'a> {
    pub projects_dir: &'a Path,
    pub registros: &'a [Registry],
    pub home: &'a Path,
    pub skill_dir: Option<&'a Path>,
    pub regras: &'a GuardRules,
    pub agora_ms: f64,
    pub dias: u32,
}

impl LeituraDoConsumo<'_> {
    pub fn ler(&self, cache: &mut CacheDeLinhas) -> CartoesDoConsumo {
        let agentes = agentes_dos_registros(self.registros);
        let rows = cache.linhas(
            self.projects_dir,
            self.regras,
            &dia_inicial(self.agora_ms, self.dias),
        );
        let (home, skill) = (self.home, self.skill_dir);
        let partes = move |cwd: &str, papel: &str| -> Option<Partes> {
            partes_de(cwd, papel, home, skill.unwrap_or(Path::new(""))).map(|p| {
                if skill.is_none() {
                    Partes { skill: None, ..p }
                } else {
                    p
                }
            })
        };
        cartoes(
            &rows,
            self.dias,
            &Fontes {
                agentes: &agentes,
                e_git: &git_kind,
                repo_de: &repo_de,
                partes_de: Some(&partes as &PartesDe),
            },
        )
    }
}

#[cfg(test)]
mod tests;
