# ADR-0023: Replanteo de las fases 2 a 4
Estado: Aceptada (usuario, 2026-12-01, chat de diseño) · Redacción: Opus · Reemplaza las fases 2–5 de la sección 7 del plan maestro v0.1
## Contexto
- La puerta 2 del plan maestro ("la precarga mejora la velocidad") quedó sin objeto: precarga y caché de expertos pasaron a proyectos aparte (ADR-0022). La recepcionista (D8) no está en el foco (ADR-0021).
- Había tres "fases 2" distintas (plan maestro, pendientes C1–C6, alfa). Queda una.
- El usuario consigue una PC prestada por un solo fin de semana: la prueba de caídas tiene que entrar ahí.
## Decisión
| Fase | Qué | Puerta |
|---|---|---|
| 1 | Cierre (ADR-0022) | A3 se hace el mismo fin de semana que la fase 2 |
| **2 · Tres redes y caídas** | 3 nodos en 3 redes distintas (Wi-Fi de casa con relay + dos puntos de acceso de celular) y recuperación si se cae un nodo que no es el coordinador | (1) 3 nodos, 3 redes: 20 respuestas seguidas sin error, tok/s absoluto publicado; (2) cae un nodo a mitad de una respuesta, sin intervención: la respuesta termina, 3 de 3, pausa anotada; (3) ninguna máquina pasa el tope de RAM de su dueño |
| **3 · Producto (cerrado)** | Unirse con invitación, clave de acceso en API y relay, reparto automático por reglas, obtener el bloque (bajar y cortar), página local, sin consola | (1) desde una máquina limpia, solo enlace + código: se une como usuario y como nodo en ≤ 15 min de trabajo, sin comandos ni ayuda (la hace el usuario, simulando a un usuario público; sesgo declarado: conoce el proyecto); (2) 20 respuestas por el relay, 3 de 3; (3) el reparto automático nunca pasa el tope de RAM y elige el ganador medido; (4) el binario del instalador sigue dando ≥ 1,10× la mejor máquina sola |
| **4 · Público** (después de cerrar las pruebas) | Tauri sobre la página local, Android como usuario, firma, repo abierto | Alguien que no conoce el proyecto la instala y la usa en ≤ 10 min de trabajo (sin contar la bajada del modelo) |

- **Recuperación (decisión técnica de Opus):** sin copiar la caché de la conversación. Si cae un nodo que no es el coordinador, se pasa a un reparto de respaldo ya medido con los nodos que quedan (por ejemplo T1.4c) y el coordinador vuelve a procesar la conversación desde el texto. La caída del coordinador no está cubierta, y se dice así.
- **Regla de fecha:** si el ensayo en casa (R4) pasa 3 de 3 antes del viernes a la noche, la fase 2 se prueba el 5–6/12; si no, el 12–13/12.
- Las optimizaciones del motor (C1–C6) salen de este camino y se retoman con datos de uso real.
- **Relay:** la PC de casa al principio (nombre DNS dinámico gratis); VPS recién al ver el producto.
## Pendiente del usuario
- **Repo público:** las instrucciones del proyecto dicen "al pasar la puerta 3"; con la numeración nueva, la lectura de Opus es "en la puerta 4". Falta confirmarlo.
- Antes de la fase 4: qué privacidad se promete (D9), firma del instalador, Android.
- Permiso del dueño de la PC prestada para instalar `dei`.
## Consecuencias
- Tareas de la fase 2: R1 plan con respaldos (T2.1), A7 verificación recordada (T2.2), R2 detectar la caída, R3 pasar al respaldo y reprocesar, R4 ensayo en casa, R5 .zip para la PC prestada.
- Detalle y razones en `claude/replan-fases-2026-12-01.md` (proyecto).
