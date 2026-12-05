#!/usr/bin/env bash
# T2.20 - Pedido en curso + relay matado y relanzado (Qwen3-0.6B: coordinador capas 0-13, nodo 14-27).
# Uso: bash scripts/fase2/reconexion-t220.sh <carpeta de trabajo> <repeticiones> <dei.exe> [segundos antes de matar]
# Mata solo por PID (nunca por linea de comandos). Puertos 4171 (relay) y 4172 (API).
set -u
export MSYS_NO_PATHCONV=1
W=$1; N=${2:-3}; DEI=$3; ANTES=${4:-3}
B=D:/dev/tmp/t220/q
MODELO=D:/Dev/modelos/Qwen3-0.6B-Q8_0.gguf
C=$W/crudos; mkdir -p "$C"; PIDS=()
# El $! de bash en Windows no es el PID de Windows: se buscan los dei de ESTA prueba (su linea de
# comandos lleva la carpeta de trabajo) y se matan uno por uno por PID de Windows.
matar_de() { powershell -NoProfile -Command "Get-CimInstance Win32_Process | Where-Object { \$_.Name -like 'dei*' -and \$_.CommandLine -like '*$1*' } | ForEach-Object { Stop-Process -Id \$_.ProcessId -Force }"; }
limpiar() { matar_de "$W"; }
trap limpiar EXIT
lanzar_relay() { "$DEI" relay --escuchar /ip4/127.0.0.1/tcp/4171 --clave "$W/relay.key" >> "$C/relay.log" 2>&1 & PIDS+=($!); }
esperar_texto() { for _ in $(seq 90); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 1; done; return 1; }
: > "$C/relay.log"; lanzar_relay
esperar_texto "$C/relay.log" "p2p/" || { echo "relay no arranco"; exit 1; }
RELAY_ID=$(grep -o "p2p/[A-Za-z0-9]*" "$C/relay.log" | head -1 | cut -d/ -f2)
RELAY=/ip4/127.0.0.1/tcp/4171/p2p/$RELAY_ID
"$DEI" nodo --relay "$RELAY" --clave "$W/nodo.key" --solo-relay --espera-relay-s 5 > "$C/nodo.log" 2>&1 & PIDS+=($!)
esperar_texto "$C/nodo.log" "p2p-circuit" || { echo "nodo no reservo"; exit 1; }
NODO_ID=$(grep -o "p2p-circuit/p2p/[A-Za-z0-9]*" "$C/nodo.log" | head -1 | cut -d/ -f3)
SHA=$(sha256sum "$B/q-14-27.gguf" | cut -d' ' -f1)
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
sha256 = '$SHA'
PLAN
"$DEI" red servir --plan "$W/plan.toml" --escuchar 127.0.0.1:4172 --clave "$W/coord.key" --solo-relay --espera-caida 5 > "$C/servir.log" 2>&1 & PIDS+=($!)
esperar_texto "$C/servir.log" "4172" || { echo "servir no arranco"; tail "$C/servir.log"; exit 1; }
pedir() { curl -s -m 180 -o "$C/pedido-$1.json" -w "%{http_code}" http://127.0.0.1:4172/v1/chat/completions \
  -H 'content-type: application/json' -d '{"messages":[{"role":"user","content":"Cuenta una historia larga sobre un dragon."}],"max_tokens":150,"stream":false}'; }
for _ in 1 2 3 4 5 6; do h=$(pedir base); echo "base: $h"; [ "$h" = 200 ] && break; sleep 10; done
echo "rep,http,sesion_desconocida_en_servir" > "$C/tabla.csv"
for i in $(seq "$N"); do
  n_antes=$(grep -c "reconectado al relay" "$C/nodo.log")
  ( pedir "$i" > "$C/http-$i.txt" ) & PED=$!
  sleep "$ANTES"; echo "[$(date +%H:%M:%S)] mato relay (rep $i)"; matar_de "$W/relay.key"; sleep 2
  lanzar_relay
  wait "$PED"; h=$(cat "$C/http-$i.txt")
  echo "$i,$h,$(grep -c sesion_desconocida "$C/servir.log")" | tee -a "$C/tabla.csv"
  s=0; while [ "$(grep -c 'reconectado al relay' "$C/nodo.log")" -le "$n_antes" ] && [ $s -lt 60 ]; do sleep 1; s=$((s+1)); done
  sleep 3
done
