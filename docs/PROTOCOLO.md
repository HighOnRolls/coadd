# Protocolo DEI

**Versión 0 (aceptada por el usuario el 2026-11-25; redacción: Opus).** Pipeline por bloques de capas (ADR 0015). Alcance: fase 1, red de casa, nodos de confianza. Lo marcado **[fase 3]** no se implementa ahora, pero el formato deja lugar para que no haya que romper la versión.

Objetivo de este documento: que otra implementación, leyendo solo esto, pueda sumar un nodo a la misma red (ADR 0007).

## 1. Transporte
- **rust-libp2p** (stack cerrado, ADR 0003): TCP + Noise (cifrado y autenticación con la clave del nodo) + Yamux. QUIC queda para después.
- Un único protocolo de aplicación: **`/dei/pipeline/0`** sobre streams de libp2p. El número es la versión mayor (sección 8).
- Cada mensaje viaja como **un cuadro**: longitud (varint sin signo, LEB128) + cuerpo en **CBOR** (RFC 8949). Los datos de tensores van como CBOR *byte string*, sin conversión.
- Todos los números de los tensores son **little-endian**.
- Recomendación de implementación: desactivar Nagle (`TCP_NODELAY`); los mensajes son chicos y van y vienen en cada token.

## 2. Identidad
- Cada nodo tiene un par de claves **Ed25519**; su identidad es el **PeerId** de libp2p. Se genera la primera vez y se guarda en el dispositivo (D7).
- [fase 3] Firma de resultados y reputación.

## 3. Descubrimiento
- Fase 1: **mDNS** de libp2p en la red local y, además, una lista fija de direcciones en la configuración (para redes donde mDNS no pasa).
- [fase 3] Kademlia (DHT) y relays para salir de la red local.

## 4. Roles
- **Terminal:** el dispositivo donde está el usuario. Tokeniza, manda el pedido (`pedido`), recibe los tokens y los muestra. **No calcula capas.** Cualquier dispositivo puede ser terminal (celular, PC débil) (ADR 0018).
- **Coordinador:** arma el plan (qué nodo tiene qué bloque) y lo reparte. En la fase 1 es el primer nodo de cálculo.
- **Nodo de cálculo:** tiene un rango de capas `[desde, hasta]`. Solo entra si pasa la regla de ADR 0018 (al menos una capa le entra cómoda; ligas de capacidad parecida). El **primero** hace además el embedding de tokens; el **último** aplica la norma final, la cabeza de salida y el muestreo.
Un dispositivo puede tener varios roles (una PC fuerte puede ser terminal, coordinador y nodo de cálculo a la vez).

## 5. Mensajes
Todos llevan `v` (versión mayor, entero) y `tipo` (texto). Los campos marcados `?` son opcionales.

### 5.1 Presentación
**`hola`** (al abrir la conexión, los dos lados):
| Campo | Tipo | Qué es |
|---|---|---|
| `implementacion` | texto | nombre y versión del programa ("dei 0.1.0") |
| `roles` | lista | los que ofrece: `"terminal"`, `"calculo"` |
| `ram_util_bytes` | entero | RAM que ofrece para cálculo (0 si es solo terminal) |
| `perfil?` | mapa | prueba de admisión (ADR 0018): `bw_bytes_ms`, `flops_ms` (las del simulador), `avx2`, `enchufado`; obligatorio si ofrece `"calculo"` |
| `modelos` | lista | `{id, sha256}` de los GGUF que el nodo ya tiene en disco |
| `latido_ms` | entero | cada cuánto manda `latido` (por defecto 1000) |

### 5.2 Plan
**`asignar_bloque`** (coordinador → nodo):
| Campo | Tipo | Qué es |
|---|---|---|
| `modelo` | mapa | `{id, sha256}` del GGUF |
| `desde`, `hasta` | enteros | capas, inclusive |
| `embedding` | bool | si el nodo hace el embedding de tokens (solo el primero) |
| `salida` | bool | si el nodo es el último (norma final + cabeza + muestreo) |
| `siguiente?` | PeerId | a quién manda sus activaciones (falta en el último). Va en texto base58 (`12D3Koo...`). Fase 1: también se acepta una multiaddr terminada en `/p2p/<PeerId>`, para que el nodo pueda conectarse sin descubrimiento |
| `contexto_max` | entero (u32) | tokens máximos por sesión (dimensiona la caché KV) |
| `ruta?` | texto | **Solo fase 1, se reemplaza por descarga verificada en la fase 3.** Ruta local del archivo del bloque en el nodo. En esta fase `modelo.sha256` es el sha256 **del archivo del bloque** (no del GGUF entero) |

