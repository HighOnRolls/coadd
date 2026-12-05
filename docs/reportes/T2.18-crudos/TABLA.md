# T2.18 - tablas (generadas por resumir.ps1 sobre los CSV crudos; maximos/minimos por paso)
Columnas: privado = PrivateMemorySize64 del proceso; comprometido/disponible = del sistema (MELINA, 15,4 GB de RAM, limite inicial 16748 MB); pf = % de uso del archivo de paginacion; C: libre en GB.

## Corrida A2: harness, repack encendido (como el nodo), secuencia 18-35, 18-47, 18-35, 18-47

| paso | privado max (MB) | WS max (MB) | comprometido max (MB) | disponible min (MB) | pf uso max (%) | C: libre min (GB) |
|---|---|---|---|---|---|---|
| (sin marca) | 0 | 0 | 4690 | 12179 | 11.2 | 81.24 |
| INICIO sin_repack=false | 2 | 6 | 4808 | 12074 | 11.2 | 81.24 |
| CARGAR 0 | 79 | 65 | 13350 | 3537 | 11.2 | 81.24 |
| CARGADO 0 | 68 | 54 | 4779 | 12104 | 11.2 | 81.24 |
| SESION_ABIERTA 0 | 506 | 521 | 5157 | 11671 | 11.2 | 81.24 |
| CALENTADO 0 | 506 | 1835 | 5168 | 10378 | 11.2 | 81.24 |
| CINCO_PEDIDOS 0 | 506 | 1846 | 5160 | 10369 | 11.2 | 81.24 |
| SESION_SOLTADA 0 | 68 | 1755 | 4725 | 10445 | 11.2 | 81.24 |
| MODELO_SOLTADO 0 | 5 | 10 | 4655 | 12217 | 11.2 | 81.24 |
| CARGAR 1 | 91 | 66 | 16356 | 571 | 11.4 | 79.73 |
| CARGADO 1 | 261 | 179 | 4896 | 12089 | 5.7 | 79.73 |
| SESION_ABIERTA 1 | 586 | 2498 | 5224 | 9757 | 5.7 | 79.73 |
| CALENTADO 1 | 587 | 2785 | 5227 | 9467 | 5.7 | 79.73 |
| CINCO_PEDIDOS 1 | 587 | 2830 | 5231 | 9420 | 5.7 | 79.73 |
| SESION_SOLTADA 1 | 201 | 2705 | 4725 | 9534 | 5.7 | 79.73 |
| MODELO_SOLTADO 1 | 5 | 11 | 4626 | 12273 | 11.4 | 79.73 |
| CARGAR 2 | 80 | 66 | 13965 | 2954 | 11.4 | 81.24 |
| CARGADO 2 | 177 | 130 | 4815 | 12137 | 11.4 | 81.24 |
| SESION_ABIERTA 2 | 507 | 1310 | 5143 | 10936 | 11.4 | 81.24 |
| CALENTADO 2 | 507 | 1761 | 5147 | 10490 | 11.4 | 81.24 |
| CINCO_PEDIDOS 2 | 507 | 1846 | 5150 | 10414 | 11.4 | 81.24 |
| SESION_SOLTADA 2 | 68 | 1756 | 4723 | 10486 | 11.4 | 81.24 |
| MODELO_SOLTADO 2 | 5 | 11 | 4722 | 12221 | 11.4 | 81.24 |
| CARGAR 3 | 91 | 66 | 15979 | 968 | 11.4 | 79.73 |
| CARGADO 3 | 80 | 55 | 4825 | 12186 | 6.4 | 79.73 |
| SESION_ABIERTA 3 | 586 | 2557 | 5211 | 9790 | 6.4 | 79.73 |
| CALENTADO 3 | 587 | 2807 | 5215 | 9548 | 6.4 | 79.73 |
| CINCO_PEDIDOS 3 | 587 | 2829 | 5214 | 9516 | 6.4 | 79.73 |
| SESION_SOLTADA 3 | 80 | 2697 | 4710 | 9636 | 6.4 | 79.73 |
| MODELO_SOLTADO 3 | 5 | 11 | 4638 | 12358 | 6.4 | 79.73 |
| FIN | 5 | 11 | 4647 | 12347 | 12.8 | 79.73 |

## Corrida B: harness, --sin-repack, misma secuencia

