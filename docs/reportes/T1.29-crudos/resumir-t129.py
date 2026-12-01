# T1.29: tabla del control DEI (vuelta2/dei-*/respuesta-*.jsonl) y eventos de mesh-llm. Todo derivado de los crudos.
# tok/s: n-1 intervalos entre el primer y el ultimo trozo con contenido; "primeros 128": trozos 1..128; "regimen": trozos 385..512.
import json, glob, os, statistics, sys
sys.stdout.reconfigure(encoding='utf-8', errors='replace')
base = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'vuelta2')

def trozos(f):
    ts = []
    for l in open(f, encoding='utf-8'):
        d = json.loads(l)
        s = d.get('linea', '')
        if s.startswith('data: ') and s != 'data: [DONE]':
            try: c = json.loads(s[6:])['choices'][0]['delta'].get('content')
            except (ValueError, KeyError, IndexError): c = None
            if c: ts.append(d['t'])
    return ts

def tps(ts, a, b):  # trozos a..b (1-based, inclusivos)
    if len(ts) < b or b <= a: return None
    return (b - a) / (ts[b - 1] - ts[a - 1])

for cfg in ('q6', 'q4'):
    d = os.path.join(base, f'dei-{cfg}')
    if not os.path.isdir(d): continue
    arr = {}
    p = os.path.join(d, 'tiempos.csv')
    if os.path.exists(p):
        for l in list(open(p))[1:]:
            c = l.strip().split(',')
            arr[c[0]] = float(c[2])
    print(f'## DEI {cfg}')
    print('corrida | trozos | arranque_s | primer_token_s | tok/s total | tok/s primeros128 | tok/s regimen(385-512)')
    reg = {'m': [], 'p': [], 'r': []}
    for f in sorted(glob.glob(os.path.join(d, 'respuesta-*.jsonl'))):
        nom = os.path.basename(f)[10:-6]
        ts = trozos(f)
        if len(ts) < 2: print(nom, len(ts), 'sin datos'); continue
        t_all, t128, t_reg = tps(ts, 1, len(ts)), tps(ts, 1, 128), tps(ts, 385, 512)
        print(f'{nom} | {len(ts)} | {arr.get(nom, float("nan")):.1f} | {ts[0]:.2f} | {t_all:.2f} | {t128 or float("nan"):.2f} | {t_reg or float("nan"):.2f}')
        if nom.startswith('m') and t_all: reg['m'].append((t_all, t128, t_reg))
    if reg['m']:
        for i, n in enumerate(('total', 'primeros128', 'regimen')):
            v = [x[i] for x in reg['m'] if x[i]]
            if v: print(f'mediana de {len(v)} corridas m ({n}): {statistics.median(v):.2f} tok/s (min {min(v):.2f}, max {max(v):.2f})')
    print()

print('## mesh-llm: eventos clave por variante')
for f in sorted(glob.glob(os.path.join(base, '*-pc.out')) + glob.glob(os.path.join(base, '*-melina.out'))):
    claves = {}
    for l in open(f, encoding='utf-8-sig', errors='replace'):
        try: d = json.loads(l)
        except ValueError: continue
        m = str(d.get('message', ''))
        for k in ('missing_vram', 'split_capacity_shortfall', 'standing by', 'exceeds local runtime capacity', '(direct)', 'relay'):
            if k in m: claves[k] = claves.get(k, 0) + 1
    print(os.path.basename(f), claves)

print('## RAM libre (corrida r1, con muestreo; costo aparte, no entra en los tok/s) y bytes de red de la PC por token')
import csv
for cfg in ('q6', 'q4'):
    d = os.path.join(base, f'dei-{cfg}')
    for quien in ('pc', 'melina'):
        f = os.path.join(d, f'ram-{quien}-r1-muestreo.csv')
        if not os.path.exists(f): continue
        v = [int(r['ram_libre_bytes']) for r in csv.DictReader(open(f))]
        print(f'{cfg} {quien}: {len(v)} muestras, libre inicial {v[0]/2**30:.2f} GB, minimo {min(v)/2**30:.2f} GB, final {v[-1]/2**30:.2f} GB')
    t = [l.strip().split(',') for l in list(open(os.path.join(d, 'tiempos.csv')))[1:] if l.startswith('r1')]
    if t:
        a = {x.split(':')[0]: (int(x.split(':')[1]), int(x.split(':')[2])) for x in t[0][4].split(';')}
        b = {x.split(':')[0]: (int(x.split(':')[1]), int(x.split(':')[2])) for x in t[0][5].split(';')}
        for k in a:
            print(f'{cfg} adaptador {k}: recibido {(b[k][0]-a[k][0])/512:.0f} B/token, enviado {(b[k][1]-a[k][1])/512:.0f} B/token (todo el trafico del adaptador, 512 tokens)')
