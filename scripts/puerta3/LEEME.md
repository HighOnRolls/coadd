# Kit de la prueba de la puerta 3 (T3.14)

Todo lo que hace falta para la etapa 1 (probar a mano) está en esta carpeta. Los scripts se corren con
doble clic en el archivo o con `powershell -NoProfile -ExecutionPolicy Bypass -File <script>`.

## Qué hace cada archivo

| Archivo | Para qué |
|---|---|
| `DEI-0.0.0-windows.zip` | Lo que se le da al probador: `dei.exe`, `dei-app.exe`, la guía. Armado con `scripts/empaquetar-app.ps1` desde la rama `t/3.14-verificar-puerta3` (mismo código que `main`). |
| `arrancar-anfitrion.ps1` | Descomprime el zip en `app-anfitrion\`, detecta la IP de la LAN y arranca el anfitrión (`dei red crear`: relay + coordinador). El modelo lo bajan los nodos de Hugging Face (la invitación exige `https://`; `http` solo se acepta hacia `127.0.0.1`), así que el probador necesita internet. Escribe `invitacion.txt` y `pids.txt`. |
| `parar.ps1` | Mata **solo** los PIDs de `pids.txt` (verifica el nombre del proceso antes). Corré esto al terminar. |
| `segunda-app.ps1` | Abre una segunda copia de `dei-app` (puerto 8141) para ver "En reserva". |
| `sumar-nodo.ps1` | Coadd un nodo extra de esta misma PC (sin página). Solo si hace falta un nodo más para pruebas. |
| `vhd-chico.txt` / `quitar-vhd-chico.txt` | Disco virtual de 100 MB para el aviso de disco (ver abajo). |

Puertos (de la spec): relay 4175, API del anfitrión 4177 (solo 127.0.0.1), páginas de `dei-app` 8140 y 8141.
Modelo: Qwen3-0.6B-Q8_0 (copia en `D:\dev\modelos\` para el anfitrión; los nodos lo bajan de Hugging Face). El anfitrión **declara poca RAM libre (0,3 GB)** en su `equipo.json` para que el
modelo (0,47 GB) no quepa solo y haga falta un nodo; no usa `--tope-ram-gb` (con un tope menor que ~0,7 GB el runtime ni carga el bloque).

## Una sola vez, como administrador (los dos son opcionales según qué se pruebe)

1. **Firewall de entrada** (sin esto, ningún otro equipo ni el Sandbox puede entrar a la PC; la PC en la misma máquina sí):
   ```
   New-NetFirewallRule -DisplayName "DEI prueba puerta 3" -Direction Inbound -Protocol TCP -LocalPort 4175 -Action Allow -Profile Private,Public
   ```
   Para sacarla después: `Remove-NetFirewallRule -DisplayName "DEI prueba puerta 3"`.
2. **Disco chico para el aviso de disco** (crea `chico.vhd` de 100 MB y lo monta como `R:`):
   ```
   diskpart /s D:\dev\dei-resultados\kit-puerta3\vhd-chico.txt
   ```
   Para sacarlo: `diskpart /s D:\dev\dei-resultados\kit-puerta3\quitar-vhd-chico.txt`. Si no querés usar administrador:
   un pendrive casi lleno (menos de ~0,4 GB libres) sirve igual; usá su letra en lugar de `R:`.

## Etapa 1, en orden

1. **Disco insuficiente.** Con el volumen chico montado (`R:`), abrir `dei-app.exe --carpeta R:\dei-datos` (desde una consola en la
   carpeta donde descomprimiste el zip; el doble clic usa `%LOCALAPPDATA%\DEI`, que tiene espacio). Antes hay que tener el anfitrión
   andando (paso 2) para tener un código. Pegar el código: debería aparecer **"No alcanza el disco: el bloque puede ocupar
   hasta X GB y hay Y GB libres en R:\dei-datos…"** y, al tocar Unirme, el error 507 sin lanzar nada. Cerrar esa app.
2. **Anfitrión.** Doble clic en `arrancar-anfitrion.ps1`. Tarda unos segundos (lee el modelo una vez). Al final imprime la IP de la
   LAN y el código; queda también en `invitacion.txt`. Si imprime el AVISO de firewall, otros equipos no podrán unirse hasta correr el
   comando del punto 1.
3. **Bloque y Descarga.** Abrir `dei-app.exe` (doble clic, carpeta por defecto), pegar el código, **Unirme**. Esperado: el aviso de
   disco dice que alcanza; la fila **Descarga** muestra "X GB bajados de Y GB" mientras baja; después la fila **Bloque** pasa a
   `capas 14–27` (o las que toquen) y el Log dice `listo: bloque X..=Y en su lugar; sirviendo`.
4. **En reserva.** Con el paso 3 terminado, doble clic en `segunda-app.ps1` (abre otra página en el puerto 8141). Pegar el mismo
   código y **Unirme**. Esperado: **"En reserva: la red no necesita tu equipo por ahora."**; el nodo queda conectado.
5. **Salir.** En la página de la primera app (8140), sección **Salir** → **Salir** → aceptar "¿Seguro?". Esperado: la página dice
   "Listo: DEI se cerró…", `dei-app.exe` y su `dei.exe` desaparecen del Administrador de tareas, y en `logs\anfitrion.err.log` aparece
   `nodo <id> caido (ConexionCerrada)`.
6. **Terminar.** Doble clic en `parar.ps1`. Si se usó el firewall o el disco chico, sacarlos con los comandos de arriba.

## Windows Sandbox (revisión de `scripts/sandbox/dei-prueba.wsb`)

- En esta PC el Sandbox **no está instalado**: no existe `C:\Windows\System32\WindowsSandbox.exe`. Para activarlo (administrador, y
  reiniciar): `Enable-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM -All`.
- El `.wsb` deja `<Networking>Enable</Networking>`: red por defecto (NAT de Hyper-V). Desde adentro se llega a `192.168.1.85`
  (la PC es un destino más de esa NAT), **pero** la conexión entra a la PC por la interfaz virtual del Sandbox y el firewall la trata
  como entrada: hace falta la regla del punto 1 (puerto 4175). Sin la regla, el Sandbox no alcanza `192.168.1.85:4175`.
  (Hipótesis, sin probar: no se pudo abrir el Sandbox en esta tarea.)
- El zip que monta el `.wsb` es `D:\dev\dei-resultados\zip\DEI-0.0.0-windows.zip`; esta tarea lo regeneró con el mismo código.
  Dentro del Sandbox el código se pega en `dei-app.exe` y la IP de la invitación ya es la de la LAN.
