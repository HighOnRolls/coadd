# T1.30: prediccion por techo de ancho de banda del NVMe de MELINA (escribe T1.30-crudos/prediccion.md).
# Entradas: bytes del GGUF (tam.py sobre el modelo) y T1.12a (NVMe 1814 MB/s secuencial, 209 MB/s en 64 KiB).
CAPA_EXP = 3 * 564_019_200      # expertos de una capa (gate+up+down, MXFP4)
ACTIVOS = 4 / 128               # expert_used_count / expert_count
ATENCION = 12_533_760 * 2 + 1_566_720 * 2   # q,o,k,v de una capa (siempre calientes)
CABEZA = 615_329_280
RAM_CACHE = 12e9                # RAM de MELINA que queda para cache de paginas (16 GB - SO - trabajo)
NVME_MAX, NVME_MIN = 1.814e9, 0.209e9
def techo(capas, ram_otros=0.0):
    exp = capas * CAPA_EXP
    fijo = capas * ATENCION + CABEZA
    hit = max(0.0, min(1.0, (RAM_CACHE - fijo) / exp))   # acierto si los expertos se usaran parejo (peor caso)
    fallo = capas * CAPA_EXP * ACTIVOS * (1 - hit)
    return fallo, hit
rows = []
for nom, capas in (("M1 (MELINA sola, 36 capas)", 36), ("repartido (MELINA 30 capas)", 30)):
    fallo, hit = techo(capas)
    rows.append((nom, hit, fallo, NVME_MIN / fallo, NVME_MAX / fallo))
out = ["# Prediccion T1.30 (escrita antes de la primera corrida)", "",
 "Techo por ancho de banda del NVMe de MELINA: bytes de expertos que no estan en RAM por token / lectura del NVMe. Acierto de cache = RAM de cache / bytes de expertos (reparto parejo = piso; el ruteo real es sesgado, E2: 25 % de expertos aciertan ~62 %).", "",
 "| caso | acierto de cache (piso) | GB leidos por token | tok/s con 209 MB/s | tok/s con 1814 MB/s |", "|---|---|---|---|---|"]
for n, h, f, lo, hi in rows: out.append(f"| {n} | {h:.2f} | {f/1e9:.2f} | {lo:.2f} | {hi:.2f} |")
r = rows[1][4] / rows[0][4]
out += ["", f"Cociente de techos repartido/M1 = {r:.2f}: la PC solo quita 6 de 36 capas al disco de MELINA, asi que el reparto no puede dar 1,5x sobre M1 por este mecanismo (si Opus acierta en >=1,5x, tiene que venir de otra causa: los tirones de mmap, no del ancho de banda).", "",
 "## Prediccion registrada",
 "- Repartido: central 0,9 tok/s, rango 0,4-1,4 (acierto real mejor que el piso por el sesgo del ruteo, lectura efectiva entre los dos extremos del NVMe).",
 "- M1 (MELINA sola): central 0,7 tok/s, rango 0,3-1,2.",
 f"- Cociente repartido/M1: central 1,25, rango 1,1-1,4 (no se cumple el >=1,5x de Opus; se declara asi antes de medir).",
 "- PC sola (modelo en HDD, 148 MB/s): <= 0,09 tok/s (1,6 GB de fallos por token / 148 MB/s); central 0,05, y con 82 IOPS en 4 KiB puede ser peor.",
 "- Modelo nulo: repartido = M1 (cociente 1,0).", "",
 "No se uso `dei estimar`: no modela mmap con modelo mayor que la RAM (usa el regimen en RAM)."]
open("docs/reportes/T1.30-crudos/prediccion.md", "w", encoding="utf-8").write("\n".join(out) + "\n")
print("\n".join(out))
