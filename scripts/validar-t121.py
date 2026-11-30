# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.21: ajusta la curva de arranque (mmap) con los crudos de T1.20 y arma la tabla predicho/medido/nulo.

Uso: python -I scripts/validar-t121.py docs/reportes/T1.20-crudos > docs/reportes/T1.21-crudos/validacion.md
Exceso por token = ms_local_crudo[t] - REGIMEN_MS (t = 1..N; el indice 0 es el paso del prompt).
Candidatas (ambas con forma exponencial; solo cambia la parametrizacion del tamano):
  A) exceso(t) = a * exp(-t / tau), a y tau libres.
  B) exceso total S = k * GB mapeados, tau fijo; a = S / tau (con un solo bloque, GB = 15,4 fijo).
Validacion cruzada: se ajusta con 128 y se predice 512, y al reves. Nulo: sin arranque (exceso 0).
"""

import json
import statistics
import sys
from pathlib import Path

import numpy as np

REGIMEN_MS = 71.51182503751917  # dei estimar, ms_primero del bloque 0-29 en MELINA (T1.19, est-L0.json)
SEGUNDO_MS = 52.64652537231445  # idem, ms_segundo (bloque 30-47 en la principal)
GB_BLOQUE = 15.4  # bloque 0-29 de Q6_K mapeado (T1.20)
L_WIFI_MS = 12.1  # latencia por mensaje Wi-Fi (T1.12b)
SALTO_MS = 3.0
NULO_BLOQUE_MS = 117.5  # nulo de T1.20: "igual que T1.19 por cable"
NULO_NODO_MS = 44.2  # nulo: ms del bloque 0-17 de la principal (T1.4c, caso de ajuste)
NULO_SOLA_TOK_S = 3.82  # MELINA sola (T1.8)
TAUS = np.arange(10.0, 400.0, 1.0)


def leer_json(ruta: Path) -> dict:
    lineas = [x for x in ruta.read_text(encoding="utf-8").splitlines() if x.startswith('{"')]
    return json.loads(lineas[-1])


def cargar(carpeta: Path) -> list[np.ndarray]:
    return [np.array(leer_json(r)["ms_local_crudo"][1:]) for r in sorted(carpeta.glob("rep-*.out.txt"))]


def ajustar(series: list[np.ndarray], tau_fijo: float | None = None) -> tuple[float, float]:
    """Minimos cuadrados de exceso(t) = a * exp(-t/tau); devuelve (a, tau). a por forma cerrada."""
    taus = TAUS if tau_fijo is None else np.array([tau_fijo])
    mejor = (float("inf"), 0.0, 0.0)
    for tau in taus:
        num = den = 0.0
        for s in series:
            f = np.exp(-np.arange(1, len(s) + 1) / tau)
            num += float(np.dot(f, s - REGIMEN_MS))
            den += float(np.dot(f, f))
        a = max(num / den, 0.0)
        err = sum(float(np.sum((s - REGIMEN_MS - a * np.exp(-np.arange(1, len(s) + 1) / tau)) ** 2)) for s in series)
        if err < mejor[0]:
            mejor = (err, a, float(tau))
    return mejor[1], mejor[2]


def curva(a: float, tau: float, n: int) -> np.ndarray:
    return REGIMEN_MS + a * np.exp(-np.arange(1, n + 1) / tau)


def err_pct(p: float, m: float) -> float:
    return (p - m) / m * 100


def main() -> None:
    base = Path(sys.argv[1])
    s128, s512 = cargar(base / "melina"), cargar(base / "melina-513")
    m128 = float(np.mean([x.mean() for x in s128]))
    m512 = float(np.mean([x.mean() for x in s512]))
    tr128 = float(np.mean([x[96:128].mean() for x in s128]))
    tr512 = float(np.mean([x[384:512].mean() for x in s512]))
    perfil = lambda ss, n: np.mean([x[:n] for x in ss], axis=0)  # noqa: E731

    print("# T1.21 - validacion del arranque (generado por scripts/validar-t121.py)\n")
    print(f"Regimen = {REGIMEN_MS:.2f} ms (estimador). Medidos: media 128 = {m128:.1f}, media 512 = {m512:.1f}, "
          f"tokens 97-128 = {tr128:.1f}, tokens 385-512 = {tr512:.1f} ms.\n")

    # ---- ajuste y validacion cruzada
    a128, t128 = ajustar(s128)
    a512, t512 = ajustar(s512)
    aT, tT = ajustar(s128 + s512)
    # B: tau fijo = el de todo junto; S = k * GB, k sale de las dos series (un solo bloque)
    aB128, _ = ajustar(s128, tT)
    aB512, _ = ajustar(s512, tT)
    print("## Ajuste (exceso sobre el regimen)\n")
    print("| ajuste con | a (ms) | tau (tokens) | exceso total S (s) |")
    print("|---|---|---|---|")
    for n, a, t in (("128", a128, t128), ("512", a512, t512), ("128+512", aT, tT)):
        print(f"| {n} | {a:.1f} | {t:.0f} | {a * t / 1000:.2f} |")

    print("\n## Validacion cruzada (error de la media de ms por token)\n")
    print("| candidata | ajusta 128 -> predice 512 | ajusta 512 -> predice 128 | error absoluto medio |")
    print("|---|---|---|---|")
    filas = {}
    cand = {
        "nulo: sin arranque": (None, None),
        "A: a y tau libres": ((a128, t128), (a512, t512)),
        "B: S = k x GB, tau fijo": ((aB128, tT), (aB512, tT)),
    }
    for nombre, par in cand.items():
        if par[0] is None:
            p512 = p128 = REGIMEN_MS
        else:
            p512 = float(curva(*par[0], 512).mean())  # ajustado con 128, predice 512
            p128 = float(curva(*par[1], 128).mean())  # ajustado con 512, predice 128
        e1, e2 = err_pct(p512, m512), err_pct(p128, m128)
        filas[nombre] = (e1, e2)
        print(f"| {nombre} | {p512:.1f} ms ({e1:+.1f} %) | {p128:.1f} ms ({e2:+.1f} %) | {(abs(e1) + abs(e2)) / 2:.1f} % |")
    elegida = min((n for n in filas if not n.startswith("nulo")), key=lambda n: sum(abs(x) for x in filas[n]))
    print(f"\nElegida (menor error cruzado): **{elegida}**. Constantes finales (ajuste con 128+512): "
          f"a = {aT:.2f} ms, tau = {tT:.0f} tokens, S = {aT * tT / 1000:.3f} s para {GB_BLOQUE} GB "
          f"({aT * tT / GB_BLOQUE:.1f} ms por GB y por token-equivalente).")

    # ---- tabla predicho / medido / nulo
    def tok_s_wifi(ss: list[np.ndarray], i0: int, i1: int) -> float:
        return 1000 / float(np.mean([np.mean(leer_tok(r)[i0:i1]) for r in ss]))

    def leer_tok(ruta: Path) -> np.ndarray:
        return np.array(leer_json(ruta)["ms_token_crudo"][1:])

    reps128 = sorted((base / "melina").glob("rep-*.out.txt"))
    reps512 = sorted((base / "melina-513").glob("rep-*.out.txt"))
    pred_c128 = float(curva(aT, tT, 128).mean())
    pred_c512 = float(curva(aT, tT, 512).mean())
    red = L_WIFI_MS + SALTO_MS
    med_w128 = 1000 / float(np.mean([leer_tok(r)[:128].mean() for r in reps128]))
    med_w512 = 1000 / float(np.mean([leer_tok(r)[384:512].mean() for r in reps512]))
    pred_w128 = 1000 / (pred_c128 + SEGUNDO_MS + red)
    pred_wreg = 1000 / (REGIMEN_MS + SEGUNDO_MS + red)
    nulo_w = NULO_SOLA_TOK_S

    # nodo de la principal: tokens 385-512 de la corrida de 513 y media de la de 128
    def nodo(ruta: Path, n_pasos: int) -> list[float]:
        v = [float(x.split()[3]) for x in ruta.read_text(encoding="utf-8").splitlines() if x.startswith("calculo paso")]
        return [statistics.mean(v[i + 1 : i + n_pasos]) for i in range(0, len(v), n_pasos)]  # por corrida, sin el paso 0

    n513 = nodo(base / "nodo-principal-513.err", 513)
    n128 = nodo(base / "nodo-principal.err", 129)
    cola = [float(x.split()[3]) for x in (base / "nodo-principal-513.err").read_text(encoding="utf-8").splitlines()
            if x.startswith("calculo paso")]
    # ultimos 128 pasos de cada corrida de 513 (tokens 385-512)
    cola512 = statistics.mean(cola[i + 385 : i + 513][j] for i in range(0, len(cola), 513) for j in range(128))
    med_n128 = statistics.mean(n128)

    print("\n## Predicho / medido / nulo (error = (predicho - medido) / medido)\n")
    print("| caso | predicho | medido | error modelo | nulo | error nulo |")
    print("|---|---|---|---|---|---|")

    def fila(nombre, p, m, nulo, u):
        d = 2 if u == "tok/s" else 1
        print(f"| {nombre} | {p:.{d}f} {u} | {m:.{d}f} {u} | {err_pct(p, m):+.1f} % | {nulo:.{d}f} {u} | {err_pct(nulo, m):+.1f} % |")

    fila("coordinador 0-29, media 128 tokens (con arranque)", pred_c128, m128, REGIMEN_MS, "ms")
    fila("coordinador 0-29, media 512 tokens (con arranque)", pred_c512, m512, REGIMEN_MS, "ms")
    fila("coordinador 0-29, regimen (tokens 385-512)", REGIMEN_MS, tr512, NULO_BLOQUE_MS, "ms")
    fila("nodo principal 30-47, regimen (tokens 385-512)", SEGUNDO_MS, cola512, NULO_NODO_MS, "ms")
    fila("nodo principal 30-47, media 128 tokens", SEGUNDO_MS, med_n128, NULO_NODO_MS, "ms")
    fila("reparto completo por Wi-Fi, regimen (385-512)", pred_wreg, med_w512, nulo_w, "tok/s")
    fila("reparto completo por Wi-Fi, primeros 128", pred_w128, med_w128, nulo_w, "tok/s")
    print(f"\nNodo principal, medias por corrida de 513: {', '.join(f'{x:.1f}' for x in n513)} ms; de 129: "
          f"{', '.join(f'{x:.1f}' for x in n128)} ms. Red = L {L_WIFI_MS} + salto {SALTO_MS} ms (L de T1.12b, derivada de un medido de Wi-Fi: "
          "no es validacion independiente).")
    print(f"\nNulos: bloque = T1.19 por cable ({NULO_BLOQUE_MS} ms); nodo = caso de ajuste de la principal "
          f"({NULO_NODO_MS} ms, T1.4c); reparto = MELINA sola ({NULO_SOLA_TOK_S} tok/s, T1.8).")
    print(f"\nTexto para el codigo: ARRANQUE_A_MS = {aT:.2f}; ARRANQUE_TAU = {tT:.0f}; GB_REF = {GB_BLOQUE}")


if __name__ == "__main__":
    main()
