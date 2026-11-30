# T1.25: elige R1/R2/R3 desde la prediccion registrada (T1.24b-crudos/repartos.json).
import json, sys
d = json.load(open('docs/reportes/T1.24b-crudos/repartos.json'))
rs = d['repartos']  # ya viene ordenado por puesto (regimen)
r1 = rs[0]
r2 = next(r for r in rs if r['tok_s'] <= 0.90 * r1['tok_s'])
c3 = [r for r in rs if r['tok_s'] <= 0.75 * r1['tok_s'] and r['tok_s'] >= 2]
r3 = c3[0] if c3 else min((r for r in rs if r['tok_s'] >= 2), key=lambda r: r['tok_s'])
if r2['coordina'] == r3['coordina'] == r1['coordina']:
    r2 = next(r for r in rs if r['coordina'] != r1['coordina'] and r['tok_s'] <= 0.90 * r1['tok_s'])
out = {'fuente': 'T1.24b-crudos/repartos.json', 'latencia_ms': d['latencia_ms'], 'primeros_n': d['primeros_n'],
       'elegidos': {k: {**r, 'regimen_pred_tok_s': r['tok_s'], 'primeros128_pred_tok_s': r['tok_s_primeros_n']}
                    for k, r in (('R1', r1), ('R2', r2), ('R3', r3))}}
json.dump(out, open('docs/reportes/T1.25-crudos/elegidos.json', 'w'), indent=1)
for k, v in out['elegidos'].items(): print(k, v['puesto'], v['coordina'], v['capas_coordinador'], v['capas_nodo'], round(v['tok_s'], 3), round(v['tok_s_primeros_n'], 3))
