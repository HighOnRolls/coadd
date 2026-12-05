# Predicción de Opus vs medido vs nulo ("con tope = sin tope"), nodo real, rondas validas (sin 1,4; con 2,5).
import csv, json, statistics as st
def col(f,k): return [float(x[k]) for x in csv.DictReader(open(f,encoding="utf-8-sig")) if "error" not in x.values()]
def tps(r): return st.median([json.loads(l)["tps"] for l in open(f"ped-{r}.jsonl",encoding="utf-8")])
R={"sin":["1sin","4sin"],"con":["2con","5con"]}
m={}
for modo,rs in R.items():
    m[modo]=dict(tps=st.mean(tps(r) for r in rs),
      ws=max(max(col(f"proc-t35-{r}.csv","ws_mb")) for r in rs),
      disp=min(min(col(f"ram-t35-{r}.csv","disponible_mb")) for r in rs),
      comp=max(max(col(f"ram-t35-{r}.csv","comprometido_mb")) for r in rs))
c,s=m["con"],m["sin"]
caida=(1-c["tps"]/s["tps"])*100
print("| criterio | prediccion (con tope 10 GB) | medido con tope | nulo = sin tope | veredicto |")
print("|---|---|---|---|---|")
print(f"| working set max | <= 10752 MB | {c['ws']:.0f} MB | {s['ws']:.0f} MB | cumple, pero el nulo tambien (el bloque 18-35 pesa 9,7 GB: el tope casi no muerde) |")
print(f"| disponible min | >= 4096 MB | {c['disp']:.0f} MB | {s['disp']:.0f} MB | NO cumple; igual que el nulo |")
print(f"| comprometido max | <= 12288 MB | {c['comp']:.0f} MB | {s['comp']:.0f} MB | cumple, pero el nulo tambien |")
print(f"| tok/s (media de medianas) | caida 10-40 % (4-6 tok/s) | {c['tps']:.2f} (caida {caida:.1f} %) | {s['tps']:.2f} | NO cumple: caida < 10 %, dentro del ruido entre rondas (2con {tps('2con'):.2f}, 5con {tps('5con'):.2f}) |")
