# T1.27: tabla de experimentos (control vs variante) a partir de los crudos. Uso: python -I scripts/tabla-t127.py
import json, statistics as st
from pathlib import Path
R = Path("docs/reportes/T1.27-crudos")
def dei(p): return json.loads(p.read_text(encoding="utf-8-sig"))["tg_entero_tps"]
def bench(p):
    d = json.loads(p.read_text(encoding="utf-8-sig"))[0]
    return [d["n_gen"] / (x / 1e9) for x in d["samples_ns"]][1:]
def etiqueta(p):
    n = p.stem.split("-", 1)[1]
    return n.replace("X_dei-t127x.exe", "control").replace("control_DEI_T127_", "")
def tabla(carpeta, titulo):
    filas = [(etiqueta(p), dei(p)) for p in sorted((R / carpeta).glob("*.json"))]
    ctl = [x for n, v in filas if n == "control" for x in v]
    m0 = st.median(ctl)
    print(f"\n### {titulo}\n\n| variante | tok/s (muestras) | mediana | vs control % |\n|---|---|---|---|")
    por = {}
    for n, v in filas: por.setdefault(n, []).extend(v)
    for n, v in por.items():
        print(f"| {n} | {', '.join(f'{x:.3f}' for x in v)} | {st.median(v):.3f} | {(st.median(v)/m0-1)*100:+.1f} |")
tabla("exp1", "Tanda 1 (1 vuelta; control n=2)")
if (R / "exp5").exists(): tabla("exp5", "Tanda 5: confirmacion FA off")
print("\n### llama-bench: modos de carga y ngl (Q6, sin la 1a muestra)\n\n| corrida | mediana tok/s |\n|---|---|")
for c in ("exp2", "exp4"):
    for p in sorted((R / c).glob("*-A.json")): print(f"| {c}/{p.stem} | {st.median(bench(p)):.3f} |")
