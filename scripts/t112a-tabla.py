# T1.12a: tabla medido contra techo + repack on/off. Salida a docs/reportes/T1.12a-crudos/tabla.md.
# Uso: python scripts/t112a-tabla.py   (lee los crudos; no mide nada)
import glob, json, os, statistics as st

R = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'docs', 'reportes')
C = os.path.join(R, 'T1.12a-crudos')

def j(p):
    b = open(p, 'rb').read()  # la redireccion de PowerShell 5.1 escribe UTF-16 con BOM
    return json.loads(b.decode('utf-16' if b[:2] in (bytes([255, 254]), bytes([254, 255])) else 'utf-8-sig'))

def ts(p):  # tg128 de un llama-bench
    return [r['avg_ts'] for r in j(p) if r['n_gen'] == 128][0]

def dei(p):
    return j(p)['tg_entero_tps'][0]

modelos = {'Q4_K_M': 'Qwen3-30B-A3B-Q4_K_M', 'Q5_K_M': 'Qwen3-30B-A3B-Q5_K_M',
           'Q6_K': 'Qwen3-30B-A3B-Q6_K', 'Qwen3.6 Q4_K_M': 'Qwen3.6-35B-A3B-Q4_K_M'}
bytes_tok = {k: j(f'{C}/principal-{v}.json')['techo']['bytes_por_token'] for k, v in modelos.items()}
bw = {'principal': j(f'{C}/principal-Qwen3-30B-A3B-Q4_K_M.json')['memoria_gb_s_n_hilos'],
      'MELINA': j(f'{C}/melina-Qwen3-30B-A3B-Q4_K_M.json')['memoria_gb_s_n_hilos']}
# Medidos en MELINA (T1.5b: t15b = Q4, t15c = Q6, t15d = Q5; A = llama-bench, C = DEI --entero, 6 hilos).
fuentes = {'Q4_K_M': 't15b', 'Q5_K_M': 't15d', 'Q6_K': 't15c'}
out = ['## Medido contra techo (techo = ancho de banda de N hilos de `dei equipo medir` / bytes por token)',
       '| equipo | modelo | GB/s | GB/token | techo tok/s | DEI medido | DEI / techo | llama-bench | llama-bench / techo |',
       '|---|---|---|---|---|---|---|---|---|']
for eq in ('MELINA', 'principal'):
    for m in modelos:
        t = bw[eq] * 1e9 / bytes_tok[m]
        d = a = None
        if eq == 'MELINA' and m in fuentes:
            dd = sorted(glob.glob(f'{R}/T1.5b-crudos/{fuentes[m]}/C?.json'))
            aa = sorted(glob.glob(f'{R}/T1.5b-crudos/{fuentes[m]}/A?.json'))
            d = st.mean(dei(p) for p in dd)
            a = st.mean(ts(p) for p in aa)
        f = lambda x: '-' if x is None else f'{x:.2f}'
        g = lambda x: '-' if x is None else f'{100 * x / t:.0f} %'
        out.append(f'| {eq} | {m} | {bw[eq]:.1f} | {bytes_tok[m] / 1e9:.3f} | {t:.2f} | {f(d)} | {g(d)} | {f(a)} | {g(a)} |')
out.append('')
out.append('Principal: no hay tok/s medidos del modelo entero en los crudos existentes (T1.5b solo midio MELINA y OLMoE); queda solo el techo.')

pares = {}
for p in sorted(glob.glob(f'{C}/melina-repack/*.json')):
    n = os.path.basename(p)[:-5]
    modelo, rep, par = n.rsplit('-', 2)
    pares.setdefault(modelo, {}).setdefault(rep, []).append(ts(p))
out += ['', '## Repack on/off en MELINA (llama-bench, `--repack 0|1`, pp64 + tg128, 6 hilos, -r 1, orden on/off, off/on, on/off)',
        '| modelo | repack | tg128 por par (tok/s) | mediana | off / on |', '|---|---|---|---|---|']
for m, d in pares.items():
    med = {k: st.median(v) for k, v in d.items()}
    for k in ('repack1', 'repack0'):
        if k in d:
            r = f'{med["repack0"] / med["repack1"]:.3f}' if k == 'repack0' and 'repack1' in med else ''
            out.append(f'| {m} | {k[-1]} | {" / ".join(f"{x:.2f}" for x in d[k])} | {med[k]:.2f} | {r} |')
txt = '\n'.join(out) + '\n'
open(f'{C}/tabla.md', 'w', encoding='utf-8').write(txt)
print(txt)
