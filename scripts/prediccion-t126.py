# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.26: prediccion del primer pedido (128 tokens) para A/B/C a partir de `dei estimar` (T1.24b).

Uso: python -I scripts/prediccion-t126.py docs/reportes/T1.26-crudos
Modelo: el exceso del nodo con mmap es arranque_nodo_s * exp(-t/52) por token (t = tokens del proceso).
El calentamiento de N tokens consume los primeros N: el pedido arranca en t = N.
Supuesto (optimista): el calentamiento toca los mismos expertos que el pedido de medicion.
"""

import json
import math
import sys
from pathlib import Path

TAU = 52.0
N = 128


def exceso_s(arr: float, t0: int, n: int) -> float:
    return arr * (math.exp(-t0 / TAU) - math.exp(-(t0 + n) / TAU))


def main() -> None:
    base = Path(sys.argv[1])
    r = json.loads((base / "estimar-primeros128.json").read_text(encoding="utf-8"))["repartido"]
    arr = r["arranque_nodo_s"]
    total_ms = N * 1000.0 / r["tok_s_primeros_n"]
    base_ms = total_ms - exceso_s(arr, 0, N) * 1000.0
    out = {}
    for nombre, calentar in (("A", 0), ("B", 64), ("C", 256)):
        ex = exceso_s(arr, calentar, N)
        out[nombre] = {
            "calentar": calentar,
            "tok_s_primer_pedido": N * 1000.0 / (base_ms + ex * 1000.0),
            # costo del calentamiento (sin usuario esperando): N tokens con la misma curva
            "calentamiento_s": calentar * base_ms / N / 1000.0 + exceso_s(arr, 0, calentar),
            "regimen_tok_s": r["tok_s"],
        }
    (base / "prediccion.json").write_text(json.dumps(out, indent=2), encoding="utf-8")
    print(json.dumps(out, indent=2))


main()
