# E3d parte B: resumen de los contadores de disco de MELINA durante la generacion.
# Uso: python -I e3d-resumen-lecturas.py <carpeta con ventanas.csv y contadores-melina.csv> <salida.md>
# Ventana de generacion de un pedido = los ultimos 128/tps segundos antes de su fin (el resto es proceso del prompt).
import csv, sys, os, statistics as st

TOKENS = 128


def leer(ruta):
    with open(ruta, encoding="utf-8") as f:
        return list(csv.DictReader(f))


def main():
    d, salida = sys.argv[1], sys.argv[2]
    vent = leer(os.path.join(d, "ventanas.csv"))
    cont = leer(os.path.join(d, "contadores-melina.csv"))
    for c in cont:
        for k in c:
            c[k] = float(c[k])
    filas = []
    for v in vent:
        if not v["tps"]:
            filas.append((v["pedido"], None)); continue
        tps = float(v["tps"]); fin = float(v["fin_ms_remoto"]); ini = fin - 1000 * TOKENS / tps
        m = [c for c in cont if ini <= c["epoch_ms"] <= fin]
        filas.append((v["pedido"], (v, tps, m)))
    out = ["# E3d parte B: lecturas de disco de MELINA durante la generacion (gpt-oss-120b, PC 0-6 + MELINA 7-35, sin lote)\n",
           "Ventana = ultimos 128/tps s de cada pedido; 1 muestra por segundo (contadores del sistema, `_Total` = el disco C: de MELINA). "
           "Tamano medio de lectura = suma(bytes/s) / suma(lecturas/s) (ponderado, no promedio de promedios).\n",
           "| pedido | tok/s | muestras | KiB por lectura (ponderado) | KiB por lectura (media de `Avg. Disk Bytes/Read`) | lecturas/s | GB/s | MB de disco por token | cola de lectura media | cola actual media | RAM libre min (MB) | CPU PC media / max % | cargo/rustc en la PC |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|"]
    tot_b = tot_r = 0.0
    for n, r in filas:
        if r is None:
            out.append(f"| {n} | (fallo: el nodo cerro la sesion) | | | | | | | | | | | |"); continue
        v, tps, m = r
        sb = sum(c["read_bytes_s"] for c in m); sr = sum(c["reads_s"] for c in m)
        tot_b += sb; tot_r += sr
        out.append(f"| {n} | {tps:.3f} | {len(m)} | {sb/sr/1024:.1f} | {st.mean(c['avg_bytes_read'] for c in m)/1024:.1f} | {sr/len(m):.0f} | "
                   f"{sb/len(m)/1e9:.2f} | {sb/TOKENS/1e6:.0f} | {st.mean(c['avg_read_queue'] for c in m):.2f} | {st.mean(c['current_queue'] for c in m):.2f} | "
                   f"{min(c['mem_disponible_mb'] for c in m):.0f} | {v['cpu_pc_media']} / {v['cpu_pc_max']} | {v['con_cargo_o_rustc']} |")
    if tot_r:
        out.append(f"\nTodos los pedidos validos juntos: {tot_b/tot_r/1024:.1f} KiB por lectura ponderado.")
    open(salida, "w", encoding="utf-8").write("\n".join(out) + "\n")
    print("\n".join(out))


if __name__ == "__main__":
    main()
