//! Casos dos cartões do Consumo (`usage.tsx`, `src/lib/usage.ts`, `src/lib/usage-fixo.ts`).

use std::fs;
use std::path::Path;

use indexmap::IndexMap;
use serde_json::json;

use super::*;
use crate::budget::BudgetLevel;
use crate::transcripts::Open;

fn row(session: &str, cwd: &str, day: &str) -> Row {
    Row {
        session: session.into(),
        sidechain: false,
        day: day.into(),
        cwd: cwd.into(),
        cost: 0.0,
        turns: 0,
        poll_turns: 0,
        poll_cost: 0.0,
        rewrite_cost: 0.0,
        ctx_sum: 0.0,
        ctx_max: 0.0,
        follow_turns: Some(0),
        follow_cost: Some(0.0),
        follow_ctx_sum: Some(0.0),
        models: IndexMap::new(),
        efforts: IndexMap::new(),
        read: 0.0,
        write: 0.0,
        output: 0.0,
        first: format!("{day}T10:00:00Z"),
        last: format!("{day}T11:00:00Z"),
        tok: IndexMap::new(),
        open: None,
    }
}

fn agente(name: &str, worktree: &str) -> RegistroAgente {
    RegistroAgente {
        name: name.into(),
        worktree: worktree.into(),
        role: "impl".into(),
        ..RegistroAgente::default()
    }
}

/// `/repo` é clone principal; o resto não tem git.
fn git_fake(dir: &Path) -> Option<bool> {
    (dir == Path::new("/repo")).then_some(true)
}

// ---------------------------------------------------------------- estimado × real

fn plano_json() -> Value {
    json!({"v": 1, "warnPct": 100, "askPct": 150, "plans": [
        {"registry": "proj", "path": "/x/plans/p.md", "approved": false, "units": [
            {"unit": "u1", "estimate": {"unit": "u1", "costP25": 1.0, "costMedian": 2.0, "costP75": 4.0,
                "wallP25": null, "wallMedian": null, "wallP75": null, "gateMedian": null, "sample": 3,
                "confidence": "baixa", "basis": "x"},
             "real": {"costUsd": 5.0, "wallMin": 10, "state": "working", "phase": "review"},
             "pct": 125.7, "level": "warn"},
            {"unit": "u2", "estimate": null, "real": null, "pct": null, "level": null}
        ]},
        {"registry": "_skill", "path": "/y/q.md", "approved": true, "units": []}
    ]})
}

#[test]
fn estimado_real_ida_e_volta_preserva_o_json() {
    let v = plano_json();
    let e = EstimadoReal::from_value(&v);
    assert_eq!(e.plans.len(), 2);
    assert_eq!(e.com_unidades().count(), 1);
    assert_eq!(EstimadoReal::from_value(&e.to_value()), e);
    let p = &e.plans[0];
    assert!(!p.approved);
    assert_eq!(p.arquivo(), "p.md");
    assert_eq!(p.em_execucao(), 1);
    assert_eq!(p.units[0].level, Some(BudgetLevel::Warn));
    assert_eq!(p.units[1].estimate, None);
}

#[test]
fn detalhe_da_unidade_junta_trabalhando_fase_e_confianca_fraca() {
    let e = EstimadoReal::from_value(&plano_json());
    let u = &e.plans[0].units[0];
    assert!(u.trabalhando());
    assert_eq!(
        u.detalhe().as_deref(),
        Some("trabalhando · review · confiança baixa")
    );
    assert_eq!(u.pct_texto().as_deref(), Some("125%"));
    assert_eq!(e.plans[0].units[1].detalhe(), None);
    let mut sem_fase = u.clone();
    sem_fase.real.as_mut().unwrap().phase = None;
    sem_fase.estimate.as_mut().unwrap().confidence = "alta".into();
    assert_eq!(sem_fase.detalhe().as_deref(), Some("trabalhando"));
}

