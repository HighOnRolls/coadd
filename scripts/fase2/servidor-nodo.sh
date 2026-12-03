#!/usr/bin/env bash
# T2.8 - Arranca el nodo del servidor: `dei nodo --relay <RELAY>` con clave fija y --mmap, en segundo plano con log.
# Uso: servidor-nodo.sh <RELAY>     (RELAY = multiaddr del relay con /p2p/<PeerId>)
# Lo lanza con setsid+nohup: sobrevive al cierre de la sesion SSH. Imprime "LISTO" cuando el log muestra la reserva en el relay.
set -euo pipefail
BASE="${DEI_BASE:-$HOME/dei-fase2}"
RELAY="${1:?uso: servidor-nodo.sh <RELAY multiaddr con /p2p/...>}"
HILOS="${DEI_HILOS:-8}"
LOG="$BASE/nodo.log"
mkdir -p "$BASE"
if [ -f "$BASE/nodo.pid" ] && kill -0 "$(cat "$BASE/nodo.pid")" 2>/dev/null; then
  echo "ya hay un nodo corriendo (pid $(cat "$BASE/nodo.pid")); usa servidor-parar.sh antes"; exit 1
fi
: > "$LOG"
# Clave fija: mismo PeerId en cada arranque (el plan lo lleva escrito).
setsid nohup "$BASE/bin/dei" nodo --relay "$RELAY" --clave "$BASE/servidor.key" --mmap --hilos "$HILOS" \
  >"$BASE/nodo.out" 2>"$LOG" < /dev/null &
echo $! > "$BASE/nodo.pid"
for _ in $(seq 1 120); do
  if grep -q 'p2p-circuit' "$LOG" 2>/dev/null; then echo "LISTO pid $(cat "$BASE/nodo.pid")"; exit 0; fi
  kill -0 "$(cat "$BASE/nodo.pid")" 2>/dev/null || { echo "el nodo murio:"; tail -5 "$LOG"; exit 1; }
  sleep 1
done
echo "NO LISTO tras 120 s:"; tail -5 "$LOG"; exit 1
