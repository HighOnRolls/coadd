import json,glob,os,re
base=r"D:\dev\dei-par\docs\reportes\T2.15c-crudos"
out=["| binario | caso | rep | falla | ausencia | siguiente | 503 en siguiente | pasos al respaldo | vueltas al principal | pausa falla (s) |","|---|---|---|---|---|---|---|---|---|---|"]
res={}
for b,c in [("A","muerto"),("B","muerto"),("A","congelado"),("B","congelado")]:
    d=os.path.join(base,f"{b}-{c}")
    ev=[json.loads(l) for l in open(os.path.join(d,"eventos.jsonl"),encoding="utf-8") if l.strip()] if os.path.exists(os.path.join(d,"eventos.jsonl")) else []
    for e in ev:
        if e.get("fase")==c:
            out.append(f"| {b} | {c} | {e['rep']} | {e['falla']['estado']} | {e['ausencia']['estado']} | {e['siguiente']['estado']} | {e['siguiente']['n503']} | {e['pasos_al_respaldo']} | {e['siguiente']['vueltas_al_plan_principal']} | {e['falla']['hueco_max_ms']/1000:.1f} |")
            res.setdefault(b,[]).append(e)
    # 503 en logs
    n=0
    for f in glob.glob(os.path.join(d,"logs","servir-*.err")):
        n+=sum(1 for l in open(f,encoding="utf-8",errors="replace") if "503" in l or "rechaz" in l.lower())
    out.append(f"<!-- {b}-{c}: lineas 503/rechazo en logs servir: {n} -->")
for b in "AB":
    es=res.get(b,[]);print(b,len(es),"ausencia!=200:",sum(e['ausencia']['estado']!=200 for e in es),"falla!=200:",sum(e['falla']['estado']!=200 for e in es),"sig!=200:",sum(e['siguiente']['estado']!=200 for e in es))
open(os.path.join(base,"resumen.md"),"w",encoding="utf-8").write("\n".join(out)+"\n")
print("\n".join(out))

