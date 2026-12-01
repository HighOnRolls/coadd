## Tok/s por vuelta (sin calentamiento)

| config | n | por vuelta | media | mediana | rango |
|---|---|---|---|---|---|
| Q6 R (PC 0-17 + MELINA 18-47) | 5 | 6.523, 6.515, 6.562, 6.311, 6.549 | 6.492 | 6.523 | 6.311-6.562 |
| Q6 R-FA (flash attn off) | 5 | 6.282, 6.294, 6.248, 6.293, 6.542 | 6.332 | 6.293 | 6.248-6.542 |
| Q6 S (MELINA sola, DEI; 1 decimal) | 5 | 5.2, 4.7, 4.8, 4.8, 4.8 | 4.9 | 4.8 | 4.7-5.2 |
| gpt-oss R5 (PC 0-5 + MELINA 6-35) | 5 | 1.905, 1.789, 1.764, 1.778, 1.774 | 1.802 | 1.778 | 1.764-1.905 |
| gpt-oss S1 mitad 1 (llama-server) | 5 | 1.211, 1.207, 1.204, 1.215, 1.178 | 1.203 | 1.207 | 1.178-1.215 |
| gpt-oss R6 (PC 0-6 + MELINA 7-35) | 3 | 1.890, 1.982, 1.916 | 1.929 | 1.916 | 1.890-1.982 |
| gpt-oss S1 mitad 2 (llama-server) | 3 | 1.185, 1.170, 1.168 | 1.174 | 1.170 | 1.168-1.185 |

### 1. Puerta Q6 = R / S (256 tok)

Media 1.336x; rango 1.214x a 1.396x; mediana de las razones por vuelta: 1.364x; mediana de tok/s: 6.523 / 4.800 = 1.359x.

| modelo | valor | error % vs medido |
|---|---|---|
| medido | 1.336x | - |
| prediccion de Opus | 1.33x | 0.4 |
| nulo | 1.00x | 25.1 |

La prediccion le gana al nulo: si; dentro del rango predicho 1.25-1.42: si.

### 2. Puerta gpt-oss = R5 / S1 (mitad 1, 128 tok)

Media 1.498x; rango 1.451x a 1.617x; mediana de las razones por vuelta: 1.482x; mediana de tok/s: 1.778 / 1.207 = 1.474x.

| modelo | valor | error % vs medido |
|---|---|---|
| medido | 1.498x | - |
| prediccion de Opus | 1.40x | 6.5 |
| nulo | 1.00x | 33.2 |

La prediccion le gana al nulo: si; dentro del rango predicho 1.3-1.5: si.

### 3. B10 = R-FA / R (Q6)

Media 0.975x; rango 0.952x a 1.036x; mediana de las razones por vuelta: 0.966x; mediana de tok/s: 6.293 / 6.523 = 0.965x.

| modelo | valor | error % vs medido |
|---|---|---|
| medido | 0.975x | - |
| prediccion de Opus | 1.00x | 2.5 |
| nulo | 1.00x | 2.5 |

La prediccion le gana al nulo: no; dentro del rango predicho 0.96-1.04: si.

(B10: la prediccion y el nulo coinciden en 1,00; pasar el rango +-0,04 no cuenta como validacion distinta del nulo.)

### 4. Reparto 0-6 = (R6 / S1 mitad 2) contra (R5 / S1 mitad 1)

R6/S1 = 1.929 / 1.174 = 1.643x; R5/S1 = 1.498x; **cociente 1.097 (+9.7 %)**. S1 entre mitades: 1.174 contra 1.203 (-2.4 %).

| modelo | cociente | error % |
|---|---|---|
| medido | 1.097 | - |
| prediccion de Opus (<= 1; esperado -15 % a +5 %; punto medio 0,95) | 0.95 | 13.4 |
| nulo (igual) | 1.00 | 8.9 |

R6 <= R5 en razon: no; dentro de -15 %..+5 %: no; la prediccion le gana al nulo: no.

### 6. A9: primeros intentos fallidos

- A: 0 (sesion.log)
- B1: 0 (sesion.log)
- B2: 0 (sesion.log)
- Total: 0
