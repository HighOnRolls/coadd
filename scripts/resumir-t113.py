# T1.13: resume los crudos de docs/reportes/T1.13-crudos/{antes,despues}-{1,2,3}: tok/s del modelo entero
# (`dei bloque medir`, 3 repeticiones por par) y de los dos procesos (`dei red generar`, 3 repeticiones por par).
import json, statistics as st, sys
raiz = 'docs/reportes/T1.13-crudos'
def leer(p): return json.load(open(p, encoding='utf-8-sig'))
def juntar(cond):
    ent, red, ms = [], [], []
    por_par = []
    for i in (1, 2, 3):
        b = leer(f'{raiz}/{cond}-{i}/bloque-medir.json')['tg_entero_tps']
        g = [leer(f'{raiz}/{cond}-{i}/generar-{r}.json') for r in (1, 2, 3)]
        r = [x['tps_generacion'] for x in g]
        ent += b; red += r; ms += [x['ms_token']['mediana'] for x in g]
        por_par.append((st.median(b), st.median(r)))
    return ent, red, ms, por_par
a, d = juntar('antes'), juntar('despues')
f = lambda v: ' / '.join(f'{x:.2f}' for x in v)
print('| medida | antes (por par: mediana) | despues (por par: mediana) | mediana antes | mediana despues | variacion | rango antes (min-max, n=9) |')
print('|---|---|---|---|---|---|---|')
for nombre, k in (('tg modelo entero (dei bloque medir), tok/s', 0), ('tg dos procesos (dei red generar), tok/s', 1)):
    ma, md = st.median(a[k]), st.median(d[k])
    print(f"| {nombre} | {f([p[k] for p in a[3]])} | {f([p[k] for p in d[3]])} | {ma:.2f} | {md:.2f} | {100 * (md - ma) / ma:+.1f} % | {min(a[k]):.2f}-{max(a[k]):.2f} |")
ma, md = st.median(a[2]), st.median(d[2])
print(f"| ms por token (mediana de medianas, dos procesos) | - | - | {ma:.2f} | {md:.2f} | {100 * (md - ma) / ma:+.1f} % | {min(a[2]):.2f}-{max(a[2]):.2f} |")
