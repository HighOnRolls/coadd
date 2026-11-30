# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.25: predicho (T1.24b-crudos/repartos.json, via elegidos.json) contra medido en R1/R2/R3, con orden y nulo.

Uso: python -I scripts/validar-t125.py docs/reportes/T1.25-crudos > docs/reportes/T1.25-crudos/validacion.md
Medido: regimen = tokens 385-512, primeros 128 = tokens 1-128 (el token 0 es el prompt y se descarta).
Nulo: "todos iguales a T1.4c medido en T1.23 caso 1": 6,98 tok/s en regimen y 6,12 en los primeros 128.
"""

import json
import statistics
import sys
from pathlib import Path

NULO = {"regimen": 6.98, "primeros128": 6.12}
RANGOS = {"regimen": (384, 512), "primeros128": (0, 128)}


def leer_json(ruta: Path) -> dict:
    lineas = [x for x in ruta.read_text(encoding="utf-8").splitlines() if x.startswith('{"')]
    return json.loads(lineas[-1])


def pasos_nodo(ruta: Path) -> list[float]:
    """'calculo paso N ms' de la ultima sesion, sin el paso 0 (prompt)."""
    ses: list[list[float]] = []
    for x in ruta.read_text(encoding="utf-8", errors="replace").splitlines():
        p = x.split()
        if len(p) >= 4 and p[0] == "calculo" and p[1] == "paso":
            if p[2] == "0":
                ses.append([])
            elif ses:
                ses[-1].append(float(p[3].replace(",", ".")))
    return ses[-1] if ses else []


def media(s: list[float], i0: int, i1: int) -> float:
    return statistics.mean(s[i0:i1])


def err(p: float, m: float) -> float:
    return (p - m) / m * 100


def orden(vals: dict[str, float]) -> list[str]:
    return sorted(vals, key=lambda k: -vals[k])


def main() -> None:
    base = Path(sys.argv[1])
    el = json.loads((base / "elegidos.json").read_text(encoding="utf-8-sig"))["elegidos"]
    med: dict[str, dict] = {}
    for r in el:
        d = base / r
        js = [leer_json(f) for f in sorted(d.glob("rep-*.out.txt"))]
        tok = [j["ms_token_crudo"][1:] for j in js]
        loc = [j["ms_local_crudo"][1:] for j in js]
        pref = "nodo-pc-rep-" if r == "R3" else "nodo-rep-"
        nodo = [pasos_nodo(d / f"{pref}{i}.err") for i in range(1, len(js) + 1)]
        m: dict = {"n": len(js)}
        for rng, (i0, i1) in RANGOS.items():
            tps = [1000 / media(t, i0, i1) for t in tok]
            m[rng] = {"tps": tps, "media": statistics.mean(tps), "min": min(tps), "max": max(tps),
                      "ms_coord": statistics.mean(media(s, i0, i1) for s in loc),
                      "ms_nodo": statistics.mean(media(s, i0, i1) for s in nodo if len(s) >= i1)}
        med[r] = m

    print("# T1.25 - validacion (generado por scripts/validar-t125.py)\n")
    print("Error = (estimacion - medido) / medido. Nulo = 6,98 tok/s en regimen y 6,12 en primeros 128 para los tres (T1.4c medido en T1.23 caso 1). "
          "Rango = minimo-maximo de las corridas.\n")
    print("| reparto | rango de tokens | predicho tok/s | medido tok/s (media) | rango corridas | corridas | error modelo | nulo | error nulo | gana al nulo |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    for rng, clave in (("regimen", "regimen_pred_tok_s"), ("primeros128", "primeros128_pred_tok_s")):
        for r, e in el.items():
            m = med[r][rng]
            em, en = err(e[clave], m["media"]), err(NULO[rng], m["media"])
            g = "si" if abs(em) < abs(en) else "NO"
            etiqueta = f"{r} {e['coordina'][:8]} {e['capas_coordinador']} / {e['capas_nodo']}"
            print(f"| {etiqueta} | {rng} | {e[clave]:.2f} | {m['media']:.2f} | {m['min']:.2f}-{m['max']:.2f} | {med[r]['n']} | {em:+.1f} % | {NULO[rng]:.2f} | {en:+.1f} % | {g} |")

    print("\n## Orden de los repartos (de mayor a menor tok/s)\n")
    print("| rango | orden predicho | orden medido | coinciden | menor distancia entre medidos vs. mayor rango de corridas |")
    print("|---|---|---|---|---|")
    for rng, clave in (("regimen", "regimen_pred_tok_s"), ("primeros128", "primeros128_pred_tok_s")):
        op = orden({r: e[clave] for r, e in el.items()})
        om = orden({r: med[r][rng]["media"] for r in el})
        mm = sorted(med[r][rng]["media"] for r in el)
        gap = min(b - a for a, b in zip(mm, mm[1:]))
        ruido = max(med[r][rng]["max"] - med[r][rng]["min"] for r in el)
        print(f"| {rng} | {' > '.join(op)} | {' > '.join(om)} | {'si' if op == om else 'NO'} | {gap:.2f} vs {ruido:.2f} tok/s ({'separa' if gap > ruido else 'NO separa'}) |")

    print("\n## Por maquina (ms por token, media de las corridas)\n")
    print("| reparto | rango | coordinador predicho | coordinador medido | nodo predicho | nodo medido |")
    print("|---|---|---|---|---|---|")
    for r, e in el.items():
        for rng in RANGOS:
            m = med[r][rng]
            print(f"| {r} | {rng} | {e['ms_primero']:.1f} | {m['ms_coord']:.1f} | {e['ms_segundo']:.1f} | {m['ms_nodo']:.1f} |")
    print("\n(El `ms_primero`/`ms_segundo` predicho es el de regimen; en primeros 128 el medido incluye el arranque.)")

    print("\n## Corridas individuales (tok/s por corrida)\n")
    for r in el:
        print(f"- {r}: regimen {', '.join(f'{x:.2f}' for x in med[r]['regimen']['tps'])}; primeros 128 {', '.join(f'{x:.2f}' for x in med[r]['primeros128']['tps'])}")


if __name__ == "__main__":
    main()
