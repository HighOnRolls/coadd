# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.24: calibra el estimador v1 con una fuente y valida con la otra (T1.20 <-> T1.23), contra el nulo.

Uso: python -I scripts/validar-t124.py docs/reportes/T1.20-crudos docs/reportes/T1.23-crudos > docs/reportes/T1.24-crudos/validacion.md
Modelo (espejo de crates/dei-cli/src/estimador.rs): ms(t) = base/efic + k*t + [mmap] a_rol*exp(-t/TAU), t = 1..N.
  - base: ms del bloque con las constantes de `main` (JSON registrados de T1.23; EFIC_CABE = 1).
  - efic (PC, "cabe"): mediana de los `calculo paso` en regimen (t >= 200) menos k*t, contra la base.
  - k (ms por token de contexto): pendiente comun por minimos cuadrados en t >= 200 de las series de la fuente.
  - a_rol (arranque): exceso medido sobre el regimen medido (ultimo cuarto de la corrida) dividido por sum(exp(-t/TAU)).
Nulo = estimador de `main` (regimen sin contexto + arranque T1.21 solo en el coordinador con mmap).
Con una sola fuente el arranque del nodo no se puede validar con la otra: en esa tabla queda sin arranque (como `main`).
"""

import importlib.util
import json
import math
import statistics
import sys
from pathlib import Path

import numpy as np

TAU = 52.0
A_MAIN = 124.43  # arranque de `main` (T1.21), coordinador MELINA 0-29, 15,4 GB
LO = 200  # primer token del regimen para k y la eficiencia

_s = importlib.util.spec_from_file_location("v123", Path(__file__).with_name("validar-t123.py"))
v123 = importlib.util.module_from_spec(_s)
_s.loader.exec_module(v123)


def tabla_fuentes(t120: Path, t123: Path) -> dict:
    """Series (lista de corridas, cada una ms por token t=1..N) y sus tok/s totales, por fuente."""
    j = lambda d: [v123.leer_json(r) for r in sorted(d.glob("rep-*.out.txt"))]
    loc = lambda js: [x["ms_local_crudo"][1:] for x in js]
    tok = lambda js: [x["ms_token_crudo"][1:] for x in js]
    m513, m129 = j(t120 / "melina-513"), j(t120 / "melina")
    d1, d2 = t123 / "caso1", t123 / "caso2"
    c1, c2 = j(d1), j(d2)
    p = lambda c, n: json.loads((t123 / f"prediccion-{c}-primeros{n}.json").read_text(encoding="utf-8-sig"))["repartido"]
    p1, p2 = p("caso1", 512), p("caso2", 512)
    return {
        "T1.20": {
            # (nombre, rol, mmap, base ms de main, series)
            "bloques": [
                ("coordinador MELINA 0-29 (mmap)", "coord", True, p2["ms_primero"], loc(m513), loc(m129)),
                ("nodo PC 30-47", "nodo", False, p2["ms_segundo"], v123.pasos_nodo(t120 / "nodo-principal-513.err"), v123.pasos_nodo(t120 / "nodo-principal.err")),
            ],
            "tok": (tok(m513), tok(m129)),
            "rangos": [("primeros 128", 0, 128, 1), ("media 512", 0, 512, 0), ("regimen (385-512)", 384, 512, 0)],
            "ms_red": p2["ms_red"],
        },
        "T1.23": {
            "bloques": [
                ("coordinador PC 0-17", "coord", False, p1["ms_primero"], loc(c1), None),
                ("nodo MELINA 18-47 (mmap)", "nodo", True, p1["ms_segundo"], [v123.pasos_nodo(d1 / f"nodo-rep-{i}.err")[0] for i in range(1, len(c1) + 1)], None),
                ("coordinador MELINA 0-29 (mmap)", "coord", True, p2["ms_primero"], loc(c2), None),
                ("nodo PC 30-47", "nodo", False, p2["ms_segundo"], v123.pasos_nodo(d2 / "nodo-pc.err")[1:], None),
            ],
            "tok": (tok(c1), tok(c2)),
            "rangos": [],
            "ms_red": p1["ms_red"],
        },
    }


# ------------------------------------------------------------------ calibracion
def pendiente_comun(series: list[list[float]]) -> float:
    """k comun a varias series, cada una con su propio nivel (minimos cuadrados con t >= LO)."""
    num = den = 0.0
    for s in series:
        t = np.arange(LO + 1, len(s) + 1, dtype=float)
        y = np.array(s[LO:])
        num += float(np.sum((t - t.mean()) * (y - y.mean())))
        den += float(np.sum((t - t.mean()) ** 2))
    return num / den


def calibrar(bloques: list, con_k_por_rol: bool = False) -> dict:
    """bloques: [(nombre, rol, mmap, base, series_512, ...)] de UNA fuente. Devuelve k, efic, a por rol."""
    largas = [b for b in bloques if len(b[4][0]) > LO + 50]
    # k: series con precarga o ya estabilizadas (spec): las de precarga y las mmap en t >= LO
    k = pendiente_comun([s for b in largas for s in b[4]])
    kp = pendiente_comun([s for b in largas if not b[2] for s in b[4]])
    km = pendiente_comun([s for b in largas if b[2] for s in b[4]]) if any(b[2] for b in largas) else None
    # eficiencia de la PC (bloques con precarga, "cabe"): base de main / mediana de (ms - k*t)
    def eficiencia(kk):
        efs = []
        for b in largas:
            if not b[2]:
                efs.append(b[3] / statistics.median(x - kk * (i + 1) for s in b[4] for i, x in enumerate(s) if i >= LO))
        return statistics.median(efs), efs

    efic, efs = eficiencia(k)  # con el k global (el que usa el modelo); `efic_r` con el k de precarga
    efic_r = eficiencia(kp)[0]
    # arranque por rol: exceso sobre el regimen medido (ultimo cuarto de la corrida) / sum(exp(-t/TAU))
    a = {}
    for nombre, rol, mmap, base, ss, *_ in bloques:
        if not mmap:
            continue
        n = len(ss[0])
        w = n // 4  # regimen = ultimo cuarto (128 de 512, 64 de 256)
        reg = statistics.mean(statistics.mean(s[n - w :]) for s in ss)
        exc = statistics.mean(sum(x - reg for x in s) for s in ss)  # ms
        a.setdefault(rol, []).append(exc / sum(math.exp(-t / TAU) for t in range(1, n + 1)))
    a = {r: statistics.mean(v) for r, v in a.items()}
    return {"k": k, "kp": kp, "km": km, "efic": efic, "efic_r": efic_r, "a": a, "efs": efs}


# ------------------------------------------------------------------ modelo y nulo
def ms_modelo(base, efic, k, a, mmap, i0, i1, fisica_efic):
    b = base / efic if fisica_efic else base
    return statistics.mean(b + k * t + (a * math.exp(-t / TAU) if mmap else 0.0) for t in range(i0 + 1, i1 + 1))


def ms_nulo(base, rol, mmap, i0, i1):
    ex = statistics.mean(A_MAIN * math.exp(-t / TAU) for t in range(i0 + 1, i1 + 1)) if (mmap and rol == "coord") else 0.0
    return base + ex


def err(p, m):
    return (p - m) / m * 100


def filas_validacion(fuente: dict, cal: dict, k_sel: str, tok_series, etiqueta: str):
    """Filas (rango, magnitud, pred modelo, medido, pred nulo, unidad) de la fuente de validacion."""
    filas = []
    ms_red = fuente["ms_red"]
    k_de = lambda mmap: cal["k"] if k_sel == "global" else (cal["km"] if (mmap and cal["km"] is not None) else cal["kp"])
    efic = cal["efic"] if k_sel == "global" else cal["efic_r"]
    # grupos: bloques de la misma configuracion (coordinador, nodo) con sus rangos
    if etiqueta == "T1.20":
        grupos = [("T1.20", fuente["bloques"], fuente["rangos"], (1, 0))]
        casos = []
        cm, nd = fuente["bloques"]
        s513, s129, p513, p129 = cm[4], cm[5], nd[4], nd[5]
        t513, t129 = fuente["tok"]
        for rango, i0, i1, es128 in fuente["rangos"]:
            serie_c = s129 if es128 else s513
            serie_n = p129 if es128 else p513
            tk = t129 if es128 else t513
            medc = statistics.mean(statistics.mean(s[i0:i1]) for s in serie_c)
            medn = statistics.mean(statistics.mean(s[i0:i1]) for s in serie_n)
            medt = 1000 / statistics.mean(statistics.mean(s[i0:i1]) for s in tk)
            casos.append((rango, [(cm, medc, i0, i1), (nd, medn, i0, i1)], medt, None))
    else:
        b1c, b1n, b2c, b2n = fuente["bloques"]
        t1, t2 = fuente["tok"]
        casos = []
        for rango, i0, i1, caso in (("primeros 128", 0, 128, 1), ("regimen (385-512)", 384, 512, 1), ("257 completos", 0, 257, 2), ("ultimos 64", 193, 257, 2)):
            bc, bn, tk = (b1c, b1n, t1) if caso == 1 else (b2c, b2n, t2)
            med = lambda b: statistics.mean(statistics.mean(s[i0:i1]) for s in b[4])
            medt = 1000 / statistics.mean(statistics.mean(s[i0:i1]) for s in tk)
            casos.append((f"caso {caso}, {rango}", [(bc, med(bc), i0, i1), (bn, med(bn), i0, i1)], medt, None))
    for rango, parts, medt, _ in casos:
        pm, pn, ms_m, ms_n = [], [], 0.0, 0.0
        for (nombre, rol, mmap, base, *_r), medido, i0, i1 in parts:
            # el arranque del nodo con mmap no esta en la fuente de ajuste de T1.20: sin arranque
            a = cal["a"].get(rol, 0.0) if mmap else 0.0
            pred = ms_modelo(base, efic if not mmap else 1.0, k_de(mmap), a, mmap, i0, i1, not mmap)
            nulo = ms_nulo(base, rol, mmap, i0, i1)
            filas.append((rango, nombre, pred, medido, nulo, "ms"))
            pm.append(pred)
            pn.append(nulo)
        filas.append((rango, "reparto Wi-Fi", 1000 / (sum(pm) + ms_red), medt, 1000 / (sum(pn) + ms_red), "tok/s"))
    return filas


def imprimir(titulo, filas, resumen):
    print(f"\n### {titulo}\n")
    print("| rango | magnitud | predicho v1 | medido | error v1 | nulo (main) | error nulo | gana |")
    print("|---|---|---|---|---|---|---|---|")
    for rango, mag, p, m, n, u in filas:
        d = 2 if u == "tok/s" else 1
        ep, en = err(p, m), err(n, m)
        print(f"| {rango} | {mag} | {p:.{d}f} {u} | {m:.{d}f} {u} | {ep:+.1f} % | {n:.{d}f} | {en:+.1f} % | {'si' if abs(ep) < abs(en) else 'NO'} |")
    ep = [abs(err(p, m)) for _, _, p, m, _, _ in filas]
    en = [abs(err(n, m)) for _, _, _, m, n, _ in filas]
    gana = sum(a < b for a, b in zip(ep, en))
    print(f"\nError absoluto medio: v1 {statistics.mean(ep):.1f} %, nulo {statistics.mean(en):.1f} %; v1 gana en {gana} de {len(filas)} filas.")
    resumen.append((titulo, statistics.mean(ep), statistics.mean(en), gana, len(filas)))


def main() -> None:
    t120, t123 = Path(sys.argv[1]), Path(sys.argv[2])
    f = tabla_fuentes(t120, t123)
    cal20 = calibrar(f["T1.20"]["bloques"])
    cal23 = calibrar(f["T1.23"]["bloques"])
    cal_todo = calibrar(f["T1.20"]["bloques"] + f["T1.23"]["bloques"])
    print("# T1.24 - validacion cruzada del estimador v1 (generado por scripts/validar-t124.py)\n")
    print("Error = (estimado - medido) / medido. Nulo = estimador de `main`. 'gana' = |error v1| < |error nulo|.\n")
    print("## Constantes calibradas\n")
    print("| fuente | k global (ms/token) | k precarga | k mmap | efic PC | a coordinador mmap (ms) | a nodo mmap (ms) | efic por serie |")
    print("|---|---|---|---|---|---|---|---|")
    for n, c in (("T1.20", cal20), ("T1.23", cal23), ("T1.20 + T1.23", cal_todo)):
        km = "-" if c["km"] is None else f"{c['km']:.4f}"
        ef = "-" if c["efic"] is None else f"{c['efic']:.4f}"
        print(f"| {n} | {c['k']:.4f} | {c['kp']:.4f} | {km} | {ef} | {c['a'].get('coord', float('nan')):.1f} | {c['a'].get('nodo', float('nan')):.1f} | {', '.join(f'{x:.3f}' for x in c['efs'])} |")
    resumen: list = []
    for ksel in ("global", "por-regimen"):
        print(f"\n## k {ksel}\n")
        imprimir(f"calibrado con T1.20, validado con T1.23 (k {ksel})", filas_validacion(f["T1.23"], cal20, ksel, None, "T1.23"), resumen)
        imprimir(f"calibrado con T1.23, validado con T1.20 (k {ksel})", filas_validacion(f["T1.20"], cal23, ksel, None, "T1.20"), resumen)
    print("\n## Resumen\n")
    print("| validacion | error abs. medio v1 | error abs. medio nulo | filas donde gana v1 |")
    print("|---|---|---|---|")
    for t, a, b, g, n in resumen:
        print(f"| {t} | {a:.1f} % | {b:.1f} % | {g} de {n} |")
    print("\n## Constantes finales (T1.20 + T1.23, para estimador.rs)\n")
    c = cal_todo
    print(f"- k global = {c['k']:.5f} ms/token; k precarga = {c['kp']:.5f}; k mmap = {c['km']:.5f}")
    print(f"- EFIC_CABE = {c['efic']:.4f}")
    print("\n## Medianas de regimen de la PC (t >= 200), fuente de EFIC_CABE\n")
    print("| serie | base de main (ms) | mediana medida (ms) | mediana de t | modelo base/EFIC + k*t (ms) |")
    print("|---|---|---|---|---|")
    for b in f["T1.20"]["bloques"] + f["T1.23"]["bloques"]:
        if b[2] or len(b[4][0]) <= LO + 50:
            continue
        xs = [(i + 1, x) for s in b[4] for i, x in enumerate(s) if i >= LO]
        mt, mm = statistics.median(t for t, _ in xs), statistics.median(x for _, x in xs)
        print(f"| {b[0]} ({len(b[4][0])} tokens, {'T1.20' if b in f['T1.20']['bloques'] else 'T1.23'}) | {b[3]:.4f} | {mm:.2f} | {mt:.0f} | {b[3] / c['efic'] + c['k'] * mt:.2f} |")
    print(f"- arranque coordinador mmap: a = {c['a']['coord']:.2f} ms ({c['a']['coord'] * sum(math.exp(-t / TAU) for t in range(1, 513)) / 1000:.2f} s); nodo mmap: a = {c['a']['nodo']:.2f} ms")


if __name__ == "__main__":
    main()
