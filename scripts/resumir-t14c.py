# Resume los crudos de T1.4c (puerta 1 con Q6_K): tablas en Markdown, todo calculado con codigo.
# Uso: python scripts/resumir-t14c.py > docs/reportes/T1.4c-crudos/resumen.md
import json, re, statistics as st
raiz = 'docs/reportes/T1.4c-crudos'
REPS = 3
# Prediccion de Opus (spec T1.4c): (punto medio, rango)
PRED = {'m1': (4.1, (3.6, 4.6)), 'wifi': (5.75, (5.0, 6.5)), 'cable': (6.25, (5.5, 7.0))}


def leer(p):
    b = open(p, 'rb').read()
    return b.decode('utf-16' if b[:2] in (b'\xff\xfe', b'\xfe\xff') else 'utf-8-sig', 'replace')


def p95(v):
    s = sorted(v)
    return s[min(len(s) - 1, int(0.95 * len(s)))]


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


med = st.median
print('## M1: MELINA sola, Q6_K, 6 hilos (A = llama-bench tg128, C = `dei bloque medir --entero`), intercalados')
print('| Camino | tg por par (tok/s) | mediana |')
print('|---|---|---|')
A = []
C = []
for i in range(1, REPS + 1):
    a = [r for r in json.loads(leer(f'{raiz}/M1/A{i}.json')) if r['n_gen'] == 128]
    A.append(a[0]['avg_ts'])
    C.append(json.loads(leer(f'{raiz}/M1/C{i}.json'))['tg_entero_tps'][0])
print(f"| A llama-bench | {' / '.join(f'{x:.2f}' for x in A)} | {med(A):.2f} |")
print(f"| C dei --entero | {' / '.join(f'{x:.2f}' for x in C)} | {med(C):.2f} |")
M1 = max(med(A), med(C))
print(f"\nM1 = max de las medianas = {M1:.2f} tok/s ({'llama-bench' if med(A) >= med(C) else 'dei'}).\n")

print(f'## Repartido (f32, bloque principal con precarga, bloque de MELINA con --mmap, 128 decodes, {REPS} repeticiones)')
print('| Modo | tg por rep. (tok/s) | tg mediana | ms/tok mediana | p95 ms | max ms |')
print('|---|---|---|---|---|---|')
R = {}
desg = []
for modo in ('wifi', 'cable'):
    r = [json_de(f'{raiz}/{modo}/rep-{i}.out.txt') for i in range(1, REPS + 1)]
    tg = [x['tps_generacion'] for x in r]
    c = [x['ms_token_crudo'] for x in r]
    R[modo] = med(tg)
    print(f"| {modo} | {' / '.join(f'{x:.2f}' for x in tg)} | {med(tg):.2f} | {med(med(v) for v in c):.1f} | {med(p95(v) for v in c):.1f} | {max(max(v) for v in c):.0f} |")
    loc = [x['ms_local_crudo'][1:] for x in r]
    ses = sesiones_nodo(f'{raiz}/{modo}/nodo.err')[1:1 + REPS]   # sin calentamiento
    nod = [s[1:] for s in ses]
    desg.append((modo, med(med(v) for v in c), med(med(v) for v in loc), med(med(v) for v in nod)))

print('\n## Desglose por token y tiempo quieto de cada nodo (mediana de las medianas por repeticion)')
print('| Modo | ms/token | calculo principal (0..=17) | calculo MELINA (18..=47 + salida) | red + resto | quieto principal (ms, %) | quieto MELINA (ms, %) |')
print('|---|---|---|---|---|---|---|')
for modo, a, b, d in desg:
    qp, qm = a - b, a - d
    print(f'| {modo} | {a:.1f} | {b:.1f} | {d:.1f} | {a - b - d:.1f} | {qp:.1f} ({100 * qp / a:.0f} %) | {qm:.1f} ({100 * qm / a:.0f} %) |')
print('\nPrediccion: quieto principal ~65-70 %, MELINA ~35 %; nulo 50 % / 50 %.\n')

print('## Prediccion contra medido y contra el nulo ("repartido = M1")')
print('| Que | Prediccion (rango) | Medido | Error pred. | Nulo y su error | Resultado |')
print('|---|---|---|---|---|---|')
p, (lo, hi) = PRED['m1']
print(f"| M1 | {p:.2f} ({lo}-{hi}) | {M1:.2f} | {100 * (p - M1) / M1:+.1f} % | n/a | {'dentro' if lo <= M1 <= hi else 'fuera'} del rango |")
for modo in ('wifi', 'cable'):
    p, (lo, hi) = PRED[modo]
    v = R[modo]
    en, nu = abs(p - v) / v, abs(M1 - v) / v
    print(f"| Repartido {modo} | {p:.2f} ({lo}-{hi}) | {v:.2f} | {100 * (p - v) / v:+.1f} % | {M1:.2f} ({100 * (M1 - v) / v:+.1f} %) | {'dentro' if lo <= v <= hi else 'fuera'} del rango; {'le gana' if en < nu else 'NO le gana'} al nulo |")
razon = R['wifi'] / M1
print(f"| Puerta 1 (Wi-Fi / M1 >= 1,10) | pasa (1,15-1,6x) | {razon:.3f} x | | nulo 1,000 x (no pasa) | **{'PASA' if razon >= 1.10 else 'NO PASA'}** |")
print(f"| Cable / M1 | | {R['cable'] / M1:.3f} x | | | |")

print('\n## Tokens (prompt fijo, greedy, 32 tokens)')
rt = json.loads(leer(f'{raiz}/M1/referencia.json'))['tokens']
print('| Comparacion | comparados | identicos | primer distinto |')
print('|---|---|---|---|')
for modo in ('wifi', 'cable'):
    x = json_de(f'{raiz}/{modo}/tokens32.out.txt')['tokens']
    n = min(len(x), len(rt))
    d = next((i for i in range(n) if x[i] != rt[i]), None)
    print(f"| referencia M1 ({len(rt)}) contra {modo} ({len(x)}) | {n} | {'si' if d is None and len(x) == len(rt) else 'NO'} | {d} |")

print('\n## Paginacion (muestreo cada ~1 s; columnas: hora, RAM libre, fallos de pagina/s, paginas leidas/s)')
print('Los fallos incluyen la carga inicial del bloque; las "paginas leidas/s" son lecturas de disco por paginacion (en MELINA con --mmap incluyen leer el bloque).')
print('| Modo | Maquina | muestras | RAM libre min (GB) | fallos/s mediana | fallos/s p95 | paginas leidas/s mediana | p95 | max | muestras con >1000 pag/s |')
print('|---|---|---|---|---|---|---|---|---|---|')
for modo in ('wifi', 'cable'):
    for maq in ('principal', 'melina'):
        filas = [l.strip().split(',') for l in open(f'{raiz}/{modo}/ram-{maq}.csv') if re.match(r'\d\d:', l)]
        libre = [int(f[1]) for f in filas]
        fa = [float(f[2]) for f in filas if len(f) > 3 and f[2]]
        pl = [float(f[3]) for f in filas if len(f) > 3 and f[3]]
        print(f'| {modo} | {maq} | {len(filas)} | {min(libre) / 1e9:.2f} | {med(fa):.0f} | {p95(fa):.0f} | {med(pl):.0f} | {p95(pl):.0f} | {max(pl):.0f} | {sum(x > 1000 for x in pl)} |')
print('\n## RAM libre (bytes; hora, momento, principal, MELINA)')
print(open(f'{raiz}/ram.csv').read())
