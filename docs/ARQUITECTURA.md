# Arquitectura de DEI

Interfaces: se definen en cada spec.

| # | Módulo | Qué hace | Inspirado en | Modo |
|---|---|---|---|---|
| 01 | Expert Prefetcher | Predice qué expertos pedirá el próximo token y los trae antes | Edge0 | Reimplementación |
| 02 | Expert Cache Manager | Mantiene en RAM los expertos más usados y saca los fríos | Edge0, Strata | Reimplementación |
| 03 | Adaptive Memory Manager | Reparte RAM, SSD y CPU según la máquina y el uso del dueño | Strata | Reimplementación |
| 04 | Distributed Session Manager | Guarda el estado de cada conversación repartida y la retoma si un nodo cae | Petals | Referencia |
| 05 | Node Health Monitor | Mide latencia y disponibilidad de nodos y detecta caídas | Petals, libp2p | Reimplementación sobre libp2p |
| 06 | Model Loading Toolkit | Lee GGUF, separa expertos en archivos y los carga por partes | AirLLM, llama.cpp, Colibri | Dependencia ggml + reimplementación de la separación |
| 07 | Expert Router | Decide qué nodo calcula cada experto de cada capa | Propio (ideas de Petals) | Propio |
| 08 | Recepcionista | Modelo local chico: responde lo privado, clasifica sensibilidad, limpia datos personales | Propio | Propio |
| 09 | Privacy Relay | Pasa la consulta por nodos intermedios | Propio (ideas de Tor y relays libp2p) | Propio |
| 10 | Manifest & Verification | Lista firmada de expertos con hash y pruebas al azar | Propio | Propio |
| 11 | Credits Ledger | Cuenta aporte y consumo, da prioridad al que aporta | Propio | Propio |