#[test]
fn faixa_usa_escala_de_um_e_meio_p75_ou_o_real() {
    let e = EstimadoReal::from_value(&plano_json());
    let g = e.plans[0].units[0].faixa().unwrap();
    // topo = max(4 × 1,5, 5) = 6
    assert!((g.banda_inicio - 1.0 / 6.0).abs() < 1e-9);
    assert!((g.banda_largura - 0.5).abs() < 1e-9);
    assert!((g.mediana.unwrap() - 2.0 / 6.0).abs() < 1e-9);
    assert!((g.real.unwrap() - 5.0 / 6.0).abs() < 1e-9);
    let mut caro = e.plans[0].units[0].clone();
    caro.real.as_mut().unwrap().cost_usd = 12.0;
    assert_eq!(caro.faixa().unwrap().real, Some(1.0));
    assert_eq!(e.plans[0].units[1].faixa(), None);
}

#[test]
fn rotulo_e_descricao_seguem_o_painel() {
    assert_eq!(
        rotulo_do_nivel(Some(BudgetLevel::Ask)),
        "passou muito do p75"
    );
    assert_eq!(rotulo_do_nivel(None), "dentro do estimado");
    let e = EstimadoReal::from_value(&plano_json());
    assert!(
        e.descricao()
            .contains("acima de 100% do p75; acima de 150%")
    );
}

// ---------------------------------------------------------------- papéis

#[test]
fn classifica_agente_worktree_sem_registro_orquestrador_e_interativa() {
    let agentes = [agente("a", "/wt/a"), agente("ab", "/wt/a/b")];
    let c = |cwd: &str| classificar(cwd, &agentes, &git_fake);
    assert_eq!(c("/wt/a/b/src").nome.as_deref(), Some("ab"));
    assert_eq!(c("/wt/a").nome.as_deref(), Some("a"));
    assert_eq!(c("/wt/ab").papel, "interactive");
    assert_eq!(
        c("/h/.herdr/worktrees/x/").papel,
        papeis::PAPEL_NAO_REGISTRADO
    );
    assert_eq!(c("/repo/src").papel, "orchestrator");
    assert_eq!(c("/outro").papel, "interactive");
}

#[test]
fn contem_dir_casa_por_componente() {
    assert!(contem_dir("/a/b", "/a/b/c"));
    assert!(contem_dir("/a/b/", "/a/b"));
    assert!(!contem_dir("/a/b", "/a/bc"));
    assert!(!contem_dir("", "/a"));
    assert!(contem_dir("/", "/x"));
    assert!(contem_dir("/a/b/../b", "/a/b/c"));
}

#[test]
fn acompanhamento_soma_so_a_sessao_principal_do_orquestrador() {
    let mut r = row("s", "/repo", "2026-12-01");
    r.turns = 10;
    r.ctx_sum = 1_000_000.0;
    r.cost = 10.0;
    r.follow_turns = Some(4);
    r.follow_ctx_sum = Some(200_000.0);
    r.follow_cost = Some(1.0);
    let mut lado = r.clone();
    lado.sidechain = true;
    let fora = row("t", "/outro", "2026-12-01");
    let papel = |cwd: &str| classificar(cwd, &[], &git_fake).papel;
    let a = acompanhamento(&[r, lado, fora], &papel).unwrap();
    assert_eq!(
        a.follow,
        GrupoDeTurnos {
            turns: 4,
            ctx_avg: 50_000,
            cost: 1.0
        }
    );
    assert_eq!(
        a.decision,
        GrupoDeTurnos {
            turns: 6,
            ctx_avg: 133_333,
            cost: 9.0
        }
    );
    assert_eq!(a.turnos(), 10);
    assert_eq!(a.pct(&a.follow), Some(40));
    assert_eq!(
        a.to_value(),
        json!({"follow": {"turns": 4, "ctxAvg": 50000, "cost": 1},
               "decision": {"turns": 6, "ctxAvg": 133333, "cost": 9}})
    );
}

#[test]
fn sem_turno_de_acompanhamento_o_cartao_some() {
    let mut r = row("s", "/repo", "2026-12-01");
    r.turns = 3;
    let papel = |cwd: &str| classificar(cwd, &[], &git_fake).papel;
    assert_eq!(acompanhamento(&[r], &papel), None);
}

