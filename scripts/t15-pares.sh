#!/bin/bash
# T1.5 paso 2: pares intercalados A=llama-bench, B=dei bloque medir (OLMoE en RAM). Uso: t15-pares.sh <carpeta de crudos> <pares> [args extra de dei]
OUT=$1; N=$2; shift 2
M="$DEI_MODELO_PRUEBA"; D=/d/dev/cargo-target/release/dei.exe
for i in $(seq 1 $N); do
  /d/dev/llama-rpc/bin/llama-bench.exe -m "$M" -p 64 -n 128 -t 4 -r 3 -o json > "$OUT/A_$i.json" 2>/dev/null
  $D bloque medir --entero "$M" --bloques "$M" --tokens 128 --repeticiones 3 --hilos 4 "$@" > "$OUT/B_$i.json" 2>/dev/null
done
