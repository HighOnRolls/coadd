#!/bin/bash
# uso: eco.sh <exe> <salida>
exe=$1; out=$2
rm -f /d/dev/tmp/t116/e-*.key
"$exe" red eco --escuchar /ip4/127.0.0.1/tcp/0 --clave 'D:\dev\tmp\t116\e-a.key' 2> $out.srv.err > $out.srv.out &
pid=$!
for i in $(seq 1 50); do sleep 0.2; d=$(grep -o '/ip4/[^ ]*/p2p/[A-Za-z0-9]*' $out.srv.err | head -1); [ -n "$d" ] && break; done
"$exe" red eco --conectar "$d" --clave 'D:\dev\tmp\t116\e-b.key' --pasos 500 > $out.cli.out 2> $out.cli.err
kill $pid 2>/dev/null