#[test]
fn reaproveitada_por_clears_reabertura_ou_atividade_depois_do_done() {
    let mut a = agente("a", "/wt/a");
    assert!(!agente_reaproveitado(Some(&a), 0.0));
    assert!(!agente_reaproveitado(None, 1e15));
    a.clears = 1.0;
    assert!(agente_reaproveitado(Some(&a), 0.0));
    a.clears = 0.0;
    a.reopened_after_done = true;
    assert!(agente_reaproveitado(Some(&a), 0.0));
    a.reopened_after_done = false;
    a.done_at = Some("2026-12-01T10:30:00Z".into());
    let depois = crate::transcripts::parse_ts_ms("2026-12-01T11:00:00Z");
    assert!(agente_reaproveitado(Some(&a), depois));
    assert!(!agente_reaproveitado(Some(&a), depois - 3_600_000.0));
}

#[test]
fn reaproveitamento_separa_unidades_por_balde() {
    let mut velho = agente("velho", "/wt/velho");
    velho.clears = 2.0;
    let agentes = [velho, agente("novo", "/wt/novo")];
    let mut r1 = row("s1", "/wt/velho", "2026-12-01");
    r1.turns = 5;
    r1.cost = 2.0;
    let mut r2 = row("s2", "/wt/velho", "2026-12-02");
    r2.turns = 1;
    r2.cost = 1.0;
    let mut sub = row("s2", "/wt/velho", "2026-12-02");
    sub.sidechain = true;
    sub.turns = 2;
    let mut r3 = row("s3", "/wt/novo", "2026-12-01");
    r3.turns = 7;
    r3.cost = 0.5;
    let c = Classificador::new(&agentes, &git_fake);
    let r = reaproveitamento(&[r1, r2, sub, r3], &c).unwrap();
    assert_eq!(
        r.reused,
        BaldeDeSessoes {
            units: 1,
            sessions: 2,
            turns: 8,
            cost: 3.0
        }
    );
    assert_eq!(
        r.fresh,
        BaldeDeSessoes {
            units: 1,
            sessions: 1,
            turns: 7,
            cost: 0.5
        }
    );
    let vazio = Classificador::new(&[], &git_fake);
    assert_eq!(
        reaproveitamento(&[row("x", "/outro", "2026-12-01")], &vazio),
        None
    );
}

#[test]
fn registro_de_agente_le_o_json_e_ignora_sem_nome() {
    let r = RegistroAgente::from_value(&json!({"name": "a", "worktree": "/w", "clears": "2",
        "reopenedAfterDone": true, "doneAt": "", "pr": 12}))
    .unwrap();
    assert_eq!(r.clears, 2.0);
    assert!(r.reopened_after_done);
    assert_eq!(r.done_at, None);
    assert_eq!(r.pr, Some(json!(12)));
    assert_eq!(RegistroAgente::from_value(&json!({"name": ""})), None);
}

#[test]
fn agentes_dos_registros_le_a_pasta_agents() {
    let dir = tempfile::tempdir().unwrap();
    let orch = dir.path().join("orchestration");
    fs::create_dir_all(orch.join("agents")).unwrap();
    fs::write(
        orch.join("agents/b.json"),
        r#"{"name":"b","worktree":"/b"}"#,
    )
    .unwrap();
    fs::write(
        orch.join("agents/a.json"),
        r#"{"name":"a","worktree":"/a"}"#,
    )
    .unwrap();
    fs::write(orch.join("agents/x.txt"), "{}").unwrap();
    let regs = [Registry {
        slug: "p".into(),
        orch,
    }];
    let nomes: Vec<String> = agentes_dos_registros(&regs)
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(nomes, ["a", "b"]);
}

// ---------------------------------------------------------------- contexto fixo

