import glob, json, re, statistics as st
from resumen import resumen
res={}
for p in sorted(glob.glob('nodo-*-muestreo.csv')):
    e=re.match(r'nodo-(\w+)-muestreo\.csv',p).group(1)
    d=resumen(p)
    # el ped-*.out esta en UTF-16 (redireccion de PowerShell)
    t=open(f'ped-{e}.out',encoding='utf-16',errors='replace').read() if True else ''
    filas=[eval(l) for l in t.splitlines() if l.strip().startswith('{')]
    tps=[f.get('tps') for f in filas if f.get('tps')]
    d['pedidos']=[f.get('tps', f.get('error') or f.get('omitido')) for f in filas]
    d['tps_1']=tps[0] if tps else None
    d['tps_mediana_2a5']=st.median(tps[1:]) if len(tps)>1 else None
    s=open(f'servir-{e}.err',encoding='utf-16',errors='replace').read() if False else open(f'servir-{e}.err',errors='replace').read()
    m=re.search(r'calentamiento: 8 tokens en ([\d.,]+) s',s); d['calentamiento_s']=float(m.group(1).replace(',','.')) if m else None
    n=open(f'nodo-{e}.err',errors='replace').read()
    m=re.search(r'prefetch del mapeo: (\w+) \(modo (\w+)',n); d['prefetch']=m.group(1) if m else None
    res[e]=d
json.dump(res,open('resumen-nodo.json','w'),indent=1)
for e,d in res.items(): print(e,{k:(round(v,1) if isinstance(v,float) else v) for k,v in d.items()})
