# T1.5b: OLMoE antes/despues del arreglo (--entero E --bloques E), pares intercalados; calculada desde los crudos.
import json, statistics as s, glob
n = len(glob.glob('docs/reportes/T1.5b-crudos/olmoe/antes-*.json'))
print('| par | antes entero | antes bloques | despues entero | despues bloques | dif entero % | dif bloques % |\n|---|---|---|---|---|---|---|')
A = []
for i in range(1, n + 1):
    a = json.load(open(f'docs/reportes/T1.5b-crudos/olmoe/antes-{i}.json')); b = json.load(open(f'docs/reportes/T1.5b-crudos/olmoe/despues-{i}.json'))
    v = [s.mean(a['tg_entero_tps']), s.mean(a['tg_bloques_tps']), s.mean(b['tg_entero_tps']), s.mean(b['tg_bloques_tps'])]
    A.append(v)
    print(f'| {i} | {v[0]:.2f} | {v[1]:.2f} | {v[2]:.2f} | {v[3]:.2f} | {(v[2]/v[0]-1)*100:+.1f} | {(v[3]/v[1]-1)*100:+.1f} |')
for nombre, f in (('media', s.mean), ('mediana', s.median)):
    m = [f(x[j] for x in A) for j in range(4)]
    print(f'| {nombre} | {m[0]:.2f} | {m[1]:.2f} | {m[2]:.2f} | {m[3]:.2f} | {(m[2]/m[0]-1)*100:+.1f} | {(m[3]/m[1]-1)*100:+.1f} |')
