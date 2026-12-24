# Moirai

**English** · [Português (Brasil)](README.pt-BR.md)

Moirai: estimates and per-window usage for the Hades agents.

## Crates

- `crates/moirai-core`: business rules, no interface.
- `crates/moirai-cli`: the `moirai` binary (clap).
- `crates/moirai-app`: exported gpui view and the `moirai-app` binary.

## Status

- **CLI and app:** ported (estimate, history, cap, windows, settings). The app also opens embedded in the Hades panel
  (`FerramentaEmbutida` from Hades-UI v0.3.0). The Teto ao vivo (live cap) screen has the "Estimado × real" (estimated ×
  actual) card from the web panel: every unit of each plan, with the p25 to p75 range, the median, the actual cost,
  "trabalhando · fase" (working · phase), low or no confidence and the "plano alterado após a aprovação" (plan changed
  after approval) badge.
- **Usage in the panel:** the `moirai_core::consumo` module provides, without gpui, the data for the cards "Estimado ×
  real" (estimated × actual), "Orquestrador: acompanhamento × decisão" (orchestrator: follow-up × decision), "Contexto
  fixo" (fixed context) and "Sessões reaproveitadas × novas" (reused × new sessions) on the Consumo (usage) page, with
  `to_value` using the keys of the web panel's JSON.
- **Enable it in Hades:** with `HADES_MOIRAI_IMPL=rust` (Configurações, Orquestração group), `hades moirai …` calls the
  `moirai` binary from `HADES_MOIRAI_BIN` or from PATH. Without the binary, the command fails with code 69 and does not
  fall back to TypeScript. The default `ts` keeps using the TypeScript version.

## Relationship with Hades-Skill

This is part of the Rust rewrite of the [Hades-Skill](https://github.com/The-Hades-Organization/Hades-Skill) tools. Hades-Skill remains the source until the cutover, when it starts calling the binary.

## License

MIT. See `LICENSE`.