**`bloque_listo`** (nodo → coordinador): `{desde, hasta, bytes_cargados, ms_carga}` o **`error`**.
El nodo verifica el sha256 antes de cargar (`hash_distinto` si no coincide). Si no tiene el archivo (o falta `ruta`), responde `error` con `codigo = "sin_modelo"` (fase 1: el usuario copia el archivo; [fase 3] transferencia de pesos). Repetir la misma asignación (mismo rango, `ruta` y `siguiente`) en un nodo que ya la tiene devuelve `bloque_listo` sin recargar.

### 5.3 Sesión
**`pedido`** (terminal → coordinador): `{tokens, max_tokens, muestreo?}`. El coordinador abre la sesión en los nodos y le devuelve a la terminal cada `token` a medida que sale. Si la terminal es también el primer nodo de cálculo, este mensaje es interno.

**`abrir_sesion`** (coordinador → cada nodo): `{sesion (16 bytes al azar), muestreo?}`. `muestreo` solo para el último: `{temperatura, top_p, top_k, semilla}`.
Cada nodo guarda la caché KV de **sus** capas para esa sesión.

**`cerrar_sesion`** (coordinador → cada nodo): `{sesion}`. Libera la caché KV.

### 5.4 Paso hacia adelante
**`activaciones`** (nodo i → nodo i+1):
| Campo | Tipo | Qué es |
|---|---|---|
| `sesion` | bytes | |
| `paso` | entero (u64) | número de paso de la sesión, desde 0 y de a 1 (para detectar desorden y duplicados) |
| `posicion` | entero (u32) | posición del primer token en la secuencia |
| `n_tokens` | entero (u32) | 1 en generación; > 1 en el prefill (lotes de hasta 512) |
| `dim` | entero (u32) | `hidden_size` del modelo |
| `formato` | texto | `"f32"` (fase 1) o `"f16"` |
| `datos` | bytes | `n_tokens × dim` valores, little-endian, fila por token |
| `ultimo?` | bool | `false` en los lotes intermedios del prefill: el último nodo avanza su caché pero no muestrea ni responde. Si falta vale `true` |

**`token`** (último → coordinador → terminal): `{sesion, paso, id}` (`paso` u64, el de las `activaciones` que lo produjeron). En el prefill solo viaja el token que sigue al último del prompt (el lote con `ultimo` ausente o `true`). Fase 1: el `token` vuelve por el mismo camino que fueron las `activaciones`: cada nodo con `siguiente` reenvía hacia atrás el `token` que le llega de él.

**El ciclo por token** con N nodos es un anillo: primer nodo → … → último → primer nodo (más un tramo a la terminal si está aparte). Son N tramos de ida por token, en vez de los ~1,9 viajes de ida y vuelta por token que midió el RPC de llama.cpp en T0.8j más el retorno de los logits.

Tamaño por tramo con Qwen3-30B-A3B en generación: 2048 × 4 B = **8 KiB** de activaciones; el regreso, **4 B** de id.

### 5.5 Salud
**`latido`** (cada nodo → coordinador, cada `latido_ms`): `{carga?, ram_libre_bytes?}` (`carga` f32, `ram_libre_bytes` u64).
Si el coordinador no recibe nada de un nodo en 3 × `latido_ms`, lo da por caído: fase 1 aborta la sesión y lo informa. [fase 3] Retomar con otro nodo (módulo 04).

**`error`** (cualquiera): `{codigo, detalle}`. Códigos v0: `sin_modelo`, `hash_distinto`, `sin_ram`, `sesion_desconocida`, `paso_fuera_de_orden`, `version`, `interno`.

