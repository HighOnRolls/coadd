# E3a: resumen de la traza de ruteo de gpt-oss-120b y simulacion offline de cache de expertos.
# Uso: python -I e3a-analisis.py <carpeta con .jsonl> <salida.md> [<salida.json>]
# Solo biblioteca estandar. Cada linea: {fase, pos, token, texto, expertos[capa][k], pesos}.
import json, sys, glob, os, random
from collections import Counter, OrderedDict

EXPERTOS = 128
FRANJA = 4406400            # bytes de una franja (gate, up o down) de un experto MXFP4 2880x2880
UNIDAD = 3 * FRANJA         # un experto de una capa = gate + up + down
CAPAS_BLOQUE = range(21, 36)  # el bloque de MELINA: capas 21..35 (15 capas)
RAM_BLOQUE = 10e9           # RAM disponible para el bloque (spec)
TRONCO = 25_880e6 - len(CAPAS_BLOQUE) * EXPERTOS * UNIDAD  # lo que no es experto en el bloque (aprox.)
SEMILLA = 12345


def cargar(carpeta):
    prompts = {}
    for ruta in sorted(glob.glob(os.path.join(carpeta, "*.jsonl"))):
        pasos = []
        with open(ruta, encoding="utf-8") as f:
            for l in f:
                if l.strip():
                    pasos.append(json.loads(l))
        prompts[os.path.splitext(os.path.basename(ruta))[0]] = pasos
    return prompts


def cubre(cuentas, frac):
    """Minimo de expertos que suman al menos frac de las selecciones."""
    total = sum(cuentas.values())
    acc = 0
    for n, (_, c) in enumerate(cuentas.most_common(), 1):
        acc += c
        if acc >= frac * total:
            return n
    return len(cuentas)


def estadistica_capas(prompts):
    """Por capa, sobre los tokens generados: distintos, cobertura 50/80/95 y repeticion token a token."""
    filas = []
    ncapas = len(next(iter(prompts.values()))[0]["expertos"])
    for c in range(ncapas):
        dist, c50, c80, c95, rep = [], [], [], [], []
        for pasos in prompts.values():
            gen = [p for p in pasos if p["fase"] == "generado"]
            cu = Counter(e for p in gen for e in p["expertos"][c])
            dist.append(len(cu)); c50.append(cubre(cu, .5)); c80.append(cubre(cu, .8)); c95.append(cubre(cu, .95))
            for a, b in zip(gen, gen[1:]):
                pa = set(a["expertos"][c]); pb = b["expertos"][c]
                rep.append(sum(1 for e in pb if e in pa) / len(pb))
        m = lambda v: sum(v) / len(v)
        filas.append((c, m(dist), m(c50), m(c80), m(c95), m(rep)))
    return filas


def simular(prompts, capas, capacidad_unidades):
    """Aciertos (sobre tokens generados) de las politicas, por prompt y global.
    Una unidad = (capa, experto). Cache fria al empezar cada prompt; el prompt entra al cache."""
    ids = list(prompts)
    tot_unidades = len(capas) * EXPERTOS
    rng = random.Random(SEMILLA)
    # frecuencia por prompt (solo tokens generados) para el "fijar los mas frecuentes"
    frec = {n: Counter((c, e) for p in pasos if p["fase"] == "generado" for c in capas for e in p["expertos"][c])
            for n, pasos in prompts.items()}
    res = {k: [0, 0] for k in ("lru", "fijo_otros", "fijo_oraculo", "token_anterior", "azar_fijo")}
    for n, pasos in prompts.items():
        # (ii) fijo: los mas frecuentes de los OTROS prompts (honesto) y de este mismo (cota superior)
        otros = Counter()
        for m, f in frec.items():
            if m != n:
                otros.update(f)
        fijo_otros = {u for u, _ in otros.most_common(capacidad_unidades)}
        fijo_orac = {u for u, _ in frec[n].most_common(capacidad_unidades)}
        # nulo: conjunto fijo al azar de la misma capacidad
        todas = [(c, e) for c in capas for e in range(EXPERTOS)]
        azar = set(rng.sample(todas, min(capacidad_unidades, len(todas))))
        lru = OrderedDict()
        prev = None
        for p in pasos:
            usados = [(c, e) for c in capas for e in p["expertos"][c]]
            gen = p["fase"] == "generado"
            if gen:
                res["fijo_otros"][0] += sum(u in fijo_otros for u in usados); res["fijo_otros"][1] += len(usados)
                res["fijo_oraculo"][0] += sum(u in fijo_orac for u in usados); res["fijo_oraculo"][1] += len(usados)
                res["azar_fijo"][0] += sum(u in azar for u in usados); res["azar_fijo"][1] += len(usados)
                res["lru"][0] += sum(u in lru for u in usados); res["lru"][1] += len(usados)
                if prev is not None:
                    res["token_anterior"][0] += sum(u in prev for u in usados); res["token_anterior"][1] += len(usados)
            # actualizar LRU (todos los tokens, tambien los del prompt)
            for u in usados:
                if u in lru:
                    lru.move_to_end(u)
                else:
                    lru[u] = 1
                    if len(lru) > capacidad_unidades:
                        lru.popitem(last=False)
            prev = set(usados)
    return {k: (a / b if b else float("nan")) for k, (a, b) in res.items()}, tot_unidades


