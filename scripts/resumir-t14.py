# Resume los crudos de T1.4 (puerta 1): tablas en Markdown, todo calculado con codigo.
import json, re, statistics as st, sys
raiz = 'docs/reportes/T1.4-crudos'
PRED = {'m1': 5.2, 'wifi': 6.8, 'cable': 7.2}


def leer(p):
    b = open(p, 'rb').read()
    return b.decode('utf-16' if b[:2] in (b'\xff\xfe', b'\xfe\xff') else 'utf-8-sig', 'replace')


def p95(v):
    s = sorted(v)
    return s[min(len(s) - 1, int(0.95 * len(s)))]


def json_de(p):
    # el JSON es la ultima linea que empieza con '{' (la primera es el texto generado)
    lin = [l for l in leer(p).splitlines() if l.startswith('{')]
    return json.loads(lin[-1])


def med(v):
    return st.median(v)


def sesiones_nodo(p):
    # lista de sesiones (una por `avanzar` con paso 0): [ms de cada paso]
    ses = []
    for l in leer(p).splitlines():
        m = re.match(r'calculo paso (\d+) ([\d.]+)', l)
        if m:
            if int(m.group(1)) == 0:
                ses.append([])
            ses[-1].append(float(m.group(2)))
    return ses


print('## M1 (MELINA sola, modelo entero con mmap, `bloque medir`)')
print('| Hilos | tg bloque unico por rep. (tok/s) | mediana | tg entero por rep. (tok/s) | mediana |')
print('|---|---|---|---|---|')
m1 = {}
for h in (4, 6):
    j = json.loads(leer(f'{raiz}/M1/h{h}/bloque-medir.json'))
    b, e = j['tg_bloques_tps'], j['tg_entero_tps']
    m1[h] = med(b)
    print(f"| {h} | {' / '.join(f'{x:.2f}' for x in b)} | {med(b):.2f} | {' / '.join(f'{x:.2f}' for x in e)} | {med(e):.2f} |")
mejor = max(m1, key=m1.get)
M1 = m1[mejor]
print(f'\nM1 elegido: {mejor} hilos, {M1:.2f} tok/s (mediana de `tg_bloques_tps`, mismo camino de codigo que el repartido).\n')

print('## Repartido (f32, precarga, TCP_NODELAY, 128 decodes, 5 repeticiones)')
print('| Modo | tg por rep. (tok/s) | tg mediana | ms/tok mediana | p95 ms | >80 ms por rep. | >1,5 x mediana por rep. | max ms |')
print('|---|---|---|---|---|---|---|---|')
R = {}
desg = []
for modo in ('wifi', 'cable'):
    r = [json_de(f'{raiz}/{modo}/rep-{i}.out.txt') for i in range(1, 6)]
    tg = [x['tps_generacion'] for x in r]
    c = [x['ms_token_crudo'] for x in r]
    R[modo] = med(tg)
    print(f"| {modo} | {' / '.join(f'{x:.2f}' for x in tg)} | {med(tg):.2f} | {med(med(v) for v in c):.1f} | {med(p95(v) for v in c):.1f} | {' / '.join(str(sum(t > 80 for t in v)) for v in c)} | {' / '.join(str(sum(t > 1.5 * med(v) for t in v)) for v in c)} | {max(max(v) for v in c):.0f} |")
    loc = [x['ms_local_crudo'][1:] for x in r]            # sin el paso 0 (prefill)
    ses = sesiones_nodo(f'{raiz}/{modo}/nodo.err')[1:6]   # sin calentamiento, las 5 repeticiones
    nod = [s[1:] for s in ses]
    a, b, d = med(med(v) for v in c), med(med(v) for v in loc), med(med(v) for v in nod)
    desg.append((modo, a, b, d))

print('\n## Desglose por token (mediana de las medianas por repeticion)')
print('| Modo | ms/token total | calculo coordinador (bloque 0..=25) | calculo nodo (26..=47 + salida) | calculo suma | red + resto (total - calculo) |')
print('|---|---|---|---|---|---|')
for modo, a, b, d in desg:
    print(f'| {modo} | {a:.1f} | {b:.1f} | {d:.1f} | {b + d:.1f} | {a - b - d:.1f} |')
print('\nEstimacion de Opus: ~132 ms por token de calculo con este modelo.\n')

print('## Criterio de la puerta 1 (ADR 0017) y prediccion contra medido')
print('| Que | Prediccion | Medido | Error de la prediccion | Nulo ("repartido = M1") y su error | Resultado |')
print('|---|---|---|---|---|---|')
print(f"| M1 (MELINA sola) | {PRED['m1']:.2f} tok/s | {M1:.2f} | {100 * (PRED['m1'] - M1) / M1:+.1f} % | n/a | |")
for modo, rango in (('wifi', (6.0, 7.4)), ('cable', (6.5, 7.8))):
    v = R[modo]
    dentro = rango[0] <= v <= rango[1]
    en = 100 * abs(PRED[modo] - v) / v
    nulo = 100 * abs(M1 - v) / v
    gana = en < nulo
    print(f"| Repartido {modo} | {PRED[modo]:.2f} (rango {rango[0]}-{rango[1]}) | {v:.2f} | {100 * (PRED[modo] - v) / v:+.1f} % | {M1:.2f} ({100 * (M1 - v) / v:+.1f} %) | {'cumplida' if dentro else 'no cumplida'} (rango); {'le gana' if gana else 'NO le gana'} al nulo |")
razon = R['wifi'] / M1
ok = razon >= 1.10 and R['wifi'] >= 2.0
print(f"| Puerta 1: Wi-Fi >= 1,10 x M1 y >= 2 tok/s | pasa (1,18 x) | {razon:.3f} x M1, {R['wifi']:.2f} tok/s | | nulo: 1,000 x (no pasa) | **{'PASA' if ok else 'NO PASA'}** |")
print(f"| Cable / M1 | | {R['cable'] / M1:.3f} x | | | |")

print('\n## Tokens (prompt fijo, greedy, 32 tokens)')
ref = json.loads(leer(f'{raiz}/M1/referencia.json'))
rt = ref['tokens']
print('| Comparacion | tokens | identicos | primer token distinto |')
print('|---|---|---|---|')
for modo in ('wifi', 'cable'):
    x = json_de(f'{raiz}/{modo}/tokens32.out.txt')['tokens']
    n = min(len(x), len(rt))
    d = next((i for i in range(n) if x[i] != rt[i]), None)
    print(f"| M1 (referencia, {len(rt)}) contra {modo} ({len(x)}) | {n} comparados | {'si' if d is None and len(x) == len(rt) else 'NO'} | {d} |")
print('\n## RAM libre (bytes; columnas: hora, momento, principal, MELINA)')
print(open(f'{raiz}/ram.csv').read())
for modo in ('wifi', 'cable'):
    v = [int(l.split(',')[1]) for l in open(f'{raiz}/{modo}/ram-principal.csv') if l.strip()]
    print(f'RAM libre minima de la principal durante la corrida de tokens ({modo}): {min(v) / 1e9:.2f} GB ({len(v)} muestras)')
