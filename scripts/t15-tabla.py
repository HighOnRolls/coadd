# T1.5: tabla de pares A/B desde los crudos de paso2 (calculada, no a mano).
import json, statistics as s
filas = []
for i in (1, 2, 3):
    a = json.load(open(f'docs/reportes/T1.5-crudos/paso2/A_{i}.json'))
    b = json.load(open(f'docs/reportes/T1.5-crudos/paso2/B_{i}.json'))
    ta = next(x['avg_ts'] for x in a if x['n_prompt'] == 0 and x['n_gen'] > 0)
    tb = s.mean(b['tg_bloques_tps'])
    filas.append((i, ta, tb, (ta - tb) / ta * 100))
print('| par | A llama-bench tg | B dei tg | brecha % | nulo (A=B) error % |\n|---|---|---|---|---|')
for i, ta, tb, g in filas:
    print(f'| {i} | {ta:.2f} | {tb:.2f} | {g:.1f} | {abs(g):.1f} |')
ma, mb = s.mean(f[1] for f in filas), s.mean(f[2] for f in filas)
print(f'| media | {ma:.2f} | {mb:.2f} | {(ma-mb)/ma*100:.1f} | |')
