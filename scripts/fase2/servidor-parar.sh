#!/usr/bin/env bash
# T2.8 - Para el nodo del servidor (solo el proceso que arranco servidor-nodo.sh).
BASE="${DEI_BASE:-$HOME/dei-fase2}"
if [ -f "$BASE/nodo.pid" ]; then
  kill -9 "$(cat "$BASE/nodo.pid")" 2>/dev/null && echo "parado pid $(cat "$BASE/nodo.pid")" || echo "no corria"
  rm -f "$BASE/nodo.pid"
else
  echo "sin pid"
fi
