# K2 — Kit de Franco definitivo: binario con C1 + Qwen3-30B Q4_K_M + ensayo completo

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 18:30.** Solo la PC; MELINA no se usa (es de la usuaria hoy). Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos del kit: 4175 (relay), 4176 (directo), 4177 (API). Matar solo por PID propio.

## Contexto
- La prueba por internet con Franco es **hoy o mañana**. Su PC tiene **16 GB de RAM**; el usuario pide **ir a lo seguro** → modelo **Qwen3-30B-A3B Q4_K_M** (17,28 GB; `https://huggingface.co/Qwen/Qwen3-30B-A3B-GGUF/resolve/main/Qwen3-30B-A3B-Q4_K_M.gguf`). Opus lo está bajando a `D:\dev\modelos\Qwen3-30B-A3B-Q4_K_M.gguf` (esta tarea arranca cuando la descarga terminó).
- El zip de `kit-franco\para-franco\` se armó **antes** de C1. C1 (rama `t/c1-anfitrion-se-cae`, apilada sobre `t/q4.4-vendor-llamacpp-actual`) arregla el rearranque con puerto ocupado y registra cierres. El kit con `-IpPublica`/`-ClaveRelay` está en `t/k1-kit-franco`. Ninguna está en main todavía (se mergean después de la prueba; no hagas push).
- Reportes de referencia: K1 (`docs/reportes/K1.md` en `t/k1-kit-franco`) y C1.

## Qué hacer
1. Rama `t/k2-kit-franco-final` desde `t/c1-anfitrion-se-cae`; `git merge --no-ff t/k1-kit-franco` (resolver conflictos si hay, sin cambiar comportamiento). Compilar `cargo build --release -p dei-cli --bins` y `scripts/empaquetar-escritorio.ps1` (en `cargo-target-par`). fmt/clippy/test en verde.
2. Reemplazar el zip de `D:\dev\dei-resultados\kit-franco\para-franco\` por el nuevo (anotar sha256 del zip y la versión/commit del `dei.exe` adentro).
3. **`parar.ps1`:** que termine el anfitrión y los nodos por PID y **confirme que 4175–4177 quedaron libres** (si no, avisa en rojo). Borrar el `prueba-local\pids.txt` viejo.
4. **Ensayo del día con el modelo real** (simula a Franco con un segundo nodo local por LAN, porque por la IP pública el router no hace NAT loopback): anfitrión con `-IpPublica 203.0.113.10 -ClaveRelay D:\dev\dei-resultados\relay-pc\relay.key -Modelo D:\dev\modelos\Qwen3-30B-A3B-Q4_K_M.gguf -UrlModelo <la de arriba> -RamAnfitrionGb <RAM libre real>`; comprobar con portchecker que 4175 da abierto; nodo local con la invitación LAN declarando **14 GB** (como sería la PC de Franco con 16 GB) en una carpeta nueva, que baje su bloque desde HF. Anotar: reparto de capas, GB y minutos de descarga, tiempo hasta "listo", un chat de punta a punta (tok/s con dos procesos en una máquina es solo referencia), y la **caída a mitad de pedido** (matar el nodo por PID durante una respuesta de 300 tokens: qué responde el anfitrión, cuánto tarda, si el pedido siguiente anda tras volver a sumar el nodo). Después `parar.ps1` y un **rearranque** reusando claves (prueba de C1). Borrar el bloque del nodo simulado al final (es de prueba).
5. Actualizar `LEEME-dia-de-prueba.md` (comando exacto con Q4_K_M, valores de RAM, tiempos medidos en el ensayo, qué esperar en la caída) y `LEEME-Franco.md` (bloque ~8–9 GB, tiempo de bajada estimado con su conexión desconocida: dar la cuenta para 50 y 100 Mbps). Mantener el aviso de privacidad A.

## Terminado
`docs/reportes/K2.md` con las cinco líneas de CLAUDE.md, el ensayo con números y crudos en `docs/reportes/K2-crudos/`. Kit actualizado en `D:\dev\dei-resultados\kit-franco\`. Commits con `-s`. Sin push ni PR. **Nada corriendo al terminar** (ni relay ni nodos) y 4175–4177 libres.

## Comando de prueba
El del punto 4 (copiado tal cual en el reporte) + `parar.ps1` + `cargo test --workspace`.

## Predicción (Opus)
Reparto ~mitad y mitad (≈ 8–9 GB cada uno); descarga del bloque del nodo simulado 25–30 min a ~5 MB/s; el chat responde; la caída da un error claro en < 10 s y el pedido siguiente anda al volver el nodo; el rearranque con claves reutilizadas funciona. **Nulo:** el anfitrión se cuelga o se cae en la caída del nodo.
