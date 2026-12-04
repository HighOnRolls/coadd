#!/usr/bin/env python3
# T2.11 - Estabilidad de una hora: pedidos seguidos contra `dei red servir` ya arrancado (plan R3, Q6).
# Reusa pedir/coincide/evento de ensayo-t27.py. Cada pedido se guarda crudo (SSE) en <crudos>/pedidos/est-<n>.json
# y su resumen en <crudos>/eventos.jsonl (se escribe en el momento, nada se acumula en memoria).
# Uso: python -I scripts/fase2/estabilidad-t211.py correr --crudos <carpeta> --minutos 60 [--puerto 8080]
#      python -I scripts/fase2/estabilidad-t211.py tabla --crudos <carpeta> [--logs <carpeta con los .err>]
import argparse
import importlib.util
import json
import os
import statistics
import sys
import time

sys.dont_write_bytecode = True
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location("ensayo_t27", os.path.join(REPO, "scripts", "ensayo-t27.py"))
t27 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(t27)

# Prompt 0 = el de T1.34 (el de ensayo-t27.py); 1 y 2 son de largo parecido (~190 caracteres).
PROMPTS = [
    t27.PROMPT,
    ("Write a very long story about a lighthouse keeper and a ship in a storm. The keeper is young and stubborn, "
     "the ship drifts toward the rocks at dawn, and the crew slowly learn why the light never went out. "
     "Keep writing at least 600 words."),
    ("Write a very long story about a clockmaker and a city of glass. The clockmaker is blind and patient, "
     "the city wakes every spring after the snow, and the neighbors slowly find out what the clocks really count. "
     "Keep writing at least 600 words."),
]


def correr(a):
    t27.CRUDOS, t27.PUERTO = a.crudos, a.puerto
    os.makedirs(a.crudos, exist_ok=True)
    fin = time.time() + a.minutos * 60
    n = 0
    while time.time() < fin:
        n += 1
        k = (n - 1) % len(PROMPTS)
        t27.PROMPT = PROMPTS[k]
        try:
            p = t27.pedir("est", n, max_tokens=a.tokens)
        except Exception as e:  # conexion rechazada, corte de socket, timeout: se registra y se sigue
            t27.evento(fase="est", n=n, prompt=k, estado=0, tokens=0, tps=None, hueco_max_ms=None,
                       error=f"{type(e).__name__}: {e}"[:200], t_inicio_ms=t27.ahora_ms())
            time.sleep(5)
            continue
        tt = p["t_tokens_ms"]
        tps = (len(tt) - 1) * 1000 / (tt[-1] - tt[0]) if len(tt) > 1 and tt[-1] > tt[0] else None
        t27.evento(fase="est", n=n, prompt=k, estado=p["estado"], tokens=len(p["tokens"]), tps=tps,
                   t_primer_token_ms=(tt[0] - p["t_inicio_ms"]) if tt else None, hueco_max_ms=p["hueco_max_ms"],
                   t_inicio_ms=p["t_inicio_ms"], total_ms=p["t_fin_ms"] - p["t_inicio_ms"], error=p["error"][:200])
        if p["estado"] != 200:
            time.sleep(5)  # no martillar un 503 en bucle cerrado


def pct(v, q):
    v = sorted(v)
    if not v:
        return float("nan")
    i = (len(v) - 1) * q / 100
    lo = int(i)
    hi = min(lo + 1, len(v) - 1)
    return v[lo] + (v[hi] - v[lo]) * (i - lo)


def contar(ruta, claves):
    out = {c: 0 for c in claves}
    if ruta and os.path.exists(ruta):
        for l in open(ruta, encoding="utf-8", errors="replace"):
            for c in claves:
                if c in l:
                    out[c] += 1
    return out


