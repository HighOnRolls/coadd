# Protocolo DEI

**Versión 0 (aceptada por el usuario el 2026-11-25; redacción: Opus).** Pipeline por bloques de capas (ADR 0015). Alcance: fase 1, red de casa, nodos de confianza. Lo marcado **[fase 3]** no se implementa ahora, pero el formato deja lugar para que no haya que romper la versión.

Objetivo de este documento: que otra implementación, leyendo solo esto, pueda sumar un nodo a la misma red (ADR 0007).

## 1. Transporte
- **rust-libp2p** (stack cerrado, ADR 0003): TCP + Noise (cifrado y autenticación con la clave del nodo) + Yamux. QUIC queda para después.
- Un único protocolo de aplicación: **`/dei/pipeline/0`** sobre streams de libp2p. El número es la versión mayor (sección 8).
- Cada mensaje viaja como **un cuadro**: longitud (varint sin signo, LEB128) + cuerpo en **CBOR** (RFC 8949). Los datos de tensores van como CBOR *byte string*, sin conversión.
- Todos los números de los tensores son **little-endian**.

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
| `siguiente?` | PeerId | a quién manda sus activaciones (falta en el último) |
| `contexto_max` | entero | tokens máximos por sesión (dimensiona la caché KV) |

**`bloque_listo`** (nodo → coordinador): `{desde, hasta, bytes_cargados, ms_carga}` o **`error`**.
El nodo verifica el sha256 del GGUF antes de cargar. Si no lo tiene, responde `error` con `codigo = "sin_modelo"` (fase 1: el usuario copia el archivo; [fase 3] transferencia de pesos).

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
| `paso` | entero | número de paso de la sesión (para detectar desorden y duplicados) |
| `posicion` | entero | posición del primer token en la secuencia |
| `n_tokens` | entero | 1 en generación; > 1 en el prefill (lotes de hasta 512) |
| `dim` | entero | `hidden_size` del modelo |
| `formato` | texto | `"f32"` (fase 1) o `"f16"` |
| `datos` | bytes | `n_tokens × dim` valores, little-endian, fila por token |

**`token`** (último → coordinador → terminal): `{sesion, paso, id}`. En el prefill solo viaja el token que sigue al último del prompt.

**El ciclo por token** con N nodos es un anillo: primer nodo → … → último → primer nodo (más un tramo a la terminal si está aparte). Son N tramos de ida por token, en vez de los ~1,9 viajes de ida y vuelta por token que midió el RPC de llama.cpp en T0.8j más el retorno de los logits.

Tamaño por tramo con Qwen3-30B-A3B en generación: 2048 × 4 B = **8 KiB** de activaciones; el regreso, **4 B** de id.

### 5.5 Salud
**`latido`** (cada nodo → coordinador, cada `latido_ms`): `{carga?, ram_libre_bytes?}`.
Si el coordinador no recibe nada de un nodo en 3 × `latido_ms`, lo da por caído: fase 1 aborta la sesión y lo informa. [fase 3] Retomar con otro nodo (módulo 04).

**`error`** (cualquiera): `{codigo, detalle}`. Códigos v0: `sin_modelo`, `hash_distinto`, `sin_ram`, `sesion_desconocida`, `paso_fuera_de_orden`, `version`, `interno`.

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
- En `hola`, si las versiones mayores no coinciden, se responde `error` con `codigo = "version"` y se cierra.

## 9. Fuera de la versión 0
Expertos repartidos dentro de una capa (modo LAN), especulación en pipeline, transferencia de pesos entre nodos, privacidad (relay), créditos.
