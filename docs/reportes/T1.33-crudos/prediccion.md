# Prediccion T1.33 (registrada antes de medir)

Prediccion de Opus (spec): la causa principal es el `poll` o el planificador de hilos.

Observacion previa del ejecutor (leyendo codigo, antes de medir): los dos usan OpenMP (`GGML_OPENMP=ON` en el
build de llama-bench; `features = ["openmp"]` en dei-ggml). Con OpenMP, ggml-cpu usa `#pragma omp parallel` y no los
hilos propios del threadpool, asi que `poll`, `cpu_mask` y `prio` del threadpool deberian no tener efecto.
Hipotesis alternativas a medir: (a) llama-bench alimenta tokens aleatorios y DEI tokens greedy (cambia el patron de
expertos y de paginas); (b) llama-bench corre un token de calentamiento; (c) version de llama.cpp (T1.27 dudas).
Nulo: DEI = llama-bench.
