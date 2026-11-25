import json, statistics as st
g = json.load(open('../../../crates/dei-ggml/tests/golden/olmoe.json'))
ab = json.loads(open('a-b-bloque-medir.json', encoding='utf-16').read())
ent, blo = ab['tg_entero_tps'], ab['tg_sin_cabeza_tps']
def leer(p): return json.loads(open(p, encoding='utf-8-sig').read())
c = [leer(f'c-f32-{i}.json') for i in range(1, 6)]
d = [leer(f'd-f16-{i}.json') for i in range(1, 6)]
casos = {'(a) entero': ent, '(b) 2 bloques, 1 proceso': blo,
         '(c) 2 procesos, red local f32': [x['tps_generacion'] for x in c],
         '(d) 2 procesos, red local f16': [x['tps_generacion'] for x in d]}
base = st.median(blo); entm = st.median(ent)
print('| Caso | tg por repeticion (tok/s) | Mediana | ms/token | vs (b) | vs entero |')
print('|---|---|---|---|---|---|')
for k, v in casos.items():
    m = st.median(v)
    print(f"| {k} | {' / '.join(f'{x:.2f}' for x in v)} | {m:.3f} | {1000/m:.3f} | {100*(base/m-1):+.2f} % | {100*(entm/m-1):+.2f} % |")
for nombre, lst in (('f32', c), ('f16', d)):
    print(nombre, 'ms_token mediana de medianas', round(st.median(x['ms_token']['mediana'] for x in lst), 3),
          'p95 mediana', round(st.median(x['ms_token']['p95'] for x in lst), 3),
          'prefill ms', round(st.median(x['ms_prefill'] for x in lst), 1))
    ig = [x['tokens'][:32] == g['tokens'] for x in lst]
    print(nombre, 'primeros 32 tokens iguales al golden (con prompt The no aplica; solo informativo):', ig)
print('rango (max-min)/mediana %: ' + ', '.join(f"{k[:3]} {100*(max(v)-min(v))/st.median(v):.1f}" for k, v in casos.items()))
