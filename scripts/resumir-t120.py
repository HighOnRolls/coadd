# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.20: calculo del coordinador (MELINA, capas 0-29 con mmap) por tramos de tokens y RAM libre.

Uso: python -I scripts/resumir-t120.py docs/reportes/T1.20-crudos
Lee `melina/` (3 corridas de 128 tokens) y `melina-513/` (2 corridas de 512 tokens).
"""

import csv
import json
import statistics
import sys
from pathlib import Path

PREDICHO_MS = 71.5  # dei estimar, ms_primero (T1.19)
T119_MS = (116.0, 119.0)  # ms_local_crudo medio de T1.19 por cable


def leer_json(ruta: Path) -> dict:
    lineas = [x for x in ruta.read_text(encoding="utf-8").splitlines() if x.startswith('{"')]
    return json.loads(lineas[-1])


def tabla(m: Path, tramo: int) -> tuple[float, float]:
    """Imprime la tabla por tramos; devuelve (media de todo, media del ultimo tramo)."""
    reps = sorted(m.glob("rep-*.out.txt"))
    datos = [leer_json(r) for r in reps]
    n = len(datos[0]["ms_local_crudo"]) - 1
    cab = " | ".join(f"{i + 1}-{min(i + tramo, n)}" for i in range(0, n, tramo))
    print(f"\n**{m.name}** (ms de calculo del coordinador por token, tramos de {tramo})\n")
    print(f"| corrida | media {n} | {cab} | ms_token medio |")
    print("|---|---|" + "---|" * len(range(0, n, tramo)) + "---|")
    medias, ultimos = [], []
    for r, d in zip(reps, datos):
        loc = d["ms_local_crudo"][1:]  # el 0 es el paso del prompt
        tr = [statistics.mean(loc[i : i + tramo]) for i in range(0, len(loc), tramo)]
        medias.append(statistics.mean(loc))
        ultimos.append(tr[-1])
        mt = statistics.mean(d["ms_token_crudo"])
        print(f"| {r.stem.split('.')[0]} | {medias[-1]:.1f} | " + " | ".join(f"{x:.1f}" for x in tr) + f" | {mt:.1f} |")
    return statistics.mean(medias), statistics.mean(ultimos)


def ram(m: Path) -> None:
    with (m / "ram.csv").open(encoding="utf-8") as f:
        filas = [r for r in csv.DictReader(f) if r["dei_ws_gb"]]
    horas = [x[11:19] for x in (m / "marcas.txt").read_text(encoding="utf-8").split() if x.startswith("20")]
    for nombre, desde, hasta in (
        ("calentamiento (carga incluida)", "00:00:00", horas[0]),
        ("corridas medidas", horas[0], horas[-1]),
    ):
        rep = [r for r in filas if desde <= r["hora"][:8] <= hasta]
        lr = [float(r["ram_libre_gb"]) for r in rep]
        wr = [float(r["dei_ws_gb"]) for r in rep]
        print(
            f"- {m.name}, {nombre} ({len(rep)} muestras): RAM libre min {min(lr):.2f}, mediana "
            f"{statistics.median(lr):.2f}, max {max(lr):.2f} GiB; working set de dei mediana "
            f"{statistics.median(wr):.2f}, max {max(wr):.2f} GB"
        )


def main() -> None:
    base = Path(sys.argv[1])
    m128, u128 = tabla(base / "melina", 32)
    m512, u512 = tabla(base / "melina-513", 128)
    print("\n**Predicho contra medido** (error = (estimacion - medido) / medido)\n")
    print("| estimacion | ms | vs media 128 | vs tramo 97-128 | vs media 512 | vs tramo 385-512 |")
    print("|---|---|---|---|---|---|")
    for nombre, v in (
        ("estimador (ms_primero)", PREDICHO_MS),
        ("nulo: T1.19 por cable", statistics.mean(T119_MS)),
    ):
        errs = [100 * (v - x) / x for x in (m128, u128, m512, u512)]
        print(f"| {nombre} | {v:.1f} | " + " | ".join(f"{e:+.1f} %" for e in errs) + " |")
    print(f"\nMedidos: media 128 = {m128:.1f}, tramo 97-128 = {u128:.1f}, media 512 = {m512:.1f}, tramo 385-512 = {u512:.1f} ms\n")
    exceso = (m512 - u512) * 512 / 1000
    print(f"Costo de arranque por proceso (512 tokens, sobre el tramo final): {exceso:.1f} s\n")
    ram(base / "melina")
    ram(base / "melina-513")


if __name__ == "__main__":
    main()
