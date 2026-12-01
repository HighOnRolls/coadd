# ADR-0020: Resultado de la puerta 1 y cómo se mide la máquina sola (M1)
Estado: Propuesta (Opus, 2026-12-01) · revisión del usuario pendiente · Modifica ADR-0017
## Contexto
ADR-0017 fijó la puerta 1: con el motor de DEI, 2 nodos, Wi-Fi, un modelo más grande que la RAM útil de la mejor máquina sola, **repartido ≥ 1,10× la mejor sola** en la misma sesión, y **≥ 2 tok/s**.

Se anunció 1,54× con Qwen3-30B-A3B Q6_K. Ese número comparaba el repartido (7,00–7,13 tok/s) contra un M1 de **llama-bench** (4,64) medido otro día. Después se encontró:
- **T1.33:** llama-bench genera con tokens aleatorios. Con modelos que no entran en RAM, eso cambia qué expertos se leen del disco; en gpt-oss-120b infla la máquina sola un +42 % (1,876 contra 1,325 con texto real).
- **T1.34:** con texto real, la mejor herramienta en MELINA sola es DEI `--sin-repack` en Q6 (5,37) y llama-server sin repack en gpt-oss (1,325). DEI empata o gana a llama.cpp.
- **Entre noches la velocidad varía ±7–12 %** (T1.34, T1.36: el 1/12 todo salió ~12 % más lento, repartido y sola por igual).

Mediciones en una sola sesión, con texto real y orden rotado:
| Modelo (tamaño vs RAM) | Repartido | Mejor sola | Puerta | Rango | Fuente |
|---|---|---|---|---|---|
| Qwen3-30B-A3B Q6_K (23 GB; 1,5× la RAM de una) | 7,130 | 5,333 (DEI) | **1,34×** | 1,29–1,38× | T1.35, n = 3 |
| gpt-oss-120b MXFP4 (63 GB; 2× la RAM sumada) | 1,653 | 1,179 (llama-server) | **1,40×** | 1,32–1,50× | T1.36, n = 3 |
## Decisión
1. **M1 se mide con texto real, en la misma sesión que el repartido, con la misma entrada** (mismos tokens de prompt, sin plantilla de chat en un lado y crudo en el otro), **orden rotado** entre configuraciones, y se informa el **rango**. M1 = la mejor herramienta en la máquina sola (DEI o llama.cpp), elegida en esa misma sesión.
2. llama-bench queda solo para comparar llama.cpp contra sí mismo; nunca como M1.
3. **La puerta 1 se da por pasada con 1,34× (Q6, Wi-Fi), no 1,54×.** Se corrigen los documentos que dicen 1,54×.
4. **gpt-oss-120b no cuenta como puerta 1:** pasa el 1,10× pero no el piso de 2 tok/s (1,65). Se usa como resultado del foco ("un modelo del doble de la RAM sumada corre 1,40× más rápido repartido que en la mejor máquina sola"), **siempre con el tok/s absoluto al lado**.
## Desvío abierto respecto de ADR-0017
ADR-0017 pide **mediana de ≥ 5 repeticiones**; T1.35 y T1.36 tienen 3 vueltas rotadas cada una. Opciones: (a) completar 2 vueltas más de cada una en la noche del 1/12, reusando las corridas de B10 y de 0–5/0–6 (recomendado, ~30 min); (b) aceptar 3 vueltas rotadas con rango como criterio nuevo. Decide el usuario.
## Alternativas descartadas
- Seguir con llama-bench como M1: sesgado justo en el caso que le importa a DEI (modelos más grandes que la RAM).
- Promediar sesiones distintas: la variación entre noches (±7–12 %) es del mismo orden que la ventaja que se quiere medir.
## Consecuencias
- Toda spec que mida una puerta corre repartido y M1 intercalados en la misma noche.
- Las publicaciones (comparación con mesh-llm, página del proyecto) usan estos números y su rango, nunca el 1,54×.
