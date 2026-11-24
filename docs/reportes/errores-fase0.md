# Errores míos en la fase 0

Alcance: solo T0.5 y T0.6, que son lo único que quedó registrado en mi sesión. T0.1 a T0.4 no están: ese trabajo fue anterior y no tengo nada que pueda verificar.

Cada punto: qué pasó · causa · cómo se detectó · regla de CLAUDE.md que lo habría evitado. «Ninguna» = no existe una regla que lo cubra; entonces va una propuesta. «Global» = `~/.claude/CLAUDE.md`; «Proyecto» = `CLAUDE.md` del repo.

## T0.5

1. **Commit con BOM al principio del asunto** (`0eaf306`, amendado a `ceec42a` antes de pushear).
   - Causa: pasé el mensaje a `git commit -F -` por la tubería de PowerShell 5.1, que antepone U+FEFF.
   - Detección: `git log --oneline` mostró el carácter; lo confirmé con `Format-Hex` tras el amend.
   - Regla: Ninguna. Propuesta: mensaje de commit desde un archivo UTF-8 sin BOM (`git commit -F archivo`) y `git log -1 --format=%B` antes de pushear.

2. **Comentario basura dentro de `Estadistica` en `bench.rs`.**
   - Causa: una edición que no pedía ningún cambio y que escribí igual.
   - Detección: la releí con `Grep` un minuto después; la deshice antes de compilar.
   - Regla: Global, «Al modificar código: archivos completos, nunca fragmentos sueltos».

3. **4 de los 6 prompts de `prompts-ruteo.json` fuera del rango 200–400 tokens** (550, 499, 445 y 473).
   - Causa: los escribí por cantidad de caracteres, sin medir tokens.
   - Detección: un test temporal que contó los tokens de cada uno con el modelo real.
   - Regla: Ninguna. Propuesta: todo criterio numérico de la spec se mide antes de dar por escrito el artefacto.

4. **Extracto de código leído de un archivo que ya había cambiado.** No llegó al repo.
   - Causa: el script de los prompts leía `bench.rs` del árbol de trabajo mientras el `origen` citaba el commit `fb55fe1`; yo ya había editado `bench.rs` y las líneas se habían corrido.
   - Detección: releí el script antes de regenerar el JSON.
   - Regla: Ninguna. Propuesta: lo que se cita con un commit se lee con `git show <commit>:<ruta>`, nunca del árbol de trabajo.

5. **`with_extension` para armar `tiempos-capa-<equipo>.json`, y equipo vacío sin tratar.**
   - Causa: con un nombre de equipo con punto (`host.local`) el sufijo se pierde; con `HOSTNAME` ausente salía `tiempos-capa-.json`.
   - Detección: la encontré al releer `trazar.rs` antes de la corrida real; no llegó a ejecutarse.
   - Regla: Ninguna. Propuesta: los nombres de archivo que salen del entorno se arman con `format!`, y los casos vacío y con punto se prueban.

6. **Suma mal hecha en `base-DESKTOP-3HOB43F.md`**: escribí 7241,6 MiB; la cuenta da 7237,6.
   - Causa: sumé de cabeza y lo puse bajo «Hecho verificado».
   - Detección: la releí después de editarla.
   - Regla: Global, «Separar siempre hecho verificado / hipótesis / especulación» (una cifra sin recalcular no es un hecho verificado).

7. **El reporte de T0.5 decía que el código tenía un `shortcut` de lectura solo-CPU; el código no tenía el marcador.**
   - Causa: escribí la línea del reporte antes de que existiera el comentario.
   - Detección: al cerrar, busqué `shortcut` en el código y no estaba.
   - Regla: Ninguna. Propuesta: cada afirmación del reporte sobre el código se comprueba con `grep` antes de commitear.

8. **Commits no atómicos.** `8d96f23` junta el comando `trazar`, el arreglo de `--hilos 0`, los prompts, dos JSON editados y un cambio en `dei-ggml/src/lib.rs`; `94e35c0` junta resultados, docs, spec y reporte.
   - Causa: agrupé para no intercalar los cambios de `main.rs`, que mezclaba las dos unidades.
   - Detección: el `--stat` del commit; no lo corregí.
   - Regla: Global, «Commit atómico al terminar cada unidad de trabajo que compile».

## T0.5 y T0.6

9. **Commits firmados como «Mateo».** Los 7 de T0.5 (`ceec42a`, `2bbe60a`, `8d96f23`, `94e35c0`) y T0.6 (`abd189a`, `a6156d1`, `897c651`). El de T0.4 (`e0cb464`) tiene lo mismo y no es mío.
   - Causa: no verifiqué `git config user.name` antes de commitear; el valor global es un placeholder.
   - Detección: leí los trailers `Signed-off-by` después del cuarto commit. Lo avisé una vez, al cerrar T0.5; seguí con T0.6 con la misma identidad y no lo volví a avisar.
   - Regla: Proyecto, «Siempre `git commit -s` (DCO)» exige la firma pero no que sea válida. Propuesta: antes del primer commit de la rama se verifican `user.name` y `user.email`; si son un placeholder, se para y se avisa.

## T0.6

10. **Test con igualdad exacta sobre un flotante** (`la_base_barajada_absorbe_la_popularidad`).
    - Causa: comparé con `assert_eq!` un promedio de 20 sumas de `f64`; dio 7.999999999999994 contra 8.0.
    - Detección: el test falló en `cargo test`.
    - Regla: Ninguna. Propuesta: los tests con flotantes comparan con tolerancia, salvo valores exactos por construcción.

## T0.8h y T0.8j

11. **Predicciones de Qwen generadas desde TOML no commiteados.** T0.8h y T0.8j: predicciones de Qwen generadas desde TOML no commiteados; el reporte de T0.8h decía que la sección estaba en grande.toml. Corregido en T0.8j con `sim/escenarios/grande-qwen/*.toml (subcarpeta: `dei simular` lee todos los .toml de sim/escenarios/, no recursivo)`.
