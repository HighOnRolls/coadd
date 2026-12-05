#!/usr/bin/env bash
# T2.16 - Prueba de reconexion: relay (puerto 4101) + nodo (Qwen3-0.6B, capas 14-27) + servir (API 4102, capas 0-13 local).
# Se mata el relay 30 s y se relanza con la MISMA clave; el nodo tiene que reconectar solo y un pedido posterior dar 200.
# Uso: bash scripts/fase2/reconexion-t216.sh <carpeta de trabajo con q-0-13-sc.gguf y q-14-27.gguf> <repeticiones>
# Deja todo el crudo (logs de relay, nodo, servir y la respuesta de cada pedido) en <carpeta>/crudos.
set -u
export MSYS_NO_PATHCONV=1
W=$1; N=${2:-3}
DEI=${DEI:-D:/Dev/cargo-target-par/debug/dei.exe}
MODELO=${MODELO:-D:/Dev/modelos/Qwen3-0.6B-Q8_0.gguf}
C=$W/crudos; mkdir -p "$C"
PIDS=()
# Se matan solo los dei de esta prueba (su linea de comandos lleva la carpeta de trabajo), no todos los dei.exe.
matar() { powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='dei.exe'\" | Where-Object { \$_.CommandLine -like '*$1*' } | ForEach-Object { Stop-Process -Id \$_.ProcessId -Force }"; }
limpiar() { matar "$W"; }
trap limpiar EXIT
ahora() { date +%H:%M:%S; }

lanzar_relay() { "$DEI" relay --escuchar /ip4/127.0.0.1/tcp/4101 --clave "$W/relay.key" >> "$C/relay.log" 2>&1 & RELAY_PID=$!; PIDS+=("$RELAY_PID"); }
# PeerId de una clave: lo imprime el proceso al arrancar.
esperar_texto() { for _ in $(seq 60); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 1; done; return 1; }

: > "$C/relay.log"; lanzar_relay
esperar_texto "$C/relay.log" "p2p/" || { echo "el relay no arranco"; cat "$C/relay.log"; exit 1; }
RELAY_ID=$(grep -o "p2p/[A-Za-z0-9]*" "$C/relay.log" | head -1 | cut -d/ -f2)
RELAY=/ip4/127.0.0.1/tcp/4101/p2p/$RELAY_ID

"$DEI" nodo --relay "$RELAY" --clave "$W/nodo.key" --solo-relay --espera-relay-s 5 > "$C/nodo.log" 2>&1 & PIDS+=($!)
esperar_texto "$C/nodo.log" "p2p-circuit" || { echo "el nodo no reservo"; cat "$C/nodo.log"; exit 1; }
NODO_ID=$(grep -o "p2p-circuit/p2p/[A-Za-z0-9]*" "$C/nodo.log" | head -1 | cut -d/ -f3)
SHA=$(sha256sum "$W/q-14-27.gguf" | cut -d' ' -f1)
cat > "$W/plan.toml" <<PLAN
modelo = '$MODELO'
[primer_bloque]
ruta = '$W/q-0-13-sc.gguf'
hasta = 13
[[nodos]]
multiaddr = '$RELAY/p2p-circuit/p2p/$NODO_ID'
ruta = '$W/q-14-27.gguf'
desde = 14
hasta = 27
sha256 = '$SHA'
PLAN
"$DEI" red servir --plan "$W/plan.toml" --escuchar 127.0.0.1:4102 --clave "$W/coord.key" --solo-relay --espera-caida 5 > "$C/servir.log" 2>&1 & PIDS+=($!)
esperar_texto "$C/servir.log" "4102" || { echo "servir no arranco"; tail "$C/servir.log"; exit 1; }

pedir() { # $1 = etiqueta; guarda el crudo y devuelve el codigo HTTP
  curl -s -m 120 -o "$C/pedido-$1.json" -w "%{http_code}" http://127.0.0.1:4102/v1/chat/completions \
    -H 'content-type: application/json' \
    -d '{"messages":[{"role":"user","content":"Di hola."}],"max_tokens":8}'
}
echo "base: $(pedir base)"
echo "rep,t_matar,t_relay_vuelve,http_inmediato,http_tras_reconexion,reconecto_en_s" > "$C/tabla.csv"
for i in $(seq "$N"); do
  t0=$(ahora); matar "relay.key"; echo "[$t0] relay muerto (rep $i)"
  sleep 30
  n_antes=$(grep -c "reconectado al relay" "$C/nodo.log")
  lanzar_relay; t1=$(ahora); echo "[$t1] relay de vuelta"
  s=0; while [ "$(grep -c 'reconectado al relay' "$C/nodo.log")" -le "$n_antes" ] && [ $s -lt 90 ]; do sleep 1; s=$((s+1)); done
  # Primer pedido justo tras reconectar (puede dar 503 si el coordinador aun no reincorporo al nodo) y luego otro.
  h1=$(pedir "$i-a"); sleep 3; h2=$(pedir "$i-b")
  echo "$i,$t0,$t1,$h1,$h2,$s" | tee -a "$C/tabla.csv"
done
