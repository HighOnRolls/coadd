# T1.9: resume docs/reportes/T1.9-crudos/crudo.jsonl (salida de scripts/medir-t19.py). Sin calentamiento.
import json, statistics as st, sys
filas = [json.loads(l) for l in open(sys.argv[1], encoding='utf-8')]
filas = [f for f in filas if not f['calentamiento']]
def stats(v): return (len(v), st.median(v), min(v), max(v))
print('| Variante | pedidos | mediana tok/s | min | max |\n|---|---|---|---|---|')
res = {}
for v in ('viejo', 'nuevo'):
    x = [f['tps_decode'] for f in filas if f['variante'] == v]
    res[v] = st.median(x)
    print('| %s | %d | %.2f | %.2f | %.2f |' % ((v,) + stats(x)))
print('\nnuevo / viejo (medianas): %.3f  (%+.1f %%)' % (res['nuevo'] / res['viejo'], (res['nuevo'] / res['viejo'] - 1) * 100))
print('\nPor ronda (mediana de los 5 pedidos de cada arranque):\n\n| ronda | viejo | nuevo | nuevo/viejo |\n|---|---|---|---|')
for r in sorted({f['ronda'] for f in filas}):
    a = st.median([f['tps_decode'] for f in filas if f['ronda'] == r and f['variante'] == 'viejo'])
    b = st.median([f['tps_decode'] for f in filas if f['ronda'] == r and f['variante'] == 'nuevo'])
    print('| %d | %.2f | %.2f | %.3f |' % (r, a, b, b / a))
tn = [f['timings']['tok_s'] for f in filas if f['variante'] == 'nuevo']
cn = [f['tps_decode'] for f in filas if f['variante'] == 'nuevo']
print('\n`timings.tok_s` (servidor) en el nuevo: mediana %.2f, contra %.2f medido del lado del cliente con los trozos SSE.' % (st.median(tn), st.median(cn)))
# dispersion: coeficiente de variacion de cada variante
for v in ('viejo', 'nuevo'):
    x = [f['tps_decode'] for f in filas if f['variante'] == v]
    print('dispersion %s: desvio/media = %.1f %%' % (v, st.pstdev(x) / st.mean(x) * 100))
