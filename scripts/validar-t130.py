# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.30: tabla repartido / M1 (MELINA sola) / PC sola, predicho contra medido, con modelo nulo.
Lee los crudos de docs/reportes/T1.30-crudos y escribe resumen.md ahi mismo."""
import csv, json, statistics as st
from pathlib import Path

C = Path(__file__).resolve().parent.parent / "docs/reportes/T1.30-crudos"
PRED = {"repartido": 0.9, "m1": 0.7, "pc": 0.05}  # de prediccion.md (central)


def json_de_texto(p):
    b = Path(p).read_bytes()  # la redireccion de PowerShell 5 puede dejar UTF-16
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def json_de(p):
    t = json_de_texto(p)
    return json.loads(t[t.index("{"):])


def tps(ms):  # tok/s de una lista de ms por token
    return 1000.0 / (sum(ms) / len(ms)) if ms else float("nan")


filas = []
a_tps, a_ini, a_fin = [], [], []
for r in ("rep-1", "rep-2", "rep-3"):
    j = json_de(C / "A" / f"{r}.out.txt")
    ms = j["ms_token_crudo"]
    a_tps.append(j["tps_generacion"])
    a_ini.append(tps(ms[:32]))
    a_fin.append(tps(ms[-32:]))
rep = st.mean(a_tps)
m1_dei = st.mean(json_de(C / "M1/dei-bloque-medir.json")["tg_entero_tps"])
m1_lb = json.loads(json_de_texto(C / "M1/llama-bench.json"))[0]["avg_ts"]
pcf = C / "PC/llama-bench.json"
try:
    pc = json.loads(json_de_texto(pcf))[0]["avg_ts"]
except Exception:
    pc = float("nan")


def disco(fase):
    f = C / fase / "ram-melina.csv"
    v, libre = [], []
    for r in csv.DictReader(f.open(encoding="utf-8")):
        try:
            v.append(float(r["disco_lectura_mb_s"])); libre.append(float(r["ram_libre_gb"]))
        except ValueError:
            pass
    return (st.mean(v), max(v), min(libre)) if v else (float("nan"),) * 3


def err(pred, med):
    return abs(pred - med) / med * 100 if med == med and med > 0 else float("nan")


L = []
L.append("| caso | medido tok/s | predicho | error % | nulo (repartido = MELINA sola, dei) | error nulo % |")
L.append("|---|---|---|---|---|---|")
L.append(f"| repartido (PC 0-5 + MELINA 6-35), 3 corridas x 129 | {rep:.3f} (min {min(a_tps):.3f}, max {max(a_tps):.3f}) | {PRED['repartido']} | {err(PRED['repartido'], rep):.0f} | {m1_dei:.2f} | {err(m1_dei, rep):.0f} |")
L.append(f"| M1 MELINA sola, dei bloque medir | {m1_dei:.3f} | {PRED['m1']} | {err(PRED['m1'], m1_dei):.0f} | - | - |")
L.append(f"| M1 MELINA sola, llama-bench | {m1_lb:.3f} | {PRED['m1']} | {err(PRED['m1'], m1_lb):.0f} | - | - |")
L.append(f"| PC sola (HDD), llama-bench 16 tokens | {pc:.4f} | {PRED['pc']} | {err(PRED['pc'], pc):.0f} | - | - |")
L.append("")
L.append(f"Cociente repartido / M1 (dei): {rep / m1_dei:.2f}; repartido / M1 (llama-bench): {rep / m1_lb:.2f}. Prediccion: 1,25; Opus: >= 1,5.")
L.append(f"tok/s primeros 32 / ultimos 32 tokens (media de las 3 corridas): {st.mean(a_ini):.3f} / {st.mean(a_fin):.3f}")
for f in ("A", "M1"):
    m, mx, lib = disco(f)
    L.append(f"Fase {f}, disco de MELINA: lectura media {m:.0f} MB/s, maxima {mx:.0f} MB/s; RAM libre minima {lib:.2f} GB")
(C / "resumen.md").write_text("\n".join(L) + "\n", encoding="utf-8")
print("\n".join(L))
