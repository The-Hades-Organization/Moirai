//! Cartão "Estimado × real" da tela Teto (`kit/panel/ui/pages/usage.tsx:127-196`): toda unidade de cada plano, com a
//! faixa p25–p75, o traço da mediana e o marcador do custo real. O Hades-UI não tem barra de faixa; ela fica aqui.

use gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, div, px, relative,
};
use hades_ui::components::{Card, Dot, StatusBadge};
use hades_ui::tokens::{FONT_MONO, Palette, size, space};
use hades_ui::{Tone, palette};
use moirai_core::consumo::GeometriaDaFaixa;

use super::MoiraiView;
use crate::vm::{self, COLUNAS_ESTIMADO, LinhaEstimado, PlanoDoEstimado, SELO_PLANO_ALTERADO};

const LARGURA_FAIXA: f32 = 200.0;
const LARGURA_ESTIMADO: f32 = 170.0;
const LARGURA_REAL: f32 = 190.0;
const ALTURA_FAIXA: f32 = 16.0;

fn cor_do_tom(p: &Palette, tom: Tone) -> Hsla {
    match tom {
        Tone::Bad => p.bad,
        Tone::Warn => p.warn,
        _ => p.ok,
    }
}

/// Barra de faixa (`RangeBar` do painel web): trilho, banda p25–p75, traço da mediana e marcador do real.
fn barra_de_faixa(p: &Palette, g: GeometriaDaFaixa, tom: Tone) -> AnyElement {
    let mut barra = div()
        .relative()
        .w_full()
        .h(px(ALTURA_FAIXA))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(ALTURA_FAIXA / 2.0))
                .h(px(1.0))
                .bg(p.border_strong),
        )
        .child(
            div()
                .absolute()
                .top(px(4.0))
                .h(px(8.0))
                .left(relative(g.banda_inicio as f32))
                .w(relative(g.banda_largura.min(1.0 - g.banda_inicio) as f32))
                .bg(p.fg.opacity(0.2)),
        );
    if let Some(m) = g.mediana {
        barra = barra.child(
            div()
                .absolute()
                .top(px(2.0))
                .h(px(12.0))
                .w(px(1.0))
                .left(relative(m as f32))
                .bg(p.fg),
        );
    }
    if let Some(r) = g.real {
        barra = barra.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(4.0))
                .ml(px(-2.0))
                .left(relative(r as f32))
                .bg(cor_do_tom(p, tom)),
        );
    }
    barra.into_any_element()
}

fn celula(largura: f32) -> gpui::Div {
    div().w(px(largura)).flex_none().flex().justify_end()
}

fn cabecalho(p: &Palette) -> AnyElement {
    let [unidade, faixa, estimado, real] = COLUNAS_ESTIMADO;
    div()
        .flex()
        .items_center()
        .gap(px(space::MD))
        .py(px(space::XS))
        .border_b_1()
        .border_color(p.border)
        .text_size(px(size::META))
        .text_color(p.muted_fg)
        .child(div().flex_1().min_w_0().child(unidade))
        .child(div().w(px(LARGURA_FAIXA)).flex_none().child(faixa))
        .child(celula(LARGURA_ESTIMADO).child(estimado))
        .child(celula(LARGURA_REAL).child(real))
        .into_any_element()
}

fn linha(p: &Palette, id: &str, l: &LinhaEstimado) -> AnyElement {
    let mut nome = div()
        .flex()
        .items_center()
        .gap(px(space::SM))
        .font_weight(gpui::FontWeight::MEDIUM);
    if l.trabalhando {
        nome =
            nome.child(Dot::new(SharedString::from(format!("{id}-vivo")), Tone::Busy).pulse(true));
    }
    let mut unidade = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(nome.child(l.unidade.clone()));
    if let Some(d) = &l.detalhe {
        unidade = unidade.child(
            div()
                .text_size(px(size::META))
                .text_color(p.muted_fg)
                .child(d.clone()),
        );
    }
    let faixa = match l.faixa {
        Some(g) => barra_de_faixa(p, g, vm::tom_do_marcador(l.nivel)),
        None => div()
            .text_size(px(size::META))
            .text_color(p.muted_fg)
            .child("sem estimativa")
            .into_any_element(),
    };
    let mut real = celula(LARGURA_REAL)
        .items_center()
        .gap(px(space::SM))
        .font_family(FONT_MONO)
        .child(
            div()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(l.real.clone()),
        );
    if let Some(pct) = &l.pct {
        real = real.child(div().text_color(p.muted_fg).child(pct.clone()));
    }
    if let Some(selo) = l.selo {
        real = real.child(StatusBadge::new(selo, vm::tom_do_nivel(l.nivel)));
    }
    div()
        .flex()
        .items_center()
        .gap(px(space::MD))
        .py(px(space::SM))
        .border_b_1()
        .border_color(p.border)
        .child(unidade)
        .child(div().w(px(LARGURA_FAIXA)).flex_none().child(faixa))
        .child(
            celula(LARGURA_ESTIMADO)
                .font_family(FONT_MONO)
                .text_color(p.muted_fg)
                .child(l.estimado.clone()),
        )
        .child(real)
        .into_any_element()
}

fn bloco_do_plano(p: &Palette, i: usize, plano: &PlanoDoEstimado) -> AnyElement {
    let mut titulo = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::SM))
        .text_size(px(size::META))
        .text_color(p.muted_fg)
        .child(
            div()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(p.fg)
                .child(plano.registro.clone()),
        )
        .child(div().font_family(FONT_MONO).child(plano.arquivo.clone()));
    if plano.alterado {
        titulo = titulo.child(StatusBadge::new(SELO_PLANO_ALTERADO, Tone::Warn));
    }
    let mut bloco = div()
        .flex()
        .flex_col()
        .gap(px(space::XS))
        .child(titulo)
        .child(cabecalho(p));
    for (j, l) in plano.linhas.iter().enumerate() {
        bloco = bloco.child(linha(p, &format!("estimado-{i}-{j}"), l));
    }
    bloco.into_any_element()
}

impl MoiraiView {
    /// O cartão, ou nada quando nenhum plano tem unidade (como no painel web).
    pub(super) fn cartao_estimado(&self, cx: &mut Context<Self>) -> Option<Card> {
        if self.estimado.is_empty() {
            return None;
        }
        let p = palette(cx);
        let total: usize = self.estimado.iter().map(|pl| pl.linhas.len()).sum();
        let mut cartao = Card::new().title("Estimado × real").meta(format!(
            "faixa provável (p25–p75) · {}",
            vm::unidades(total)
        ));
        if let Some(d) = &self.estimado_desc {
            cartao = cartao.description(d.clone());
        }
        let mut corpo = div().flex().flex_col().gap(px(space::XL));
        for (i, plano) in self.estimado.iter().enumerate() {
            corpo = corpo.child(bloco_do_plano(&p, i, plano));
        }
        Some(cartao.child(corpo))
    }
}