### 5.6 Transferencia de bloques (T1.11, ampliación de la v0)
Mensajes **nuevos**; los existentes no cambian y la versión mayor sigue en 0 (un nodo viejo nunca los recibe: solo se usan si `asignar_bloque` llega sin `ruta`). Pasan por el mismo stream de la asignación.
- `asignar_bloque` **sin `ruta`**: `modelo.id` es el nombre de archivo del bloque (sin directorios) y `modelo.sha256` el del archivo. Un nodo sin carpeta de bloques responde `error` `sin_modelo`.
- Si el nodo ya tiene `<carpeta>/<modelo.id>` con ese sha256, responde `bloque_listo` directo. Si lo tiene con otro sha256, lo renombra a `.viejo` (nunca lo borra) y baja el correcto.
- **`pedir_bloque`** (nodo → coordinador): `{sha256, desde, max}`. `desde` es el desplazamiento en bytes (u64); `max` el tamaño de trozo pedido (el nodo usa 4 MiB; el coordinador lo recorta a 16 MiB).
- **`trozo_bloque`** (coordinador → nodo): `{sha256, desde, total, datos}`. `total` es el tamaño del bloque; `datos` puede ser más corto que `max` y queda vacío si `desde >= total`. Si el `sha256` pedido no es el de la asignación, el coordinador responde `error` `hash_distinto`.
- El nodo va pidiendo trozos hasta completar `total`, escribe en `<id>.parcial`, verifica el sha256 del archivo completo y recién entonces lo renombra y lo carga (`bloque_listo`). Si el stream se corta, el `.parcial` queda y la próxima asignación **reanuda** desde su tamaño. Si el sha256 final no coincide, borra el `.parcial` y responde `hash_distinto`.

### 5.7 Pedido de usuario (T3.17, protocolo 0.1)
Un miembro de la red usa el modelo. **Versión menor 0.1:** es un protocolo de stream **aparte**, `/dei/pedido-usuario/1`; `/dei/pipeline/0` y la `v` (0) no cambian, y un coordinador que no lo registra simplemente no lo acepta (el miembro recibe "protocolo no soportado"). Mismo cuadro y CBOR de la sección 1.
- **Quién llama a quién:** el miembro abre el stream hacia el coordinador (circuito por relay, datos de la invitación) y manda un solo mensaje; el coordinador contesta por el mismo stream y lo cierra. Un stream por pedido.
- **Quién puede:** la red ya es privada (pnet, "Red privada"): quien llega al coordinador tiene la clave. No hay otra autenticación en esta versión. El PeerId del miembro es el de su stream; `dei app` usa una identidad propia (`identidad-usuario.key`), distinta de la del nodo de cálculo.
- **`pedido_chat`** (miembro → coordinador): `{cuerpo}`, el JSON de `POST /v1/chat/completions` como texto (`messages`, `max_tokens?`, `temperature?`, `top_p?`, `seed?`, `stop?`, `stream?`, `chat_template_kwargs?`, y desde K3a `contexto_max?`: tokens de entrada que el usuario quiere, historial incluido; el coordinador ignora lo que no conoce y siempre contesta en trozos). `messages` lleva la conversación entera (roles `user`/`assistant`); la plantilla del modelo la arma el coordinador.
- **`trozo_chat`** (coordinador → miembro, cero o más): `{texto}` en UTF-8 completo.
- **`fin_chat`** (coordinador → miembro, último si todo salió bien): `{razon ("stop" o "length"), n_prompt, n_generados, prompt_ms, generacion_ms, tok_s}` y, desde K3a, lo que se aplicó de verdad: `max_tokens_aplicado` (tokens de respuesta, ya acotado por el tope y el contexto), `contexto_aplicado` (tokens de entrada permitidos; 0 = sin límite pedido), `descartados` (mensajes viejos que se descartaron del historial) y `soporta_pensar` (la plantilla del modelo permite apagar el pensamiento). Un coordinador anterior no los manda: se leen como 0/`false`. Un coordinador anterior ignora `contexto_max` y aplica sus valores por defecto.
- **`error`** (en lugar de `fin_chat`, antes o en medio de los trozos): `{codigo, detalle}` con `detalle` apto para mostrar. Códigos de este protocolo: `pedido_invalido` (400: JSON mal, o un solo mensaje que no entra en el tope), `pedido_en_curso` (429: ese miembro ya tiene un pedido), `preparando` (503, K3a: la red todavía se está armando; el `detalle` dice el paso, p. ej. "paso 2 de 3: cargando el modelo"), `calentando` (503, K3a: primer arranque), `no_disponible` (503: un nodo cayó), `interno`. El coordinador registra este protocolo desde que arranca (antes de repartir el modelo), así que un miembro que llega temprano recibe `preparando` y no "protocolo no soportado".
- **Cola:** los pedidos de los miembros y los de la API local del anfitrión entran a **una sola cola FIFO**; el coordinador atiende uno a la vez. Cada miembro puede tener **un** pedido (en cola o en curso): el segundo recibe `pedido_en_curso` ("ya tenés un pedido en curso…") sin esperar, y se libera cuando el primero termina o su stream se cierra.
- **Topes del anfitrión** (`dei red crear --max-tokens` por defecto 1024, `--max-prompt` por defecto 8192; en `dei red servir` `--tope-tokens` y `--tope-prompt`): desde K3a los valores por defecto son 4096 y 16384, y un `max_tokens` o `contexto_max` mayor **se acota** al tope (no se rechaza); el `fin_chat` dice qué se aplicó. Sin `max_tokens` vale el menor entre el valor por defecto del servidor y el tope. El largo del prompt se mide en tokens con la plantilla de chat aplicada; si el historial no entra en `contexto_max` (o en el tope), se descartan los mensajes más viejos (los `system` y el último mensaje nunca) y se informa en `descartados`. Con `--automatico` el contexto de todos los bloques es `tope_prompt + tope_tokens` (20480 por defecto).
- **Privacidad:** lo que el miembro escribe pasa en claro por el coordinador y por los nodos de cálculo (activaciones). Este protocolo **no** lo protege; la privacidad entre nodos sigue pendiente.

