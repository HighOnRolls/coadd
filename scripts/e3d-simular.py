# E3d parte A: simulacion de politicas de cache de expertos para el nodo de MELINA (capas 7-35, gpt-oss-120b).
# Uso: python -I e3d-simular.py <carpeta con .jsonl de E3a> <salida.md> <salida.json>
# Solo biblioteca estandar. Reusa la traza de E3a (cada linea: {fase, pos, token, expertos[capa][k]}).
import json, sys, glob, os, random
from collections import Counter, OrderedDict

EXPERTOS = 128
FRANJA = 4406400
UNIDAD = 3 * FRANJA                    # un experto de una capa = gate + up + down
CAPAS = list(range(7, 36))             # bloque de MELINA en E3c: capas 7..35
CAP_BYTES = 6e9                        # RAM util para el bloque (spec; no hay working set medido de T3.x para este bloque)
# tronco por capa: de E3a (bloque 21-35: 25,88 GB de archivo menos los expertos), aproximado
TRONCO_CAPA = (25_880e6 - 15 * EXPERTOS * UNIDAD) / 15
PAG = 65536                            # granularidad de la LRU de paginas (lectura de 64 KiB, como el mmap en E3a (a))
PAG_FRANJA = -(-FRANJA // PAG)         # paginas por franja
# calibracion con E3c (MELINA 7-35, 1,955 tok/s, 257 MB/token de disco a 0,55 GB/s)
TPS_E3C, MB_TOKEN_E3C, BW_E3C = 1.955, 257.0, 0.55e9
BW_GRANDE = 2.83e9                     # E3a (b): lecturas de 4,4 MB de a una


def cargar(carpeta):
    pr = {}
    for ruta in sorted(glob.glob(os.path.join(carpeta, "*.jsonl"))):
        with open(ruta, encoding="utf-8") as f:
            pr[os.path.splitext(os.path.basename(ruta))[0]] = [json.loads(l) for l in f if l.strip()]
    return pr


def usados_de(p):
    return [(c, e) for c in CAPAS for e in p["expertos"][c]]


def sim_paginas(pasos, cap_pag):
    """LRU de paginas de 64 KiB. Por token y por capa: primero el tronco de la capa, luego sus expertos."""
    lru = OrderedDict()
    pag_tronco = int(TRONCO_CAPA // PAG)
    hit_e = mis_e = mis_total = 0
    gen_mis = []
    for p in pasos:
        gen = p["fase"] == "generado"
        mis_tok = 0
        for c in CAPAS:
            claves = [(c, -1, i) for i in range(pag_tronco)]
            for e in p["expertos"][c]:
                claves += [(c, e, i) for i in range(3 * PAG_FRANJA)]
            nt = len(claves)
            for j, k in enumerate(claves):
                es_exp = j >= pag_tronco
                if k in lru:
                    lru.move_to_end(k)
                    if gen and es_exp:
                        hit_e += 1
                else:
                    lru[k] = 1
                    if len(lru) > cap_pag:
                        lru.popitem(last=False)
                    mis_tok += 1
                    if gen and es_exp:
                        mis_e += 1
        if gen:
            gen_mis.append(mis_tok * PAG)
    return hit_e, mis_e, gen_mis


class Unidades:
    """Base: cache de unidades (capa, experto) enteras; el tronco esta fijo y ya descontado de la capacidad."""
    def __init__(self, cap):
        self.cap = cap

    def acceso(self, u, t):
        raise NotImplementedError

    def fin_token(self, usados, t):
        pass


class LRU(Unidades):
    def __init__(self, cap):
        super().__init__(cap); self.d = OrderedDict()

    def acceso(self, u, t):
        hit = u in self.d
        if hit:
            self.d.move_to_end(u)
        else:
            self.d[u] = 1
            if len(self.d) > self.cap:
                self.d.popitem(last=False)
        return hit


class LFU(Unidades):
    """LFU con envejecimiento exponencial: puntaje = suma de 0,5^(edad/vida_media) de cada uso."""
    def __init__(self, cap, vida):
        super().__init__(cap); self.v = vida; self.s = {}  # u -> (puntaje, t)

    def _p(self, u, t):
        s, t0 = self.s[u]
        return s * 0.5 ** ((t - t0) / self.v)

    def acceso(self, u, t):
        hit = u in self.s
        if hit:
            self.s[u] = (self._p(u, t) + 1.0, t)
        else:
            if len(self.s) >= self.cap:
                v = min(self.s, key=lambda x: self._p(x, t))
                del self.s[v]
            self.s[u] = (1.0, t)
        return hit


class FijarMasUsados(Unidades):
    """(4) Tronco fijo (ya descontado) + la mitad de la capacidad fija con los expertos mas usados del pedido en curso
    (recalculado cada token con los conteos del mismo pedido, sin ver el futuro) + la otra mitad LRU."""
    def __init__(self, cap, frac=0.5):
        super().__init__(cap); self.np = int(cap * frac); self.cnt = Counter()
        self.fijo = set(); self.lru = OrderedDict()

    def acceso(self, u, t):
        hit = u in self.fijo or u in self.lru
        if u in self.lru:
            self.lru.move_to_end(u)
        elif not hit:
            self.lru[u] = 1
            while len(self.lru) > self.cap - self.np:
                self.lru.popitem(last=False)
        return hit

    def fin_token(self, usados, t):
        self.cnt.update(usados)
        self.fijo = {u for u, _ in self.cnt.most_common(self.np)}
        for u in list(self.lru):
            if u in self.fijo:
                del self.lru[u]


def sim_unidades(pasos, politica):
    h = n = 0
    mis_tok = []
    for t, p in enumerate(pasos):
        us = usados_de(p)
        gen = p["fase"] == "generado"
        m = 0
        for u in us:
            hit = politica.acceso(u, t)
            if not hit:
                m += 1
            if gen:
                n += 1; h += hit
        politica.fin_token(us, t)
        if gen:
            mis_tok.append(m * UNIDAD)
    return h, n, mis_tok


def main():
    carpeta, salida_md, salida_json = sys.argv[1:4]
    prompts = cargar(carpeta)
    tronco = TRONCO_CAPA * len(CAPAS)
    cap_u = int((CAP_BYTES - tronco) // UNIDAD)
    cap_pag = int(CAP_BYTES // PAG)
    tot_u = len(CAPAS) * EXPERTOS
    por_tok = len(CAPAS) * 4 * UNIDAD
    pol = {
        "(1) LRU de paginas (64 KiB)": None,
        "(2) LRU de expertos enteros": lambda: LRU(cap_u),
        "(3a) LFU envejecido, vida media 16 tokens": lambda: LFU(cap_u, 16),
        "(3b) LFU envejecido, vida media 64 tokens": lambda: LFU(cap_u, 64),
        "(3c) LFU envejecido, vida media 256 tokens": lambda: LFU(cap_u, 256),
        "(4) tronco fijo + 50 % mas usados del pedido + 50 % LRU": lambda: FijarMasUsados(cap_u),
    }
    res = {}
    for nom, mk in pol.items():
        H = N = 0
        mis = []
        for pasos in prompts.values():
            if mk is None:
                hit, mi, mt = sim_paginas(pasos, cap_pag)
                H += hit; N += hit + mi; mis += mt
            else:
                hit, n, mt = sim_unidades(pasos, mk())
                H += hit; N += n; mis += mt
        res[nom] = {"aciertos": H / N, "bytes_token": sum(mis) / len(mis)}
        print(nom, res[nom], flush=True)
    # nulo: conjunto fijo al azar de la misma capacidad
    rng = random.Random(12345)
    H = N = 0
    for pasos in prompts.values():
        azar = set(rng.sample([(c, e) for c in CAPAS for e in range(EXPERTOS)], cap_u))
        for p in pasos:
            if p["fase"] == "generado":
                us = usados_de(p); H += sum(u in azar for u in us); N += len(us)
    res["nulo: conjunto fijo al azar"] = {"aciertos": H / N, "bytes_token": (1 - H / N) * por_tok}
    res["sin cache"] = {"aciertos": 0.0, "bytes_token": por_tok}

    # tiempo por token = t_fijo + bytes/BW; t_fijo calibrado con E3c (todo lo que no es espera de disco)
    t_tok = 1 / TPS_E3C
    t_fijo = t_tok - MB_TOKEN_E3C * 1e6 / BW_E3C
    base = res["(1) LRU de paginas (64 KiB)"]["bytes_token"]
    for nom, r in res.items():
        r["tps_bw_e3c"] = 1 / (t_fijo + r["bytes_token"] / BW_E3C)
        r["tps_bw_grande"] = 1 / (t_fijo + r["bytes_token"] / BW_GRANDE)
        r["ganancia_vs_1_e3c"] = r["tps_bw_e3c"] / res["(1) LRU de paginas (64 KiB)"]["tps_bw_e3c"] - 1
        r["ganancia_vs_1_grande"] = r["tps_bw_grande"] / res["(1) LRU de paginas (64 KiB)"]["tps_bw_grande"] - 1

    m = ["# E3d parte A: simulacion de politicas de cache (gpt-oss-120b, bloque 7-35 de MELINA)\n"]
    ng = sum(p["fase"] == "generado" for v in prompts.values() for p in v)
    m.append(f"Traza: E3a ({len(prompts)} prompts, {ng} tokens generados, cache fria por prompt; el prompt entra al cache). "
             f"Capacidad: {CAP_BYTES/1e9:.0f} GB (spec; no hay working set medido de T3.x para el bloque 7-35) - tronco {tronco/1e9:.2f} GB "
             f"({TRONCO_CAPA/1e6:.1f} MB/capa, de E3a) = {cap_u} de {tot_u} expertos ({100*cap_u/tot_u:.1f} %). "
             f"Sin cache: {por_tok/1e6:.0f} MB/token (29 capas x 4 x {UNIDAD/1e6:.2f} MB).\n")
    m.append(f"Supuesto de tok/s: el token es espera de disco + un resto fijo. Calibrado con E3c: {TPS_E3C} tok/s = {t_tok*1e3:.0f} ms, "
             f"{MB_TOKEN_E3C:.0f} MB a {BW_E3C/1e9:.2f} GB/s = {MB_TOKEN_E3C*1e6/BW_E3C*1e3:.0f} ms de disco, resto fijo {t_fijo*1e3:.0f} ms. "
             f"Columna 'a 0,55 GB/s' = el disco sigue rindiendo como en E3c (cache propia con lecturas chicas); "
             f"columna 'a 2,83 GB/s' = lecturas grandes como E3a (b) (hipotesis, solo vale si la politica lee en bloques de 4,4 MB).\n")
    m.append("| politica | aciertos | MB leidos/token | tok/s a 0,55 GB/s | ganancia vs (1) | tok/s a 2,83 GB/s | ganancia vs (1) |\n|---|---|---|---|---|---|---|")
    for nom, r in res.items():
        m.append(f"| {nom} | {100*r['aciertos']:.1f} % | {r['bytes_token']/1e6:.0f} | {r['tps_bw_e3c']:.2f} | {100*r['ganancia_vs_1_e3c']:+.1f} % | "
                 f"{r['tps_bw_grande']:.2f} | {100*r['ganancia_vs_1_grande']:+.1f} % |")
    m.append(f"\nValidacion contra E3c: la LRU de paginas predice {base/1e6:.0f} MB/token; se midieron {MB_TOKEN_E3C:.0f} MB/token "
             f"(error {100*(base/1e6/MB_TOKEN_E3C-1):+.0f} %). Nulo 'sin cache' predice {por_tok/1e6:.0f} MB (error {100*(por_tok/1e6/MB_TOKEN_E3C-1):+.0f} %).")
    # barrido de capacidad (unidades enteras; la LRU de paginas es equivalente a la de expertos, ver tabla): sensibilidad
    barrido = {}
    m.append("\n## Barrido de capacidad (MB leidos/token; E3c midio 257): la capacidad de 6 GB de la spec no explica lo medido\n")
    m.append("| capacidad | (2) LRU expertos | (3a) LFU 16 | (4) fijar+LRU | ganancia (4) vs (2) a 0,55 GB/s | ganancia mejor vs (2) a 2,83 GB/s |\n|---|---|---|---|---|---|")
    for gb in (6, 10, 14, 18, 22, 30):
        cu = int((gb * 1e9 - tronco) // UNIDAD)
        fila = {}
        for nom, mk in (("lru", lambda: LRU(cu)), ("lfu16", lambda: LFU(cu, 16)), ("fijar", lambda: FijarMasUsados(cu))):
            mis = []
            for pasos in prompts.values():
                mis += sim_unidades(pasos, mk())[2]
            fila[nom] = sum(mis) / len(mis)
        barrido[gb] = fila
        tps = lambda b, bw: 1 / (t_fijo + b / bw)
        mejor = min(fila.values())
        m.append(f"| {gb} GB | {fila['lru']/1e6:.0f} | {fila['lfu16']/1e6:.0f} | {fila['fijar']/1e6:.0f} | "
                 f"{100*(tps(fila['fijar'], BW_E3C)/tps(fila['lru'], BW_E3C)-1):+.1f} % | {100*(tps(mejor, BW_GRANDE)/tps(fila['lru'], BW_GRANDE)-1):+.1f} % |")
    open(salida_md, "w", encoding="utf-8").write("\n".join(m) + "\n")
    json.dump({"cap_unidades": cap_u, "tronco": tronco, "t_fijo": t_fijo, "politicas": res, "barrido_bytes_token": barrido},
              open(salida_json, "w"), indent=1)
    print("\n".join(m))


if __name__ == "__main__":
    main()
