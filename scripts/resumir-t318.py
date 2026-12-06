# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# Resume los crudos de T3.18 (medir-t318.py): una fila por corrida. Uso: python -I scripts/resumir-t318.py <crudos>
import glob
import json
import os
import re
import sys


def main():
    d = sys.argv[1]
    print("corrida | tok/s | completion_tokens | bytes_directa | bytes_relay | linea LAN directa | DCUtR")
    print("---|---|---|---|---|---|---")
    for ruta in sorted(glob.glob(os.path.join(d, "pedido-*.json")), key=lambda r: int(os.path.basename(r).split("-")[1])):
        nombre = os.path.basename(ruta)[len("pedido-"):-len(".json")]
        cuerpo = open(ruta, encoding="utf-8").read().split("\n", 1)[1]
        j = json.loads(cuerpo)
        servir = open(os.path.join(d, f"servir-{nombre}.log"), encoding="utf-8", errors="replace").read()
        nodo = open(os.path.join(d, f"nodo-{nombre}.log"), encoding="utf-8", errors="replace").read()
        # `servir` calienta (32 tokens) antes del pedido medido, pero esa linea solo sale por pedidos de la cola:
        # se toma la ultima linea "bytes directa=" (el pedido medido).
        b = re.findall(r"bytes directa=(\d+) relay=(\d+) \(acumulado", servir)
        directa, relay = b[-1] if b else ("?", "?")
        lan = "si" if "conexion directa por LAN" in servir + nodo else "no"
        dcutr = " / ".join(sorted(set(re.findall(r"dcutr: (conexion directa|sin conexion directa)", servir + nodo)))) or "-"
        print(f"{nombre} | {j['timings']['tok_s']:.3f} | {j['usage']['completion_tokens']} | {directa} | {relay} | {lan} | {dcutr}")


main()