## 6. Orden y errores
- Un stream por par de nodos vecinos y por sesión; dentro del stream, los mensajes llegan en orden.
- Un nodo que recibe un `paso` que no es el siguiente responde `paso_fuera_de_orden` y no calcula.
- Si una sesión se cancela en el medio, el coordinador manda `cerrar_sesion` a todos.

## 7. Verificación
- Fase 1: sha256 del GGUF entero al cargar. Los nodos son de confianza (red de casa).
- [fase 3] Manifiesto firmado por bloque o por tensor (reemplaza en parte a ADR 0004, ver ADR 0015) y recálculo al azar de un tramo por otro nodo.

## 8. Versionado
- `v` es la versión mayor y va en el nombre del protocolo (`/dei/pipeline/0`). Un cambio que rompe (campo obligatorio nuevo, significado distinto) sube la mayor.
- Campos nuevos opcionales no suben la versión: **un nodo ignora los campos que no conoce**.
- **El receptor mira `v` antes que el resto del mensaje** (no hace falta conocer el `tipo` para detectar la diferencia). Si la `v` de cualquier mensaje (no solo `hola`) no es la suya, el que lo detecta manda `error` con `codigo = "version"` y cierra el stream.
- El otro lado, al recibir ese `error` (que trae la `v` del que lo mandó, que puede ser distinta de la suya), lo trata como error de versión sin importar su `v`, y no lo interpreta como un mensaje normal.

## Transporte: relay y DCUtR
No cambia ningún mensaje ni el nombre del protocolo (`/dei/pipeline/0`). Un nodo puede alcanzarse por una multiaddr `<relay>/p2p/<PeerId del relay>/p2p-circuit/p2p/<PeerId del nodo>` (relay v2 de libp2p). Al conectar por circuito, DCUtR intenta pasar a una conexión directa; si falla, el stream sigue por el relay. El relay de libp2p corta por defecto a 128 KiB y 2 min por circuito; un relay de DEI (`dei relay`) sube esos límites para llevar datos. Se usa también identify y AutoNAT v2.