def tabla(a):
    ev = [json.loads(l) for l in open(os.path.join(a.crudos, "eventos.jsonl"), encoding="utf-8") if l.strip() and '"est"' in l]
    ev.sort(key=lambda e: e["n"])
    ok = [e for e in ev if e["estado"] == 200 and e["tokens"] >= a.tokens_min]
    mal = [e for e in ev if e not in ok]
    t0 = min(e["t_inicio_ms"] for e in ev)
    t1 = max(e["t_inicio_ms"] + (e.get("total_ms") or 0) for e in ev)
    horas = (t1 - t0) / 3.6e6
    tps = [e["tps"] for e in ok if e.get("tps")]
    huecos = [e["hueco_max_ms"] for e in ev if e.get("hueco_max_ms")]
    # Deriva: respuestas que empezaron en el primer cuarto de la hora contra las del ultimo cuarto.
    cuarto = (t1 - t0) / 4
    q1 = [e["tps"] for e in ok if e.get("tps") and e["t_inicio_ms"] < t0 + cuarto]
    q4 = [e["tps"] for e in ok if e.get("tps") and e["t_inicio_ms"] >= t1 - cuarto]
    deriva = (statistics.mean(q4) / statistics.mean(q1) - 1) * 100 if q1 and q4 else float("nan")
    out = ["# T2.11 - Estabilidad (generado por scripts/fase2/estabilidad-t211.py tabla)", "",
           "| metrica | valor |", "|---|---|",
           f"| duracion (min) | {(t1 - t0) / 60000:.1f} |",
           f"| respuestas pedidas | {len(ev)} |", f"| respuestas sin error (200 y >= {a.tokens_min} tokens) | {len(ok)} |",
           f"| respuestas/hora | {len(ev) / horas:.1f} |", f"| % de error | {100 * len(mal) / len(ev):.1f} |",
           f"| tok/s media | {statistics.mean(tps):.3f} |", f"| tok/s p5 | {pct(tps, 5):.3f} |", f"| tok/s p95 | {pct(tps, 95):.3f} |",
           f"| tok/s primer cuarto (n={len(q1)}) | {statistics.mean(q1):.3f} |" if q1 else "| tok/s primer cuarto | n/d |",
           f"| tok/s ultimo cuarto (n={len(q4)}) | {statistics.mean(q4):.3f} |" if q4 else "| tok/s ultimo cuarto | n/d |",
           f"| deriva ultimo vs primer cuarto (%) | {deriva:+.1f} |",
           f"| mayor silencio entre tokens (ms) | {max(huecos) if huecos else 'n/d'} |", ""]
    out += ["## Errores", ""]
    out += [f"- n={e['n']} estado={e['estado']} tokens={e['tokens']} causa: {e.get('error') or 'sin texto'}" for e in mal] or ["ninguno"]
    out += ["", "## Respuesta a respuesta", "", "| n | prompt | estado | tokens | tok/s | 1.er token (ms) | mayor silencio (ms) | minuto de inicio |", "|---|---|---|---|---|---|---|---|"]
    for e in ev:
        out.append(f"| {e['n']} | {e['prompt']} | {e['estado']} | {e['tokens']} | {e['tps'] or float('nan'):.2f} | {e.get('t_primer_token_ms')} | {e.get('hueco_max_ms')} | {(e['t_inicio_ms'] - t0) / 60000:.1f} |")
    if a.logs:
        out += ["", "## Eventos de los logs (conteo de lineas)", ""]
        for arch, claves in (("servir-est.err", ["sin latido", "caido", "volvio (latido)", "paso al respaldo", "vuelta al plan principal", "limite de bytes/tiempo"]),
                             ("relay.err", ["limite", "circuito", "closed", "cerrado"])):
            c = contar(os.path.join(a.logs, arch), claves)
            out.append(f"- {arch}: " + ", ".join(f"`{k}`={v}" for k, v in c.items()))
    txt = "\n".join(out)
    open(os.path.join(a.crudos, "tabla.md"), "w", encoding="utf-8").write(txt)
    print(txt)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("parte", choices=["correr", "tabla"])
    ap.add_argument("--crudos", required=True)
    ap.add_argument("--minutos", type=float, default=60)
    ap.add_argument("--tokens", type=int, default=256)
    ap.add_argument("--tokens-min", type=int, default=256)
    ap.add_argument("--puerto", type=int, default=8080)
    ap.add_argument("--logs", default=None)
    a = ap.parse_args()
    a.crudos = os.path.abspath(a.crudos)
    return correr(a) if a.parte == "correr" else tabla(a)


if __name__ == "__main__":
    sys.exit(main() or 0)
