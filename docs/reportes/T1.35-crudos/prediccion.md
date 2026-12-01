# T1.35 — predicciones registradas antes de medir

**Opus (en la spec):** el prefetch con `ReadFile` llena la caché del sistema y no el working set del proceso, y MELINA vive sin RAM libre: **<= +5 % o empeora** con M alto; mejora > 10 % = señal fuerte.
**Nulos:** A "repartido = MELINA sola"; B "prefetch = sin prefetch (M=0)".

**Sonnet (mis números):**
- A, misma sesión: repartido Q6 7,0 tok/s (6,6–7,3); MELINA sola, mejor herramienta 5,3 (5,0–5,5); puerta = 7,0 / 5,3 = **1,32×** (1,2–1,45×).
- B, gpt-oss repartido, M=0: 1,30 tok/s (1,15–1,40). M=8 y M=16: entre -5 % y +5 % respecto de M=0 (indistinguible del ruido). M=32: -15 % a 0 % (compite con el decode por disco y RAM).
- Fallos de página del nodo: no bajan de forma apreciable con M (< 10 %); `read_bytes` del nodo (ReadFile = prefetch) crece con M.
- Registro de tareas de prefetch: el nodo no imprime las estadísticas (se mata con Stop-Process); el proxy es `read_bytes`.