#[test]
fn mediana_e_percentil_como_o_ts() {
    assert_eq!(mediana(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(mediana(&[1.0, 2.0]), Some(2.0));
    assert_eq!(mediana(&[]), None);
    let dez: Vec<f64> = (1..=10).map(f64::from).collect();
    assert_eq!(percentil(&dez, 0.9), Some(9.0));
    assert_eq!(percentil(&[5.0], 0.9), Some(5.0));
}

fn aberta(session: &str, cwd: &str, day: &str, ctx: f64, turns: u64, cost: f64) -> Row {
    let mut r = row(session, cwd, day);
    r.turns = turns;
    r.cost = cost;
    r.open = Some(Open {
        ctx,
        model: "sonnet-5-5".into(),
    });
    r
}

#[test]
fn contexto_fixo_agrupa_por_repo_papel_e_modelo_e_calcula_o_piso() {
    let mut seguinte = row("s1", "/repo", "2026-12-02");
    seguinte.turns = 10;
    seguinte.cost = 1.0;
    let rows = [
        aberta("s1", "/repo", "2026-12-01", 40_000.0, 10, 1.0),
        seguinte,
        aberta("s2", "/repo", "2026-12-02", 60_000.0, 5, 0.5),
        aberta("s3", "/outro", "2026-12-02", 10_000.0, 1, 0.0),
    ];
    let papel = |cwd: &str| classificar(cwd, &[], &git_fake).papel;
    let repo = |cwd: &str| cwd.trim_start_matches('/').to_owned();
    let partes = |cwd: &str, _: &str| {
        (cwd == "/repo").then_some(Partes {
            claude_md: Some(2048),
            ..Partes::default()
        })
    };
    let f = contexto_fixo(
        &rows,
        &EntradasFixo {
            papel_de: &papel,
            repo_de: &repo,
            partes_de: Some(&partes as &PartesDe),
        },
    )
    .unwrap();
    assert_eq!(f.spread.sessions, 3);
    assert_eq!(f.spread.median, 40_000.0);
    assert_eq!(f.spread.p90, 60_000.0);
    assert_eq!(f.by_day.len(), 2);
    assert_eq!(f.by_day[1].spread.median, 35_000.0);
    assert_eq!(f.pico_diario(), 40_000.0);
    assert_eq!(f.groups[0].repo, "repo");
    assert_eq!(f.groups[0].role, "orchestrator");
    assert_eq!(f.groups[0].spread.sessions, 2);
    assert_eq!(
        f.groups[0].parts.unwrap().texto(),
        "CLAUDE.md (cadeia) 2,0 KB"
    );
    assert_eq!(f.groups[1].parts, None);
    // piso: (40k × 20 + 60k × 5 + 10k × 1) × 0,2 / 1e6 = 0,222; custo 2,5
    assert_eq!(f.floor.turns, 26);
    assert!((f.floor.floor_cost - 0.222).abs() < 1e-9);
    assert!((f.floor.share.unwrap() - 8.88).abs() < 1e-9);
    let v = f.to_value();
    assert_eq!(v["groups"][0]["parts"], json!({"claudeMd": 2048}));
    assert_eq!(v["byDay"][0]["day"], "2026-12-01");
}

#[test]
fn sem_abertura_nao_ha_contexto_fixo() {
    let papel = |_: &str| String::new();
    let entradas = EntradasFixo {
        papel_de: &papel,
        repo_de: &papel,
        partes_de: None,
    };
    assert_eq!(
        contexto_fixo(&[row("s", "/x", "2026-12-01")], &entradas),
        None
    );
}

#[test]
fn repo_de_acha_o_clone_principal_pelo_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path().join("Projeto");
    fs::create_dir_all(clone.join(".git")).unwrap();
    let wt = dir.path().join("wt/x");
    fs::create_dir_all(wt.join("src")).unwrap();
    fs::write(
        wt.join(".git"),
        format!("gitdir: {}/.git/worktrees/x\n", clone.display()),
    )
    .unwrap();
    assert_eq!(repo_de(&clone.join("sub").to_string_lossy()), "Projeto");
    assert_eq!(repo_de(&wt.join("src").to_string_lossy()), "Projeto");
}

#[test]
fn partes_de_mede_claude_md_memory_skill_e_brief() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let cwd = dir.path().join("proj");
    let skill = dir.path().join("skill");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(cwd.join(".design-sync-reports")).unwrap();
    fs::create_dir_all(&skill).unwrap();
    fs::write(home.join(".claude/CLAUDE.md"), "aa").unwrap();
    fs::write(cwd.join("CLAUDE.md"), "bbb").unwrap();
    fs::write(cwd.join(".design-sync-reports/brief.md"), "c").unwrap();
    fs::write(skill.join("SKILL.md"), "dddd").unwrap();
    let slug: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c == '/' || c == '.' { '-' } else { c })
        .collect();
    let mem = home.join(".claude/projects").join(slug).join("memory");
    fs::create_dir_all(&mem).unwrap();
    fs::write(mem.join("MEMORY.md"), "eeeee").unwrap();
    let c = cwd.to_string_lossy();
    let p = partes_de(&c, "impl", &home, &skill).unwrap();
    assert_eq!(
        p,
        Partes {
            claude_md: Some(5),
            memory: Some(5),
            skill: Some(4),
            brief: Some(1)
        }
    );
    assert_eq!(
        partes_de(&c, "interactive", &home, &skill).unwrap().skill,
        None
    );
}

