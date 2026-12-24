# Moirai

[English](README.md) · **Português (Brasil)**

Moirai: estimativa e uso por janela dos agentes do Hades.

## Crates

- `crates/moirai-core`: regra de negócio, sem interface.
- `crates/moirai-cli`: binário `moirai` (clap).
- `crates/moirai-app`: view gpui exportada e binário `moirai-app`.

## Estado

- **CLI e app:** portados (estimar, histórico, teto, janelas, configurações); o app também abre embutido no painel do
  Hades (`FerramentaEmbutida` do Hades-UI v0.3.0). A tela Teto ao vivo traz o cartão "Estimado × real" do painel web:
  toda unidade de cada plano, com a faixa p25–p75, a mediana, o custo real, "trabalhando · fase", a confiança baixa ou
  nenhuma e o selo "plano alterado após a aprovação".
- **Consumo no painel:** o módulo `moirai_core::consumo` entrega, sem gpui, os dados dos cartões "Estimado × real",
  "Orquestrador: acompanhamento × decisão", "Contexto fixo" e "Sessões reaproveitadas × novas" da página Consumo,
  com `to_value` nas chaves do JSON do painel web.
- **Ligar no Hades:** com `HADES_MOIRAI_IMPL=rust` (Configurações, grupo Orquestração), o `hades moirai …` passa a
  chamar o binário `moirai` do `HADES_MOIRAI_BIN` ou do PATH; sem o binário, o comando falha com código 69, sem voltar
  ao TypeScript. O padrão `ts` segue usando a versão em TypeScript.

## Relação com o Hades-Skill

Faz parte da reescrita em Rust das ferramentas do [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill). O Hades-Skill continua sendo a fonte até o corte, quando passa a chamar o binário.

## Licença

MIT. Veja `LICENSE`.
