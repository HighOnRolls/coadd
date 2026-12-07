# K1 — Kit para la prueba por internet con Franco (cierre formal de la puerta 3)

**Modelo: Sonnet 5.5. Tope: 2 h. Hora de corte: 05:30.** Solo la PC; MELINA NO se usa. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos: 4175 (relay), 4176 (directo), 4177 (API); para pruebas locales extra, 4185–4189 / 8166–8169.

## Contexto (hecho, verificado por Opus el 7/12 20:00)
- IP pública de la casa: **203.0.113.10** (sin CGNAT). Router WOO GN630VE con reenvío TCP 4175 y 4176 → **192.168.1.85** (la PC, por Wi-Fi, IP sin reservar). Con un relay escuchando en 4175, portchecker.io lo dio **abierto** desde internet. DuckDNS no está configurado (no hay token en la PC): **usar la IP directa** (`/ip4/203.0.113.10/tcp/4175/p2p/<PeerId>`).
- Kit existente: `scripts/puerta3/` (`arrancar-anfitrion.ps1`, `sumar-nodo.ps1`, `parar.ps1`, `LEEME.md`). Hoy arma la invitación para la LAN y con Qwen3-0.6B.
- Identidad del relay ya creada: `D:\dev\dei-resultados\relay-pc\relay.key` (PeerId `12D3KooWQDNmD9nARvDJT9iB2f7QD7o2AYuCVdChLCZTUF6Fu3Wd`). Reutilizarla para que el PeerId no cambie.
- App para Franco: `dei-escritorio` (T4.1), `scripts/empaquetar-escritorio.ps1` (recompilar `dei.exe` en release antes, en `cargo-target-par`).
- Decisión del usuario: privacidad nivel A (aviso honesto). Franco vive a ~8.000 km: esperar latencia de 150–300 ms.

## Qué hacer
1. **Anfitrión por internet:** agregar a `arrancar-anfitrion.ps1` un parámetro `-IpPublica` (y `-ClaveRelay`) para que la invitación lleve la dirección pública del relay (y la directa `/ip4/<IpPublica>/tcp/4176` si el formato lo admite), y que el relay arranque **con `--clave-red`** de la red creada. Sin `-IpPublica` se comporta como hoy (no romper la puerta 3 local). Antes de arrancar, el script comprueba que la IP LAN de la PC siga siendo 192.168.1.85; si cambió, avisa con un texto claro (hay que editar las reglas del router).
2. **Modelo de la prueba:** Qwen3-30B-A3B Q6_K (`D:\dev\modelos\Qwen3-30B-A3B-Q6_K.gguf`, el número vigente: 7,40 tok/s PC+MELINA). Encontrar la URL https de Hugging Face del **mismo archivo** (comparar tamaño y, si se puede sin bajarlo entero, el hash/ETag) para la invitación. Reparto: anfitrión (PC) + Franco; el bloque de Franco según su RAM (la app mide y elige; documentar qué pasa si tiene 8, 16 o 32 GB). Si con un nodo a 8.000 km el reparto de 2 nodos no entra o es absurdo, proponerlo en el reporte (por ejemplo, un modelo más chico) y armar el kit igual con el Q6.
3. **Prueba local del camino público (sin Franco):** arrancar el anfitrión con `-IpPublica 203.0.113.10` y Qwen3-0.6B (rápido); con el relay corriendo, comprobar con `portchecker.io` (POST `https://portchecker.io/api/v1/query` con `{"host":"203.0.113.10","ports":[4175]}`) que 4175 esté abierto; sumar un segundo nodo local usando **la invitación pública**. Si falla por NAT loopback (el router no deja volver a la IP pública desde adentro), anotarlo y probar el mismo flujo con la dirección LAN; eso no invalida el kit. Un pedido de chat de punta a punta. Después `parar.ps1`: **no dejar el relay ni nodos corriendo**.
4. **Carpeta para Franco:** `D:\dev\dei-resultados\kit-franco\para-franco\` con el zip de `dei-escritorio` y un `LEEME-Franco.md` en español llano (≤ 1 página): qué es, qué va a pasar en su PC, cuánto disco y tiempo de bajada esperar, cómo pegar la invitación, cómo usar el modelo, cómo salir y desinstalar, y el aviso de privacidad A en 2 frases ("los otros nodos procesan partes de lo que escribís; no escribas nada que no le dirías al grupo"). La invitación NO va en la carpeta (se genera el día de la prueba).
5. **Carpeta para el usuario:** `D:\dev\dei-resultados\kit-franco\LEEME-dia-de-prueba.md`: pasos numerados para el día (comprobar IP, arrancar el anfitrión, mandar la invitación a Franco, qué mirar, qué anotar para el informe de la puerta 3, cómo parar), con los criterios de la puerta 3: responde por internet y sobrevive a la caída de un nodo a mitad de pedido (probar: Franco cierra la app a mitad de una respuesta). Y una lista de "si falla X → hacer Y" para los 5 fallos más probables.

## Terminado
- `docs/reportes/K1.md` con las cinco líneas de CLAUDE.md, la prueba del punto 3 con evidencia (crudos en `docs/reportes/K1-crudos/`), y la URL del modelo.
- Cambios de scripts commiteados con `-s`; fmt/clippy/test en verde si tocaste Rust. Sin push ni PR. Nada corriendo al terminar.

## Comando de prueba
`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\puerta3\arrancar-anfitrion.ps1 -IpPublica 203.0.113.10 -ClaveRelay D:\dev\dei-resultados\relay-pc\relay.key` + el chequeo de portchecker + `parar.ps1`.

## Predicción (Opus)
El anfitrión arranca y 4175 da abierto. El segundo nodo local por la IP pública falla por NAT loopback (el router WOO probablemente no lo soporta) y por la LAN funciona. **Nulo:** el relay con clave de red no queda accesible desde afuera.
