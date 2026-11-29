# Resume los crudos de T1.4c y T1.8 (puerta 1 con Q6_K, repetida): todo calculado con codigo.
# Uso: python scripts/resumir-t18.py > docs/reportes/T1.8-crudos/resumen.md
import json, re, statistics as st

R4 = 'docs/reportes/T1.4c-crudos'
R8 = 'docs/reportes/T1.8-crudos'
REPS = 3
med = st.median


def leer(p):
    b = open(p, 'rb').read()
    return b.decode('utf-16' if b[:2] in (b'\xff\xfe', b'\xfe\xff') else 'utf-8-sig', 'replace')


def json_de(p):
    lin = [l for l in leer(p).splitlines() if l.startswith('{')]
    return json.loads(lin[-1])


def sesiones_nodo(p):
    ses = []
    for l in leer(p).splitlines():
        m = re.match(r'calculo paso (\d+) ([\d.]+)', l)
        if m:
            if int(m.group(1)) == 0:
                ses.append([])
            ses[-1].append(float(m.group(2)))
    return ses


def fila(v):
    return f"{' / '.join(f'{x:.2f}' for x in v)} | {med(v):.2f} | {min(v):.2f} | {max(v):.2f}"


def m1(raiz, n):
    A, C = [], []
    for i in range(1, n + 1):
        a = [r for r in json.loads(leer(f'{raiz}/M1/A{i}.json')) if r['n_gen'] == 128]
        A.append(a[0]['avg_ts'])
        C.append(json.loads(leer(f'{raiz}/M1/C{i}.json'))['tg_entero_tps'][0])
    return A, C


A4, C4 = m1(R4, 3)
A8, C8 = m1(R8, 2)
A, C = A4 + A8, C4 + C8
print('## M1: MELINA sola, Q6_K, 6 hilos (A = llama-bench tg128, C = `dei bloque medir --entero`)')
print('| Camino | corridas (T1.4c x3 + T1.8 x2) | mediana | min | max |')
print('|---|---|---|---|---|')
print(f'| A llama-bench | {fila(A)} |')
print(f'| C dei --entero | {fila(C)} |')
print(f'| A solo T1.8 | {fila(A8)} |')
M1 = max(med(A), med(C))
print(f"\nM1 = max de las medianas (las 5 corridas) = {M1:.2f} tok/s; solo T1.4c = {max(med(A4), med(C4)):.2f}.\n")


def rep(raiz, d):
    r = [json_de(f'{raiz}/{d}/rep-{i}.out.txt') for i in range(1, REPS + 1)]
    return [x['tps_generacion'] for x in r], r


corr = {'wifi': [], 'cable': []}   # (origen, tg por rep)
desg = {}
fuentes = [('T1.4c', R4, 'wifi', 'wifi'), ('T1.4c', R4, 'cable', 'cable')]
for p in (1, 2):
    for m in ('cable', 'wifi'):
        fuentes.append((f'T1.8 pasada {p}', R8, m, f'{m}-p{p}'))
print(f'## Repartido (f32, 128 decodes, {REPS} repeticiones por pasada). Orden T1.8: cable, wifi, cable, wifi')
print('| Modo | Origen | tg por rep. (tok/s) | mediana | min | max |')
print('|---|---|---|---|---|---|')
for origen, raiz, m, d in fuentes:
    tg, r = rep(raiz, d)
    corr[m].append((origen, tg))
    c = [x['ms_token_crudo'] for x in r]
    loc = [x['ms_local_crudo'][1:] for x in r]
    ses = sesiones_nodo(f'{raiz}/{d}/nodo.err')[1:1 + REPS]
    nod = [s[1:] for s in ses]
    desg[(m, origen)] = (med(med(v) for v in c), med(med(v) for v in loc), med(med(v) for v in nod))
    print(f'| {m} | {origen} | {fila(tg)} |')

print('\n## Todas las corridas juntas (T1.4c + T1.8)')
print('| Modo | n | mediana | min | max | vs M1 | nulo "= M1" (error) |')
print('|---|---|---|---|---|---|---|')
junto = {}
for m in ('wifi', 'cable'):
    v = [x for _, t in corr[m] for x in t]
    junto[m] = med(v)
    print(f'| {m} | {len(v)} | {med(v):.2f} | {min(v):.2f} | {max(v):.2f} | {med(v) / M1:.3f} x | {M1:.2f} ({100 * (M1 - med(v)) / med(v):+.1f} %) |')
v8 = {m: [x for o, t in corr[m] if o.startswith('T1.8') for x in t] for m in corr}
print('\nSolo T1.8 (6 corridas por modo):')
for m in ('wifi', 'cable'):
    print(f'- {m}: mediana {med(v8[m]):.2f}, min {min(v8[m]):.2f}, max {max(v8[m]):.2f}, vs M1 {med(v8[m]) / M1:.3f} x')

print('\n## Efecto del orden (T1.8): pasada 1 (cable antes de wifi) contra pasada 2')
print('| Modo | pasada 1 (mediana) | pasada 2 (mediana) | dif. % | T1.4c (wifi antes de cable) | dif. T1.4c vs T1.8 % |')
print('|---|---|---|---|---|---|')
for m in ('cable', 'wifi'):
    t = {o: med(x) for o, x in corr[m]}
    p1, p2, o4 = t['T1.8 pasada 1'], t['T1.8 pasada 2'], t['T1.4c']
    print(f'| {m} | {p1:.2f} | {p2:.2f} | {100 * (p2 - p1) / p1:+.1f} | {o4:.2f} | {100 * (med(v8[m]) - o4) / o4:+.1f} |')

print('\n## Desglose por token (mediana de las medianas por repeticion)')
print('| Modo | Origen | ms/token | calculo principal | calculo MELINA | red + resto | quieto principal | quieto MELINA |')
print('|---|---|---|---|---|---|---|---|')
for (m, o), (a, b, d) in desg.items():
    print(f'| {m} | {o} | {a:.1f} | {b:.1f} | {d:.1f} | {a - b - d:.1f} | {a - b:.1f} ({100 * (a - b) / a:.0f} %) | {a - d:.1f} ({100 * (a - d) / a:.0f} %) |')

print('\n## Prediccion (Opus) contra medido y contra el nulo')
print('| Que | Prediccion | Medido | Nulo | Veredicto |')
print('|---|---|---|---|---|')
w = med(v8['wifi'])
print(f"| Puerta 1 repetida, Wi-Fi (mediana T1.8) | 6,6-7,6 tok/s; >= 1,10 x M1 | {w:.2f} ({w / M1:.3f} x M1) | {M1:.2f} (= M1; error {100 * (M1 - w) / w:+.1f} %) | {'dentro' if 6.6 <= w <= 7.6 else 'fuera'} del rango; {'pasa' if w >= 1.10 * M1 else 'NO pasa'} |")
def pas(m, n):
    return med([y for o, t in corr[m] if o == f'T1.8 pasada {n}' for y in t])


dif = [abs(100 * (pas(m, 2) - pas(m, 1)) / pas(m, 1)) for m in ('cable', 'wifi')]
print(f"| Diferencia por el orden | < 5 % | cable {dif[0]:.1f} %, wifi {dif[1]:.1f} % (pasada 2 contra pasada 1) | n/a | {'cumple' if max(dif) < 5 else 'NO cumple'} |")
