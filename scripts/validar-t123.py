# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.23: predicho (dei estimar, commiteado antes de medir) contra medido, con dos nulos.

Uso: python -I scripts/validar-t123.py docs/reportes/T1.23-crudos docs/reportes/T1.20-crudos > docs/reportes/T1.23-crudos/validacion.md
Nulo A "sin arranque": regimen de `dei estimar` (ms_primero, ms_segundo, tok_s).
Nulo B "igual que T1.20": ms medidos en T1.20 para el bloque de esa maquina, en el mismo rango de tokens.
Caso 2 a 257 tokens: el estimador solo se corrio con --primeros 128 y 512; el predicho de 257 y de los
ultimos 64 se recalcula con la misma curva (A, TAU de dei estimar, T1.21) y se comprueba antes que reproduce
los tok_s_primeros_n de los dos JSON registrados.
"""

import json
import math
import statistics
import sys
from pathlib import Path

import numpy as np

A_MS, TAU = 124.43, 52.0  # curva de arranque de T1.21 (crates/dei-cli, ARRANQUE_A_MS / ARRANQUE_TAU)


def leer_json(ruta: Path) -> dict:
    lineas = [x for x in ruta.read_text(encoding="utf-8").splitlines() if x.startswith('{"')]
    return json.loads(lineas[-1])


def pasos_nodo(ruta: Path) -> list[list[float]]:
    """Lista de sesiones; cada una es la lista de 'calculo paso N ms' sin el paso 0 (prompt)."""
    ses: list[list[float]] = []
    for x in ruta.read_text(encoding="utf-8", errors="replace").splitlines():
        p = x.split()
        if len(p) >= 4 and p[0] == "calculo" and p[1] == "paso":
            if p[2] == "0":
                ses.append([])
            elif ses:
                ses[-1].append(float(p[3].replace(",", ".")))
    return ses


def err(p: float, m: float) -> float:
    return (p - m) / m * 100


def media_rango(series: list[list[float]], i0: int, i1: int) -> float:
    return statistics.mean(statistics.mean(s[i0:i1]) for s in series)


def exceso_pred(n: int) -> float:
    return sum(A_MS * math.exp(-t / TAU) for t in range(1, n + 1))


def cargar_caso(base: Path, caso: str):
    d = base / caso
    reps = sorted(d.glob("rep-*.out.txt"))
    js = [leer_json(r) for r in reps]
    loc = [j["ms_local_crudo"][1:] for j in js]
    tok = [j["ms_token_crudo"][1:] for j in js]
    return d, loc, tok


def pred(base: Path, caso: str, n: int) -> dict:
    return json.loads((base / f"prediccion-{caso}-primeros{n}.json").read_text(encoding="utf-8-sig"))["repartido"]


def main() -> None:
    base, t120 = Path(sys.argv[1]), Path(sys.argv[2])
    filas: list[tuple] = []  # (caso, rango, magnitud, predicho, medido, nuloA, nuloB, unidad)

    # ---- T1.20 (nulo B): coordinador MELINA y nodo PC en los mismos rangos
    mel513 = [leer_json(r)["ms_local_crudo"][1:] for r in sorted((t120 / "melina-513").glob("rep-*.out.txt"))]
    pc513 = pasos_nodo(t120 / "nodo-principal-513.err")
    tok513 = [leer_json(r)["ms_token_crudo"][1:] for r in sorted((t120 / "melina-513").glob("rep-*.out.txt"))]
    mel129 = [leer_json(r)["ms_local_crudo"][1:] for r in sorted((t120 / "melina").glob("rep-*.out.txt"))]
    pc129 = pasos_nodo(t120 / "nodo-principal.err")

    # ---- caso 1: coordinador PC 0-17 (precarga), nodo MELINA 18-47 con mmap, 513 tokens
    d1, loc1, tok1 = cargar_caso(base, "caso1")
    nodo1 = [pasos_nodo(d1 / f"nodo-rep-{i}.err")[0] for i in range(1, len(loc1) + 1)]
    p128, p512 = pred(base, "caso1", 128), pred(base, "caso1", 512)
    rangos1 = {"primeros 128": (0, 128, p128), "regimen (385-512)": (384, 512, p512)}
    for nombre, (i0, i1, p) in rangos1.items():
        nodo_pc_t120 = media_rango(pc129, i0, i1) if i1 <= 128 else media_rango(pc513, i0, i1)
        nodo_mel_t120 = media_rango(mel129, i0, i1) if i1 <= 128 else media_rango(mel513, i0, i1)
        nb = 1000 / (nodo_pc_t120 + nodo_mel_t120 + p["ms_red"])
        na = 1000 / (p["ms_primero"] + p["ms_segundo"] + p["ms_red"])
        mpc, mme = media_rango(loc1, i0, i1), media_rango(nodo1, i0, i1)
        mt = 1000 / media_rango(tok1, i0, i1)
        pt = p["tok_s_primeros_n"] if nombre.startswith("primeros") else p["tok_s"]
        # rol de cada maquina: coordinador=PC (T1.20: nodo PC), nodo=MELINA (T1.20: coordinador MELINA)
        filas += [
            ("1", nombre, "coordinador PC 0-17", p["ms_primero"], mpc, p["ms_primero"], nodo_pc_t120, "ms"),
            ("1", nombre, "nodo MELINA 18-47 (mmap)", p["ms_segundo"], mme, p["ms_segundo"], nodo_mel_t120, "ms"),
            ("1", nombre, "reparto Wi-Fi", pt, mt, na, nb, "tok/s"),
        ]

    # exceso del nodo con mmap (caso 1) sobre su regimen medido (tokens 385-512), como en T1.20
    reg1 = media_rango(nodo1, 384, 512)
    exc1 = [sum(x - reg1 for x in s[:512]) / 1000 for s in nodo1]
    exc1_pc = [sum(x - media_rango(loc1, 384, 512) for x in s[:512]) / 1000 for s in loc1]

    # ---- caso 2: coordinador MELINA 0-29-sc (mmap), nodo PC 30-47 precargado, 257 tokens
    d2, loc2, tok2 = cargar_caso(base, "caso2")
    pcs = pasos_nodo(d2 / "nodo-pc.err")[1:]  # la primera sesion es el calentamiento
    q128, q512 = pred(base, "caso2", 128), pred(base, "caso2", 512)
    # la curva reproduce los dos JSON registrados (si no, el predicho de 257 no seria comparable)
    for n, q in ((128, q128), (512, q512)):
        rep = 1000 / ((q["ms_primero"] * n + exceso_pred(n) + (q["ms_segundo"] + q["ms_red"]) * n) / n)
        assert abs(rep - q["tok_s_primeros_n"]) < 0.05, (n, rep, q["tok_s_primeros_n"])
    reg_ms = q512["ms_primero"] + q512["ms_segundo"] + q512["ms_red"]
    for nombre, (i0, i1) in {"257 completos": (0, 257), "ultimos 64": (193, 257)}.items():
        n = i1 - i0
        ex = sum(A_MS * math.exp(-t / TAU) for t in range(i0 + 1, i1 + 1)) / n  # ms medios de exceso en el rango
        pc_ms = q512["ms_primero"] + ex
        pt = 1000 / (reg_ms + ex)
        na = 1000 / reg_ms
        nb = 1000 / (media_rango(mel513, i0, i1) + media_rango(pc513, i0, i1) + q512["ms_red"])
        filas += [
            ("2", nombre, "coordinador MELINA 0-29 (mmap)", pc_ms, media_rango(loc2, i0, i1), q512["ms_primero"], media_rango(mel513, i0, i1), "ms"),
            ("2", nombre, "nodo PC 30-47", q512["ms_segundo"], media_rango(pcs, i0, i1), q512["ms_segundo"], media_rango(pc513, i0, i1), "ms"),
            ("2", nombre, "reparto Wi-Fi", pt, 1000 / media_rango(tok2, i0, i1), na, nb, "tok/s"),
        ]
    _ = (pc129, tok513)

    print("# T1.23 - validacion (generado por scripts/validar-t123.py)\n")
    print("Error = (estimacion - medido) / medido. 'Gana al nulo' compara el error absoluto del modelo con el del mejor de los dos nulos.\n")
    print("| caso | rango | magnitud | predicho | medido | error modelo | nulo A sin arranque | error A | nulo B igual que T1.20 | error B | gana al mejor nulo |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    for caso, rango, mag, p, m, na, nb, u in filas:
        d = 2 if u == "tok/s" else 1
        em, ea, eb = err(p, m), err(na, m), err(nb, m)
        gana = "si" if abs(em) < min(abs(ea), abs(eb)) else "NO"
        print(f"| {caso} | {rango} | {mag} | {p:.{d}f} {u} | {m:.{d}f} {u} | {em:+.1f} % | {na:.{d}f} | {ea:+.1f} % | {nb:.{d}f} | {eb:+.1f} % | {gana} |")

    print("\n## Corridas individuales (media de ms por token, tokens 1..N)\n")
    print(f"- caso 1, coordinador PC: {', '.join(f'{statistics.mean(s):.1f}' for s in loc1)}; nodo MELINA: {', '.join(f'{statistics.mean(s):.1f}' for s in nodo1)} ms; total tok/s: {', '.join(f'{1000 / statistics.mean(s):.2f}' for s in tok1)}")
    print(f"- caso 2, coordinador MELINA: {', '.join(f'{statistics.mean(s):.1f}' for s in loc2)}; nodo PC: {', '.join(f'{statistics.mean(s):.1f}' for s in pcs)} ms; total tok/s: {', '.join(f'{1000 / statistics.mean(s):.2f}' for s in tok2)}")
    print("\n## Perfil por tramos de 128 tokens, caso 1 (ms por token)\n")
    print("| tramo | coordinador PC | nodo MELINA (mmap) |")
    print("|---|---|---|")
    for i0 in range(0, 512, 128):
        print(f"| {i0 + 1}-{i0 + 128} | {media_rango(loc1, i0, i0 + 128):.1f} | {media_rango(nodo1, i0, i0 + 128):.1f} |")
    print(f"\n## Arranque en el nodo con mmap (caso 1)\n\nExceso total sobre su regimen medido ({reg1:.1f} ms, tokens 385-512), suma de los primeros 512 tokens: "
          f"{', '.join(f'{x:.2f}' for x in exc1)} s por corrida (media {statistics.mean(exc1):.2f} s). "
          f"Mismo calculo para el coordinador PC con precarga (control): {', '.join(f'{x:.2f}' for x in exc1_pc)} s.")
    print("\n## Caso 2: perfil por tramos (ms por token, coordinador MELINA)\n")
    print("| tramo | coordinador MELINA | nodo PC |")
    print("|---|---|---|")
    for i0, i1 in ((0, 32), (32, 64), (64, 128), (128, 192), (192, 257)):
        print(f"| {i0 + 1}-{i1} | {media_rango(loc2, i0, i1):.1f} | {media_rango(pcs, i0, i1):.1f} |")
    a = np.array(loc2).mean(axis=0)
    print(f"\nExceso del coordinador MELINA sobre sus ultimos 64 tokens ({np.mean(a[193:257]):.1f} ms): {float(np.sum(a - np.mean(a[193:257]))) / 1000:.2f} s en 257 tokens.")


if __name__ == "__main__":
    main()
