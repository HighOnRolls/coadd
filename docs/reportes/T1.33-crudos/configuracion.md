# Configuraciones lado a lado (leidas del codigo; llama-bench d812350 y dei-ggml)

| parametro | llama-bench | DEI (`bloque medir --entero`) | efecto medido |
|---|---|---|---|
| tokens de entrada en tg | **aleatorios** (`std::rand() % n_vocab`) | **greedy** (argmax de los logits) | **causa de la brecha** (tanda 3 y 5) |
| calentamiento | si, 1 token de gen (`--no-warmup` lo apaga) | 1 corrida tg completa descartada | `--no-warmup`: -10 % en llama-bench |
| contexto nuevo por repeticion | no (`llama_memory_clear`) | si (`abrir_bloque` por corrida) | sin efecto visible |
| n_ctx / n_batch / n_ubatch | n_gen / 2048 / 512 | n_prompt+n_gen+8 / igual / default | descartado en T1.27 |
| hilos | `-t` (threadpool propio, poll 50, cpu_mask 0, prio normal) | `--hilos` (n_threads = n_threads_batch) | ver tabla |
| OpenMP | si (GGML_OPENMP=ON) | si (feature openmp) | por eso poll/cpu_mask/prio no cuentan |
| flash_attn | AUTO | default (AUTO) | T1.27: apagada +6,8 % |
| swa_full | false | default de la libreria | no medido |
| carga | `-lm mmap`, repack 0 | mmap, `--sin-repack` | igual |
| version de llama.cpp | d812350 | ggml 0.26 (llama-cpp-sys-2 0.1.161) | no aislado |
