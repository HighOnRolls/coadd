#!/usr/bin/env python3
# Tabla de T2.7 (predicho contra medido contra nulo), calculada con codigo a partir de los crudos:
# eventos.jsonl (conductor), logs/caidas.csv (coordinador) y pedidos/*.json (SSE crudo).
# Uso: python -I scripts/validar-t27.py [carpeta-crudos]  -> escribe tabla.md y resumen-pedidos.csv en esa carpeta.
import csv
import json
import os
import statistics as st
import sys

C = sys.argv[1] if len(sys.argv) > 1 else os.path.join(r"D:\dev\dei", "docs", "reportes", "T2.7-crudos")

# Prediccion de Opus (spec T2.7): (pausa ms, rango bajo, rango alto)
PRED = {"muerto": (1500, 800, 4000), "congelado": (11500, 10500, 14000)}
PRED_VUELTA_MAX = 2000
PRED_DETECCION_MUERTO_MAX = 1000


def cargar():
    ev = [json.loads(l) for l in open(os.path.join(C, "eventos.jsonl"), encoding="utf-8") if l.strip()]
    filas = list(csv.DictReader(open(os.path.join(C, "logs", "caidas.csv"), encoding="utf-8")))
    return ev, filas


def pedidos():
    out = {}
    d = os.path.join(C, "pedidos")
    for f in sorted(os.listdir(d)):
        p = json.load(open(os.path.join(d, f), encoding="utf-8"))
        out[f[:-5]] = (p["t_inicio_ms"], p["t_fin_ms"], p["estado"], len(p["tokens"]))
    return out


def fila_de(filas, t0, t1, causa_vuelta):
    for r in filas:
        h = int(r["hora_unix_ms"])
        if t0 <= h < t1 and (r["causa"] == "vuelta") == causa_vuelta:
            return r
    return None


def resumen(xs):
    xs = [x for x in xs if x is not None]
    if not xs:
        return "-"
    return f"{st.mean(xs):.0f} [{min(xs):.0f}-{max(xs):.0f}]"


