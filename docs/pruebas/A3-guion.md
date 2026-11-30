# A3 — Guion de la prueba por internet (relay + DCUtR)

Referencia (solo lectura): tutorial de hole punching de rust-libp2p 0.56,
https://docs.rs/crate/libp2p/0.56.0/source/src/tutorials/hole_punching.rs

Hecho verificado en localhost (T1.28): 256 tokens por relay salen completos, con el mismo texto que la ruta directa. Hipótesis sin medir: que DCUtR funcione entre el hotspot (CGNAT) y casa. Con ~30 % de fallos esperables, seguir por relay es un resultado válido.

## 0. Antes
- Principal (casa): `dei` en release, `olmoe-0-7-sc.gguf` y el modelo. MELINA: `olmoe-8-15.gguf`. Todas las rutas son las de `D:\dev\modelos\...`; cambiarlas en MELINA.
- MELINA conectada al hotspot del celular (no a la wifi de casa).
- Anotar la IP pública de casa: `IP_PUBLICA`.

## 1. Abrir el puerto (solo durante la prueba)
1. En el router: reenviar TCP 4001 a la IP local de la principal.
2. Firewall de Windows (PowerShell como administrador):
   `New-NetFirewallRule -DisplayName "DEI-A3-relay" -Direction Inbound -Protocol TCP -LocalPort 4001 -Action Allow`

## 2. Comandos
**Principal, relay** (terminal 1):
```
dei relay --escuchar /ip4/0.0.0.0/tcp/4001 --clave D:\dev\tmp\relay.key
```
Imprime los límites efectivos (`relay: 4294967296 bytes y 7200 s por circuito, ...`) y `escuchando en .../p2p/<PEER_RELAY>`. Armar `RELAY=/ip4/IP_PUBLICA/tcp/4001/p2p/<PEER_RELAY>`.

**MELINA, nodo** (sin `--escuchar`):
```
dei nodo --relay RELAY --clave melina.key --hilos 4
```
Imprime `escuchando en RELAY/p2p-circuit/p2p/<PEER_MELINA>`.

**Principal, plan** `plan-relay.toml`:
```
modelo = 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf'
[primer_bloque]
ruta = 'D:\dev\modelos\bloques\olmoe-0-7-sc.gguf'
hasta = 7
[[nodos]]
multiaddr = 'RELAY/p2p-circuit/p2p/<PEER_MELINA>'
ruta = 'D:\dev\modelos\bloques\olmoe-8-15.gguf'
desde = 8
hasta = 15
sha256 = '<sha256 de olmoe-8-15.gguf>'
```
**Principal, generar** (terminal 2; guardar stderr y JSON crudos):
```
dei red generar --plan plan-relay.toml --prompt "Escribi un cuento largo sobre un viaje en tren." --tokens 256 --hilos 4 --clave coord.key > salida.json 2> salida.err
```
(No usar `--solo-relay`: es solo para pruebas locales y desactiva DCUtR.)

## 3. Eventos esperados (en stderr)
1. `red: conexion por relay con <PEER_MELINA>` y la multiaddr con `/p2p-circuit`.
2. `dcutr:` con resultado. Éxito: `conectado directo (DCUtR)` y después `red: conexion directa con <PEER_MELINA>`.
3. Fallo de DCUtR: `conectado por relay (DCUtR fallo|sin resultado)`. **Es esperable en ~30 % de los casos**: no se aborta, el pedido sigue por el relay.
4. Si el relay corta el circuito: `circuito por relay cerrado por limite de bytes/tiempo` y el pedido termina con error (no se cuelga).

## 4. Criterio de éxito
Un pedido de 256 tokens termina por la ruta que quede (directa o relay). Anotar: tipo de conexión final, tok/s (`tps_generacion` del JSON) y si el texto coincide con el de la ruta directa en localhost. Repetir 3 veces.

## 5. Cerrar al terminar
1. Ctrl+C en el relay.
2. Quitar la regla del firewall: `Remove-NetFirewallRule -DisplayName "DEI-A3-relay"`.
3. Quitar el reenvío del puerto 4001 en el router y verificar que quedó cerrado.
