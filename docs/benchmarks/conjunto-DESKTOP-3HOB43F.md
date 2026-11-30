# Conjunto de trabajo, etiquetas y localidad: DESKTOP-3HOB43F

- Modelo sha256: e8c15d00c56c053c4de0154bd7102adc68d9f197890a9fd26cb1f60059ca458f
- llama.cpp: d81235049384534c167caea52b85a694f6103d14
- 6 prompts, 16 capas, k = 8, E = 64 expertos (sacado de los datos).
- Semilla de la base barajada: 20261121; del azar de localidad: 20261122; repeticiones: 20.

Fases: `prompt` = tokens del prompt; `generado` = tokens generados. Solo hechos medidos; la interpretacion la hace Opus.

## Prompts

| prompt | tokens prompt | tokens generado |
|---|---:|---:|
| codigo-rust | 318 | 128 |
| datos | 367 | 128 |
| dialogo | 299 | 128 |
| matematica | 359 | 128 |
| prosa-en | 303 | 128 |
| prosa-es | 306 | 128 |

## Conjunto de trabajo: expertos distintos / E

Barajado = pasos de la misma fase de todos los prompts repartidos al azar (semilla fija, repeticiones de la base).

| fase | corte | observado | barajado (media) | barajado (sd) | observado - barajado |
|---|---|---:|---:|---:|---:|
| prompt | 16 | 62.4 % | 78.4 % | 1.8 % | -16.0 % |
| prompt | 32 | 74.2 % | 92.3 % | 0.9 % | -18.1 % |
| prompt | 64 | 82.2 % | 98.2 % | 0.4 % | -16.0 % |
| prompt | 128 | 87.5 % | 99.6 % | 0.1 % | -12.1 % |
| prompt | todos | 92.9 % | 100.0 % | 0.0 % | -7.1 % |
| generado | 16 | 58.5 % | 78.9 % | 1.3 % | -20.4 % |
| generado | 32 | 74.2 % | 92.2 % | 0.4 % | -18.0 % |
| generado | 64 | 82.2 % | 97.4 % | 0.2 % | -15.2 % |
| generado | 128 | 86.4 % | 98.9 % | 0.1 % | -12.5 % |
| generado | todos | 86.4 % | 98.9 % | 0.1 % | -12.5 % |

### Por capa (corte 128 y todos)

| capa | prompt 128 obs | prompt 128 barajado | prompt todos obs | prompt todos barajado | generado todos obs | generado todos barajado |
|---:|---:|---:|---:|---:|---:|---:|
| 0 | 96.9 % | 99.9 % | 98.2 % | 100.0 % | 95.3 % | 99.5 % |
| 1 | 96.6 % | 100.0 % | 99.2 % | 100.0 % | 98.4 % | 100.0 % |
| 2 | 95.1 % | 100.0 % | 97.9 % | 100.0 % | 93.2 % | 99.9 % |
| 3 | 92.7 % | 99.6 % | 96.4 % | 99.9 % | 91.4 % | 99.4 % |
| 4 | 90.4 % | 100.0 % | 96.1 % | 100.0 % | 86.7 % | 99.3 % |
| 5 | 87.0 % | 99.8 % | 93.0 % | 100.0 % | 82.8 % | 98.7 % |
| 6 | 81.0 % | 99.0 % | 92.2 % | 100.0 % | 80.5 % | 97.1 % |
| 7 | 83.9 % | 99.8 % | 89.6 % | 100.0 % | 82.8 % | 99.1 % |
| 8 | 85.2 % | 99.5 % | 91.4 % | 100.0 % | 83.6 % | 98.8 % |
| 9 | 86.7 % | 99.9 % | 92.2 % | 100.0 % | 85.4 % | 98.7 % |
| 10 | 89.3 % | 100.0 % | 94.5 % | 100.0 % | 88.8 % | 100.0 % |
| 11 | 84.9 % | 99.6 % | 91.1 % | 100.0 % | 84.6 % | 98.1 % |
| 12 | 83.3 % | 99.4 % | 90.1 % | 99.9 % | 83.1 % | 96.6 % |
| 13 | 85.2 % | 99.8 % | 91.1 % | 100.0 % | 83.3 % | 99.0 % |
| 14 | 85.9 % | 99.2 % | 91.1 % | 99.9 % | 84.1 % | 99.4 % |
| 15 | 76.8 % | 98.7 % | 82.3 % | 99.8 % | 78.4 % | 98.3 % |

## Cobertura del 90 % (fraccion de E)

