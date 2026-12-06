# Resumen de E3e: python -I scripts/e3e-resumen.py docs/reportes/E3e-crudos docs/reportes/E3e-crudos/resumen.md
import csv, statistics as st, sys, os
d, salida = sys.argv[1], sys.argv[2]
g = list(csv.DictReader(open(os.path.join(d, 'grupos.csv'), encoding='utf-8')))
br = list(csv.DictReader(open(os.path.join(d, 'brazos.csv'), encoding='utf-8')))
mu = list(csv.DictReader(open(os.path.join(d, 'muestreo.csv'), encoding='utf-8')))
def media_desv(x): return (st.mean(x), st.stdev(x) if len(x) > 1 else 0.0)
# GB/s por (brazo, rep) y ms por grupo; muestras del contador dentro de la ventana de cada brazo
tab = {}
for b in br:
    f = [r for r in g if r['brazo'] == b['brazo'] and r['rep'] == b['rep']]
    bytes_ = sum(int(r['bytes']) for r in f); us = sum(int(r['dur_us']) for r in f)
    ini, fin = int(b['epoch_ms_ini']), int(b['epoch_ms_fin'])
    m = [r for r in mu if ini <= int(r['epoch_ms']) <= fin + 1000]
    t = tab.setdefault(b['brazo'], {'gbs': [], 'ms': [], 'kib': [], 'cola': [], 'colaact': [], 'esc': [], 'libre': []})
    t['gbs'].append(bytes_ / us * 1e6 / 1e9)  # bytes / s en GB/s (1e9)
    t['ms'] += [int(r['dur_us']) / 1000 for r in f]
    t['kib'] += [float(r['avg_bytes_read']) / 1024 for r in m if float(r['reads_s']) > 0]
    t['cola'] += [float(r['avg_read_queue']) for r in m]; t['colaact'] += [float(r['current_queue']) for r in m]
    t['esc'] += [float(r['write_bytes_s']) / 1e6 for r in m]; t['libre'].append(int(b['libre_mb_antes']))
    t.setdefault('n', []).append(len(m))
L = ['| brazo | GB/s (3 rep, media ± desvio) | vs a | ms por grupo de 4 (media ± desvio, 150 grupos) | KiB/lectura (contador) | cola de lectura media | cola actual media | escritura MB/s media | muestras de 1 s | libre MB antes (min-max) |', '|---|---|---|---|---|---|---|---|---|---|']
ma = st.mean(tab['a']['gbs'])
for k in 'abcd':
    t = tab[k]; mg, dg = media_desv(t['gbs']); mm, dm = media_desv(t['ms'])
    f = lambda x: f'{st.mean(x):.2f}' if x else 'n/d'
    L.append(f"| {k} | {mg:.3f} ± {dg:.3f} | {mg / ma:.2f}x | {mm:.1f} ± {dm:.1f} | {f(t['kib'])} | {f(t['cola'])} | {f(t['colaact'])} | {f(t['esc'])} | {sum(t['n'])} | {min(t['libre'])}-{max(t['libre'])} |")
# tok/s: token = espera de disco (MB/token / GB/s) + 44 ms fijos
L += ['', '| brazo | GB/s | tok/s con 67 MB/token | 124 MB/token | 257 MB/token |', '|---|---|---|---|---|']
for k in 'abcd':
    v = st.mean(tab[k]['gbs']); L.append(f'| {k} | {v:.3f} | ' + ' | '.join(f'{1 / (mb / 1000 / v + 0.044):.2f}' for mb in (67, 124, 257)) + ' |')
L += ['', 'Por repeticion (GB/s): ' + '; '.join(f"{k}: " + ', '.join(f'{x:.3f}' for x in tab[k]['gbs']) for k in 'abcd')]
open(salida, 'w', encoding='utf-8').write('\n'.join(L) + '\n'); print('\n'.join(L))
