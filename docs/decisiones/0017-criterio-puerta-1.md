# ADR-0017: Criterio de la puerta 1, contra la mejor máquina sola (cierra D12)
Estado: Aceptada (usuario, 2026-11-25) · Redacción: Opus
## Contexto
El plan maestro fijó la puerta 1 en "al menos 2 tokens/s en red local con OLMoE". Se pasó en la fase 0 (T0.7: 16,8–24,3 tok/s), pero el criterio es débil: OLMoE entra entero en una sola máquina (3,9 GB), así que repartirlo no prueba que repartir sirva. La pregunta real de DEI es si repartir le gana a lo que el usuario ya tiene: su mejor máquina sola, leyendo del disco lo que no entra en RAM.

Datos de la sesión del 2026-11-24 (Qwen3-30B-A3B Q4_K_M, 17,3 GB, más que la RAM útil de cualquiera de las dos máquinas):
| Medición | tok/s | vs mejor sola |
|---|---|---|
| M1: MELINA sola (NVMe, mmap) | 5,24 | 1,00× |
| M2: RPC de llama.cpp por Wi-Fi | 4,84 | 0,92× ❌ |
| M9: RPC de llama.cpp por cable | 7,29 | 1,39× ✅ |
## Decisión
La puerta 1 pasa si **las tres** condiciones se cumplen con **el motor propio de DEI** (protocolo v0, no el RPC de llama.cpp), en 2 nodos, por el **Wi-Fi de casa**:
1. **Modelo más grande que la RAM útil de la mejor máquina sola** (Qwen3-30B-A3B Q4_K_M o mayor).
2. **tg repartido ≥ 1,10 × tg de la mejor máquina sola**, mismo modelo y cuantización, mismo prompt y longitud, mediana de ≥ 5 repeticiones, medidos en la misma sesión. Modelo nulo en la misma tabla: "repartido = mejor sola".
3. **tg ≥ 2 tok/s** (piso de uso para un chat).

Lectura del resultado:
- Pasa por Wi-Fi → puerta 1 pasada, se sigue a la fase 2.
- Falla por Wi-Fi pero pasa por cable → DEI sirve solo en LAN cableada; antes de seguir, rediseño del transporte o del producto (modo LAN).
- Falla también por cable → rediseño.

El 1,10 deja margen sobre el ruido entre sesiones y exige que repartir valga la complejidad. El M1 que se use es el de la misma sesión (pregunta 6 del sprint: M1 podría estar inflado; se mide de nuevo).
## Alternativas descartadas
- Mantener "≥ 2 tok/s con OLMoE": ya pasó y no prueba la idea.
- Contra la suma de las dos máquinas: no es lo que el usuario puede tener sin DEI.
## Consecuencias
- La medición de la pregunta 2 del sprint (semana intensiva) es la medición de la puerta 1.
- Hay que medir M1 de nuevo en la misma sesión que el motor propio.
