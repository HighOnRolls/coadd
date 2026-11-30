# T1.27: resume los crudos de docs/reportes/T1.27-crudos/<carpeta>/ (llama-bench = A, dei = B/X).
# Uso: python -I scripts/validar-t127.py <carpeta> [<carpeta> ...]   (escribe resumen.md en cada una)
# A: llama-bench -r N: se descarta la primera muestra (arranque con mmap). B/X: dei ya descarta
# su pasada de calentamiento; todas sus repeticiones cuentan. Nulo: "DEI = llama-bench" (brecha 0).
import json
import re
import statistics as st
import sys
from pathlib import Path


def tps_de(ruta):
    if re.search(r"-A\.json$", ruta.name):
        d = json.loads(ruta.read_text(encoding="utf-8-sig"))
        ns = d[0]["samples_ns"]
        n = d[0]["n_gen"]
        todas = [n / (x / 1e9) for x in ns]
        return todas[1:], todas
    d = json.loads(ruta.read_text(encoding="utf-8-sig"))
    todas = d["tg_entero_tps"]
    return todas, todas


def resumir(carpeta):
    filas = []
    for f in sorted(carpeta.glob("*.json")):
        etiqueta = f.stem
        validas, todas = tps_de(f) if re.search(r"-[ABX]", f.name) else (None, None)
        if not validas:
            continue
        clase = "A" if etiqueta.endswith("-A") else ("B" if etiqueta.endswith("-B") else "X:" + etiqueta.split("-", 1)[1])
        filas.append((etiqueta, clase, validas, todas))
    sal = [f"# T1.27 resumen de {carpeta.name} (generado por validar-t127.py)\n",
           "tok/s de generacion. A: se descarta la 1a muestra de llama-bench. B/X: dei (calentamiento ya descartado).\n",
           "| corrida | variante | muestras validas | mediana corrida | todas (sin descartar) |", "|---|---|---|---|---|"]
    por = {}
    for e, c, v, t in filas:
        sal.append(f"| {e} | {c} | {', '.join(f'{x:.3f}' for x in v)} | {st.median(v):.3f} | {', '.join(f'{x:.3f}' for x in t)} |")
        por.setdefault(c, []).extend(v)
    sal += ["", "| variante | n | mediana | min | max | vs A (%) | nulo (DEI = llama-bench) error % |", "|---|---|---|---|---|---|---|"]
    a = st.median(por["A"]) if "A" in por else None
    for c, v in por.items():
        m = st.median(v)
        rel = f"{(m / a - 1) * 100:+.1f}" if a and c != "A" else "-"
        nulo = f"{abs(m / a - 1) * 100:.1f}" if a and c != "A" else "-"
        sal.append(f"| {c} | {len(v)} | {m:.3f} | {min(v):.3f} | {max(v):.3f} | {rel} | {nulo} |")
    (carpeta / "resumen.md").write_text("\n".join(sal) + "\n", encoding="utf-8")
    print("\n".join(sal))


for a in sys.argv[1:]:
    resumir(Path(a))
