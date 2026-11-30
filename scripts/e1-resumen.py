# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Resume los JSON por capa de e1-base-delta.py en resumen.md. Uso: python scripts/e1-resumen.py DIR"""
import glob
import json
import sys

import numpy as np

d = sys.argv[1]
capas = [json.load(open(f)) for f in sorted(glob.glob(f"{d}/capa*.json"))]
CONDS = ["nulo", "sin_alinear", "alineado", "alineado_refinado"]
TIPOS = ["gate", "up", "down"]
M, N, E = 1024, 2048, 64  # neuronas intermedias, dimension oculta, expertos (OLMoE)
L = []
L.append(f"Capas medidas: {[c['capa'] for c in capas]}. Permutacion verificada (max error relativo): {max(c['verif_permutacion'] for c in capas):.1e}\n")
L.append("## Energia singular acumulada del delta en rango r (media sobre capas y expertos)\n")
L.append("| tipo | condicion | r=8 | 16 | 32 | 64 | 128 | r90 |")
L.append("|---|---|---|---|---|---|---|---|")
r90 = {}
for t in TIPOS:
    for c in CONDS:
        e = {r: np.mean([x["tipos"][t][c]["energia_en_r"][r] for x in capas]) for r in ["8", "16", "32", "64", "128"]}
        r90[(t, c)] = float(np.mean([x["tipos"][t][c]["r90"] for x in capas]))
        L.append(f"| {t} | {c} | " + " | ".join(f"{100 * e[r]:.1f} %" for r in e) + f" | {r90[(t, c)]:.0f} |")
L.append("\n## Ganancia del alineado (r=64, puntos porcentuales sobre sin alinear / sobre nulo)\n")
L.append("| tipo | alineado - sin_alinear | alineado - nulo |")
L.append("|---|---|---|")
for t in TIPOS:
    v = {c: np.mean([x["tipos"][t][c]["energia_en_r"]["64"] for x in capas]) for c in CONDS}
    L.append(f"| {t} | {100 * (v['alineado'] - v['sin_alinear']):+.1f} | {100 * (v['alineado'] - v['nulo']):+.1f} |")
L.append("\n## Compresion equivalente (por capa, 64 expertos, r = r90 alineado medio de cada tipo)\n")
L.append("Original = 64 matrices completas; comprimido = 1 base + 64 deltas de rango r (factores U,V). f16 = 2 B/peso; Q4 aprox. = 0,5625 B/peso aplicado tambien a los factores (optimista: no se midio el efecto de cuantizar los factores).\n")
L.append("| tipo | r90 | orig f16 (MB) | comprimido f16 (MB) | razon f16 | orig Q4 (MB) | comprimido Q4 (MB) | razon Q4 |")
L.append("|---|---|---|---|---|---|---|---|")
to = tc = 0.0
for t in TIPOS:
    r = round(r90[(t, "alineado")])
    orig = E * M * N
    comp = M * N + E * r * (M + N)
    to += orig
    tc += comp
    L.append(f"| {t} | {r} | {orig * 2 / 1e6:.0f} | {comp * 2 / 1e6:.0f} | {comp / orig:.2f}x | {orig * .5625 / 1e6:.0f} | {comp * .5625 / 1e6:.0f} | {comp / orig:.2f}x |")
L.append(f"| total | - | {to * 2 / 1e6:.0f} | {tc * 2 / 1e6:.0f} | {tc / to:.2f}x | {to * .5625 / 1e6:.0f} | {tc * .5625 / 1e6:.0f} | {tc / to:.2f}x |")
L.append("\n(razon > 1 = ocupa mas que el original.)\n")
cal = [c for c in capas if "calidad" in c]
if cal:
    L.append("## Calidad: error relativo de la salida del experto (512 activaciones N(0,1), 8 expertos por capa, alineado contra experto 0)\n")
    L.append(f"Capas con calidad: {[c['capa'] for c in cal]}. Escala N(0,1): supuesto, no hay activaciones reales en esta tarea.\n")
    L.append("| condicion | r=32 | 64 | 128 | 256 |")
    L.append("|---|---|---|---|---|")
    for c in ["nulo", "sin_alinear", "alineado"]:
        L.append(f"| {c} | " + " | ".join(f"{np.mean([x['calidad'][c][r] for x in cal]):.3f}" for r in ["32", "64", "128", "256"]) + " |")
open(f"{d}/resumen.md", "w", encoding="utf-8").write("\n".join(L) + "\n")
print("\n".join(L))
