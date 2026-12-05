# E3c: resume los crudos (resumen.csv de la ronda 1 y de parte2/). Mediana de los pedidos 2-5 por ronda,
# mediana de las rondas por brazo, cociente con/sin y bytes de disco por pedido. Escribe resumen-e3c.md.
import csv, statistics as st, sys
from pathlib import Path

base = Path(sys.argv[1] if len(sys.argv) > 1 else "docs/reportes/E3c-crudos")
filas = []
# la corrida se partio por un bug del script (ronda 1 sin; parte2 = ronda 2 con; parte3 = rondas 3-6; parte4 = ronda 7 exploratoria con --lote-siguiente)
for sub, off in ((".", 0), ("parte2", 1), ("parte3", 2), ("parte4", 6)):
    p = base / sub / "resumen.csv"
    if not p.exists():
        continue
    for r in csv.DictReader(p.open(encoding="utf-8")):
        if r["tps"] == "":
            continue
        filas.append(dict(ronda=int(r["ronda"]) + off, brazo=r["brazo"], pedido=int(r["pedido"]),
                          tps=float(r["tps"]), disco=int(r["disco_bytes"]) - int(r["disco_bytes_antes"]),
                          ws=int(r["ws_bytes"])))

rondas = {}
for f in filas:
    rondas.setdefault((f["ronda"], f["brazo"]), []).append(f)
out = ["| ronda | brazo | tok/s pedidos 2-5 (mediana) | MB leidos de disco por pedido (mediana 2-5) | working set GB |", "|---|---|---|---|---|"]
por_brazo = {}
for (n, b), fs in sorted(rondas.items()):
    f25 = [f for f in fs if f["pedido"] >= 2]
    if len(f25) < 4:
        out.append(f"| {n} | {b} | incompleta ({len(f25)} pedidos) | | |")
        continue
    m = st.median(f["tps"] for f in f25)
    d = st.median(f["disco"] for f in f25) / 1e6
    por_brazo.setdefault(b, []).append(m)
    out.append(f"| {n} | {b} | {m:.3f} | {d:.0f} | {max(f['ws'] for f in fs)/1e9:.1f} |")
out.append("")
for b, v in por_brazo.items():
    out.append(f"- Brazo {b}: n={len(v)}, mediana de rondas {st.median(v):.3f} tok/s (rondas: {', '.join(f'{x:.3f}' for x in v)})")
if "sig" in por_brazo:
    out.append(f"- Brazo sig (exploratorio, n=1): {por_brazo['sig'][0]:.3f} tok/s")
if "con" in por_brazo and "sin" in por_brazo:
    c = st.median(por_brazo["con"]) / st.median(por_brazo["sin"])
    out.append(f"- Cociente con/sin = {c:.3f} ({(c-1)*100:+.1f} %); nulo = 1,000; puerta >= 1,150 -> {'PASA' if c >= 1.15 else 'NO PASA'}")
(base / "resumen-e3c.md").write_text("\n".join(out) + "\n", encoding="utf-8")
print("\n".join(out))
