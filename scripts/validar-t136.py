# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.36: puerta de gpt-oss-120b en una sola sesion (R repartido, S1 llama-server, S2 DEI sola).
Uso: python -I scripts/validar-t136.py <T1.36-crudos>   (tabla por stdout; redirigir a tabla.md)
Los calentamientos no entran."""
import json, re, statistics as st, sys
from pathlib import Path

C = Path(sys.argv[1])
PRED = {"puerta": 1.38, "R": 1.85, "S": 1.34}


def texto(p):
    b = Path(p).read_bytes()  # la redireccion de PowerShell 5 puede dejar UTF-16
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def palabras(s):
    return " ".join(s.split()[:20])


def leer_r(f):
    t = texto(f)
    j = json.loads(t[t.rindex('{"formato"'):])
    return j["tps_generacion"], palabras(t[: t.rindex('{"formato"')])


def leer_s1(f):
    j = json.loads(texto(f))
    return j["timings"]["predicted_per_second"], palabras(j["content"])


def leer_s2(d):
    t = texto(d / "medida.txt")
    e = texto(d / "medida.err")
    # llama_perf: "eval time = X ms / N runs ( ... , Y tokens per second)"; se toma la linea sin "prompt"
    m = [x for x in re.findall(r"(?<!prompt )eval time =\s*([\d.]+) ms /\s*(\d+) runs", e)]
    if m:
        ms, n = float(m[-1][0]), int(m[-1][1])
        tps, fuente = n / (ms / 1000), f"llama_perf {ms:.1f} ms / {n}"
    else:
        tps, fuente = float(re.search(r"generaci\S*n: ([\d.]+) tokens/s", t).group(1)), "1 decimal de DEI"
    cuerpo = t.split("\ntokens del prompt")[0].split("600 words.", 1)[-1]  # DEI repite el prompt al inicio
    return tps, palabras(cuerpo), fuente


datos = {"R": [], "S1": [], "S2": []}
textos, fuentes = [], set()
for v in (1, 2, 3):
    try:
        tps, w = leer_r(C / f"R-v{v}-medida.txt"); datos["R"].append(tps); textos.append(("R", v, tps, w))
    except Exception as e:
        textos.append(("R", v, None, f"sin dato ({e.__class__.__name__})"))
    try:
        tps, w = leer_s1(C / f"S1-v{v}" / "medida.json"); datos["S1"].append(tps); textos.append(("S1", v, tps, w))
    except Exception as e:
        textos.append(("S1", v, None, f"sin dato ({e.__class__.__name__})"))
    try:
        tps, w, f = leer_s2(C / f"S2-v{v}"); datos["S2"].append(tps); fuentes.add("1 decimal de DEI" if f.startswith("1") else "llama_perf"); textos.append(("S2", v, tps, w))
    except Exception as e:
        textos.append(("S2", v, None, f"sin dato ({e.__class__.__name__})"))

out = ["## Puerta de gpt-oss-120b en una sola sesion (128 tokens, prompt real de T1.34, orden rotado)\n"]
out.append("| config | n | por vuelta (tok/s) | media | min | max |\n|---|---|---|---|---|---|")
nombres = {"R": "R repartido (PC 0-5 + MELINA 6-35)", "S1": "S1 MELINA sola, llama-server sin repack", "S2": "S2 MELINA sola, DEI `--sin-repack`"}
for k in ("R", "S1", "S2"):
    v = datos[k]
    if v:
        out.append(f"| {nombres[k]} | {len(v)} | {', '.join(f'{x:.3f}' for x in v)} | {st.mean(v):.3f} | {min(v):.3f} | {max(v):.3f} |")
    else:
        out.append(f"| {nombres[k]} | 0 | - | - | - | - |")
if datos["R"] and (datos["S1"] or datos["S2"]):
    mejor = max((k for k in ("S1", "S2") if datos[k]), key=lambda k: st.mean(datos[k]))
    s, r = datos[mejor], datos["R"]
    p = st.mean(r) / st.mean(s)
    lo, hi = min(r) / max(s), max(r) / min(s)
    e_pred = abs(PRED["puerta"] - p) / p * 100
    e_nulo = abs(1.0 - p) / p * 100
    out.append(f"\n**Puerta = media R / mejor media de S ({mejor}) = {st.mean(r):.3f} / {st.mean(s):.3f} = {p:.3f}x**; rango {lo:.3f}x (min R / max S) a {hi:.3f}x (max R / min S).")
    out.append("\n| modelo | puerta | error % |\n|---|---|---|")
    out.append(f"| medido | {p:.3f}x | - |")
    out.append(f"| prediccion de Opus (1,38x; rango 1,28-1,48) | {PRED['puerta']:.2f}x | {e_pred:.1f} |")
    out.append(f"| nulo (repartido = MELINA sola) | 1,00x | {e_nulo:.1f} |")
    out.append(f"\nPrediccion de R: {PRED['R']} (medido {st.mean(r):.3f}, error {abs(PRED['R'] - st.mean(r)) / st.mean(r) * 100:.1f} %); mejor S: {PRED['S']} (medido {st.mean(s):.3f}, error {abs(PRED['S'] - st.mean(s)) / st.mean(s) * 100:.1f} %).")
    out.append(f"\nCriterio del titular (lo decide Opus): media >= 1,30x: {'si' if p >= 1.30 else 'no'}; rango inferior >= 1,20x: {'si' if lo >= 1.20 else 'no'}. Prediccion dentro de su rango 1,28-1,48: {'si' if 1.28 <= p <= 1.48 else 'no'}. La prediccion le gana al nulo: {'si' if e_pred < e_nulo else 'no'}.")
out.append(f"\nFuente de tok/s de S2: {', '.join(sorted(fuentes)) or '-'}.")
out.append("\n### Primeras 20 palabras\n\n| corrida | tok/s | texto |\n|---|---|---|")
for k, v, tps, w in textos:
    out.append(f"| {k}-v{v} | {'-' if tps is None else f'{tps:.3f}'} | {w} |")
print("\n".join(out))
