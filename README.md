# DEI — Distributed Expert Inference

DEI es un runtime que reparte los expertos de un modelo MoE (Mixture of Experts)
entre máquinas comunes y los coordina como una sola, para correr modelos grandes
sin una máquina grande.

- **Estado:** fase 0, repo privado.
- **Licencia:** MPL-2.0 (ver `LICENSE`).
- **Aportes:** con DCO, ver `CONTRIBUTING.md`.
- **Reglas de trabajo:** ver `CLAUDE.md`.
- **Licencias de terceros:** ver `THIRD_PARTY.md`.
- **Arquitectura:** [docs/ARQUITECTURA.md](docs/ARQUITECTURA.md).
- **Protocolo:** [docs/PROTOCOLO.md](docs/PROTOCOLO.md) (se define en la fase 1).
- **Decisiones:** `docs/decisiones/` (un ADR por decisión).

**Usar una app de chat con DEI:** `dei red servir --plan plan.toml --clave servir.key` y apuntá la app (formato "compatible con OpenAI") a `http://127.0.0.1:8080/v1`; sin clave de API, solo en tu equipo, un pedido a la vez. El modelo tiene que traer plantilla de chat. Detalles en `docs/ARQUITECTURA.md`.