| paso | privado max (MB) | WS max (MB) | comprometido max (MB) | disponible min (MB) | pf uso max (%) | C: libre min (GB) |
|---|---|---|---|---|---|---|
| (sin marca) | 0 | 0 | 4611 | 12389 | 12.1 | 81.24 |
| INICIO sin_repack=true | 2 | 6 | 4619 | 12373 | 12.1 | 81.24 |
| CARGAR 0 | 79 | 65 | 4697 | 12305 | 12.1 | 81.24 |
| CARGADO 0 | 177 | 129 | 4797 | 12236 | 12.1 | 81.24 |
| SESION_ABIERTA 0 | 506 | 1421 | 5126 | 10873 | 12.1 | 81.24 |
| CALENTADO 0 | 506 | 1783 | 5127 | 10573 | 12.1 | 81.24 |
| CINCO_PEDIDOS 0 | 506 | 1846 | 5126 | 10516 | 12.1 | 81.24 |
| SESION_SOLTADA 0 | 68 | 1755 | 4691 | 10583 | 12.1 | 81.24 |
| MODELO_SOLTADO 0 | 5 | 10 | 4631 | 12342 | 12.1 | 81.24 |
| CARGAR 1 | 91 | 66 | 16885 | 202 | 12.2 | 79.73 |
| CARGADO 1 | 581 | 180 | 5188 | 12292 | 6.1 | 79.73 |
| SESION_ABIERTA 1 | 586 | 2623 | 5192 | 9828 | 6.1 | 79.73 |
| CALENTADO 1 | 587 | 2722 | 5194 | 9737 | 6.1 | 79.73 |
| CINCO_PEDIDOS 1 | 587 | 2829 | 5198 | 9621 | 6.1 | 79.73 |
| SESION_SOLTADA 1 | 80 | 2696 | 4700 | 9738 | 6.1 | 79.73 |
| MODELO_SOLTADO 1 | 6 | 11 | 4627 | 12443 | 6.1 | 79.73 |
| CARGAR 2 | 80 | 66 | 13547 | 3557 | 6.1 | 79.73 |
| CARGADO 2 | 177 | 130 | 4799 | 12358 | 6.1 | 79.73 |
| SESION_ABIERTA 2 | 507 | 1208 | 5130 | 11213 | 6.1 | 79.73 |
| CALENTADO 2 | 507 | 1780 | 5132 | 10699 | 6.1 | 79.73 |
| CINCO_PEDIDOS 2 | 507 | 1846 | 5134 | 10627 | 6.1 | 79.73 |
| SESION_SOLTADA 2 | 68 | 1756 | 4699 | 10694 | 6.1 | 79.73 |
| MODELO_SOLTADO 2 | 5 | 11 | 4639 | 12453 | 6.1 | 79.73 |
| CARGAR 3 | 92 | 66 | 16928 | 212 | 6.1 | 79.73 |
| CARGADO 3 | 581 | 180 | 5179 | 12331 | 6.1 | 79.73 |
| SESION_ABIERTA 3 | 587 | 2495 | 5189 | 9999 | 6.1 | 79.73 |
| CALENTADO 3 | 587 | 2796 | 5198 | 9697 | 6.1 | 79.73 |
| CINCO_PEDIDOS 3 | 587 | 2830 | 5201 | 9650 | 6.1 | 79.73 |
| SESION_SOLTADA 3 | 80 | 2697 | 4699 | 9768 | 6.1 | 79.73 |
| MODELO_SOLTADO 3 | 5 | 11 | 4631 | 12476 | 6.1 | 79.73 |
| FIN | 5 | 11 | 4637 | 12478 | 12.2 | 79.73 |

## Corrida N: NODO REAL (dei.exe de main, --mmap --hilos 6) con servir de la PC; marcas HEALTH_OK/PEDIDO_1..5 (primeras) son falsas: se escribieron con servir calentando (503); valen HEALTH_REAL y PEDIDO_REAL_*

