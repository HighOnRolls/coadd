# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.39: puertas de Q6 y gpt-oss (5 vueltas), B10 (flash attention) y reparto 0-6.
Uso: python -I scripts/validar-t139.py <T1.39-crudos>   (tabla por stdout; redirigir a tabla.md)
Los calentamientos no entran. Todas las cifras salen de los crudos."""
import json, re, statistics as st, sys
from pathlib import Path

C = Path(sys.argv[1])


def texto(p):
    b = Path(p).read_bytes()
    bom = b[:2] in (bytes([0xFF, 0xFE]), bytes([0xFE, 0xFF]))
    return b.decode("utf-16" if bom else "utf-8-sig", errors="replace")


def leer_r(f):
    t = texto(f)
    return json.loads(t[t.rindex('{"formato"'):])["tps_generacion"]


def leer_s_dei(d):
    return float(re.search(r"generaci\S*n: ([\d.]+) tokens/s", texto(d / "medida.txt")).group(1))


def leer_s_srv(d):
    return json.loads(texto(d / "medida.json"))["timings"]["predicted_per_second"]


def serie(base, nombre, lector, n=5):
    xs = []
    for v in range(1, n + 1):
        try:
            xs.append(lector(base / (f"{nombre}-v{v}-medida.txt" if lector is leer_r else f"{nombre}-v{v}")))
        except Exception:
            xs.append(None)
    return xs


def ok(xs):
    return [x for x in xs if x is not None]


def razon(a, b):
    a, b = ok(a), ok(b)
    return st.mean(a) / st.mean(b), min(a) / max(b), max(a) / min(b)


def fila(nombre, xs, dec=3):
    v = ok(xs)
    if not v:
        return f"| {nombre} | 0 | - | - | - | - |"
    return f"| {nombre} | {len(v)} | {', '.join('-' if x is None else f'{x:.{dec}f}' for x in xs)} | {st.mean(v):.{dec}f} | {st.median(v):.{dec}f} | {min(v):.{dec}f}-{max(v):.{dec}f} |"


def err(pred, med):
    return abs(pred - med) / med * 100


out = []
A, B1, B2 = C / "A", C / "B1", C / "B2"
R = serie(A, "R", leer_r); RFA = serie(A, "R-FA", leer_r); S = serie(A, "S", leer_s_dei)
G5 = serie(B1, "R5", leer_r); S1a = serie(B1, "S1", leer_s_srv)
G6 = serie(B2, "R6", leer_r, 3); S1b = serie(B2, "S1", leer_s_srv, 3)

out.append("## Tok/s por vuelta (sin calentamiento)\n")
out.append("| config | n | por vuelta | media | mediana | rango |\n|---|---|---|---|---|---|")
out += [fila("Q6 R (PC 0-17 + MELINA 18-47)", R), fila("Q6 R-FA (flash attn off)", RFA), fila("Q6 S (MELINA sola, DEI; 1 decimal)", S, 1),
        fila("gpt-oss R5 (PC 0-5 + MELINA 6-35)", G5), fila("gpt-oss S1 mitad 1 (llama-server)", S1a),
        fila("gpt-oss R6 (PC 0-6 + MELINA 7-35)", G6), fila("gpt-oss S1 mitad 2 (llama-server)", S1b)]

res = {}
def bloque(titulo, clave, a, b, pred, nulo, lo_pred=None, hi_pred=None):
    if not ok(a) or not ok(b):
        out.append(f"\n### {titulo}\n\nSin datos suficientes."); return
    m, lo, hi = razon(a, b)
    res[clave] = m
    out.append(f"\n### {titulo}\n")
    out.append(f"Media {m:.3f}x; rango {lo:.3f}x a {hi:.3f}x; mediana de las razones por vuelta: "
               + (f"{st.median([x / y for x, y in zip(a, b) if x is not None and y is not None]):.3f}x" if any(x is not None and y is not None for x, y in zip(a, b)) else "-")
               + f"; mediana de tok/s: {st.median(ok(a)):.3f} / {st.median(ok(b)):.3f} = {st.median(ok(a)) / st.median(ok(b)):.3f}x.")
    out.append("\n| modelo | valor | error % vs medido |\n|---|---|---|")
    out.append(f"| medido | {m:.3f}x | - |")
    out.append(f"| prediccion de Opus | {pred:.2f}x | {err(pred, m):.1f} |")
    out.append(f"| nulo | {nulo:.2f}x | {err(nulo, m):.1f} |")
    extra = "" if lo_pred is None else f"; dentro del rango predicho {lo_pred}-{hi_pred}: {'si' if lo_pred <= m <= hi_pred else 'no'}"
    out.append(f"\nLa prediccion le gana al nulo: {'si' if err(pred, m) < err(nulo, m) else 'no'}{extra}.")

bloque("1. Puerta Q6 = R / S (256 tok)", "q6", R, S, 1.33, 1.00, 1.25, 1.42)
bloque("2. Puerta gpt-oss = R5 / S1 (mitad 1, 128 tok)", "g5", G5, S1a, 1.40, 1.00, 1.30, 1.50)
bloque("3. B10 = R-FA / R (Q6)", "b10", RFA, R, 1.00, 1.00, 0.96, 1.04)
out.append("\n(B10: la prediccion y el nulo coinciden en 1,00; pasar el rango +-0,04 no cuenta como validacion distinta del nulo.)")

out.append("\n### 4. Reparto 0-6 = (R6 / S1 mitad 2) contra (R5 / S1 mitad 1)\n")
if ok(G6) and ok(S1b) and ok(G5) and ok(S1a):
    r6 = st.mean(ok(G6)) / st.mean(ok(S1b)); r5 = st.mean(ok(G5)) / st.mean(ok(S1a))
    rel = r6 / r5
    out.append(f"R6/S1 = {st.mean(ok(G6)):.3f} / {st.mean(ok(S1b)):.3f} = {r6:.3f}x; R5/S1 = {r5:.3f}x; **cociente {rel:.3f} ({(rel - 1) * 100:+.1f} %)**. S1 entre mitades: {st.mean(ok(S1b)):.3f} contra {st.mean(ok(S1a)):.3f} ({(st.mean(ok(S1b)) / st.mean(ok(S1a)) - 1) * 100:+.1f} %).")
    out.append("\n| modelo | cociente | error % |\n|---|---|---|")
    out.append(f"| medido | {rel:.3f} | - |\n| prediccion de Opus (<= 1; esperado -15 % a +5 %; punto medio 0,95) | 0.95 | {err(0.95, rel):.1f} |\n| nulo (igual) | 1.00 | {err(1.0, rel):.1f} |")
    out.append(f"\nR6 <= R5 en razon: {'si' if rel <= 1 else 'no'}; dentro de -15 %..+5 %: {'si' if 0.85 <= rel <= 1.05 else 'no'}; la prediccion le gana al nulo: {'si' if err(0.95, rel) < err(1.0, rel) else 'no'}.")
else:
    out.append("Sin datos suficientes.")

out.append("\n### 6. A9: primeros intentos fallidos\n")
tot = 0
for d in (A, B1, B2):
    lg = d / "sesion.log"
    if lg.exists():
        n = len(re.findall("PRIMER_INTENTO_FALLO", texto(lg)))
        tot += n; out.append(f"- {d.name}: {n} (sesion.log)")
out.append(f"- Total: {tot}")
for f in sorted(C.glob("*/*.intento*.err")):
    ls = [l for l in texto(f).splitlines() if "conexion directa" in l and "cerrada" in l]
    out.append(f"- {f.parent.name}/{f.name}: " + ("; ".join(ls) if ls else "sin lineas 'conexion directa ... cerrada'"))

print("\n".join(out))