## Relays
Un relay que acepta tráfico de DEI permite circuitos de al menos 1 h y 1 GiB, o publica su política (`dei relay` imprime sus límites efectivos al arrancar). Cada nodo informa si su conexión con un par es directa o por relay (`red: conexion directa|por relay con <par>`). Si el relay corta un circuito por límite, el pedido falla con `circuito por relay cerrado por limite de bytes/tiempo`.
## Red privada (opcional)
Una red puede cerrarse con una clave compartida (pnet de libp2p, T3.1). No cambia ningún mensaje ni el nombre del protocolo.
- **Formato del archivo** (estándar de libp2p, `dei red generar-clave --salida <archivo>`): tres líneas, `/key/swarm/psk/1.0.0/`, `/base16/` y 64 caracteres hex (32 bytes al azar).
- **Cuándo se aplica:** con `--clave-red <archivo>` en `dei relay`, `dei nodo`, `dei red servir` y `dei red generar`, el transporte TCP hace el handshake pnet (XSalsa20 con la clave) **antes** de Noise. Con un relay que tiene la misma clave, los circuitos quedan cubiertos porque llegar al relay ya exige la clave; con un **relay abierto** (sin clave) la cubre la membresía por desafío (sección siguiente).
- **Todos o ninguno:** si un lado tiene clave y el otro no, o las claves difieren, el handshake falla enseguida y `conectar` devuelve un error que incluye "la clave de red no coincide o falta". Sin `--clave-red` todo funciona como antes (red abierta).
- La clave de red no es la identidad Ed25519 (`--clave`) ni la clave de la API (`--clave-api`, solo HTTP de `dei red servir`).

## Relays abiertos y membresía por desafío (R1)
Protocolo nuevo `/dei/miembro/1` (ADR-0024). No cambia ningún mensaje de `/dei/pipeline/0` ni de `/dei/pedido-usuario/1`.
- **Relay abierto:** un relay que corre sin `--clave-red` porque lo comparten todas las redes. Un nodo con clave de red **no hace pnet al marcar** a una dirección de su lista de abiertos (el resto de los sockets TCP siguen con pnet). La lista sale de: una constante compilada, el campo `relays` del `coadd-remoto.json` firmado y el campo `abiertos` de la invitación (abajo). Un relay abierto es exento del desafío: solo reenvía, no es miembro.
- **Cuándo hay desafío:** solo si el nodo tiene clave de red. Toda conexión que no pasó por pnet (circuito `/p2p-circuit`, o marcado a una dirección abierta cuyo PeerId no es un relay abierto conocido) debe completarlo antes de cualquier otro protocolo de DEI. Una conexión directa con pnet ya prueba la clave y no lo necesita. Sin clave de red no hay membresía (red abierta, como antes).
- **Quién inicia:** el lado que marcó (dialer) abre un stream `/dei/miembro/1`; el otro lado responde. Un solo stream por conexión, simétrico.
- **Intercambio (todo en bytes crudos, sin CBOR):** (1) iniciador → 32 bytes `nonce_i`; (2) respondedor → 32 bytes `nonce_r`; (3) cada lado manda un tag de 32 bytes, `HMAC-SHA256(clave_red, "dei-miembro-v1" ‖ nonce_emisor ‖ nonce_receptor ‖ peer_id_emisor ‖ peer_id_receptor)` (`peer_id` = `PeerId::to_bytes()`, el autenticado por Noise; `clave_red` = los 32 bytes de la clave); (4) cada lado verifica el tag del otro en tiempo constante con los mismos valores del revés. El orden emisor/receptor hace que un tag reflejado no valga y los nonces que el de otra sesión no valga.
- **Plazo y corte:** 5 s desde que se establece la conexión. Sin tag válido: log `red: <par> queda afuera: no paso el desafio de membresia (...)`, se cierra la conexión y se descarta todo stream que ese par abra. Los dos lados vigilan el plazo (un par que no inicia el desafío también se corta).
- **Efecto:** un par que no es miembro no puede abrir `/dei/pipeline/0` ni `/dei/pedido-usuario/1` (el stream entrante se descarta); y abrir un stream hacia un par con desafío pendiente espera su resultado y falla con "la clave de red no coincide o falta" si no lo pasó.
- **Qué ve el relay compartido:** direcciones IP y tamaño/momento del tráfico (cifrado con Noise de punta a punta entre los nodos); no el contenido.

