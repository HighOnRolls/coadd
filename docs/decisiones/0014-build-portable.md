# ADR-0014: Build portable con backends dinámicos de ggml
Estado: Aceptada · Fecha: 2026-11-24
## Contexto
El instalador del grupo de prueba tiene que arrancar en PCs ajenas. El build normal de `llama-cpp-sys-2` 0.1.161, sin `target-cpu` (verificado en T0.11: no hay `target-cpu` ni `GGML_*` en el repo ni en el entorno), usa `GGML_NATIVE=OFF` y los valores por defecto de ggml: queda fijo en AVX2/FMA/F16C/BMI2 (el diagnóstico imprime `AVX2 = 1`). Funciona en la principal (i5-6500) pero no arranca en un CPU sin AVX2, y con `target-cpu=native` quedaría atado a la CPU de quien compila.
## Decisión
Feature `portable` en `dei-ggml` (y en `dei-cli`), **apagado por defecto**, que activa `dynamic-backends` de `llama-cpp-2` y `llama-cpp-sys-2`: ggml se compila con `GGML_BACKEND_DL` + `GGML_CPU_ALL_VARIANTS` y elige la mejor variante de CPU al arrancar. Con el feature, `Motor::iniciar` carga las DLL de backends de la carpeta del ejecutable (`load_backends_from_path`) antes de iniciar el backend. El parche de ADR 0013 no cambió.
- Build del instalador: `cargo build --release -p dei-cli --features portable`. El CI y el build diario no cambian.
- Qué empaquetar, todo en **la misma carpeta que `dei.exe`**: `ggml.dll`, `ggml-base.dll`, `llama.dll`, `llama-common.dll` y todas las `ggml-cpu-*.dll`. Salen de `<target>/release/build/llama-cpp-sys-2-*/out/bin/` y `.../out/backends/` (cargo no las copia junto al ejecutable). Las `ggml-cpu-*.dll` pueden faltar parcialmente: ggml usa la mejor que esté y que el CPU soporte; la base (`ggml-cpu-x64.dll`) es la red de seguridad y debe estar siempre.
## Alternativas descartadas
- `target-cpu=native`: ata el binario a la máquina de compilación.
- Build estático sin variantes: AVX2 fijo (el actual), no arranca en CPUs viejos; o SSE2 mínimo, más lento.
- Un instalador por variante de CPU: complica la distribución sin ganar velocidad.
## Consecuencias
- El instalador pasa de un `.exe` a una carpeta con DLL; hay que empaquetarlas.
- El build portable tarda más (compila ~9 variantes) y usa su propio directorio de build si se quiere no pisar el de desarrollo.
- Las cifras de velocidad y la prueba de quitar DLL están en `docs/reportes/T0.11.md`.
