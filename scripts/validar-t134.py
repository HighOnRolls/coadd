# T1.34: tabla de tok/s por herramienta y modelo, nuevo M1 y puerta recalculada. Uso: python -I scripts/validar-t134.py <crudos>
import csv, json, re, statistics, sys
from pathlib import Path

d = Path(sys.argv[1])
REPARTIDO = {"q": 7.00, "g": 1.35}  # T1.29 Q6 y T1.30b gpt-oss (reportes)
M1_VIEJO = {"q": 4.64, "g": 1.749}  # llama-bench: T1.4c/T1.8 y T1.30b
MODELO = {"q": "Qwen3-30B Q6_K", "g": "gpt-oss-120b MXFP4"}


def tps(carpeta, herr):
    if herr == "lb":
        f = carpeta / "salida.json"
        return [x for j in json.loads(f.read_text(encoding="utf-8-sig")) for x in j["samples_ts"]] if f.exists() else []
    if herr == "srv":
        v = []
        for f in sorted(carpeta.glob("rep-*.json")):
            t = json.loads(f.read_text(encoding="utf-8-sig"))["timings"]
            v.append(t["predicted_per_second"])
        return v
    v = []
    for f in sorted(carpeta.glob("rep-*.txt")):
        m = re.search(r"generaci\S*n: ([\d.]+) tokens/s", f.read_text(encoding="utf-8", errors="replace"))
        if m:
            v.append(float(m.group(1)))
    return v


filas = {}
for r in csv.reader((d / "corridas.csv").read_text(encoding="utf-8-sig").splitlines()):
    idc, herr, mod, tok, reps, estado = r[:6]
    v = tps(d / idc, herr) if estado == "ok" else []
    filas[idc] = (herr, mod, estado, v)

print("| corrida | herramienta | modelo | estado | n | media tok/s | min | max |\n|---|---|---|---|---|---|---|---|")
for idc, (herr, mod, estado, v) in filas.items():
    if v:
        print(f"| {idc} | {herr} | {MODELO[mod]} | {estado} | {len(v)} | {statistics.mean(v):.3f} | {min(v):.3f} | {max(v):.3f} |")
    else:
        print(f"| {idc} | {herr} | {MODELO[mod]} | {estado} | 0 | - | - | - |")

print("\n| modelo | M1 viejo (llama-bench) | mejor llama.cpp texto real | mejor DEI texto real | M1 nuevo | puerta vieja | puerta nueva | error nulo 'M1 nuevo = M1 viejo' |\n|---|---|---|---|---|---|---|---|")
for mod in "qg":
    srv = [statistics.mean(v) for _, (h, m, e, v) in filas.items() if h == "srv" and m == mod and v]
    dei = [statistics.mean(v) for _, (h, m, e, v) in filas.items() if h == "dei" and m == mod and v]
    ls, ds = (max(srv) if srv else None), (max(dei) if dei else None)
    cand = [x for x in (ls, ds) if x is not None]
    if not cand:
        continue
    m1 = max(cand)
    f = lambda x: "-" if x is None else f"{x:.3f}"
    print(f"| {MODELO[mod]} | {M1_VIEJO[mod]:.3f} | {f(ls)} | {f(ds)} | {m1:.3f} | {REPARTIDO[mod]/M1_VIEJO[mod]:.2f}x | {REPARTIDO[mod]/m1:.2f}x | {abs(M1_VIEJO[mod]-m1)/m1*100:.1f} % |")
    if ls and ds and ls > ds:
        print(f"\nBrecha del motor ({MODELO[mod]}): llama.cpp con texto real le gana a DEI solo por {(ls/ds-1)*100:.1f} %.")
