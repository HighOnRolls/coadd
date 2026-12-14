# R1 — Relay compartido (Hetzner) + membresía por desafío + direcciones por defecto

**Modelo: Sonnet 5.5. Tope: 3 h. Hora de corte: 23:30.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos de prueba 4185–4189 / 8166–8169. Base: `origin/main`. Esta spec autoriza tocar `docs/PROTOCOLO.md` (sección nueva) y agregar un ADR nuevo (0022). Reporte de 5 líneas en `docs/reportes/R1.md`.

## Problema (Opus)
Hoy cada anfitrión usa como relay su propia PC (puerto 4001, `crear.rs`): casi nadie abre puertos, así que las invitaciones por internet no le andan a la gente común. Se contrató un relay compartido en Hetzner (`2.29.186.152`, TCP 4001), que corre `dei relay` **sin** `--clave-red`, porque lo comparten todas las redes. Pero `dei-red/src/transporte.rs` aplica pnet (PSK) a **todo** socket TCP, así que un nodo con clave no puede hablar con un relay sin clave. Además las conexiones por circuito (`/p2p-circuit`) nunca pasaron por pnet: hoy la clave de red no protege lo que viaja por relay.

## Decisiones (Opus, cerradas)
1. **Relays abiertos:** el transporte no hace pnet al **marcar** a una dirección de un relay abierto (el `and_then` recibe el `ConnectedPoint`: comparar la IP/puerto o el PeerId con la lista). Todo lo demás sigue con pnet como hoy. La lista sale de: constante compilada + campo nuevo `relays` en `coadd-remoto.json` firmado + invitación (marca por relay `abierto`). Una invitación vieja sin marca se trata como hasta ahora.
2. **Membresía por desafío:** protocolo nuevo `/dei/miembro/1`. Toda conexión que **no** pasó por pnet (circuito por relay, o directa a/desde quien no es relay abierto con DCUtR sobre TCP sin pnet si aplica) debe completar, en ambos sentidos y antes de cualquier otro protocolo de DEI, un desafío: cada lado manda un nonce de 32 bytes; cada lado responde HMAC-SHA256(clave_red, "dei-miembro-v1" ‖ nonce_propio ‖ nonce_ajeno ‖ peer_id_emisor ‖ peer_id_receptor). Sin respuesta válida en 5 s: cortar la conexión y no aceptar pedidos de ese par. Comparación en tiempo constante. Los relays abiertos están exentos (no son miembros; solo reenvían). Tests: miembro con clave buena pasa; clave mala, sin respuesta o respuesta reenviada de otra sesión se rechazan; un par sin desafío no puede pedir nada (`/dei/pedido-usuario/1` ni bloques).
3. **Por defecto:** al crear una red desde la app, si hay relays abiertos conocidos se usan esos (no se abre relay propio ni se pide puerto); el relay propio queda como opción avanzada (`--relay-propio`). La invitación lleva los relays abiertos primero y, si existe, el de la LAN.
4. Relay por defecto compilado: `/ip4/2.29.186.152/tcp/4001/p2p/<PEERID>`; Opus deja el PeerId en `D:\dev\dei-resultados\opus\relay-hetzner-peerid.txt` (leelo; si no está, usá un marcador y anotalo).
5. URL remota por defecto (hoy no hay ninguna): `https://highonrolls.github.io/coadd/coadd-remoto.json` (sigue pudiendo pisarse con `COADD_REMOTO_URL` o `remoto.json`).
6. Mail de contacto: reemplazá `CONTACTO_PENDIENTE@coadd` por `coadd.fastersing@gmail.com` en `docs/publico/`.
7. Revisá si `dei-escritorio.exe` necesita de verdad las referencias a `cmd` y `reg` (WACK las marca). Si se pueden reemplazar por llamadas directas (API de registro de Windows / `CreateProcess` del binario propio) sin riesgo, hacelo; si no, anotá por qué.

## Documentos
ADR 0022 (relays abiertos + membresía), sección en PROTOCOLO.md, ARQUITECTURA.md, política de privacidad en `docs/publico/` (el relay compartido ve direcciones IP y tamaños de tráfico cifrado, no el contenido), THIRD_PARTY si sumás crates (hmac/sha2 ya podrían estar).

## Terminado
- De punta a punta en localhost con Qwen3-0.6B: relay abierto **sin** clave + anfitrión + 1 miembro con `--solo-relay`, pedido completo por el relay; y un tercer nodo con clave equivocada que llega por el mismo relay y queda afuera (log claro). Prueba de UI de K6 verde.
- fmt, clippy `-D warnings`, `cargo test --workspace` verdes. Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.