| capa | prompt 128 | prompt todos | generado todos |
|---:|---:|---:|---:|
| 0 | 65.1 % | 67.4 % | 66.1 % |
| 1 | 68.0 % | 70.6 % | 69.3 % |
| 2 | 60.7 % | 61.7 % | 59.1 % |
| 3 | 55.7 % | 57.3 % | 54.7 % |
| 4 | 54.4 % | 54.9 % | 51.0 % |
| 5 | 50.3 % | 50.0 % | 48.2 % |
| 6 | 45.1 % | 46.9 % | 44.5 % |
| 7 | 49.7 % | 51.3 % | 47.4 % |
| 8 | 50.3 % | 52.3 % | 50.0 % |
| 9 | 51.0 % | 54.2 % | 51.0 % |
| 10 | 55.7 % | 57.6 % | 57.0 % |
| 11 | 48.4 % | 50.0 % | 50.0 % |
| 12 | 49.7 % | 52.6 % | 50.3 % |
| 13 | 47.7 % | 50.3 % | 48.7 % |
| 14 | 47.4 % | 50.8 % | 50.3 % |
| 15 | 41.4 % | 44.5 % | 49.0 % |
| total | 52.5 % | 54.5 % | 52.9 % |

## Nodos teoricos: bloques de N expertos tocados

| fase | N | tocados (media) | bloques totales | fraccion |
|---|---:|---:|---:|---:|
| prompt | 16 | 4.00 | 4 | 100.0 % |
| prompt | 32 | 2.00 | 2 | 100.0 % |
| generado | 16 | 4.00 | 4 | 100.0 % |
| generado | 32 | 2.00 | 2 | 100.0 % |

## Etiquetas de expertos (por capa)

Fraccion de selecciones por clase, sumando todos los expertos de la capa. Experto mas usado: sus 3 etiquetas principales (sin stopwords).

| capa | stopwords | puntuacion | digitos | espacio/sufijo | palabra | otro | experto mas usado | top 3 |
|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 6 | "\n" (95), "." (55), "," (53) |
| 1 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 18 | "\n" (84), " \"" (39), "." (39) |
| 2 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 61 | " =" (29), "x" (26), " +" (20) |
| 3 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 6 | "," (49), "\n" (44), "." (36) |
| 4 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 21 | "\n" (44), " \"" (39), "\":" (34) |
| 5 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 0 | "\n" (39), "." (36), "\":" (35) |
| 6 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 24 | "," (55), " \"" (39), "\":" (36) |
| 7 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 4 | "\":" (36), " =" (33), " \"" (31) |
| 8 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 54 | "\n" (43), " \"" (36), "\":" (36) |
| 9 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 51 | " \"" (39), "\":" (36), " $" (33) |
| 10 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 56 | "\n" (50), "\":" (36), "." (35) |
| 11 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 47 | "\":" (36), "." (34), " $" (33) |
| 12 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 31 | "," (28), "-" (27), "x" (26) |
| 13 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 21 | "," (40), " \"" (36), "." (36) |
| 14 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 8 | "," (49), " \"" (38), "." (24) |
| 15 | 0 | 26.0 % | 6.4 % | 26.2 % | 41.4 % | 0.0 % | 17 | "\":" (36), "." (35), " $" (33) |

## Localidad temporal (totales sobre capas)

Reuso: fraccion de los k expertos del token t ya elegidos en la ventana previa. Prediccion: fraccion de los expertos reales que estaban entre los M precargados. Azar y popular son nulos.

