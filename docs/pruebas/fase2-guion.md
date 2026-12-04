# Guion de la fase 2: PC + MELINA (celular) + servidor Hetzner (T2.8)

Quién hace qué: **Opus** corre todos los comandos; 👤 = paso del usuario (cosas de hardware, cuentas, router, doble clic).
Todo lo de `scripts/fase2/` está probado en seco (Qwen3-0.6B, todo en la PC, ver `docs/reportes/T2.8.md`); **contra MELINA y el servidor real no se probó nada**.
Variables de este guion: `$IP_PUB` = IP pública de la casa, `$IP_LAN` = IP de la PC en la Wi-Fi, `$SRV` = `root@<IP del servidor>` (o el usuario que dé Hetzner), `$CLAVE_SRV` = clave SSH del servidor, `$T` = `D:\dev\tmp\f2`.

## Armado
- Coordinador + relay: PC, Wi-Fi de casa, relay en TCP 4001 (puerto abierto en el router solo durante la prueba).
- MELINA: punto de acceso del celular, entra por el relay. Nadie la maneja por SSH ese día.
- Servidor Hetzner (x86_64, 8 vCPU, 16 GB, Ubuntu 24.04): entra por el relay. Opus lo maneja por SSH.
- Modelo Qwen3-30B-A3B Q6_K (48 capas). Principal: PC 0–17 · MELINA 18–35 · servidor 36–47. Respaldo `sin-servidor`: PC 0–17 · MELINA 18–47. Respaldo `sin-melina`: PC 0–17 · servidor 18–47. La PC no cambia de bloque en ningún caso.
- Modelo (misma fuente que usa la PC): `https://huggingface.co/Qwen/Qwen3-30B-A3B-GGUF/resolve/main/Qwen3-30B-A3B-Q6_K.gguf`, 25 092 531 712 bytes, sha256 `0c1754eaf4514d9cb6aaf1a6a2c15cd496d56b8413843b2ea9328f215a5eb8ff` (coincide con el `oid` LFS de la API de Hugging Face).

