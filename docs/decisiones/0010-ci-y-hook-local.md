# ADR-0010: Hook pre-push local y CI como aviso
Estado: Aceptada · Fecha: 2026-11-21
## Contexto
GitHub Free no permite ramas protegidas ni rulesets en repos privados, así que no se puede bloquear un merge con la CI en rojo.
## Decisión
Un hook `pre-push` local (`.githooks/`, instalado con `scripts/instalar-hooks.sh`) frena el push si fallan fmt, clippy o los tests. La CI (Linux en cada push, Windows en PR a `main`) avisa, pero no bloquea.
## Alternativas descartadas
- GitHub Pro mientras el repo sea privado: costo sin necesidad.
- Confiar solo en CLAUDE.md: una regla escrita no frena nada.
## Consecuencias
El hook se puede saltear con `--no-verify`; la regla en CLAUDE.md y CONTRIBUTING lo prohíbe. Reevaluar al hacer público el repo: ahí sí se pueden proteger ramas gratis.