| fase | tipo | ventana | M | observado | azar (media) | azar (sd) | popular |
|---|---|---:|---:|---:|---:|---:|---:|
| prompt | reuso | 1 | 0 | 44.1 % | n/d | n/d | n/d |
| prompt | reuso | 2 | 0 | 54.9 % | n/d | n/d | n/d |
| prompt | reuso | 4 | 0 | 67.7 % | n/d | n/d | n/d |
| prompt | reuso | 8 | 0 | 80.0 % | n/d | n/d | n/d |
| prompt | reuso | 16 | 0 | 89.5 % | n/d | n/d | n/d |
| prompt | acumulado | 0 | 0 | 98.0 % | n/d | n/d | n/d |
| prompt | prediccion | 1 | 8 | 44.1 % | 12.5 % | 0.1 % | 25.5 % |
| prompt | prediccion | 1 | 16 | 52.5 % | 25.0 % | 0.1 % | 40.8 % |
| prompt | prediccion | 1 | 32 | 68.7 % | 50.0 % | 0.1 % | 65.6 % |
| prompt | prediccion | 1 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| prompt | prediccion | 2 | 8 | 41.0 % | 12.5 % | 0.1 % | 25.5 % |
| prompt | prediccion | 2 | 16 | 57.9 % | 25.0 % | 0.1 % | 40.8 % |
| prompt | prediccion | 2 | 32 | 72.1 % | 50.0 % | 0.1 % | 65.6 % |
| prompt | prediccion | 2 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| prompt | prediccion | 4 | 8 | 41.4 % | 12.5 % | 0.1 % | 25.5 % |
| prompt | prediccion | 4 | 16 | 60.5 % | 25.0 % | 0.1 % | 40.8 % |
| prompt | prediccion | 4 | 32 | 76.6 % | 50.0 % | 0.1 % | 65.6 % |
| prompt | prediccion | 4 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| prompt | prediccion | 8 | 8 | 42.3 % | 12.5 % | 0.1 % | 25.5 % |
| prompt | prediccion | 8 | 16 | 61.0 % | 25.0 % | 0.1 % | 40.8 % |
| prompt | prediccion | 8 | 32 | 81.2 % | 50.0 % | 0.1 % | 65.6 % |
| prompt | prediccion | 8 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| prompt | prediccion | 16 | 8 | 43.3 % | 12.5 % | 0.1 % | 25.5 % |
| prompt | prediccion | 16 | 16 | 62.4 % | 25.0 % | 0.1 % | 40.8 % |
| prompt | prediccion | 16 | 32 | 83.4 % | 50.0 % | 0.1 % | 65.6 % |
| prompt | prediccion | 16 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| generado | reuso | 1 | 0 | 43.8 % | n/d | n/d | n/d |
| generado | reuso | 2 | 0 | 55.3 % | n/d | n/d | n/d |
| generado | reuso | 4 | 0 | 66.2 % | n/d | n/d | n/d |
| generado | reuso | 8 | 0 | 79.3 % | n/d | n/d | n/d |
| generado | reuso | 16 | 0 | 91.1 % | n/d | n/d | n/d |
| generado | acumulado | 0 | 0 | 99.9 % | n/d | n/d | n/d |
| generado | prediccion | 1 | 8 | 43.8 % | 12.5 % | 0.1 % | 21.6 % |
| generado | prediccion | 1 | 16 | 52.4 % | 25.0 % | 0.1 % | 36.7 % |
| generado | prediccion | 1 | 32 | 67.9 % | 50.0 % | 0.1 % | 60.9 % |
| generado | prediccion | 1 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| generado | prediccion | 2 | 8 | 40.8 % | 12.5 % | 0.1 % | 21.6 % |
| generado | prediccion | 2 | 16 | 58.3 % | 25.0 % | 0.1 % | 36.7 % |
| generado | prediccion | 2 | 32 | 72.2 % | 50.0 % | 0.1 % | 60.9 % |
| generado | prediccion | 2 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| generado | prediccion | 4 | 8 | 39.9 % | 12.5 % | 0.1 % | 21.6 % |
| generado | prediccion | 4 | 16 | 58.8 % | 25.0 % | 0.1 % | 36.7 % |
| generado | prediccion | 4 | 32 | 75.4 % | 50.0 % | 0.1 % | 60.9 % |
| generado | prediccion | 4 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| generado | prediccion | 8 | 8 | 40.0 % | 12.5 % | 0.1 % | 21.6 % |
| generado | prediccion | 8 | 16 | 58.6 % | 25.0 % | 0.1 % | 36.7 % |
| generado | prediccion | 8 | 32 | 80.0 % | 50.0 % | 0.1 % | 60.9 % |
| generado | prediccion | 8 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |
| generado | prediccion | 16 | 8 | 41.9 % | 12.5 % | 0.1 % | 21.6 % |
| generado | prediccion | 16 | 16 | 60.9 % | 25.0 % | 0.1 % | 36.7 % |
| generado | prediccion | 16 | 32 | 83.7 % | 50.0 % | 0.1 % | 60.9 % |
| generado | prediccion | 16 | 64 | 100.0 % | 100.0 % | 0.0 % | 100.0 % |

## Predicciones registradas: chequeo (hechos, sin interpretar)

- Conjunto a 128 tokens del prompt: 87.5 % del total de E (por capa, min-max 76.8 % - 96.9 %). Criterio 50-80 %: no cumple.
- Cobertura 90 % a 128 tokens del prompt: 52.5 %. Criterio 25-40 %: no cumple.
- Regla de archivo (observado > 85 %): se archiva la idea de cadenas mas cortas.
- Localidad, generado, ventana 16, M = 4k = 32: observado 83.7 %, azar 50.0 % (sd 0.1 %), popular 60.9 %. Criterio observado >= 60 %: cumple. Criterio azar <= 35 %: no cumple.
  - Valor teorico del azar con M/E: 50.0 % (M = 32, E = 64). Si M/E supera 35 %, el criterio de azar no se puede cumplir por construccion.
