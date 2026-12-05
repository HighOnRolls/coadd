# Genera la tabla de T3.5/T3.5b desde los CSV/JSONL crudos de esta carpeta.
import csv, json, statistics as st
rondas = [("1sin","sin",1,""),("2con","con",2,""),("3con","con",3,"CONTAMINADA (proceso dei matado a mano)"),("4sin","sin",4,""),("5con","con",5,"repeticion de 3con")]
def col(f, k):
    r = [x for x in csv.DictReader(open(f, encoding="utf-8-sig")) if "error" not in x.values()]
    return [float(x[k]) for x in r]
print("| ronda | modo | tok/s mediana (5) | tok/s med. 2-5 | WS max MB | privado max MB | disponible min MB | comprometido max MB | pagefile uso % max | C: libre min GB | nota |")
print("|---|---|---|---|---|---|---|---|---|---|---|")
for rid, modo, _, nota in rondas:
    t = [json.loads(l).get("tps") for l in open(f"ped-{rid}.jsonl", encoding="utf-8")]
    t = [x for x in t if x]
    med = f"{st.median(t):.2f}" if t else "-"
    med25 = f"{st.median(t[1:]):.2f}" if len(t) > 1 else "-"
    p = f"proc-t35-{rid}.csv"; r = f"ram-t35-{rid}.csv"
    print(f"| {rid} | {modo} | {med} | {med25} | {max(col(p,'ws_mb')):.0f} | {max(col(p,'privado_mb')):.0f} | {min(col(r,'disponible_mb')):.0f} | {max(col(r,'comprometido_mb')):.0f} | {max(col(r,'pagefile_uso_pct')):.1f} | {min(col(r,'c_libre_gb')):.2f} | {nota} |")
