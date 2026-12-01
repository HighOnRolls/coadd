# ADR-0022: Decisiones de red y motor al cierre de la fase 1
Estado: Propuesta (Opus, 2026-12-01) · decisiones tomadas con el usuario el 29/11, el 30/11 y el 1/12 · revisión pendiente
## Contexto
Durante la fase 1 se tomaron decisiones chicas que quedaron solo en notas. Esta ADR las junta para que el repo las tenga.
## Decisión
**Red**
1. **Cadenas por cercanía de latencia** (amplía D6): el pedido arma su cadena con los nodos más cercanos en RTT; la ciudad es preferencia, no muro. El 29/11 se estimó el punto de cruce en ~89 ms de RTT; el número se revisa con la prueba por internet (A3).
2. **Coordina la PC principal (B2):** reparto T1.4c (PC 0–17, MELINA 18–47 en Q6). En régimen el reparto no cambia la velocidad (T1.20–T1.25).
3. **Prueba por internet (A3):** relay en la PC de casa con **un solo puerto abierto solo durante la prueba**; fecha: sábado 5/12. El relay de largo plazo (VPS o comunitario) sigue **sin decidir**.
4. **Con la API abierta no se muestran direcciones de nodos** a quien pide.

**Motor**
5. **Se mantiene llama.cpp d812350 (D17):** master no da el +15 % en CPU que justificaría actualizar (T1.22). Se reabre si un modelo o MTP lo exigen.
6. **Alcance del estimador (`dei estimar`):** acierta en régimen; el desvío viene del arranque con mmap; **no ordena bien repartos lejanos** entre sí. No se le agregan más constantes (no paga); el siguiente paso es "medir el aporte" (C5).
7. **`--sin-repack` (ADR-0019)** es obligatorio para modelos más grandes que la RAM.
8. **Recalentar al reiniciar un nodo (A8):** el coordinador recalienta con el N de `--calentar` antes del siguiente pedido (T1.38).

## Pasa a la fase 2 (replanteo del 1/12)
- **A7, arranque de `servir` (~100 s):** el nodo verifica el sha256 del bloque entero en cada arranque (en gpt-oss, 53 GB leídos). Se arregla recordando la verificación si el archivo no cambió (T2.2), porque en la fase 2 los nodos se reinician y se recupera de caídas.

## Pasa a proyectos aparte (no son parte de DEI por ahora; decisión del usuario, 1/12)
- **F3, localidad de expertos en Qwen3 y gpt-oss:** mucho tiempo para algo que no es seguro de aplicar.
- **Prefetch de expertos sobre el working set (F2 como implementación):** solo se mide el reparto 0–5 contra 0–6 de gpt-oss, que da la relación entre RAM libre del nodo y forma de repartir sin escribir código.

## Archivado (no se sigue)
- E1 base + delta (no comprime, #65).
- Cadenas más cortas por conversación (E2).
- Prefetch de expertos por `ReadFile` en el tiempo quieto (T1.35: ningún M sale del ruido; los fallos de página no cambian).

## Consecuencias
- El cierre formal de la fase 1 queda sujeto a: A3 (sábado), A9 y B8 (T1.37), A8 (T1.38), A4 y el desvío de repeticiones de ADR-0020.
- B10 (flash attention) se resuelve con una comparación en la noche del 1/12; si no gana con claridad, se archiva.