## Invitación
Un código de texto con todo lo que un probador necesita para unirse (T3.4). No cambia ningún mensaje. **Contiene la clave de la red: da acceso y no debe publicarse.**
- **Texto:** `dei1.` + base64url sin relleno de un JSON compacto + `.` + 8 hex minúsculas del CRC32 (IEEE) de ese JSON. El CRC se comprueba antes de interpretar el JSON: detecta códigos mal copiados.
- **Campos del JSON:** `v` (1), `red` (nombre), `relay` (multiaddr completa con `/p2p/<id>`; `/ip4/…`, `/ip6/…`, `/dns4/…` o `/dns6/…`), `coordinador` (PeerId), `modelo` (`url` de Hugging Face, `sha256` y `bytes` del GGUF), `manifiesto` (sha256 del TOML de `dei bloque manifiesto`), `clave_red` (hex de 32 bytes).
- **Varios relays (T3.19, compatible hacia atrás):** campo opcional `relays` = lista ordenada de multiaddrs completas (mismo formato que `relay`) que van **después** de `relay`; el orden de preferencia es `relay`, `relays[0]`, … Sin el campo (invitaciones anteriores, o un solo relay) el JSON es idéntico al de antes, y un `dei` anterior ignora el campo y usa solo `relay`. Se rechaza un relay repetido o sin `/p2p/<id>`. `dei invitacion crear --relay R1 [--relay-alternativo R2 …]`. **Relays abiertos (R1, compatible hacia atrás):** campo opcional `abiertos` = lista de cuáles de las multiaddrs de `relay` y `relays` son relays abiertos (sin clave de red; ver sección anterior); cada una tiene que estar en la invitación. Sin el campo (invitaciones anteriores) todos los relays se tratan como hasta ahora, con pnet. `dei invitacion crear --relay-abierto R` (repetible). `dei red crear` pone primero los abiertos conocidos y después, si se pidió (`--relay-propio` o `--relay-publico host:puerto`), el relay de este equipo. El nodo reserva en todos los que contestan (cada uno con `--espera-conexion-relay-s`, 5 s por defecto) y el coordinador, que reservó en todos, se alcanza por cualquiera. No cambia ningún mensaje entre nodos.
- **Versión:** un `v` distinto de 1 se rechaza ("versión de invitación desconocida") antes de mirar el resto; un campo faltante se nombra en el error.
- **Comandos:** `dei invitacion crear --red --relay --coordinador --url-modelo --manifiesto --clave-red [--salida]` y `dei unirme <código> [--carpeta] [--tope-ram-gb] [--desde N --hasta M]`.
- **Qué guarda `dei unirme`** (en `--carpeta`, por defecto `%LOCALAPPDATA%\DEI`): `invitacion.json` (sin la clave), `red.psk` (clave de red) e `identidad.key` (se reutiliza). Reserva un lugar en el relay con la clave (espera máxima 20 s) y termina con `listo: esperando un bloque`; sin `--desde/--hasta` la reserva termina con el proceso. Errores: código mal copiado, versión desconocida, relay inalcanzable, clave rechazada.
- Las direcciones `/dns4/…` se resuelven en el transporte TCP de todos los nodos y del relay.

