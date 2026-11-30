# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.19: predicho / medido / nulo para el caso de internet real (t110, roles invertidos).

Uso: python -I scripts/validar-t119.py > docs/reportes/T1.19-crudos/validacion.md
Lee los JSON de `dei red generar` de t110/*-d y las estimaciones de T1.19-crudos/est-L*.json.
L (ms por mensaje) = media(ms_token_crudo internet-d) - media(ms_token_crudo cable-d); cable = L 0.
"""
import json
import statistics
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent / "docs" / "reportes"
NULO = 3.82  # MELINA sola con DEI --entero (T1.8), el mismo nulo de T1.12b


def reps(modo):
    out = []
    for r in (1, 2, 3):
        texto = (RAIZ / "T1.17-crudos" / "t110" / modo / f"rep-{r}.out.txt").read_text(encoding="utf-8", errors="replace")
        linea = [x for x in texto.splitlines() if x.startswith('{"formato"')][0]
        out.append(json.loads(linea))
    return out


def ms_token(modo):
    return statistics.mean(x for j in reps(modo) for x in j["ms_token_crudo"])


def tps(modo):
    return statistics.mean(j["tps_generacion"] for j in reps(modo))


def pred(nombre):
    return json.loads((RAIZ / "T1.19-crudos" / nombre).read_text())["repartido"]["tok_s"]


L = ms_token("internet-d") - ms_token("cable-d")
print(f"ms/token cable-d {ms_token('cable-d'):.1f}, internet-d {ms_token('internet-d'):.1f}; L = {L:.1f} ms\n")
print("| caso | predicho | medido | error modelo | nulo (MELINA sola 3,82) | error nulo |\n|---|---|---|---|---|---|")
for nombre, modo, est in (("cable, L=0", "cable-d", "est-L0.json"), (f"internet, L={L:.1f} (derivada del crudo)", "internet-d", "est-L66.7.json")):
    p, m = pred(est), tps(modo)
    print(f"| {nombre} | {p:.2f} | {m:.2f} | {100*(p-m)/m:+.1f} % | {NULO:.2f} | {100*(NULO-m)/m:+.1f} % |")