def main():
    ev, filas = cargar()
    ped = pedidos()
    with open(os.path.join(C, "resumen-pedidos.csv"), "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["pedido", "t_inicio_ms", "t_fin_ms", "estado", "tokens"])
        for k, (a, b, e, n) in ped.items():
            w.writerow([k, a, b, e, n])
    nulos = [e for e in ev if e["fase"] == "nulo"]
    nulo_ms = [e["ms_primer_token"] for e in nulos]
    nulo_media = st.mean(nulo_ms)
    base = [e for e in ev if e["fase"] == "base"]
    L = ["# T2.7 - tabla (calculada por scripts/validar-t27.py)", ""]
    L.append(f"Base: {sum(1 for e in base if e['estado'] == 200 and e['igual_a_ref'])} de {len(base)} pedidos 200 con texto igual a la referencia "
             f"(128 tokens; total {resumen([e['total_ms'] for e in base])} ms; primer token {resumen([e['t_primer_token_ms'] for e in base])} ms).")
    L.append(f"Nulo (arranque en frio de `servir` hasta el primer token, 3 veces): {resumen(nulo_ms)} ms; hasta /health 200: {resumen([e['ms_hasta_health'] for e in nulos])} ms.")
    L.append("")
    L.append("Pausa = hueco maximo entre dos tokens consecutivos que vio el cliente del streaming. `ms_primer_token` es la columna del CSV "
             "(recarga + reproceso, no incluye la deteccion). Errores = |medido - predicho| en ms; el nulo predice la pausa = arranque en frio.")
    L.append("")
    L.append("| tipo | 3 de 3 terminan (falla / ausencia / siguiente 200) | texto de la falla igual a la ref. | tokens iguales en la falla | ausencia igual | "
             "pausa cliente ms (media [rango]) | ms_deteccion | ms_primer_token CSV | deteccion + primer_token | predicho | error predicho | error nulo | gana al nulo | "
             "rango predicho cubre | ms_vuelta (CSV) | siguiente usa 3 nodos |")
    L.append("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    detalle = []
    for tipo in ("muerto", "congelado"):
        es = [e for e in ev if e["fase"] == tipo and "falla" in e]
        n = len(es)
        term = sum(1 for e in es if e["falla"]["estado"] == 200 and e["ausencia"]["estado"] == 200 and e["siguiente"]["estado"] == 200)
        igual = sum(1 for e in es if e["falla"]["igual"])
        tigual = [e["falla"]["tokens_iguales"] for e in es]
        pref = [e["falla"]["prefijo_comun"] for e in es]
        aus = sum(1 for e in es if e["ausencia"]["igual"])
        pausas, dets, prims, sumas, vueltas, tres = [], [], [], [], [], 0
        for e in es:
            t0 = e["t_disparo_ms"]
            r = fila_de(filas, t0, t0 + 120000, False)
            v = fila_de(filas, t0, t0 + 120000, True)
            pausas.append(e["falla"]["hueco_max_ms"])
            if r:
                dets.append(float(r["ms_deteccion"]))
                prims.append(float(r["ms_primer_token"]))
                sumas.append(float(r["ms_deteccion"]) + float(r["ms_primer_token"]))
            if v:
                vueltas.append(float(v["ms_vuelta"]))
                p3 = ped.get(f"{tipo}-{e['rep']}-{e['rep']}-post")
                # el siguiente usa los 3 si la vuelta se escribio durante ese pedido (preparar corre antes de calcular)
                usa = p3 is not None and p3[0] - 1000 <= int(v["hora_unix_ms"]) <= p3[1]
                tres += 1 if usa else 0
            detalle.append((tipo, e["rep"], t0, r and r["hora_unix_ms"], v and v["hora_unix_ms"], ped.get(f"{tipo}-{e['rep']}-{e['rep']}-post")))
        pred, lo, hi = PRED[tipo]
        m = st.mean(pausas)
        err_p, err_n = abs(m - pred), abs(m - nulo_media)
        cubre = sum(1 for x in pausas if lo <= x <= hi)
        L.append(f"| {tipo} | {term}/{n} | {igual}/{n} | {resumen(tigual)} de 128 (prefijo comun {resumen(pref)}) | {aus}/{n} | {resumen(pausas)} | {resumen(dets)} | "
                 f"{resumen(prims)} | {resumen(sumas)} | {pred} ({lo}-{hi}) | {err_p:.0f} | {err_n:.0f} | {'si' if err_p < err_n else 'NO'} | {cubre}/{n} | {resumen(vueltas)} | {tres}/{n} |")
    L.append("")
    L.append(f"Predicciones sobre la vuelta (< {PRED_VUELTA_MAX} ms) y la deteccion del proceso muerto (< {PRED_DETECCION_MUERTO_MAX} ms): ver columnas ms_vuelta y ms_deteccion.")
    extras = [e for e in ev if e["fase"] not in ("base", "nulo", "muerto", "congelado")]
    for e in extras:
        if "falla" in e:
            L.append(f"- Extra `{e['fase']}` rep {e['rep']}: siguiente 200={e['siguiente']['estado'] == 200}, igual={e['siguiente']['igual']}, "
                     f"vueltas={e['siguiente']['vueltas_al_plan_principal']}, pasos A={e['siguiente']['pasos_calculo_nodo_a']}, "
                     f"pasos B={e['siguiente']['pasos_calculo_nodo_b']}; pausa de la falla {e['falla']['hueco_max_ms']} ms.")
    for e in ev:
        if e.get("extra"):
            L.append(f"- Extra muerto rep {e['rep']} ({e['extra']}): 200={e['estado'] == 200}, igual={e['igual']}, vueltas={e['vueltas']}, pasos de B={e['pasos_b']}.")
    L.append("")
    L.append("Detalle por falla (t_disparo, hora fila caida, hora fila vuelta, ventana del pedido siguiente):")
    for d in detalle:
        L.append(f"- {d}")
    open(os.path.join(C, "tabla.md"), "w", encoding="utf-8").write("\n".join(L) + "\n")
    print("\n".join(L))


main()
