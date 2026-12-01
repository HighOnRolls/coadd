# Tabla de T1.33: tok/s por corrida (llama-bench o dei), fallos de pagina totales y pico de working set,
# contra el control intercalado (promedio de las corridas ctl) y contra el nulo "DEI = llama-bench".
import csv, json, sys, glob, os, statistics as st
raiz = sys.argv[1] if len(sys.argv) > 1 else 'docs/reportes/T1.33-crudos/t133-t1'
filas = []
for d in sorted(glob.glob(os.path.join(raiz, '[0-9]*'))):
    nom = os.path.basename(d)
    try:
        j = json.load(open(os.path.join(d, 'salida.json'), encoding='utf-8-sig'))
    except Exception:
        continue
    if isinstance(j, list):
        v = j[0]['samples_ts']
    else:
        v = j['tg_entero_tps']
    pf = ws = 0
    ruta = os.path.join(d, 'contadores.csv')
    if os.path.exists(ruta):
        for r in csv.DictReader(open(ruta, encoding='utf-8-sig')):
            pf = max(pf, int(r['page_faults'])); ws = max(ws, int(r['working_set']))
    filas.append((nom, v, pf, ws))
ctl = [x for f in filas if '-ctl' in f[0] for x in f[1]]
mc = st.mean(ctl)
print(f'control llama-bench: media {mc:.3f} tok/s (n={len(ctl)})\n')
print('| corrida | muestras tok/s | media | vs control | fallos de pagina (M) | pico WS (GB) |')
print('|---|---|---|---|---|---|')
for nom, v, pf, ws in filas:
    m = st.mean(v)
    print(f'| {nom} | {", ".join(f"{x:.2f}" for x in v)} | {m:.3f} | {100*(m/mc-1):+.1f} % | {pf/1e6:.2f} | {ws/1e9:.1f} |')
dei = [x for f in filas if f[0].split('-',1)[1].startswith('dei') for x in f[1]]
if dei:
    print(f'\nDEI: media {st.mean(dei):.3f} (n={len(dei)}); nulo "DEI = llama-bench" ({mc:.3f}) erra {100*(mc/st.mean(dei)-1):+.1f} % respecto de DEI')
