# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.7: tabla del barrido de latencia desde los crudos (tps_generacion de cada repeticion)."""
import json
import re
import statistics
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent / "docs" / "reportes" / "T1.7-crudos"
BASE_MS = 126.5  # ms por token por cable, T1.4c/T1.8 (prediccion registrada en la spec)
M1 = 4.64  # MELINA sola, Q6, llama-bench (T1.4c/T1.8)

filas = []
for d in sorted(RAIZ.iterdir()):
    m = re.fullmatch(r"L(\d+)-V(\d+)", d.name)
    if not d.is_dir() or not m:
        continue
    lat, var = int(m.group(1)), int(m.group(2))
    tps = []
    for f in sorted(d.glob("rep-*.out.txt")):
        texto = f.read_text(encoding="utf-8", errors="replace")
        i = texto.find("{")
        if i >= 0:
            tps.append(json.loads(texto[i:])["tps_generacion"])
    if tps:
        filas.append((lat, var, tps))

filas.sort()
base = statistics.median(next(t for l, v, t in filas if l == 0 and v == 0))
print("| L (ms) | V (ms) | tok/s por repeticion | mediana | predicho 1000/(126,5+L) | error % | nulo = L0 (error %) | vs MELINA sola 4,64 |")
print("|---|---|---|---|---|---|---|---|")
for lat, var, tps in filas:
    med = statistics.median(tps)
    pred = 1000 / (BASE_MS + lat)
    err = 100 * (pred - med) / med
    err_nulo = 100 * (base - med) / med
    reps = " / ".join(f"{x:.2f}" for x in tps)
    print(f"| {lat} | {var} | {reps} | {med:.2f} | {pred:.2f} | {err:+.1f} | {err_nulo:+.1f} | {med / M1:.2f} x |")
