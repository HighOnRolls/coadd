# Declaración DCO retroactiva

Yo, Mateo (coadd.fastersing@gmail.com), declaro que los commits de la lista de abajo son míos y certifico sobre cada uno el Developer Certificate of Origin 1.1 (https://developercertificate.org/), el mismo que `CLAUDE.md` pide con `git commit -s`.

Todos llevan `Signed-off-by: Mateo <coadd.fastersing@gmail.com>`. «Mateo» era un valor sin completar de `user.name` en la configuración global de git, no un nombre de otra persona. El correo es el mío y es el de todos mis commits.

## Alcance

- Cubre solo los commits listados. El historial no se reescribe: los hashes siguen siendo esos.
- Los commits que llevan un trailer `Co-Authored-By` se prepararon con ayuda de una herramienta de IA; la responsabilidad de enviarlos y de certificarlos es mía.
- Los commits firmados `Mateo` no necesitan esta declaración.
- Desde esta rama `user.name` es `Mateo` y `CLAUDE.md` pide verificar la identidad antes de commitear (sección «Verificación antes de commitear»).

## Commits

Lista generada con `git log --all --grep='Signed-off-by: Mateo'`: 10 commits.

| Hash | Asunto |
|---|---|
| `87c5a619e96400a1bca4285fea6a640636b8207e` | agregar referencia greedy y reporte T0.3 |
| `5d16439365fb14e16be7263e15542b151ce3abab` | agregar comandos referencia y bench, logs silenciados y sha256 |
| `e0cb4643c29e5461be2f6288cd24868695648603` | agregar benchmark base, spec, reporte y docs de T0.4 |
| `ceec42a3978a7cf08ee5f67ec6a1cffa284c6b8f` | agregar parche local de llama-cpp-2 con with_cb_eval |
| `2bbe60a10de9060495da88180e0d9d8a4ebc957e` | agregar callback de traza de tiempos y ruteo en dei-ggml |
| `8d96f23805280c229abdb3092683e9ad4ae90115` | agregar comando trazar y hacer que --hilos 0 sean los nucleos fisicos |
| `94e35c0a65bdfee46528e844f13b0aabfd55238f` | agregar tiempos por capa, docs, spec y reporte de T0.5 |
| `abd189ad07dafa5f4ed4fac5034ddef21b597604` | agregar analizar-ruteo y buscar la raiz del repo en trazar |
| `a6156d11178ecbd8b788ebf2e147a66870c67f1d` | agregar resultados y docs del analisis de ruteo de T0.6 |
| `897c651b5f8c0a308d77f367b0e998abd0c4d292` | agregar reporte de T0.6 |

## Commits sin Signed-off-by (T0.8e)

Estos dos commits **no llevan ningún trailer `Signed-off-by`** (a diferencia de los de la tabla de arriba, que llevan el valor sin completar). Se olvidó `git commit -s`. Sobre cada uno vale la misma declaración de arriba: son míos y certifico el DCO 1.1. Ya están en `main` (PR #14); no se reescriben.

| Hash | Asunto |
|---|---|
| `be898c2d55d72b9a1fb1e08815a3ff77aa8d65e2` | T0.8e: spec, muestreador de disco por CSV incremental y script de analisis |
| `c6d168c96bdb41c87c943b214d64ddc6879d76f1` | T0.8e: linea base de Qwen3-30B-A3B desde HDD (SSD no corrido: C: con 3,3 GB libres) |

Ambos llevan `Co-Authored-By` (herramienta de IA); la responsabilidad de certificarlos es mía.