| paso | privado max (MB) | WS max (MB) | comprometido max (MB) | disponible min (MB) | pf uso max (%) | C: libre min (GB) |
|---|---|---|---|---|---|---|
| INICIO_NODO | 3 | 13 | 4696 | 12461 | 12.2 | 81.24 |
| SERVIR_ARRANCA | 583 | 188 | 16868 | 293 | 12.1 | 79.73 |
| HEALTH_OK | 583 | 188 | 5245 | 12268 | 12.1 | 81.24 |
| PEDIDO_1 | 82 | 62 | 4799 | 12384 | 12.1 | 81.24 |
| PEDIDO_2 | 82 | 62 | 4739 | 12401 | 12.1 | 81.24 |
| PEDIDO_3 | 82 | 62 | 4793 | 12374 | 12.1 | 81.24 |
| PEDIDO_4 | 82 | 62 | 4803 | 12378 | 12.1 | 81.24 |
| PEDIDO_5 | 82 | 62 | 4775 | 12389 | 12.1 | 81.24 |
| CALENTANDO_ESPERANDO_HEALTH | 83 | 63 | 4791 | 12367 | 12.1 | 81.23 |
| HEALTH_REAL | 590 | 8225 | 5287 | 4201 | 12.1 | 81.24 |
| PEDIDO_REAL_1 | 590 | 8236 | 5294 | 4183 | 12.1 | 81.24 |
| PEDIDO_REAL_2 | 590 | 8236 | 5300 | 4180 | 12.1 | 81.24 |
| PEDIDO_REAL_3 | 590 | 8236 | 5305 | 4173 | 12.1 | 81.24 |
| PEDIDO_REAL_4 | 590 | 8236 | 5308 | 4174 | 12.1 | 81.24 |
| PEDIDO_REAL_5 | 83 | 8100 | 4852 | 4275 | 12.1 | 81.24 |
| SERVIR_MUERTO | 81 | 8098 | 4763 | 4355 | 12.1 | 81.24 |

## Corrida F: mmap puro de 18-35 con archivo FRIO (prefetch solo / tocar paginas solo), sin llama.cpp

| paso | privado max (MB) | WS max (MB) | comprometido max (MB) | disponible min (MB) | pf uso max (%) | C: libre min (GB) |
|---|---|---|---|---|---|---|
| INICIO | 0 | 0 | 4599 | 12506 | 12.2 | 81.24 |
| E1_EXPULSAR | 0 | 0 | 4613 | 12499 | 12.2 | 81.24 |
| E1_EXPULSADO | 0 | 0 | 4604 | 12498 | 12.2 | 81.24 |
| F1_MAPEAR | 0 | 0 | 4638 | 12501 | 12.2 | 81.24 |
| F1_PREFETCH_FRIO | 0 | 0 | 13422 | 3711 | 12.2 | 81.24 |
| F1_PREFETCH_FIN ok=True | 0 | 0 | 4698 | 12403 | 12.2 | 81.24 |
| F1_SOLTAR | 0 | 0 | 4622 | 12480 | 12.2 | 81.24 |
| E2_EXPULSAR | 0 | 0 | 4638 | 12481 | 12.2 | 81.24 |
| E2_EXPULSADO | 0 | 0 | 4630 | 12479 | 12.2 | 81.24 |
| F2_MAPEAR | 0 | 0 | 4652 | 12480 | 12.2 | 81.24 |
| F2_TOCAR_FRIO | 0 | 0 | 4655 | 3992 | 12.2 | 81.24 |
| F2_TOCADO | 0 | 0 | 4656 | 3178 | 12.2 | 81.24 |
| F2_SOLTAR | 0 | 0 | 4656 | 4881 | 12.2 | 81.24 |
| FIN | 0 | 0 | 4644 | 12461 | 12.2 | 81.24 |

## Corrida P: mmap puro de 18-35 con archivo TIBIO (tocar, prefetch)

| paso | privado max (MB) | WS max (MB) | comprometido max (MB) | disponible min (MB) | pf uso max (%) | C: libre min (GB) |
|---|---|---|---|---|---|---|
| INICIO | 0 | 0 | 4597 | 12389 | 12.8 | 81.24 |
| T1_MAPEAR | 0 | 0 | 4639 | 12373 | 12.1 | 81.24 |
| T1_TOCAR_PAGINAS | 0 | 0 | 4634 | 3144 | 12.1 | 81.24 |
| T1_TOCADO | 0 | 0 | 4636 | 3078 | 12.1 | 81.24 |
| T1_SOLTAR | 0 | 0 | 4633 | 5078 | 12.1 | 81.24 |
| T2_MAPEAR | 0 | 0 | 4639 | 12362 | 12.1 | 81.24 |
| T2_PREFETCH | 0 | 0 | 4640 | 12364 | 12.1 | 81.24 |
| T2_PREFETCH_FIN ok=True | 0 | 0 | 4643 | 12352 | 12.1 | 81.24 |
| T2_SOLTAR | 0 | 0 | 4617 | 12359 | 12.1 | 81.24 |
| FIN | 0 | 0 | 4619 | 12361 | 12.1 | 81.24 |
