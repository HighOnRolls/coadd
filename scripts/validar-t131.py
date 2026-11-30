# T1.31: tabla de DEI y llama-bench con y sin repack a partir de los crudos. Uso: python -I scripts/validar-t131.py <carpeta>
import json, statistics as st, sys
from pathlib import Path
R = Path(sys.argv[1] if len(sys.argv) > 1 else "docs/reportes/T1.31-crudos")
def dei(p): return json.loads(p.read_text(encoding="utf-8-sig"))["tg_entero_tps"]
def bench(p):
    d = json.loads(p.read_text(encoding="utf-8-sig"))[0]
    return [d["n_gen"] / (x / 1e9) for x in d["samples_ns"]][1:]  # la 1a muestra se descarta
filas = {}
for p in sorted(R.glob("*.json")):
    e = p.stem.split("-", 1)[1]
    try: filas.setdefault(e, []).extend((bench if e.startswith("R") else dei)(p))
    except Exception as ex: print(f"# {p.name}: sin datos ({ex})")
nombre = {"B": "DEI con repack", "S": "DEI --sin-repack", "R1": "llama-bench --repack 1", "R0": "llama-bench --repack 0"}
print("| variante | n | tok/s (muestras) | mediana | vs con repack % | error del nulo (sin = con) % |\n|---|---|---|---|---|---|")
for e, ref in (("B", "B"), ("S", "B"), ("R1", "R1"), ("R0", "R1")):
    if e in filas and ref in filas:
        m, m0 = st.median(filas[e]), st.median(filas[ref])
        d = (m / m0 - 1) * 100
        print(f"| {nombre[e]} | {len(filas[e])} | {', '.join(f'{x:.3f}' for x in filas[e])} | {m:.3f} | {d:+.1f} | {abs(d):.1f} |")
if all(e in filas for e in ("B", "R1")):
    print(f"\nBrecha DEI/llama-bench con repack: {(st.median(filas['B'])/st.median(filas['R1'])-1)*100:+.1f} %")
if all(e in filas for e in ("S", "R0")):
    print(f"Brecha DEI/llama-bench sin repack: {(st.median(filas['S'])/st.median(filas['R0'])-1)*100:+.1f} %")
