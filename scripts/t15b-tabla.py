# T1.5b: tabla desde los crudos de t15b/t15c/t15d (A = llama-bench, C = DEI entero). Calculada, no a mano.
import json, statistics as s
CARPETAS = [('t15b', 'Q4_K_M'), ('t15c', 'Q6_K'), ('t15d', 'Q5_K_M')]
print('| corrida | modelo | A llama-bench tg (1, 2) | C DEI tg (1, 2) | media A | media C | C/A |\n|---|---|---|---|---|---|---|')
for c, nombre in CARPETAS:
    d = f'docs/reportes/T1.5b-crudos/{c}'
    a = [next(x['avg_ts'] for x in json.load(open(f'{d}/A{i}.json')) if x['n_prompt'] == 0 and x['n_gen'] > 0) for i in (1, 2)]
    cc = [json.load(open(f'{d}/C{i}.json'))['tg_entero_tps'][0] for i in (1, 2)]
    ma, mc = s.mean(a), s.mean(cc)
    print(f'| {c} | {nombre} | {a[0]:.2f}, {a[1]:.2f} | {cc[0]:.2f}, {cc[1]:.2f} | {ma:.2f} | {mc:.2f} | {mc/ma:.2f} |')
