# ADR-0024: Relays abiertos y membresía por desafío
Estado: Aceptada (Opus, spec R1, 2026-12-13) · Redacción: Code (R1)
Nota de numeración: la spec R1 pedía "ADR 0022", pero 0022 y 0023 ya existían; se usó el siguiente libre.
## Contexto
- Cada anfitrión usaba su propia PC como relay (puerto 4001): casi nadie abre puertos, así que las invitaciones por internet no le andaban a la gente común.
- Se contrató un relay compartido (Hetzner, `2.29.186.152`, TCP 4001) que corre `dei relay` **sin** `--clave-red`, porque lo comparten todas las redes.
- `dei-red` aplicaba pnet (clave de red) a todo socket TCP: un nodo con clave no podía hablar con un relay sin clave.
- Las conexiones por circuito (`/p2p-circuit`) nunca pasaron por pnet (Noise y Yamux se montan sobre el circuito): la clave de red no protegía lo que viaja por relay; solo "llegar al relay" la exigía.
## Decisión
1. **Relays abiertos.** Una lista de relays sin clave. Al **marcar** a una dirección de esa lista el transporte no hace pnet; todo lo demás sigue igual. La lista = constante compilada (`transporte::RELAYS_ABIERTOS`) + `relays` del `coadd-remoto.json` firmado + `abiertos` de la invitación. Una invitación vieja sin la marca se trata como hasta ahora.
2. **Membresía por desafío** (`/dei/miembro/1`, PROTOCOLO "Membresía por desafío"). Con clave de red, toda conexión que no pasó por pnet (circuito por relay, o marcado a una dirección abierta que no es un relay abierto conocido) debe completar, en ambos sentidos, un desafío HMAC-SHA256 con la clave de red antes de cualquier otro protocolo de DEI. Plazo 5 s; sin respuesta válida se corta la conexión. Los relays abiertos están exentos (solo reenvían). Un par que no es miembro no puede abrir `/dei/pipeline/0` ni `/dei/pedido-usuario/1`: el stream entrante se descarta.
3. **Por defecto**, `dei red crear` (y la app) usan los relays abiertos conocidos: no abre relay propio ni pide puerto. El relay propio queda como opción avanzada (`--relay-propio`, o un `--relay-publico host:puerto`). La invitación lleva los abiertos primero y después el propio, si existe.
4. URL remota por defecto: `https://highonrolls.github.io/coadd/coadd-remoto.json` (la variable `COADD_REMOTO_URL` y un `remoto.json` la pisan; un `remoto.json` con `url` vacía apaga el aviso).
## Por qué
- Sin relay compartido, "se une quien tiene un router configurado" contradice el principio **Abierto**.
- Abrir el relay no abre la red: la clave de red sigue siendo lo que da acceso; el desafío la exige donde pnet ya no llega. El HMAC liga la clave a los dos nonces y a los dos PeerId (en orden emisor/receptor): una respuesta reflejada o de otra sesión no sirve y un tercero no puede reusar la respuesta de un miembro.
## Consecuencias y límites
- El relay compartido ve direcciones IP y tamaños/momentos del tráfico cifrado, no el contenido (política de privacidad en `docs/publico/`).
- Un intruso sin clave **sí** puede llegar a abrir un circuito hasta un nodo (el relay no sabe quién es miembro) y ocuparle 5 s de conexión Noise antes de ser cortado. No obtiene ningún servicio. Mitigación futura: límites de circuitos por par en el relay.
- La lista de relays abiertos es un estado global del proceso (`transporte::fijar_relays_abiertos`) para no cambiar las firmas de los cinco puntos que crean una `Red`; `Red::iniciar_con_abiertos` recibe la lista explícita (pruebas).
- El relay compartido es un punto único de falla y de confianza para la disponibilidad (no para el contenido). Se pueden listar varios abiertos en el remoto firmado.
- Un par con pnet directo es miembro sin desafío. Si pasa a una conexión por relay y la directa se cae, sigue como miembro mientras haya alguna conexión con él; al quedar sin conexiones, el próximo circuito repite el desafío.