## Viernes a la noche (MELINA en casa, en la Wi-Fi)
1. 👤 Crear el servidor en Hetzner (Ubuntu 24.04, 8 vCPU / 16 GB, con clave SSH pública de la PC) y pasarle a Opus IP y usuario. *Es un costo: lo aprueba el usuario; el servidor se borra el domingo (ver "Cierre").*
2. Opus: compilar `dei` de main en la PC (`cargo build --release -p dei-cli`), anotar `sha256` de `dei.exe`.
3. Opus: subir el kit al servidor y dejarlo listo (descarga 25 GB, compila, corta; reanuda si se corta, se puede repetir):
   `powershell -ExecutionPolicy Bypass -File scripts\fase2\subir-al-servidor.ps1 -Servidor $SRV -Clave $CLAVE_SRV`
   Al final imprime el PeerId del servidor; quedan `~/dei-fase2/peer_id.txt` y `~/dei-fase2/bloques.sha256`. Traerlos:
   `scp -i $CLAVE_SRV ${SRV}:dei-fase2/peer_id.txt ${SRV}:dei-fase2/bloques.sha256 $T\`
4. Opus: arrancar el relay en la PC para fijar su PeerId (la clave queda fija): `dei relay --escuchar /ip4/0.0.0.0/tcp/4001 --clave $T\relay.key --max-circuito-bytes 1099511627776 --max-circuito-seg 86400 --max-circuitos 64 --max-circuitos-por-par 16` y leer `escuchando en .../p2p/<id>`; cortar el relay. Dos direcciones del mismo relay:
   - **para el coordinador (plan):** `/ip4/$IP_LAN/tcp/4001/p2p/<id>` (desde adentro de la casa la IP pública puede no andar por hairpin NAT);
   - **para MELINA y el servidor:** `/ip4/$IP_PUB/tcp/4001/p2p/<id>`.
5. Opus: instalar el kit en MELINA (por SSH o desde MELINA; copia `dei.exe`, deja `DEI-unirme.bat` en el escritorio, corta `q6-18-35` desde el Q6 que ya tiene, lee el PeerId, escribe sha256; Get-FileHash de 12 GB tarda unos minutos):
   `powershell -ExecutionPolicy Bypass -File scripts\fase2\instalar-en-melina.ps1 -Relay <relay IP pública> -DeiExe <ruta a dei.exe> -ShaDei <sha256>` (copiar antes los scripts y `dei.exe` a MELINA).
   Traer `C:\Users\dei\dei-nodo\fase2\peer_id.txt` y `sha256.txt` a `$T`.
6. Opus: completar el plan y verificarlo:
   `powershell -ExecutionPolicy Bypass -File scripts\fase2\completar-plan.ps1 -Relay <relay IP LAN> -PeerMelina <id> -PeerServidor <id> -HomeServidor /root -ShaMelina $T\sha256.txt -ShaServidor $T\bloques.sha256 -Salida $T\plan.toml`
   `python -I scripts\fase2\ensayo-fase2.py verificar-plan --plan $T\plan.toml`
   (el sha256 de `q6-18-47` del servidor debe ser `6156304e…`, igual que el de MELINA; si no, `completar-plan` avisa).
7. Opus: comprobar que el bloque de la PC está (`D:\dev\modelos\bloques\qwen6-0-17-sc.gguf`) y que `dei.exe` de la PC es el de main.

## Sábado
1. 👤 Abrir en el router el TCP 4001 hacia la IP de la PC (solo para la prueba). Opus lo anota con la hora.
2. 👤 Encender el punto de acceso del celular y conectar MELINA a él (MELINA fuera de la Wi-Fi de casa, **no** en la misma red que la PC).
3. Opus: arrancar el relay en la PC (proceso independiente, `Start-Process`): `dei relay --escuchar /ip4/0.0.0.0/tcp/4001 --clave $T\relay.key --max-circuito-bytes 1099511627776 --max-circuito-seg 86400 --max-circuitos 64 --max-circuitos-por-par 16` y comprobar desde el servidor que lo alcanza: `ssh ... "timeout 5 bash -c '</dev/tcp/$IP_PUB/4001' && echo ABIERTO"`.
4. Opus: arrancar el nodo del servidor: `ssh -i $CLAVE_SRV $SRV "bash ~/dei-fase2/servidor-nodo.sh '<relay IP pública>'"` → debe imprimir `LISTO`. (Desde T2.14 `ensayo-fase2.py` detecta si ya está vivo y no lo relanza.)
5. 👤 En MELINA: doble clic en `C:\DEI\DEI-unirme.bat` (queda una ventana negra abierta; no cerrarla).
6. Opus: ver el log del relay (`escuchando`/reservas de los dos pares). Si MELINA no aparece en 2 min, avisar al usuario (no se maneja por SSH); plan B: la prueba corre en 2 nodos con el respaldo `sin-melina` y se anota.
7. Opus: correr el ensayo (nada en paralelo; ni ping). Es un solo comando; guarda todo en `$T`:
   `python -I scripts\fase2\ensayo-fase2.py --modo real --plan $T\plan.toml --crudos $T\crudos --ssh-destino $SRV --ssh-clave $CLAVE_SRV --relay '<relay IP pública>' --hilos <los de T1.4c> todo`
   Incluye: prueba de 10 s del muestreador de RAM; arranque de `servir` (espera `/health`, hasta 15 min por el calentamiento); (a) 20 respuestas seguidas de 256 tokens greedy; (b) muerto ×3 del servidor; (c) congelado ×3 (`kill -STOP` 60 s y `kill -CONT`, desprendido en el servidor); `nulo` (arranque en frío de `servir`); y escribe `tabla.md`.
   Se puede correr por partes: `respuestas`, `muerto`, `congelado`, `nulo`, `tabla`. Si una falla dos veces seguidas por la misma causa: parar y reportar.
8. Opus: copiar los logs del servidor (`~/dei-fase2/nodo.log`) a `$T\crudos\logs` y comparar la tabla con las predicciones (ver abajo).

## Domingo
- Repetir lo que haya fallado o quedado a medias (mismo comando, otra carpeta de crudos). Si hay tiempo: el mismo ensayo con el servidor fuera (`sin-servidor`) para tener el 2 nodos de referencia.
- 👤 Si MELINA se desconectó del punto de acceso, volver a hacer doble clic (el `.bat` reintenta solo si el proceso muere; si cambió la IP del celular no hay problema: sale por el relay).

## Predicciones (Opus, registradas antes de medir)
| qué | predicción | rango |
|---|---|---|
| 3 nodos, 3 redes, Q6 | 3 tok/s, 20/20 sin error | 2–4,5 tok/s |
| proceso muerto (servidor) | pausa 8 s | 3–20 s |
| congelado 60 s | pausa 18 s | 12–30 s |
| **nulo** | pausa = arranque en frío de `servir` con este plan (se mide con la parte `nulo`) | |

La tabla compara cada predicción **y** el nulo contra lo medido (error absoluto en la misma tabla). Si el modelo no le gana al nulo, pasar el rango no cuenta como validación.

### Predicciones A3 (Opus, 4/12, antes de medir; MELINA en el punto de acceso del celular)
| qué | predicción | rango |
|---|---|---|
| 3 nodos, 3 redes, Q6, 20 respuestas | 3,8 tok/s, 20/20 | 3,0–4,6 |
| mayor silencio normal | 1,5 s | ≤ 3 s |
| proceso muerto (servidor) | 10 s | 5–20 s |
| congelado 60 s | 22 s | 15–30 s |
| nulo | arranque en frío de `servir` (se mide) | |
Razón: T2.9 dio 4,73 con MELINA en la LAN del relay; el celular agrega ~50 ms por token (dos cruces del enlace del celular por token: 211 → ~260 ms).

## Cierre (todo, en este orden)
1. Opus: `servidor-parar.sh` en el servidor y matar el relay y `servir` de la PC; confirmar 0 procesos `dei` en la PC (`Get-Process dei*`) y 0 en el servidor (`pgrep -x dei`).
2. 👤 Cerrar la ventana de `DEI-unirme.bat` en MELINA y apagar el punto de acceso.
3. 👤 **Cerrar el puerto TCP 4001 en el router.** Opus lo confirma desde afuera (el servidor intenta conectarse y debe fallar) **antes** de borrar el servidor.
4. Opus: traer de vuelta los logs y archivos del servidor (`nodo.log`, `preparar.log`, `bloques.sha256`) a `$T\crudos`.
5. 👤 **Borrar el servidor en Hetzner** (consola de Hetzner; el costo corre mientras exista, aunque esté apagado). Opus verifica que ya no responde a SSH.
6. Opus: borrar `$T\relay.key` y las claves del ensayo si ya no se usan; dejar `DEI-unirme.bat` y `C:\Users\dei\dei-nodo\fase2` en MELINA hasta que el usuario diga (los bloques ocupan ~12 GB).
7. Opus: commitear los crudos y el reporte (sin modelos ni claves).