## Asignación automática
El coordinador le dice al nodo qué capas llevar (T3.6). Mismo protocolo `/dei/pipeline/0` y misma `v` (0): son `tipo` nuevos, no cambian los existentes.
- **Quién llama a quién:** el **nodo** abre el stream hacia el coordinador (`<relay>/p2p-circuit/p2p/<coordinador>`, datos de la invitación); el coordinador (`dei red servir --automatico`) reserva su lugar en el relay y acepta. Sobre ese stream:
  1. `pedir_manifiesto` `{}` → `manifiesto` `{texto}` (el TOML de `dei bloque manifiesto`). El nodo calcula su sha256 y lo compara con el de la invitación; si no coincide lo descarta y no sigue.
  2. `presentacion` `{peer_id, equipo, tope_ram_gb?, bloques[]}`: `equipo` es el JSON de `dei equipo medir` como texto (medido una vez y guardado en `equipo.json` de la carpeta de datos; sin `--archivo` ni `--modelo`), `tope_ram_gb` el tope del dueño y `bloques[]` los bloques del manifiesto que ya tiene (`desde`, `hasta`, `sin_cabeza`, `sha256`).
  3. El coordinador espera presentaciones **sin límite de tiempo** hasta que la RAM utilizable sumada (la suya más la de los presentados) alcance para los pesos del modelo (regla 2 de `dei planificar`); `--espera-nodos-s <s>` y `--nodos <n>` cortan la espera antes (T3.13). Mientras espera anota en `estado-red.log` `esperando nodos: X GB de Y GB`. Corre las reglas de `dei planificar` con su equipo primero y los nodos en orden de llegada, y contesta `asignacion` `{desde, hasta, sin_cabeza, sha256}`. Con manifiesto v1 el bloque tiene que ser uno de sus cortes (si las reglas piden otro rango, el coordinador falla diciendo qué cortes faltan); con manifiesto v2 (ver "Manifiesto v2") vale cualquier rango y `sha256` va vacío.
  4. El nodo baja el bloque con la lógica de `dei bloque bajar` (rangos HTTP contra la URL de la invitación, verificado contra el manifiesto; si ya lo tiene con ese sha256 no baja nada) y contesta `listo` `{desde, hasta, sha256}`: `sha256` es el del archivo del bloque cortado (campo nuevo de T3.10, opcional al leer; el coordinador lo usa en el plan cuando el manifiesto no lista ese corte).
  5. Con todos los `listo` (y su propio bloque bajado), el coordinador sigue el flujo normal: se conecta a cada nodo, `hola` y `asignar_bloque` (el nodo ya tiene el archivo con ese sha256, así que no pide trozos), y atiende pedidos.
- **Reserva:** un nodo de más, que llega después del reparto, o presentado cuando el modelo entra sin él, recibe `error` con `codigo = "reserva"` y `detalle = "la red no necesita tu equipo por ahora"` (T3.13; sin cambio de versión: el código ya existía y el nodo ya lo entendía). El nodo deja de insistir, sigue conectado y su página muestra "En reserva: la red no necesita tu equipo por ahora." (la línea de su log es `el coordinador me dejo de reserva: <detalle>`). Se anota en el log del coordinador. No hay replanificación en caliente.
- **Versionado:** quien inicia es siempre el nodo, así que un coordinador sin esta función no recibe nada que no entienda, y un nodo viejo (que no manda `presentacion`) sigue con plan manual. Un `tipo` desconocido en un stream lo maneja el receptor como cualquier mensaje inesperado.

## Manifiesto v2 (T3.10)

TOML de `dei bloque manifiesto --por-tensor`. Además de `[modelo]` y `[[bloques]]` (que pueden faltar en v2), trae el sha256 de la cabecera y de cada tensor del GGUF de origen, para verificar **cualquier** rango de capas sin haberlo cortado antes. Un manifiesto sin `[cabecera]` ni `[[tensores]]` es v1 y se lee igual; tener solo una de las dos tablas es un error.

```toml
[cabecera]
bytes = 5000000            # 0..bytes: metadatos, info de tensores y relleno hasta los datos
sha256 = "..."
[[tensores]]               # en orden de archivo, sin solaparse, todos despues de la cabecera
nombre = "blk.0.attn_q.weight"
capa = 0                   # se omite en embedding, salida y normas finales
offset = 5000000           # absoluto en el GGUF de origen
bytes = 1000
sha256 = "..."             # del contenido crudo del tensor
```

- **Generación:** una sola lectura secuencial del GGUF (el disco puede ser mecánico) que calcula a la vez el sha256 del modelo, de la cabecera y de cada tensor.
- **`dei bloque bajar`:** con v2 verifica la cabecera apenas la baja y cada tensor del bloque antes de cortar; si uno no coincide falla nombrándolo y no deja bloque. Los tensores que `--sin-cabeza` recorta a una fila (`token_embd.weight`, `output.weight`) no se bajan enteros y no se verifican por tensor (el bloque no lee esa fila). El sha256 del bloque cortado se informa; si el manifiesto lista ese corte también se compara.
- **Corte determinista:** `cortar_bloque` de los mismos tensores da siempre el mismo archivo (cabecera escrita por ggml, tensores en el orden del origen, relleno de ceros), así dos nodos con el mismo rango tienen el mismo sha256 de bloque.

## 9. Fuera de la versión 0
Expertos repartidos dentro de una capa (modo LAN), especulación en pipeline, transferencia de pesos entre nodos que no pase por el coordinador, privacidad (relay), créditos.
