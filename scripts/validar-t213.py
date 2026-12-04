# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T2.13: variacion entre sesiones de los numeros principales.
Uso: python -I scripts/validar-t213.py <T2.10-crudos> <T2.11-crudos/gptoss> <T2.13-crudos>   (tabla por stdout; redirigir a tabla.md)
Cada carpeta tiene <modelo>/<cfg>-v<n>-medida.txt (repartidos) o <cfg>-v<n>/medida.{txt,json} (solas);
T2.11 solo trae gptoss (carpeta directa con los archivos). Los calentamientos no entran.
T1.39 y T2.9 no se releen: sus valores salen de sus reportes (docs/reportes/T1.39.md y T2.9.md; los crudos no se abren aqui) y van marcados."""
import json
import re
import statistics as st
import sys
from pathlib import Path

T210, T211G, T213 = (Path(a) for a in sys.argv[1:4])


def texto(p):
    b = Path(p).read_bytes()
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def leer(d, cfg, v, modelo):
    """tok/s de una corrida o None (misma logica que validar-t210.py)."""
    try:
        f = d / f"{cfg}-v{v}-medida.txt"
        if f.exists():
            t = texto(f)
            return json.loads(t[t.rindex('{"formato"'):])["tps_generacion"]
        s = d / f"{cfg}-v{v}"
        if cfg == "S-MEL" and modelo == "gptoss":
            return json.loads(texto(s / "medida.json"))["timings"]["predicted_per_second"]
        return float(re.search(r"generaci\S*n: ([\d.]+) tokens/s", texto(s / "medida.txt")).group(1).replace(",", "."))
    except Exception:
        return None


def media_ses(d, cfg, modelo):
    xs = [x for x in (leer(d, cfg, v, modelo) for v in (1, 2, 3)) if x is not None]
    return (st.mean(xs), len(xs)) if xs else (None, 0)


# (modelo, numero) -> {sesion: valor}; None = no medido en esa sesion
SES = ["T1.39", "T2.9", "T2.10", "T2.11", "T2.13"]
dirs = {"T2.10": {"gptoss": T210 / "gptoss", "q6": T210 / "q6"}, "T2.11": {"gptoss": T211G}, "T2.13": {"gptoss": T213 / "gptoss", "q6": T213 / "q6"}}
# valores de reportes (no recalculados aqui): T1.39 gpt-oss R5 (PC 0-6 + MELINA 7-35) y S1; Q6 R (PC+MELINA) y S; T2.9 Q6 R3 (mediana de 20 respuestas)
REP = {
    ("gptoss", "S-MEL"): {"T1.39": 1.203}, ("gptoss", "R3"): {"T1.39": 1.802},
    ("q6", "S-MEL"): {"T1.39": 4.9}, ("q6", "R-MEL"): {"T1.39": 6.492}, ("q6", "R3"): {"T2.9": 4.73, "T2.11": 4.72},
}
NUM = [("gptoss", "S-MEL", "gpt-oss MELINA sola"), ("gptoss", "R3", "gpt-oss R3 (PC 0-6 + srv 7-20 + MEL 21-35; T1.39: R5 sin servidor)"),
       ("q6", "S-MEL", "Q6 MELINA sola"), ("q6", "R-MEL", "Q6 R-MEL (PC 0-17 + MEL 18-47)"), ("q6", "R3", "Q6 R3 (PC 0-17 + MEL 18-35 + srv 36-47)")]
RAZ = [("gptoss", "R3", "S-MEL", "gpt-oss R3 / MELINA sola"), ("q6", "R-MEL", "S-MEL", "Q6 R-MEL / MELINA sola"), ("q6", "R3", "S-MEL", "Q6 R3 / MELINA sola")]

val = {}
for m, c, _ in NUM:
    v = dict(REP.get((m, c), {}))
    for s, dd in dirs.items():
        if m in dd and dd[m].exists():
            x, n = media_ses(dd[m], c, m)
            if x is not None:
                v[s] = x
    val[(m, c)] = v


def fila(nombre, v, fmt="{:.2f}"):
    celdas = [fmt.format(v[s]) if s in v else "-" for s in SES]
    tres = [v[s] for s in ("T2.10", "T2.11", "T2.13") if s in v]
    todas = list(v.values())
    r3 = f"{(max(tres) - min(tres)) / st.mean(tres) * 100:.1f}" if len(tres) >= 2 else "-"
    ra = f"{(max(todas) - min(todas)) / st.mean(todas) * 100:.1f}" if len(todas) >= 2 else "-"
    mm = fmt.format(st.mean(tres)) if tres else "-"
    ok = "-" if r3 == "-" else ("si" if float(r3) <= 12 else "NO")
    return f"| {nombre} | " + " | ".join(celdas) + f" | {len(tres)} | {mm} | {r3} | {ok} | {ra} |", (float(r3) if r3 != "-" else None)


enc = "| numero | " + " | ".join(SES) + " | n (T2.10/T2.11/T2.13) | media de medias | rango entre sesiones (% de la media) | <= 12 % | rango % con todas |\n|---|" + "---|" * (len(SES) + 5)
out = ["# T2.13 - Variacion entre sesiones (generado por scripts/validar-t213.py)\n",
       "Valor por sesion = media de las 3 vueltas (tok/s, greedy, 128 tokens gpt-oss / 256 Q6, calentamiento descartado). "
       "T1.39, T2.9 y la media de Q6 R3 de T2.11 (hora de estabilidad) salen de sus reportes, no se recalculan aqui. "
       "Rango % = (max - min) / media. Estadistica de 'media de medias' y de la prediccion: solo T2.10, T2.11 y T2.13 (misma configuracion). "
       "DEI sola y llama-server de Q6 S-MEL dan 1 decimal (resolucion +-0,05).\n", "## Tok/s por numero principal\n", enc]
rangos = {}
for m, c, nom in NUM:
    f, r = fila(nom, val[(m, c)])
    out.append(f)
    rangos[(m, c)] = r
out += ["\n## Ventaja (repartido / MELINA sola de la misma sesion)\n", enc.replace("numero", "razon")]
rr = {}
for m, c, base, nom in RAZ:
    v = {s: val[(m, c)][s] / val[(m, base)][s] for s in SES if s in val[(m, c)] and s in val[(m, base)]}
    f, r = fila(nom, v)
    out.append(f)
    rr[(m, c)] = r
out.append("\n## Prediccion de Opus y modelo nulo\n")
out.append("Prediccion 1: variacion entre sesiones <= 12 % en cada numero. Nulo: 'sin variacion' (0 %); solo dice que se cumple o no, no valida nada mas que estabilidad.")
fallan = [f"{m}/{c}" for (m, c), r in rangos.items() if r is not None and r > 12]
out.append(f"- Numeros sobre 12 %: {', '.join(fallan) if fallan else 'ninguno'}.")
out.append("\nPrediccion 2: la ventaja varia menos que los tok/s absolutos del repartido. Nulo: 'varian igual' (cociente de rangos = 1).\n")
out.append("| razon | rango % de la ventaja | rango % del repartido | rango % de la sola | la ventaja varia menos que ambos |\n|---|---|---|---|---|")
for m, c, base, nom in RAZ:
    a, b, s = rr[(m, c)], rangos[(m, c)], rangos[(m, base)]
    ok = "-" if None in (a, b, s) else ("si" if a < min(b, s) else "no")
    out.append(f"| {nom} | {a if a is None else round(a, 1)} | {b if b is None else round(b, 1)} | {s if s is None else round(s, 1)} | {ok} |")
out.append("\nCon n = 3 por sesion y 3 sesiones, un rango no distingue ruido de deriva del equipo; que la ventaja varie menos que ambos solo apoya la idea de que las dos cambian juntas si el sentido coincide (ver columnas por sesion).")
print("\n".join(out))
