# Cómo aportar a DEI

## DCO (Developer Certificate of Origin)
Cada commit lleva una línea `Signed-off-by: Nombre <mail>`. Con eso declarás que
escribiste el código o tenés derecho a aportarlo bajo la licencia del proyecto
(MPL-2.0). El texto completo del DCO está en https://developercertificate.org/.

Se agrega automáticamente con:

```bash
git commit -s -m "agregar separador de expertos gguf"
```

Un commit sin `Signed-off-by` no entra.

## Flujo
- Una rama por tarea: `t/<id>-<slug>`. PR a `main`.
- Cada archivo fuente lleva el encabezado MPL-2.0 (ver `CLAUDE.md`).
- Todo en español (código, commits y `docs/`); identificadores ASCII sin tildes ni ñ.
- Código ajeno: solo como dependencia, o adaptado si es MIT/Apache-2.0/BSD con
  su aviso, anotado en `THIRD_PARTY.md` en el mismo commit. GPL/AGPL/sin licencia: prohibido copiar.

## Hook local
Después de clonar: `bash scripts/instalar-hooks.sh`. Nunca uses `git push --no-verify`.
El hook `pre-push` corre fmt, clippy y los tests; ver `docs/decisiones/0010-ci-y-hook-local.md`.
