# Tabla A de T0.12 desde docs/reportes/T0.12-crudos/tiempos.csv (medianas) y regla de decision.
import csv, statistics as st, collections
d = collections.defaultdict(list)
for r in csv.DictReader(open('docs/reportes/T0.12-crudos/tiempos.csv', encoding='utf-8-sig')):
    d[(r['variante'], r['cifra'])].append(float(r['segundos']))
m = lambda v, c: st.median(d[(v, c)])
print('| Variante | t_test | t_incr | t_ciclo | t_limpio | t_deps (aparte) |\n|---|---|---|---|---|---|')
ciclo = {}
for v in ['V0', 'V1', 'V2', 'V3']:
    ciclo[v] = m(v, 't_test') + m(v, 't_incr')
    print(f"| {v} | {m(v,'t_test'):.2f} | {m(v,'t_incr'):.2f} | {ciclo[v]:.2f} | {m(v,'t_limpio'):.2f} | {m(v,'t_deps'):.2f} |")
mejor = min(ciclo, key=ciclo.get)
cerca = [v for v in ciclo if v != 'V0' and ciclo[v] <= ciclo[mejor] * 1.10]
gana = 'V0' if ciclo[mejor] >= ciclo['V0'] else min(cerca, key=['V3', 'V1', 'V2'].index)
print('menor t_ciclo:', mejor, '| a menos de 10 %:', cerca, '| gana:', gana)
print(f"t_test V2/V0 = {m('V0','t_test')/m('V2','t_test'):.1f}x mas rapido; t_incr V2/V0 = {m('V2','t_incr')/m('V0','t_incr'):.2f}x")
