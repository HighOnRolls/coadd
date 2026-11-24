# Sesión única de mediciones (T0.8f)

Un solo script, `scripts/sesion-unica.ps1`, hace en una sesión todas las mediciones pendientes de T0.7 a T0.8e en las dos PC. Un comando por máquina, los dos como administrador. Rutas de este documento con `/` salvo en comandos de Windows.

**Estado de la prueba:** probado de punta a punta solo con `-Seco -SinAdmin` en la principal contra localhost (ver `docs/reportes/T0.8f.md`). Lo que necesita administrador (reglas de firewall, suspensión, comparticiones, `net use` con `dei-lector`) se probó en una mini-prueba con admin (ver al final de este documento); el `-Preparar` real por Wi-Fi y M9 con cable real siguen sin probarse.

## Antes de la sesión (una vez)

### En la principal (192.168.1.85), PowerShell como administrador

```powershell
powershell -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-unica.ps1 -Rol Principal -Preparar
```

Crea la carpeta `D:/dev/dei-resultados`, la comparte como `dei-resultados` con escritura **solo** para `dei-lector` (permiso de compartida y NTFS), comprueba que estén los binarios, OLMoE, Qwen y iperf3 (con sus SHA256) y copia el script a `D:/dev/llama-rpc/bin/` para que MELINA lo vea por `dei-bin`.

`iperf3` va en `D:/dev/llama-rpc/bin/iperf3/` (`iperf3.exe` + `cygwin1.dll`). El script **se niega a ejecutarlo** si los SHA256 no coinciden con los de `THIRD_PARTY.md`, en las dos máquinas.

### En MELINA (192.168.1.166), PowerShell como administrador

Traer el script (la clave de `dei-lector` la tipeás vos; no se guarda):

```powershell
net use \\192.168.1.85\dei-bin /user:DESKTOP-3HOB43F\dei-lector *
New-Item -ItemType Directory -Force C:\dei-nodo | Out-Null
Copy-Item \\192.168.1.85\dei-bin\sesion-unica.ps1 C:\dei-nodo\
net use \\192.168.1.85\dei-bin /delete
```

Preparar (sin vigilancia; pide la clave una sola vez al empezar):

```powershell
powershell -ExecutionPolicy Bypass -File C:\dei-nodo\sesion-unica.ps1 -Rol Nodo -Preparar
```

- Comprueba **≥ 28 GB libres en C:**. Si no: `🛑 Solo hay X GB libres en C:` y no copia nada.
- Copia binarios (incluido iperf3), OLMoE y Qwen a `C:/dei-nodo`, verifica SHA256 (Qwen contra el publicado `0d003f66…01aa8f5`) y anota los **MB/s sostenidos** de cada copia en `C:/dei-nodo/preparacion.json`: sirve para contrastar con iperf3 (M5).
- Tiempo estimado: 20–40 min (23 GB por Wi-Fi + hash). Es idempotente: si se corta, se vuelve a correr.

## La sesión

Antes: MELINA enchufada, programas pesados cerrados en las dos PC, **no cambiar el ahorro de energía del Wi-Fi** (M8 solo lo lee). Arrancar **MELINA primero** y la principal enseguida (hay margen: la principal espera hasta 90 min a que el nodo abra el puerto RPC).

MELINA (PowerShell como administrador):

```powershell
powershell -ExecutionPolicy Bypass -File C:\dei-nodo\sesion-unica.ps1 -Rol Nodo
```

Principal (PowerShell como administrador):

```powershell
powershell -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-unica.ps1 -Rol Principal
```

Corridas largas (> 10 min, CLAUDE.md): lanzarlas con `Start-Process` como proceso independiente y mirar el log con chequeos cortos. Al empezar, cada rol imprime su tiempo estimado; al terminar, un resumen de una pantalla con ✅/❌ por medición.

### Tiempo estimado

| Máquina | Pasos | Estimado |
|---|---|---|
| MELINA | M8 1 min, M1 (Qwen local) 15–25 min, M7 4 min, luego espera pasiva hasta el fin de la principal | 20–30 min activos + espera |
| Principal | lote512 4 min, espera al nodo, ping200 1 min, calentamiento 1 min, M3 4 min, M3p 4 min, M4 4 min, M2 20–30 min, M5 4 min, M9 25 min (solo si hay cable), ping largo 10 min | 55–65 min (80–90 con M9) desde que el nodo abre el puerto |
| Total de la sesión | | **≈ 1 h 45 – 2 h 15** con las dos PC |

Son estimaciones por tipo de tarea, no mediciones: M1 y M2 dependen del disco de MELINA y del Wi-Fi.

### Qué hace cada paso

**MELINA (`-Rol Nodo`)**

