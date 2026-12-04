# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T2.10: bateria con 3 maquinas. Uso: python -I scripts/validar-t210.py <carpeta-T2.10>   (tabla por stdout; redirigir a tabla.md)
Espera <carpeta>/q6 y <carpeta>/gptoss con <cfg>-v<n>-medida.txt (repartidos) o <cfg>-v<n>/medida.{txt,json} (solas).
Los calentamientos no entran. Todas las cifras salen de los archivos medidos."""
import json, re, statistics as st, sys
from pathlib import Path

C = Path(sys.argv[1])
# RAM de cada maquina (GB, de Win32_ComputerSystem / free -g) y tamano de cada modelo (bytes del GGUF)
RAM = {"PC": 15.9, "MEL": 16.0, "SRV": 16.0}
MODELOS = {
    "q6": dict(titulo="Qwen3-30B-A3B Q6_K", gb=25092531712 / 1e9, tok=256),
    "gptoss": dict(titulo="gpt-oss-120b MXFP4", gb=63387346208 / 1e9, tok=128),
}
# config -> (nodos, redes, maquinas que suman RAM)
CFG = {
    "S-MEL": ("MELINA sola", "ninguna", ["MEL"]),
    "S-SRV": ("servidor solo (VM de centro de datos, IP publica)", "ninguna", ["SRV"]),
    "R-MEL": ("PC + MELINA", "Wi-Fi de casa (LAN)", ["PC", "MEL"]),
    "R-SRV": ("PC + servidor", "internet por relay (RTT PC-servidor 64 ms)", ["PC", "SRV"]),
    "R2-SRV": ("PC + servidor", "internet por relay (RTT PC-servidor 64 ms)", ["PC", "SRV"]),
    "R3": ("PC + MELINA + servidor", "LAN + internet por relay (RTT 64 ms)", ["PC", "MEL", "SRV"]),
}
# prediccion de Opus (antes de medir): (punto, lo, hi)
PRED = {
    ("gptoss", "R3"): (2.7, 2.0, 3.5), ("gptoss", "R2-SRV"): (2.5, None, None), ("gptoss", "S-SRV"): (2.0, 1.5, 2.5),
    ("q6", "R-SRV"): (5.0, None, None), ("q6", "S-SRV"): (6.0, 5.0, 7.0),
}


def texto(p):
    b = Path(p).read_bytes()
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def leer(d, cfg, v):
    """tok/s de una corrida o None."""
    try:
        f = d / f"{cfg}-v{v}-medida.txt"
        if f.exists():
            t = texto(f)
            return json.loads(t[t.rindex('{"formato"'):])["tps_generacion"]
        s = d / f"{cfg}-v{v}"
        # llama-server (json) solo en gpt-oss S-MEL; en Q6 la carpeta de MELINA arrastro el json viejo de gpt-oss (T2.10, desvio), vale medida.txt de DEI
        if cfg == "S-MEL" and d.name == "gptoss":
            return json.loads(texto(s / "medida.json"))["timings"]["predicted_per_second"]
        return float(re.search(r"generaci\S*n: ([\d.]+) tokens/s", texto(s / "medida.txt")).group(1))
    except Exception:
        return None


def rango(xs):
    return f"{min(xs):.2f}-{max(xs):.2f}" if xs else "-"


out = ["# T2.10 - Bateria con 3 maquinas (generado por scripts/validar-t210.py)\n",
       "RTT (ping, 10 muestras, medido antes de la bateria): PC-servidor 64 ms (63-66), MELINA-servidor 64 ms (64-65). "
       "El servidor es una **VM de centro de datos con IP publica** (no es un equipo domestico); por internet se entra siempre por el relay de la PC.\n"]
for clave in ("gptoss", "q6"):
    d = C / clave
    m = MODELOS[clave]
    if not d.exists():
        continue
    datos = {}
    for cfg in CFG:
        xs = [leer(d, cfg, v) for v in (1, 2, 3)]
        if any(x is not None for x in xs):
            datos[cfg] = xs
    out.append(f"\n## {m['titulo']} ({m['tok']} tokens, greedy, texto de T1.34, 3 vueltas en una sesion, calentamiento descartado)\n")
    out.append("| config | nodos | red | por vuelta (tok/s) | n | media | rango | vs MELINA sola | vs mejor sola |\n|---|---|---|---|---|---|---|---|---|")
    medias = {c: st.mean([x for x in xs if x is not None]) for c, xs in datos.items()}
    solas = {c: v for c, v in medias.items() if c.startswith("S-")}
    mejor = max(solas.values()) if solas else None
    for cfg, xs in datos.items():
        ok = [x for x in xs if x is not None]
        nodos, red, _ = CFG[cfg]
        vm = f"{medias[cfg] / medias['S-MEL']:.2f}x" if "S-MEL" in medias and cfg != "S-MEL" else "-"
        vb = f"{medias[cfg] / mejor:.2f}x" if mejor else "-"
        out.append(f"| {cfg} | {nodos} | {red} | {', '.join('-' if x is None else f'{x:.2f}' for x in xs)} | {len(ok)} | {medias[cfg]:.2f} | {rango(ok)} | {vm} | {vb} |")
    out.append("\n| config | N maquinas | tok/s (media) | RAM sumada (GB) | modelo (GB) | RAM / modelo |\n|---|---|---|---|---|---|")
    for cfg in datos:
        ms = CFG[cfg][2]
        ram = sum(RAM[x] for x in ms)
        out.append(f"| {cfg} | {len(ms)} | {medias[cfg]:.2f} | {ram:.1f} | {m['gb']:.1f} | {ram / m['gb']:.2f} |")
    pr = [(c, p) for (k, c), p in PRED.items() if k == clave and c in medias]
    if pr and mejor:
        out.append(f"\n### Prediccion de Opus y nulo (nulo = igual a la mejor maquina sola de esa noche = {mejor:.2f} tok/s)\n")
        out.append("| config | medido (media) | rango medido | prediccion | rango predicho | error pred. (%) | error nulo (%) | dentro del rango | pred. le gana al nulo |\n|---|---|---|---|---|---|---|---|---|")
        for c, (p, lo, hi) in pr:
            ok = [x for x in datos[c] if x is not None]
            e = abs(p - medias[c]) / medias[c] * 100
            en = abs(mejor - medias[c]) / medias[c] * 100
            dentro = "-" if lo is None else ("si" if lo <= medias[c] <= hi else "no")
            rp = "-" if lo is None else f"{lo}-{hi}"
            out.append(f"| {c} | {medias[c]:.2f} | {rango(ok)} | {p} | {rp} | {e:.1f} | {en:.1f} | {dentro} | {'si' if e < en else 'no'} |")
        out.append("\nPara las solas el nulo es la mejor sola de la noche (si es ella misma, error 0 y no valida nada); el nulo es el que cuenta para las repartidas.")
print("\n".join(out))
