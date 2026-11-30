# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.24b: validacion cruzada T1.20 <-> T1.23 con eficiencia POR EQUIPO, contra el nulo = estimador de `main` (T1.24).

Uso: python -I scripts/validar-t124b.py docs/reportes/T1.20-crudos docs/reportes/T1.23-crudos > docs/reportes/T1.24b-crudos/validacion.md
Modelo v1b (espejo de crates/dei-cli/src/estimador.rs): ms(t) = base1/(efic_equipo*factor_mmap) + k*t + [mmap] a_rol*exp(-t/TAU), t = 1..N.
  - base1: ms del bloque con eficiencia 1 (JSON registrados de T1.23; los bloques mmap llevan 0,95 adentro: se lo saca).
  - efic de la PC: mediana de `calculo paso` de regimen (t >= 200) menos k*t, contra base1 (igual que T1.24).
  - efic de MELINA: igual, con series mmap (se resta tambien el arranque a*exp(-t/TAU)); factor_mmap = 1 (shortcut: MELINA
    nunca corrio un bloque que le quepa, no se separa la eficiencia de la penalizacion por paginar).
  - k y a_rol: como en validar-t124.py.
Nulo = estimador de `main` (T1.24): EFIC_CABE 0,8567 para todos los equipos con precarga, 0,95 con mmap, k = 0,00279, a = 105,29 / 57,31.
"""

import importlib.util
import math
import statistics
import sys
from pathlib import Path

import numpy as np  # noqa: F401  (lo usa validar-t124)

_s = importlib.util.spec_from_file_location("v124", Path(__file__).with_name("validar-t124.py"))
v124 = importlib.util.module_from_spec(_s)
_s.loader.exec_module(v124)
TAU, LO, err = v124.TAU, v124.LO, v124.err

# constantes de `main` (T1.24), nulo
N_EFIC_CABE, N_EFIC_MMAP, N_K = 0.8567, 0.95, 0.00279
N_A = {"coord": 105.29, "nodo": 57.31}
EFIC_MMAP_REGISTRADA = 0.95  # la que traen adentro las bases mmap de T1.23


def base1(b):
    """Base con eficiencia 1: los bloques mmap de los JSON registrados traen 0,95 adentro."""
    return b[3] * EFIC_MMAP_REGISTRADA if b[2] else b[3]


def calibrar_b(bloques):
    """Como calibrar() de T1.24, mas la eficiencia de MELINA (series mmap). Devuelve el dict de T1.24 + efic_m."""
    cal = v124.calibrar(bloques)
    k = cal["k"]
    efs = []
    for b in bloques:
        if not b[2] or len(b[4][0]) <= LO + 50:
            continue
        a = cal["a"].get(b[1], 0.0)
        med = statistics.median(x - k * (i + 1) - a * math.exp(-(i + 1) / TAU) for s in b[4] for i, x in enumerate(s) if i >= LO)
        efs.append(base1(b) / med)
    cal["efic_m"] = statistics.median(efs)
    cal["efs_m"] = efs
    return cal


def ms_v1b(b, efic_pc, efic_m, k, a, i0, i1):
    mmap = b[2]
    e = efic_m if mmap else efic_pc  # factor_mmap = 1
    return statistics.mean(base1(b) / e + k * t + (a * math.exp(-t / TAU) if mmap else 0.0) for t in range(i0 + 1, i1 + 1))


def ms_nulo24(b, i0, i1):
    mmap = b[2]
    e = N_EFIC_MMAP if mmap else N_EFIC_CABE
    return statistics.mean(base1(b) / e + N_K * t + (N_A[b[1]] * math.exp(-t / TAU) if mmap else 0.0) for t in range(i0 + 1, i1 + 1))


def casos_de(fuente, etiqueta):
    """[(rango, [(bloque, medido, i0, i1)], tok/s medido)] (mismos rangos que T1.24)."""
    st = statistics.mean
    casos = []
    if etiqueta == "T1.20":
        cm, nd = fuente["bloques"]
        t513, t129 = fuente["tok"]
        for rango, i0, i1, es128 in fuente["rangos"]:
            sc, sn, tk = (cm[5], nd[5], t129) if es128 else (cm[4], nd[4], t513)
            casos.append((rango, [(cm, st(st(s[i0:i1]) for s in sc), i0, i1), (nd, st(st(s[i0:i1]) for s in sn), i0, i1)], 1000 / st(st(s[i0:i1]) for s in tk)))
    else:
        b1c, b1n, b2c, b2n = fuente["bloques"]
        t1, t2 = fuente["tok"]
        for rango, i0, i1, caso in (("primeros 128", 0, 128, 1), ("regimen (385-512)", 384, 512, 1), ("257 completos", 0, 257, 2), ("ultimos 64", 193, 257, 2)):
            bc, bn, tk = (b1c, b1n, t1) if caso == 1 else (b2c, b2n, t2)
            med = lambda b: st(st(s[i0:i1]) for s in b[4])
            casos.append((f"caso {caso}, {rango}", [(bc, med(bc), i0, i1), (bn, med(bn), i0, i1)], 1000 / st(st(s[i0:i1]) for s in tk)))
    return casos


def filas_validacion(fuente, cal, etiqueta):
    filas = []
    for rango, parts, medt in casos_de(fuente, etiqueta):
        pm, pn = [], []
        for b, medido, i0, i1 in parts:
            # el arranque del nodo con mmap no esta en T1.20: sin arranque en el modelo (como en T1.24)
            a = cal["a"].get(b[1], 0.0) if b[2] else 0.0
            p = ms_v1b(b, cal["efic"], cal["efic_m"], cal["k"], a, i0, i1)
            n = ms_nulo24(b, i0, i1)
            filas.append((rango, b[0], p, medido, n, "ms"))
            pm.append(p)
            pn.append(n)
        filas.append((rango, "reparto Wi-Fi", 1000 / (sum(pm) + fuente["ms_red"]), medt, 1000 / (sum(pn) + fuente["ms_red"]), "tok/s"))
    return filas


def imprimir(titulo, filas, resumen):
    print(f"\n### {titulo}\n")
    print("| rango | magnitud | predicho v1b | medido | error v1b | nulo (main T1.24) | error nulo | gana |")
    print("|---|---|---|---|---|---|---|---|")
    for rango, mag, p, m, n, u in filas:
        d = 2 if u == "tok/s" else 1
        ep, en = err(p, m), err(n, m)
        print(f"| {rango} | {mag} | {p:.{d}f} {u} | {m:.{d}f} {u} | {ep:+.1f} % | {n:.{d}f} | {en:+.1f} % | {'si' if abs(ep) < abs(en) else 'NO'} |")
    ep = [abs(err(p, m)) for _, _, p, m, _, _ in filas]
    en = [abs(err(n, m)) for _, _, _, m, n, _ in filas]
    gana = sum(a < b for a, b in zip(ep, en))
    print(f"\nError absoluto medio: v1b {statistics.mean(ep):.1f} %, nulo {statistics.mean(en):.1f} %; v1b gana en {gana} de {len(filas)} filas.")
    resumen.append((titulo, statistics.mean(ep), statistics.mean(en), gana, len(filas)))


def main():
    t120, t123 = Path(sys.argv[1]), Path(sys.argv[2])
    f = v124.tabla_fuentes(t120, t123)
    cal20, cal23 = calibrar_b(f["T1.20"]["bloques"]), calibrar_b(f["T1.23"]["bloques"])
    cal_todo = calibrar_b(f["T1.20"]["bloques"] + f["T1.23"]["bloques"])
    print("# T1.24b - validacion cruzada con eficiencia por equipo (generado por scripts/validar-t124b.py)\n")
    print("Error = (estimado - medido) / medido. Nulo = estimador de `main` (T1.24, constantes globales). 'gana' = |error v1b| < |error nulo|.\n")
    print("## Constantes calibradas\n")
    print("| fuente | k (ms/token) | efic PC | efic MELINA | efic MELINA por serie | a coord mmap (ms) | a nodo mmap (ms) |")
    print("|---|---|---|---|---|---|---|")
    for n, c in (("T1.20", cal20), ("T1.23", cal23), ("T1.20 + T1.23", cal_todo)):
        print(f"| {n} | {c['k']:.5f} | {c['efic']:.4f} | {c['efic_m']:.4f} | {', '.join(f'{x:.3f}' for x in c['efs_m'])} | {c['a'].get('coord', float('nan')):.1f} | {c['a'].get('nodo', float('nan')):.1f} |")
    resumen = []
    imprimir("calibrado con T1.20, validado con T1.23", filas_validacion(f["T1.23"], cal20, "T1.23"), resumen)
    imprimir("calibrado con T1.23, validado con T1.20", filas_validacion(f["T1.20"], cal23, "T1.20"), resumen)
    print("\n## Resumen\n")
    print("| validacion | error abs. medio v1b | error abs. medio nulo | filas donde gana v1b |")
    print("|---|---|---|---|")
    for t, a, b, g, n in resumen:
        print(f"| {t} | {a:.1f} % | {b:.1f} % | {g} de {n} |")
    tot = sum(r[4] for r in resumen)
    print(f"| **las dos** | {sum(r[1] * r[4] for r in resumen) / tot:.1f} % | {sum(r[2] * r[4] for r in resumen) / tot:.1f} % | {sum(r[3] for r in resumen)} de {tot} |")
    c = cal_todo
    print("\n## Constantes finales (T1.20 + T1.23, para los JSON de equipo)\n")
    print(f"- principal: eficiencia = {c['efic']:.4f}, factor_mmap no se informa (la PC nunca corrio con mmap)")
    print(f"- MELINA: eficiencia = {c['efic_m']:.4f}, factor_mmap = 1.0 (shortcut: MELINA nunca corrio un bloque que le quepa)")
    print(f"- k = {c['k']:.5f} ms/token (sin cambio en estimador.rs: {N_K})")


if __name__ == "__main__":
    main()