| Paso | Qué hace |
|---|---|
| (inicio) | Conecta a `//192.168.1.85/dei-resultados` como `dei-lector`, guarda en `estado.json` la suspensión original, borra restos de la corrida anterior en la carpeta de intercambio, prueba el muestreador 10 s con una lectura sin caché (tiene que reproducir los MB/s de ese lector). |
| `m8` | **M8** inventario (solo lectura): disco de trabajo (Model, MediaType, BusType), RAM total/libre y módulos, pagefile, plan de energía, si está enchufada, ahorro del Wi-Fi, adaptadores y si hay cable con enlace activo (`cable_ip`). |
| `m1` | **M1** Qwen3-30B-A3B desde el disco interno: `llama-bench -p 64 -n 32 -r 5 -t 6`, con muestreador (bytes leídos/s, lecturas/s, bytes por lectura, cola, Available MBytes). Repetición 1 aparte (caché fría no garantizada) y mediana de las 5. |
| `m7` | **M7** `t_lote` con lotes 1,2,3,4,5,8, 5 repeticiones, contexto 0 y contexto 512 (mismo método que `lote-DESKTOP-3HOB43F.json`). |
| `qwen` | Borra la copia de Qwen (deja lugar a la caché de `rpc-server`). |
| `red` | Reglas `DEI-rpc-in`, `DEI-iperf-in`, `DEI-ping-in` (solo perfil Privado, `RemoteAddress` = IP de la principal), las de cable directo si corresponde (ver más abajo) y suspensión en CA a 0. |
| `servidor` | `ggml-rpc-server -c` (con caché) + `iperf3 -s`; muestrea RAM cada segundo. Si hay cable, escucha en `0.0.0.0` para M9. |
| `espera` | Espera `fin.flag` en la carpeta de intercambio. |
| `limpieza` | Entrega lo último, avisa con `nodo-listo.flag` y limpia (siempre, también con error o Ctrl+C). |

Cada medición se guarda **apenas termina**: CSV con `Export-Csv -Append` y JSON con campos elegidos, y se **entrega** a la principal con un manifiesto de SHA256 (`manifiesto-nodo.txt`).

**Principal (`-Rol Principal`)**

| Paso | Qué hace |
|---|---|
| (inicio) | Prueba del muestreador 10 s. |
| `lote512` | `t_lote` con 512 tokens de contexto (mientras MELINA mide en local). |
| `esperarpc` | `Test-NetConnection` al puerto RPC de MELINA en bucle, tope 90 min. |
| `ping200` | **M6a** 200 pings seguidos **sin tráfico** (timestamp por paquete). |
| `calentamiento` | Corrida **descartada** de OLMoE `-ngl 9` por RPC (`-p 16 -n 8 -r 1`), después de levantar `rpc-server` y antes de M3. La primera corrida por RPC dentro del script dio 11–12 tok/s contra 23 de las siguientes; el paso la absorbe y la anota en el log como `calentamiento DESCARTADO`. |
| `m3` | **M3** OLMoE config B, `-ngl 9`, `-p 512 -n 128 -r 5`, control del día. Reparto verificado en el log con `-v`. **Sin ningún ping en paralelo** (es el control contra T0.7 B, que se midió sin ping). |
| `m3p` | **M3p** el mismo comando que M3, **con ping caliente** (pausa de 10 ms entre paquetes, una línea por paquete en `ping-m3p.csv`, columna `tramo`). El ping arranca 5 s antes de que empiece el paso y se corta 5 s después de que termina el benchmark (duración atada al benchmark, no fija); `marcas-tramos.csv` marca cada tramo (`m3p-ping-previo`, `m3p`, `m3p-fin`, `m3p-ping-posterior`). Calcula el **costo del ping** = tg M3p ÷ tg M3 − 1 (en %) y el RTT p50/p95/máx de cada tramo. `-Desde m3p` lo acepta. |
| `m4` | **M4** OLMoE config E, `-ngl 13`; comprueba que las capas 0–3 quedan en la principal. Sin ping en paralelo. |
| `m2` | **M2** Qwen3-30B-A3B por RPC, `-ngl 25` (24 capas en cada máquina; se verifica en el log: capas 0–23 locales). Sin ping en paralelo: es la medición que valida la predicción de 6,5–9,7 tok/s. |
| `m5` | **M5** iperf3 TCP, normal y `-R`, 30 s, 3 veces cada uno. |
| `m9` | **M9** (sin ping en paralelo) si el inventario de MELINA (verificado por hash) trae `cable_ip`: ping 200, iperf3 y M2 por esa IP; si no, `sin cable`. Si esa IP es 169.254.x.x (cable directo), exige que la principal también tenga un adaptador cableado con IP 169.254 y enlace activo; si no, ❌ con el motivo. |
| `pinglargo` | **M6c** ping caliente largo, **solo, sin ningún benchmark**, al final y antes de `fin.flag`: 600 s (30 s con `-Seco`), pausa de 10 ms, `ping-largo.csv`; resume el RTT p50/p95/máx. |
| `fin` | Escribe `fin.flag`, espera `nodo-listo.flag`, **verifica el SHA256 de cada archivo del nodo contra el manifiesto** antes de usarlo, los copia a `resultados/sesion-real/nodo/` y arma el resumen. |

