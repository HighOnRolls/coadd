# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Resume los crudos de T0.11 (medianas y diferencias). Uso: resumir-t011.py <carpeta>"""
import glob, json, re, statistics, sys

d = sys.argv[1]

def cargar(patron):
    return [json.load(open(f, encoding="utf-8-sig")) for f in sorted(glob.glob(f"{d}/{patron}"), key=lambda f: int(re.findall(r"(\d+)\.json$", f)[-1]))]

def med(rs, k):
    return [r[k]["media"] for r in rs]

print("== velocidad (tok/s), una repeticion por proceso")
res = {}
for v in ("actual", "portable"):
    rs = cargar(f"vel-{v}-*.json")
    pp, tg = med(rs, "pp512_tps"), med(rs, "tg128_tps")
    res[v] = (statistics.median(pp), statistics.median(tg))
    print(f"{v}: n={len(rs)} pp={[round(x, 2) for x in pp]} mediana={res[v][0]:.2f}")
    print(f"{' ' * len(v)}  tg={[round(x, 2) for x in tg]} mediana={res[v][1]:.2f}")
for i, n in enumerate(("pp512", "tg128")):
    print(f"portable/actual {n}: {100 * (res['portable'][i] / res['actual'][i] - 1):+.1f} %")

print("== quitar DLL")
pasos = dict(re.findall(r"paso (\d+) variante (\w+)", open(f"{d}/quitar-pasos.txt").read()))
base = None
for p, var in pasos.items():
    rs = cargar(f"quitar-{p}-bench-*.json")
    tg = med(rs, "tg128_tps"); pp = med(rs, "pp512_tps")
    m = statistics.median(tg)
    base = base or m
    print(f"paso {p} {var}: tg={[round(x, 2) for x in tg]} mediana={m:.2f} ({100 * (m / base - 1):+.1f} % vs paso 1) pp mediana={statistics.median(pp):.2f}")
