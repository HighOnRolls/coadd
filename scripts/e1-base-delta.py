# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""E1: ¿los expertos de una capa son base comun + deltas de rango bajo?

Mide, por capa y por tipo (gate/up/down), la energia singular acumulada del delta
(experto - base) en tres condiciones: nulo (base = ceros), sin alinear y alineado
por permutacion de neuronas (asignacion hungara). Escribe un JSON por capa apenas
la termina (nada se acumula en memoria entre capas).

Uso: python -I scripts/e1-base-delta.py MODELO.gguf SALIDA_DIR [capas separadas por coma]
"""
import json
import sys
import time

import gguf
import numpy as np
from scipy.optimize import linear_sum_assignment

RANGOS = [8, 16, 32, 64, 128]
RANGOS_CALIDAD = [32, 64, 128, 256]
TIPOS = ["gate", "up", "down"]
N_ACT = 512
BYTES_Q4 = 0.5625  # Q4_K = 4,5 bits por peso (aproximado)


def cargar(lector, capa, tipo):
    t = next(x for x in lector.tensors if x.name == f"blk.{capa}.ffn_{tipo}_exps.weight")
    return gguf.quants.dequantize(t.data, t.tensor_type).astype(np.float32)


def valores_sing2(m):
    """Cuadrados de los valores singulares (descendente) via Gram de la dimension chica."""
    g = m @ m.T if m.shape[0] <= m.shape[1] else m.T @ m
    v = np.linalg.eigvalsh(g.astype(np.float64))[::-1]
    return np.clip(v, 0, None)


def curva_energia(deltas):
    """Energia acumulada media sobre expertos (largo = dimension chica)."""
    acum = []
    for d in deltas:
        v = valores_sing2(d)
        tot = v.sum()
        acum.append(np.cumsum(v) / tot if tot > 0 else np.ones_like(v))
    return np.mean(acum, axis=0)


def salida_experto(g, u, d, x):
    a = x @ g.T
    return ((a / (1 + np.exp(-a))) * (x @ u.T)) @ d.T


def permutaciones(g, u, ref_g, ref_u):
    """Permutacion por experto que acerca (g,u) al de referencia; coseno de [gate|up] por neurona."""
    def norm(a, b):
        m = np.concatenate([a, b], axis=1)
        return m / (np.linalg.norm(m, axis=1, keepdims=True) + 1e-12)

    r = norm(ref_g, ref_u)
    perms = []
    for e in range(g.shape[0]):
        sim = r @ norm(g[e], u[e]).T  # [neurona ref, neurona e]
        _, col = linear_sum_assignment(-sim)
        perms.append(col)  # neurona ref i <- neurona col[i] del experto e
    return perms


def aplicar(perms, g, u, d):
    return (
        np.stack([g[e][p] for e, p in enumerate(perms)]),
        np.stack([u[e][p] for e, p in enumerate(perms)]),
        np.stack([d[e][:, p] for e, p in enumerate(perms)]),
    )


def err_rel(a, b):
    return float(np.linalg.norm(a - b) / np.linalg.norm(b))


def calidad(W, aligned, rng, n_exp=8):
    """Error relativo de la salida del experto con base + delta de rango r (por condicion)."""
    g, u, d = W
    x = rng.standard_normal((N_ACT, g.shape[2])).astype(np.float32)
    idx = np.linspace(0, g.shape[0] - 1, n_exp).astype(int)
    conds = {"nulo": W, "sin_alinear": W, "alineado": aligned}
    out = {}
    for nombre, (cg, cu, cd) in conds.items():
        bases = [m.mean(0) for m in (cg, cu, cd)] if nombre != "nulo" else [0, 0, 0]
        res = {r: [] for r in RANGOS_CALIDAD}
        for e in idx:
            ref = salida_experto(g[e], u[e], d[e], x)  # original (permutado = identico)
            svds = [np.linalg.svd(m[e] - bases[i], full_matrices=False) for i, m in enumerate((cg, cu, cd))]
            for r in RANGOS_CALIDAD:
                rec = [bases[i] + (s[0][:, :r] * s[1][:r]) @ s[2][:r] for i, s in enumerate(svds)]
                res[r].append(err_rel(salida_experto(*rec, x), ref))
        out[nombre] = {str(r): float(np.mean(v)) for r, v in res.items()}
    return out


def main():
    ruta, salida = sys.argv[1], sys.argv[2]
    capas = [int(c) for c in sys.argv[3].split(",")] if len(sys.argv) > 3 else list(range(16))
    capas_calidad = {capas[0], capas[len(capas) // 2], capas[-1]}
    lector = gguf.GGUFReader(ruta)
    rng = np.random.default_rng(1234)
    for capa in capas:
        t0 = time.time()
        W = [cargar(lector, capa, t) for t in TIPOS]
        g, u, d = W
        # alineacion 1: contra el experto 0; alineacion 2 (extra): contra la media de la 1
        p1 = permutaciones(g, u, g[0], u[0])
        A1 = aplicar(p1, g, u, d)
        p2 = permutaciones(*A1[:2], A1[0].mean(0), A1[1].mean(0))
        A2 = aplicar(p2, *A1)
        # verificacion funcional: la permutacion no cambia la salida del experto
        x = rng.standard_normal((16, g.shape[2])).astype(np.float32)
        verif = 0.0
        for e in (0, 17, 63):
            verif = max(verif, err_rel(salida_experto(A1[0][e], A1[1][e], A1[2][e], x),
                                        salida_experto(g[e], u[e], d[e], x)))
        assert verif < 1e-4, f"permutacion no equivalente: {verif}"
        res = {"capa": capa, "verif_permutacion": verif, "tipos": {}}
        for i, tipo in enumerate(TIPOS):
            res["tipos"][tipo] = {}
            for nombre, M in [("nulo", W[i]), ("sin_alinear", None), ("alineado", None), ("alineado_refinado", None)]:
                if nombre == "nulo":
                    deltas = list(W[i])
                else:
                    X = {"sin_alinear": W, "alineado": A1, "alineado_refinado": A2}[nombre][i]
                    deltas = list(X - X.mean(0))
                c = curva_energia(deltas)
                res["tipos"][tipo][nombre] = {
                    "energia_en_r": {str(r): float(c[r - 1]) for r in RANGOS},
                    "r90": int(np.searchsorted(c, 0.9) + 1),
                    "curva": [float(v) for v in c],
                }
        if capa in capas_calidad:
            res["calidad"] = calidad(W, A1, rng)
        with open(f"{salida}/capa{capa:02d}.json", "w") as f:
            json.dump(res, f)
        print(f"capa {capa} lista en {time.time() - t0:.0f}s verif={verif:.2e}", flush=True)


if __name__ == "__main__":
    main()