**Estructura del ping (T0.8g):** ninguna medición que valida una predicción corre con algo en paralelo, ni siquiera ping (regla en `CLAUDE.md`). Por eso: M2, M3, M4 y M9 corren **sin ping**; el costo del ping se mide en un paso aparte (`m3p`, que repite M3 con ping y lo compara contra M3); el ping caliente largo corre **solo** al final (`pinglargo`); y los 200 seguidos **sin pausa** (`ping200`, M6a) son una medición aislada, sin ningún benchmark, igual que el `calentamiento`. M5 (iperf3) va después de los benchmarks para que saturar el enlace no los contamine. El resumen de cada rol trae la línea `costo-ping` (tg M3p ÷ tg M3 − 1, en %) y una línea de RTT por tramo (`M6b` y `M6c`).

**Origen y qué esperar del costo:** en T0.8f, en seco, el ping con pausa de 10 ms en paralelo bajó el tg ~16 % dentro del script (M3 y M2 ~19,2 tok/s contra 22,7–23,6 sin ping), aunque aislado con 6 ms había bajado solo −1,3 %. En seco el `rpc-server` comparte los 4 núcleos con la principal; en la sesión real (dos PC) se espera un costo mucho menor (≥ −3 %). Si `costo-ping` da peor que −10 % en la sesión real, el ping bajo carga sale de las sesiones futuras.

## Cable directo entre las dos PC (sin DHCP, 169.254.x.x)

**Cable al router (IP que no es 169.254, red Privada):** M9 usa las IPs de cable de las dos máquinas con las **reglas normales** (Private): `DEI-rpc-in`, `DEI-iperf-in` y `DEI-ping-in` admiten como `RemoteAddress` tanto la IP de Wi-Fi como la IP de cable de la principal (que publica en `principal-cable.json`). No se crean reglas `-cable`. Si la principal no tiene cable, M9 corre con la principal por Wi-Fi y el nodo por cable, y lo dice en el detalle (`ruta:`). Probado solo simulando el inventario y el archivo de la principal con `-SinAdmin`: el log anota las tres reglas con `-RemoteAddress 127.0.0.1,192.168.1.60`.

**Cable directo sin DHCP (APIPA):** Windows asigna 169.254.x.x y esa red queda en perfil **Público**, donde las reglas `DEI-*` de solo Privado no aplican. **Solo en este caso** se crean las reglas `-cable`. El script lo maneja así:

1. **M8** detecta un adaptador cableado (802.3) con enlace activo e IPv4 (`cable_ip`, `cable_apipa` en `inventario-nodo.json`). Con `cable_ip` el `rpc-server` escucha en `0.0.0.0` (además de la IP del Wi-Fi).
2. La **principal** publica su propia IP de cable en `principal-cable.json` (carpeta de intercambio) mientras espera el puerto RPC.
3. Si el cable del nodo es APIPA, el paso `red` espera hasta 5 min ese archivo y crea `DEI-rpc-in-cable`, `DEI-iperf-in-cable` y `DEI-ping-in-cable` para los perfiles **Público y Privado**, limitadas con `-RemoteAddress` a la IP 169.254 de la principal. `-Limpiar` las borra (todas empiezan con `DEI-`). Con `-SinAdmin` solo se anotan en `comandos-sinadmin.log`.
4. **M9** usa la IP de cable del nodo como destino (ping, iperf3 y M2).

**Sin probar con cable real:** en esta PC el Ethernet está desconectado. Solo se probó la detección (devuelve nada) y que `-SinAdmin` anota los tres comandos; la creación real de las reglas y que `-Profile Public,Private` se acepte como arreglo necesitan administrador.

### Dónde queda todo

- Principal: `D:/dev/dei/resultados/sesion-real/` (sin commitear; `resultados/` está en `.gitignore`): `resumen-principal.csv`, un `.json` y un `-disco.csv` por medición, `ping-200.csv`, `ping-m3p.csv`, `ping-largo.csv`, `marcas-tramos.csv`, y `nodo/` con lo de MELINA ya verificado.
- Intercambio: `D:/dev/dei-resultados/real/` (lo escribe MELINA; fin.flag y nodo-listo.flag).
- MELINA: `C:/dei-nodo/res-real/` hasta que la principal confirma la entrega; la limpieza **no** borra esa carpeta si falta la entrega.

## Reanudar y limpiar

