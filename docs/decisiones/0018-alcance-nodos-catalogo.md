# ADR-0018: Alcance abierto a internet, quién calcula y catálogo honesto (cierra D6; D18 y D19 nuevas)
Estado: Aceptada (usuario, 2026-11-25) · Redacción: Opus · Las cifras finales (bloque cómodo, estimador) se ajustan con las mediciones de diciembre
## Contexto
Con el reparto por bloques de capas (ADR 0015), cada token recorre todos los nodos de la cadena en fila: cada salto suma su cálculo y una latencia de red, y una cadena larga se cae más seguido. Por internet (50–200 ms de RTT) eso limita la velocidad por usuario. Se discutió cerrar DEI a la red local; el usuario lo descartó: **estar abierto a internet es el principal atractivo de DEI y lo que lo diferencia**. La respuesta es mostrar la velocidad real en vez de cerrar la red.
## Decisión
1. **Alcance (D6): DEI está abierto a internet.** La cadena de un pedido se arma con los nodos más cercanos en latencia; la ciudad es una preferencia, no un límite.
2. **Quién calcula (D18):** un equipo es nodo de un modelo si **al menos una capa** de ese modelo le entra cómoda en memoria. Para servir un modelo, el nodo descarga su pedazo (paga con su memoria). El planificador arma las cadenas con nodos de **capacidad parecida** ("ligas"): un nodo chico no frena a uno grande. Un nodo chico se suma como **capacidad extra** (otra cadena para más pedidos a la vez), no dentro de una cadena rápida.
3. **Terminales (D18):** cualquier dispositivo puede pedir y mostrar respuestas **si la PC-nodo de su dueño está prendida**. Nadie consume sin aportar.
4. **Catálogo honesto (D19):** al instalar, una medición inicial abierta (RAM, ancho de banda de memoria, cálculo, RTT) decide qué modelos puede servir el equipo. Cada modelo muestra, sin promesas, si es posible con la red actual, **a cuántos tokens por segundo va a correr** (estimado con el simulador, con los nodos y RTT del momento) y **cómo aumentarlo** (sumar nodos cercanos, mejorar el equipo, agregar dispositivos más potentes).
## Alternativas descartadas
- Cerrar DEI a la red local: quita lo que lo hace distinto.
- Piso fijo de hardware (por ejemplo, ≥ 6 GB): reemplazado por la regla de una capa + ligas, que no excluye a nadie y no frena a nadie.
## Consecuencias
- Cadenas largas = lentas: con nodos de una capa, un modelo de 48 capas son 48 saltos (~0,4 tok/s solo de red con 50 ms de RTT). El estimador lo muestra antes de descargar.
- Confiabilidad: una cadena larga pierde nodos seguido (con 1 % por nodo y por minuto, 48 nodos ≈ 38 % por minuto). Las ligas chicas necesitan recuperación (módulo 04) o nodos de repuesto.
- La medición de latencia agregada (pregunta 5 del plan) pasa a ser la segunda más importante, después de la puerta 1 (ADR 0017).
- La especulación en pipeline (un modelo chico adivina varios tokens y la cadena los verifica de una pasada) sube a prioridad de la fase 2: es la palanca más fuerte para internet.
- El protocolo separa terminal, coordinador y nodo de cálculo (`docs/PROTOCOLO.md`, sección 4).
- Con pocos usuarios, conviene arrancar con 1–2 modelos "de la casa" para no repartir la red en muchos modelos con pocos nodos (a decidir).
