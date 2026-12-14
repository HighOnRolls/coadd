# R2 — Arreglar la red por el relay real de Hetzner (`red crear` + `unirme`)

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 04:00.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Base: `origin/main` (ya trae R1, `8d53643`). Reporte de 5 líneas en `docs/reportes/R2.md`. Seguí `superpowers`-estilo depuración: una hipótesis por vez, con evidencia.

## Síntoma (prueba de Opus, 14/12 00:33, crudos en `D:\dev\dei-resultados\opus\prueba-hetzner-1\`)
Script `D:\dev\dei-resultados\opus\prueba-hetzner.ps1`: `dei red crear` (Qwen3-0.6B, `--nodos 1`) sin `--relay-propio` → usa el relay abierto de Hetzner `2.29.186.152:4001` (`dei relay` sin clave, PeerId `12D3KooWD5dL…`, con `--max-circuitos-por-par 4 --max-reservas-por-par 2`). `dei unirme <codigo> --solo-relay` en otra carpeta de la misma PC.
1. El miembro llega al coordinador por el circuito, pasa la membresía y se **presenta** (OK).
2. ~0,3–0,5 s después se cae la conexión: en el journal del relay (`relay-journal.txt`) se cierran **las conexiones directas del relay con los dos** (anfitrión `QrBk…` y miembro `K9L…`) y el circuito; el proceso relay loguea "nodo … caído tras N ms sin latido" (el relay corre lógica de salud de nodo, ¿corresponde?).
3. Desde ahí el relay rechaza todo con `NoReservation`: el anfitrión **perdió su reserva y no la renueva** (el miembro reintenta cada 3 s para siempre).

## Qué hacer
1. Reproducir **en localhost** con un `dei relay` sin clave y los mismos topes (más rápido) y, si no se reproduce, contra Hetzner (podés leer su journal: `ssh -n -i D:\dev\dei-resultados\claves\hetzner-coadd root@2.29.186.152 "journalctl -u coadd-relay -n 100 --no-pager -o cat"`; **no** cambies su servicio sin anotarlo en el reporte; reiniciarlo está permitido).
2. Encontrar quién cierra las conexiones y por qué (candidatos: `rx_fallo`/`disconnect_peer_id` de la membresía alcanzando al relay o al par equivocado; `cierre_relay` de T3.21 al ver una conexión "directa" al relay abierto; topes por par/IP del relay con dos clientes detrás de la misma IP; idle timeout; la lógica de salud dentro de `dei relay`).
3. Arreglar la causa. Además, sea cual sea: **el anfitrión (coordinador) y los nodos tienen que re-reservar en el relay** si pierden la conexión o la reserva (hoy solo `nodo` lo hace, K3b/T2.16), y el relay no debe cerrar conexiones por falta de latido de nodo.
4. Test de integración `#[ignore]` que cubra exactamente este camino: `red crear` (sin relay propio, con `--relay-abierto` local) + `unirme --solo-relay` + un pedido de chat a la API del anfitrión que **tenga que pasar por el miembro** (usá un reparto forzado o un tope de RAM chico en el anfitrión para que el modelo no entre entero en el coordinador), y que siga andando ≥ 60 s después (latidos). También: matar la conexión del anfitrión al relay y ver que re-reserva.
5. Al final, la misma prueba contra **Hetzner real** con `prueba-hetzner.ps1` (ajustalo para forzar reparto) → respuesta correcta y sin `NoReservation`; pegá el resultado en el reporte.

## Terminado
Causa explicada en el reporte con evidencia; prueba real contra Hetzner OK; fmt, clippy `-D warnings`, `cargo test --workspace` verdes; commits con `-s`. Sin push ni PR. Nada corriendo al terminar (matá solo tus PID).