def main():
    carpeta, salida_md = sys.argv[1], sys.argv[2]
    prompts = cargar(carpeta)
    ngen = {n: sum(p["fase"] == "generado" for p in v) for n, v in prompts.items()}
    npr = {n: sum(p["fase"] == "prompt" for p in v) for n, v in prompts.items()}
    capas_total = len(next(iter(prompts.values()))[0]["expertos"])
    k = len(next(iter(prompts.values()))[0]["expertos"][0])
    filas = estadistica_capas(prompts)
    m = []
    m.append("# E3a: resumen de la traza de ruteo (gpt-oss-120b, MELINA)\n")
    m.append(f"Prompts: {', '.join(f'{n} (prompt {npr[n]} tok, generados {ngen[n]})' for n in prompts)}. "
             f"Capas trazadas: {capas_total}; expertos por capa: {EXPERTOS}; k = {k}.\n")
    m.append(f"Una unidad (capa, experto) = gate+up+down = {UNIDAD} B ({UNIDAD/1e6:.2f} MB); franja = {FRANJA} B.\n")
    m.append("## Por capa (tokens generados; media entre prompts)\n")
    m.append("| capa | distintos | cubren 50 % | cubren 80 % | cubren 95 % | repeticion token a token |\n|---|---|---|---|---|---|")
    for c, d, a, b, e, r in filas:
        m.append(f"| {c} | {d:.1f} | {a:.1f} | {b:.1f} | {e:.1f} | {100*r:.1f} % |")
    mm = lambda i: sum(f[i] for f in filas) / len(filas)
    m.append(f"| **media** | {mm(1):.1f} | {mm(2):.1f} | {mm(3):.1f} | {mm(4):.1f} | {100*mm(5):.1f} % |\n")
    por_tok_todo = capas_total * k * UNIDAD
    por_tok_bloque = len(CAPAS_BLOQUE) * k * UNIDAD
    m.append(f"Bytes por token si nada estuviera en RAM: modelo entero {capas_total} capas x {k} x {UNIDAD/1e6:.2f} MB = "
             f"{por_tok_todo/1e9:.3f} GB; bloque 21-35 = {por_tok_bloque/1e9:.3f} GB.\n")
    cap = int((RAM_BLOQUE - TRONCO) // UNIDAD)
    sim, tot = simular(prompts, list(CAPAS_BLOQUE), cap)
    m.append(f"## Simulacion: bloque 21-35, {RAM_BLOQUE/1e9:.0f} GB de RAM (tronco ~{TRONCO/1e9:.2f} GB, quedan {cap} de {tot} unidades = {100*cap/tot:.1f} %)\n")
    m.append("Cache fria al empezar cada prompt; se cuentan aciertos solo en tokens generados.\n")
    m.append("| politica | aciertos | MB a leer por token (bloque) |\n|---|---|---|")
    nombres = [("azar_fijo", "nulo: conjunto fijo al azar"), ("lru", "(i) LRU de unidades"),
               ("fijo_otros", "(ii) fijar los mas frecuentes (elegidos con los otros prompts)"),
               ("fijo_oraculo", "(ii) fijar los mas frecuentes (cota: del mismo prompt)"),
               ("token_anterior", "(iii) expertos del token anterior")]
    for key, nom in nombres:
        h = sim[key]
        m.append(f"| {nom} | {100*h:.1f} % | {(1-h)*por_tok_bloque/1e6:.0f} |")
    m.append(f"| sin cache | 0 % | {por_tok_bloque/1e6:.0f} |\n")
    open(salida_md, "w", encoding="utf-8").write("\n".join(m) + "\n")
    if len(sys.argv) > 3:
        json.dump({"capas": filas, "sim": sim, "cap_unidades": cap, "unidades": tot, "bytes_token_bloque": por_tok_bloque,
                   "bytes_token_modelo": por_tok_todo}, open(sys.argv[3], "w"), indent=1)
    print("\n".join(m))


if __name__ == "__main__":
    main()
