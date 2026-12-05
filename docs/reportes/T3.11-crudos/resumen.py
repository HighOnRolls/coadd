import csv, glob, re, sys, json, os
def filas(path):
    out=[]
    with open(path, encoding='utf-8', errors='replace') as f:
        for i,l in enumerate(f):
            if i==0: continue
            c=l.rstrip('\n').split(',')
            if len(c)!=10: continue
            try: out.append(dict(h=c[0],disp=float(c[1]),comp=float(c[2]),lim=float(c[3]),pf=float(c[4]),cl=float(c[5]),priv=float(c[6]),ws=float(c[7])))
            except ValueError: pass
    return out
def resumen(path):
    r=filas(path)
    base=r[:10]  # ~3 s antes de arrancar el proceso
    return dict(n=len(r),
      comp_base=min(x['comp'] for x in base), comp_max=max(x['comp'] for x in r),
      disp_min=min(x['disp'] for x in r), disp_base=max(x['disp'] for x in base),
      pf_base=base[0]['pf'], pf_max=max(x['pf'] for x in r),
      lim_ini=base[0]['lim'], lim_max=max(x['lim'] for x in r),
      cl_ini=base[0]['cl'], cl_min=min(x['cl'] for x in r),
      ws_max=max(x['ws'] for x in r), priv_max=max(x['priv'] for x in r))
if __name__=='__main__':
    tipo=sys.argv[1]; res={}
    for p in sorted(glob.glob(f'{tipo}-*muestreo.csv')):
        e=re.match(rf'{tipo}-(\w+?)-muestreo\.csv',p).group(1)
        d=resumen(p)
        if tipo=='mb':
            m=open(f'mb-{e}-marcas.txt',encoding='utf-8',errors='replace').read()
            g=re.search(r'CARGADO 0 carga_ms=(\d+)',m); d['carga_ms']=int(g.group(1)) if g else None
        res[e]=d
    json.dump(res,open(f'resumen-{tipo}.json','w'),indent=1)
    for e,d in res.items(): print(e,{k:(round(v,1) if isinstance(v,float) else v) for k,v in d.items()})
