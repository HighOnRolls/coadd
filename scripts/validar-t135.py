# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.35: puerta Q6 en una sola sesion (con rango) y prefetch de expertos en gpt-oss repartido.
Uso: python -I scripts/validar-t135.py <T1.35-crudos>   (escribe tabla por stdout; redirigir a tabla.md)
Las corridas "descartada" no entran."""
import csv, json, re, statistics as st, sys
from pathlib import Path

C = Path(sys.argv[1])
PRED_A = {"rep": 7.0, "sola": 5.3, "puerta": 1.32}  # de prediccion.md (central)
PRED_B = {0: 1.30}


def texto(p):
    b = Path(p).read_bytes()  # la redireccion de PowerShell 5 puede dejar UTF-16
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def err_pct(pred, med):
    return abs(pred - med) / med * 100


def fila_a(nombre, v, pred):
    if not v:
        return f"| {nombre} | 0 | - | - | - | {pred} | - |"
    return f"| {nombre} | {len(v)} | {st.mean(v):.3f} | {min(v):.3f} | {max(v):.3f} | {pred} | {err_pct(pred, st.mean(v)):.1f} |"


def vuelta(n):
    return sorted(C.glob(n))


out = []
# ---------- A ----------
rep, dei, srv = [], [], []
for f in vuelta("A/rep-v*.txt"):
    m = re.search(r"decode ([\d.]+) tok/s", texto(f))
    if m:
        rep.append(float(m.group(1)))
for f in vuelta("A/dei-v*/medida.txt"):
    m = re.search(r"generaci\S*n: ([\d.]+) tokens/s", texto(f))
    if m:
        dei.append(float(m.group(1)))
for f in vuelta("A/srv-v*/medida.json"):
    dei_j = json.loads(texto(f))
    srv.append(dei_j["timings"]["predicted_per_second"])
out.append("## A. Puerta Q6 en una sola sesion (256 tokens, prompt real de T1.34, intercalado)\n")
out.append("| caso | n | media tok/s | min | max | predicho | error % |\n|---|---|---|---|---|---|---|")
out.append(fila_a("repartido T1.4c (servir + API)", rep, PRED_A["rep"]))
out.append(fila_a("MELINA sola, DEI `--sin-repack`", dei, PRED_A["sola"]))
out.append(fila_a("MELINA sola, llama-server sin repack", srv, PRED_A["sola"]))
sola = max((dei, srv), key=lambda v: st.mean(v) if v else 0)
if rep and sola:
    nombre = "DEI" if sola is dei else "llama-server"
    p = st.mean(rep) / st.mean(sola)
    lo, hi = min(rep) / max(sola), max(rep) / min(sola)
    out.append(f"\n**Puerta Q6 = repartido / mejor MELINA sola ({nombre}) = {st.mean(rep):.3f} / {st.mean(sola):.3f} = {p:.3f}x** (rango {lo:.3f}x a {hi:.3f}x: minimo del repartido / maximo de la sola, y al reves).")
    out.append(f"\n| modelo | puerta | predicho | error % | nulo (repartido = MELINA sola = 1,00x) | error nulo % |\n|---|---|---|---|---|---|")
    out.append(f"| puerta Q6 | {p:.3f} | {PRED_A['puerta']} | {err_pct(PRED_A['puerta'], p):.1f} | 1.00 | {err_pct(1.0, p):.1f} |")
    out.append(f"\nEl modelo le gana al nulo: {'si' if err_pct(PRED_A['puerta'], p) < err_pct(1.0, p) else 'NO (el criterio no cuenta como validacion)'}.")

# ---------- B ----------
filas = {}  # M -> lista de dicts
for f in vuelta("B/M*-v*.out.txt"):
    mm = re.match(r"M(\d+)-v(\d+)\.out\.txt", f.name)
    if not mm:
        continue
    m, v = int(mm[1]), int(mm[2])
    try:
        t = texto(f)
        tps = json.loads(t[t.index("{"):])["tps_generacion"]
    except (ValueError, KeyError):
        continue
    nom = f.name[: -len(".out.txt")]
    pf = rb = None
    cf = C / "B" / f"mu-{nom}" / "contadores.csv"
    if cf.exists():
        ult = {}
        for r in csv.DictReader(cf.read_text(encoding="utf-8-sig").splitlines()):
            if r["nombre"].startswith("dei"):
                ult[r["pid"]] = (int(r["page_faults"]), int(r["read_bytes"]))
        if ult:
            pf = sum(a for a, _ in ult.values())
            rb = sum(b for _, b in ult.values())
    libre = None
    rf = C / "B" / f"mu-{nom}" / "ram.csv"
    if rf.exists():
        l = [float(r["ram_libre_gb"]) for r in csv.DictReader(rf.read_text(encoding="utf-8-sig").splitlines()) if r["ram_libre_gb"]]
        libre = min(l) if l else None
    filas.setdefault(m, []).append({"v": v, "tps": tps, "pf": pf, "rb": rb, "libre": libre})

out.append("\n## B. gpt-oss repartido, `--prefetch-expertos M` en el nodo de MELINA (128 tokens, 2 vueltas intercaladas)\n")
out.append("Fallos de pagina y bytes leidos con ReadFile: contadores del proceso del nodo (psapi / GetProcessIoCounters) al ultimo muestreo de 1 s; `read_bytes` = lo que lee el prefetch (el mmap no cuenta). Las estadisticas internas del prefetch (tareas completadas/cortadas) no las imprime el nodo: no estan registradas.\n")
out.append("| M | tok/s por vuelta | media | vs M=0 % | error del nulo (M=0) % | fallos de pagina (media) | read_bytes MB (media) | RAM libre min GB |\n|---|---|---|---|---|---|---|---|")
base = st.mean([x["tps"] for x in filas[0]]) if 0 in filas else None
ruido = None
if base and len(filas[0]) > 1:
    v0 = [x["tps"] for x in filas[0]]
    ruido = max((max(v0) - min(v0)) / base, 0.03)
peor = None
for m in sorted(filas):
    xs = sorted(filas[m], key=lambda x: x["v"])
    media = st.mean(x["tps"] for x in xs)
    d = (media / base - 1) * 100 if base else float("nan")

    def prom(k):
        v = [x[k] for x in xs if x[k] is not None]
        return st.mean(v) if v else None

    pf, rb, lb = prom("pf"), prom("rb"), prom("libre")
    por_vuelta = " / ".join("%.3f" % x["tps"] for x in xs)
    out.append(f"| {m} | {por_vuelta} | {media:.3f} | {d:+.1f} | {abs(d):.1f} | {f'{pf:,.0f}' if pf is not None else '-'} | {f'{rb/1e6:,.0f}' if rb is not None else '-'} | {f'{lb:.2f}' if lb is not None else '-'} |")
    if m > 0 and ruido is not None and peor is None and media < base * (1 - ruido):
        peor = m
if ruido is not None:
    out.append(f"\nUmbral de ruido: {ruido*100:.1f} % (el mayor entre 3 % y la dispersion relativa de M=0). Menor M que empeora mas alla del ruido: **{peor if peor is not None else 'ninguno'}**.")
out.append("\nPrediccion: M=0 " + str(PRED_B[0]) + " tok/s" + (f" (medido {base:.3f}, error {err_pct(PRED_B[0], base):.1f} %)" if base else "") + "; M=8/16 entre -5 % y +5 %; M=32 entre -15 % y 0 %.")
print("\n".join(out))
