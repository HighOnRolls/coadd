| caso | rol | predicho | medido | error modelo | nulo | error nulo |
|---|---|---|---|---|---|---|
| Q4_K_M sola en MELINA (r=1.39) | ajuste | 9.59 | 9.60 | -0.1 % | 10.93 (techo) | +13.9 % |
| Q5_K_M sola en MELINA (r=1.63) | VALIDACION | 6.36 | 9.56 | -33.5 % | 9.46 (techo) | -1.1 % |
| Q6_K sola en MELINA (r=1.88) | ajuste | 3.76 | 3.69 | +2.0 % | 8.27 (techo) | +124.2 % |
| Q6 cable, L=0 (9 corridas) | ajuste | 7.82 | 7.68 | +1.8 % | 3.82 (MELINA sola (DEI 3,82)) | -50.3 % |
| Q6 Wi-Fi, L=12,1 (red+resto 15,1 de T1.4c menos salto) | ajuste (L derivada del medido) | 7.14 | 7.15 | -0.1 % | 3.82 (MELINA sola (DEI 3,82)) | -46.6 % |
| Q6 cable + demora artificial L=20 ms (T1.7b) | VALIDACION | 6.76 | 6.75 | +0.2 % | 3.82 (MELINA sola (DEI 3,82)) | -43.4 % |
| Q6 cable + demora artificial L=50 ms (T1.7b) | VALIDACION | 5.62 | 5.61 | +0.2 % | 3.82 (MELINA sola (DEI 3,82)) | -31.9 % |
| Q6 cable + demora artificial L=100 ms (T1.7b) | VALIDACION | 4.39 | 4.33 | +1.4 % | 3.82 (MELINA sola (DEI 3,82)) | -11.8 % |
| Q6 cable + demora artificial L=200 ms (T1.7b) | VALIDACION | 3.05 | 2.99 | +2.0 % | 3.82 (MELINA sola (DEI 3,82)) | +27.8 % |
| Q6 internet real, L=65 ms, 4,04 tok/s (modelo y corte ASUMIDOS: Q6, 17) | VALIDACION (supuesto) | 5.19 | 4.04 | +28.3 % | 3.82 (MELINA sola (DEI 3,82)) | -5.4 % |

Mejor corte para Q6 con L=0: 22 (7.92 tok/s); recomendacion: reparti con corte 22 (7.92 tok/s contra 3.76 del mejor solo)
