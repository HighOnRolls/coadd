# K8 — Aviso de actualizaciones y catálogo de modelos, firmados, desde un JSON remoto + zip para la prueba

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 16:00.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Arrancá desde `t/k7-freedoom` (si K7 paró sin terminar, desde `t/k6-conversaciones-temas-anfitrion` y anotalo). Reportá breve (5 líneas).

## Pedido del usuario
La "página intermedia" (directorio web, todavía no existe) va a **disparar actualizaciones**: algo sencillo con la versión, el enlace y `actualizar: true|false` si la versión no coincide. También va a tener las **huellas del catálogo de modelos** para actualizarlas sin tocar el programa.

## Qué hacer
1. **Formato** `suma-remoto.json` (documentado en `docs/ARQUITECTURA.md`): `{ "version": "x.y.z", "url": "<descarga del instalador/zip>", "actualizar": true|false, "notas": "...", "catalogo": [ {id, nombre, url, bytes, sha256, pcs_16gb, toks_estimado, nota, licencia} ], "firma": "<ed25519 base64 sobre el resto, serializado canónico>" }`.
2. **Firma obligatoria:** generá un par de claves ed25519 del proyecto. **La privada va a `D:\dev\dei-resultados\claves\suma-firma.key` y NUNCA al repo** (agregá un chequeo en el hook o un test que falle si aparece una clave privada en el árbol); la pública va en el código. Script `scripts/firmar-remoto.ps1` (o subcomando `dei firmar-remoto`) que firma un JSON. La app **descarta** un JSON sin firma válida.
3. **Cliente en la app:** al arrancar y cada 6 h, baja el JSON de una URL configurable (por defecto vacía = apagado; ajuste oculto en el engranaje y variable `SUMA_REMOTO_URL`). Si `version` ≠ la de la app y `actualizar` es true: aviso en la página con las notas y botón **Actualizar** que baja el archivo de `url` (con sha256 si el JSON lo trae), lo verifica y abre la carpeta/instalador; nunca ejecuta nada sin que el usuario toque el botón. Si `actualizar` es false: aviso discreto "hay una versión nueva". El catálogo remoto reemplaza al embebido (`catalogo.rs` queda como respaldo) y, con `sha256` y `bytes`, **"Crear la red" ya puede bajar el modelo** y verificarlo.
4. Prueba con un servidor HTTP local que sirva un JSON firmado (válido → aviso; firma rota → ignorado y anotado en el log; catálogo remoto → aparece en Crear red).
5. **Zip para la prueba de la tarde:** `cargo build --release -p dei-cli --bins` + `scripts\empaquetar-escritorio.ps1`; dejar el zip en `D:\dev\dei-resultados\kit-melina\` con un `LEEME.txt` de 5 líneas (qué cambió desde el 8/12).

## Terminado
fmt, clippy `-D warnings`, `cargo test --workspace` verdes; tests de firma (válida/rota/sin firma), del cliente y del chequeo de clave privada. `docs/reportes/K8.md` (5 líneas). Commits con `-s`. Sin push ni PR. Nada corriendo al terminar.

## Comando de prueba
`cargo test --workspace` + la prueba del punto 4 (comando en el reporte).