- `-Desde <paso>` retoma desde ese paso (los anteriores se dan por hechos). Pasos de Nodo: `m8 m1 m7 qwen red servidor espera limpieza`; de Principal: `lote512 esperarpc ping200 calentamiento m3 m3p m4 m2 m5 m9 extra pinglargo fin`. Ctrl+C: la limpieza corre (probado en el rol Nodo). Un fallo se registra (❌) y sigue la siguiente medición.
- `-Limpiar` es idempotente: mata `ggml-rpc-server` e `iperf3`, borra las reglas `DEI-*`, restaura la suspensión en CA (el valor guardado en `estado.json`; si no hay y está en 0, la pone en 60 min), suelta las conexiones `net use`, borra la caché de `rpc-server` si la creó la sesión y borra `C:/dei-nodo`. Si hay resultados sin entregar, conserva esa carpeta y lo dice.

```powershell
powershell -ExecutionPolicy Bypass -File C:\dei-nodo\sesion-unica.ps1 -Rol Nodo -Limpiar
```

- La carpeta compartida `dei-resultados` **no** se borra sola (MELINA todavía puede estar entregando). Cuando termine todo: `Remove-SmbShare -Name dei-resultados -Force`.

## Prueba en seco (`-Seco`, y `-SinAdmin` solo con `-Seco`)

`-Seco`: 1 repetición, `-p 16 -n 8`, ping caliente largo 30 s, iperf3 5 s, OLMoE en lugar de Qwen en todo lo que usa `rpc-server`. La preparación copia binarios y OLMoE (no Qwen) a `D:/dei-seco` y reporta el chequeo de 28 GB sobre C: sin bloquear. Paso extra `extra`: Qwen desde D: (`-p 0 -n 16 -r 1`) con el muestreador, solo en la fase de generación (desde la línea `sched_reserve: reserving` del log de `-v`).

`-SinExtra` (solo con `-Seco`): salta el paso `extra`, que tarda ~25 min y deja la RAM casi agotada.

En seco, arrancar la principal **~25 s después** del nodo: las dos pruebas de muestreador de 10 s leen el mismo disco y, si coinciden, el muestreador ve la suma y la prueba da ❌ (pasó en una corrida). El ping caliente lleva pausa de 10 ms en seco y en real (contra localhost sin pausa gira un núcleo entero y baja M3 un 21 %).

`-SinAdmin`: salta reglas de firewall, `powercfg`, `New-SmbShare`/`icacls` y `net use`, y escribe el comando exacto que habría corrido en `comandos-sinadmin.log`. Sin comparticiones, el nodo escribe en la carpeta local de intercambio.

```powershell
powershell -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-unica.ps1 -Rol Principal -Preparar -Seco -SinAdmin -IpNodo 127.0.0.1 -IpPrincipal 127.0.0.1
powershell -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-unica.ps1 -Rol Nodo -Preparar -Seco -SinAdmin -IpNodo 127.0.0.1 -IpPrincipal 127.0.0.1
# después, dos procesos independientes (Start-Process, ocultos, con log):
... -Rol Nodo      -Seco -SinAdmin -IpNodo 127.0.0.1 -IpPrincipal 127.0.0.1 -Hilos 4
... -Rol Principal -Seco -SinAdmin -IpNodo 127.0.0.1 -IpPrincipal 127.0.0.1 -Hilos 4
```

**Mini-prueba con administrador (2026-11-23, sobre `main` en `727c897`):** probado en la principal contra `127.0.0.1`, con la clave de `dei-lector` tipeada en la consola elevada: reglas `DEI-*` normales (Private, `RemoteAddress` = IP de la principal) y `-cable` (`Public,Private`, `RemoteAddress` = una IP 169.254 de prueba) y su limpieza; suspensión a 0 y restauración; `New-SmbShare dei-resultados` con escritura solo para `dei-lector`; `net use` y escritura como `dei-lector` vía `\\127.0.0.1` (Windows lo permite desde la misma PC); `dei-bin` de solo lectura para `dei-lector`; Ctrl+C en el rol Principal (el `finally` imprime el resumen, no queda `llama-bench` y el CSV del ping se suelta); `-Limpiar` suelto idempotente; reglas, suspensión, recursos compartidos, procesos, `net use`, `icacls` y carpetas quedaron igual que antes. **Dos cosas a tener en cuenta:** (1) `-Limpiar` y la limpieza del nodo borran **todas** las reglas `DEI-*`, también las que no creó la sesión (en la principal se llevó una `DEI-ping-in` preexistente de T0.7); (2) la NTFS de `D:/dev/dei-resultados` hereda de `D:/` que cualquier usuario autenticado puede modificar: la restricción a `dei-lector` está en el permiso del recurso compartido, no en NTFS. **Sin probar:** `-Preparar` real del nodo por Wi-Fi a `192.168.1.85`, M9 con un cable real y una sesión real con MELINA.
