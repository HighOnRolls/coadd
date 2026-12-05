#!/usr/bin/env bash
# T2.20 - Sesion que el nodo libera por inactividad antes del primer paso (primer pedido frio, sin calentar).
# Uso: bash scripts/fase2/sesion-desconocida-t220.sh <carpeta> <repeticiones> <dei.exe> <inactividad-seg del nodo>
# Cada repeticion arranca un `servir` nuevo (--calentar 0): su primer pedido es el frio. Mata solo por
# PID de Windows de procesos cuya linea de comandos lleva la carpeta de trabajo. Puertos 4171/4172.
set -u
export MSYS_NO_PATHCONV=1
W=$1; N=${2:-3}; DEI=$3; INACT=${4:-1}
B=D:/dev/tmp/t220/q
MODELO=D:/Dev/modelos/Qwen3-0.6B-Q8_0.gguf
C=$W/crudos; mkdir -p "$C"
matar_de() { powershell -NoProfile -Command "Get-CimInstance Win32_Process | Where-Object { \$_.Name -like 'dei*' -and \$_.CommandLine -like '*$1*' } | ForEach-Object { Stop-Process -Id \$_.ProcessId -Force }"; }
trap 'matar_de "$W"' EXIT
esperar_texto() { for _ in $(seq 90); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 1; done; return 1; }
"$DEI" relay --escuchar /ip4/127.0.0.1/tcp/4171 --clave "$W/relay.key" > "$C/relay.log" 2>&1 &
esperar_texto "$C/relay.log" "p2p/" || { echo "relay no arranco"; exit 1; }
RELAY=/ip4/127.0.0.1/tcp/4171/p2p/$(grep -o "p2p/[A-Za-z0-9]*" "$C/relay.log" | head -1 | cut -d/ -f2)
"$DEI" nodo --relay "$RELAY" --clave "$W/nodo.key" --solo-relay --espera-relay-s 5 --inactividad-seg "$INACT" > "$C/nodo.log" 2>&1 &
esperar_texto "$C/nodo.log" "p2p-circuit" || { echo "nodo no reservo"; exit 1; }
NODO_ID=$(grep -o "p2p-circuit/p2p/[A-Za-z0-9]*" "$C/nodo.log" | head -1 | cut -d/ -f3)
cat > "$W/plan.toml" <<PLAN
modelo = '$MODELO'
[primer_bloque]
ruta = '$B/q-0-13-sc.gguf'
hasta = 13
[[nodos]]
multiaddr = '$RELAY/p2p-circuit/p2p/$NODO_ID'
ruta = '$B/q-14-27.gguf'
desde = 14
hasta = 27
sha256 = '$(sha256sum "$B/q-14-27.gguf" | cut -d' ' -f1)'
PLAN
echo "rep,http,sesion_desconocida_en_servir,nodo_liberadas" > "$C/tabla.csv"
for i in $(seq "$N"); do
  "$DEI" red servir --plan "$W/plan.toml" --escuchar 127.0.0.1:4172 --clave "$W/coord.key" --solo-relay --espera-caida 5 --calentar 0 > "$C/servir-$i.log" 2>&1 &
  esperar_texto "$C/servir-$i.log" "listo para pedidos" || { echo "servir no arranco"; tail "$C/servir-$i.log"; exit 1; }
  h=$(curl -s -m 180 -o "$C/pedido-$i.json" -w "%{http_code}" http://127.0.0.1:4172/v1/chat/completions \
    -H 'content-type: application/json' -d '{"messages":[{"role":"user","content":"Di hola."}],"max_tokens":16,"temperature":0}')
  echo "$i,$h,$(grep -c sesion_desconocida "$C/servir-$i.log"),$(grep -c 'liberadas por inactividad' "$C/nodo.log")" | tee -a "$C/tabla.csv"
  matar_de "$W/coord.key"; sleep 2
done