// ---------------------------------------------------------------- leitura completa

#[test]
fn cartoes_juntam_os_tres_e_o_json_omite_os_ausentes() {
    let agentes = [agente("a", "/wt/a")];
    let mut orq = aberta("s", "/repo", "2026-12-01", 30_000.0, 4, 1.0);
    orq.follow_turns = Some(1);
    orq.follow_cost = Some(0.1);
    orq.follow_ctx_sum = Some(30_000.0);
    orq.ctx_sum = 120_000.0;
    let mut ag = row("t", "/wt/a", "2026-12-01");
    ag.turns = 2;
    let repo = |_: &str| "r".to_owned();
    let c = cartoes(
        &[orq, ag],
        7,
        &Fontes {
            agentes: &agentes,
            e_git: &git_fake,
            repo_de: &repo,
            partes_de: None,
        },
    );
    assert!(c.acompanhamento.is_some() && c.contexto_fixo.is_some());
    assert_eq!(c.reaproveitamento.unwrap().fresh.units, 1);
    let v = c.to_value();
    assert_eq!(v["days"], 7);
    assert_eq!(v["followup"]["follow"]["turns"], 1);
    assert_eq!(v["reuse"]["fresh"]["turns"], 2);
    let vazio = cartoes(
        &[],
        7,
        &Fontes {
            agentes: &[],
            e_git: &git_fake,
            repo_de: &repo,
            partes_de: None,
        },
    );
    assert_eq!(vazio.to_value(), json!({"days": 7}));
}

#[test]
fn dia_inicial_volta_os_dias_da_janela() {
    let agora = crate::transcripts::parse_ts_ms("2026-12-21T15:00:00Z");
    assert_eq!(dia_inicial(agora, 7), "2026-12-14");
}

#[test]
fn cache_de_linhas_filtra_pelo_dia_e_reaproveita_o_parse() {
    let dir = tempfile::tempdir().unwrap();
    let linha = |ts: &str, id: &str| {
        json!({"type": "assistant", "timestamp": ts, "sessionId": "S", "requestId": id, "cwd": "/wt/a",
            "message": {"id": id, "model": "claude-sonnet-5-5", "usage": {"input_tokens": 10, "output_tokens": 5}}})
        .to_string()
    };
    fs::write(
        dir.path().join("s.jsonl"),
        [
            linha("2026-12-01T10:00:00Z", "a"),
            linha("2026-12-20T10:00:00Z", "b"),
        ]
        .join("\n"),
    )
    .unwrap();
    let regras = GuardRules::embedded();
    let mut cache = CacheDeLinhas::default();
    let rows = cache.linhas(dir.path(), &regras, "2026-12-10");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].day, "2026-12-20");
    assert_eq!(cache.linhas(dir.path(), &regras, "2026-12-10"), rows);
    assert!(cache.linhas(dir.path(), &regras, "2999-01-01").is_empty());
}
