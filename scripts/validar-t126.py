# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.26: primer pedido de `servir` con --calentar 0/64/256, predicho contra medido, con nulo.

Uso: python -I scripts/validar-t126.py docs/reportes/T1.26-crudos > docs/reportes/T1.26-crudos/validacion.md
Medido: `timings.tok_s` de la respuesta (decodes por segundo), `timings.prompt_ms` (hasta el primer token),
arranque = segundos de `servir` hasta que /health da 200 (tiempos.csv). Nulo: B y C iguales a A medido.
Umbral de la recomendacion: 90 % de 6,98 tok/s (regimen de T1.23 caso 1).
"""

import csv
import json
import statistics
import sys
from pathlib import Path

REGIMEN_T123 = 6.98
VARIANTES = (("A", 0), ("B", 64), ("C", 256))


def err(p: float, m: float) -> float:
    return (p - m) / m * 100


def main() -> None:
    base = Path(sys.argv[1])
    med = base / "medicion"
    pred = json.loads((base / "prediccion.json").read_text(encoding="utf-8"))
    arranque = {}
    for f in csv.DictReader((med / "tiempos.csv").read_text(encoding="utf-8").splitlines()):
        arranque[f["corrida"]] = float(f["arranque_s"])
    datos: dict[str, dict[str, list[float]]] = {}
    avisos = []
    for v, _ in VARIANTES:
        d = {"tok_s": [], "ttft_s": [], "arranque_s": []}
        for ruta in sorted(med.glob(f"respuesta-{v}-*.json")):
            r = json.loads(ruta.read_text(encoding="utf-8"))
            if r["usage"]["completion_tokens"] != 128:
                avisos.append(f"{ruta.name}: {r['usage']['completion_tokens']} tokens (no 128)")
            d["tok_s"].append(r["timings"]["tok_s"])
            d["ttft_s"].append(r["timings"]["prompt_ms"] / 1000.0)
            d["arranque_s"].append(arranque[ruta.stem.removeprefix("respuesta-")])
        datos[v] = d
    m = {v: {k: statistics.mean(x) for k, x in d.items()} for v, d in datos.items()}
    a = m["A"]["tok_s"]
    print("| variante | calentar | n | tok/s medido (3 corridas) | predicho | error modelo | nulo (= A) | error nulo | gana al nulo | 1.er token (s) | arranque hasta /health (s) | costo de calentar medido (s) | costo predicho (s) |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for v, n in VARIANTES:
        t = m[v]["tok_s"]
        p = pred[v]["tok_s_primer_pedido"]
        nulo = a
        em, en = err(p, t), err(nulo, t)
        gana = "-" if v == "A" else ("si" if abs(em) < abs(en) else "NO")
        cs = "|".join(f"{x:.2f}" for x in datos[v]["tok_s"])
        costo = m[v]["arranque_s"] - m["A"]["arranque_s"]
        print(
            f"| {v} | {n} | {len(datos[v]['tok_s'])} | {t:.2f} ({cs}) | {p:.2f} | {em:+.1f} % | {nulo:.2f} | {en:+.1f} % | {gana} "
            f"| {m[v]['ttft_s']:.2f} | {m[v]['arranque_s']:.1f} | {costo:.1f} | {pred[v]['calentamiento_s']:.1f} |"
        )
    umbral = 0.9 * REGIMEN_T123
    print(f"\nUmbral 90 % de {REGIMEN_T123} = {umbral:.2f} tok/s.")
    ok = [(n, v) for v, n in VARIANTES if m[v]["tok_s"] >= umbral]
    if ok:
        n, v = min(ok)
        print(f"Menor N medido que lo logra: {n} (variante {v}, {m[v]['tok_s']:.2f} tok/s).")
    else:
        print("Ninguna variante medida llega al umbral.")
    for x in avisos:
        print(f"AVISO: {x}")


main()
