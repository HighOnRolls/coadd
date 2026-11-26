# Resume los crudos de T1.3c: tg, ms/token, tokens > 80 ms (primeros 32 / resto), max y ms_carga.
import json, re, statistics as st, sys
raiz = 'docs/reportes/T1.3c-crudos'
def p95(v):
    s = sorted(v); return s[min(len(s) - 1, int(0.95 * len(s)))]
def leer(p):
    return open(p, 'rb').read().decode('utf-16' if open(p, 'rb').read(2) in (b'\xff\xfe', b'\xfe\xff') else 'utf-8', 'replace')
print('| Corrida | tg por rep. (tok/s) | tg mediana | ms/tok mediana | p95 ms | >80 ms primeros 32 (por rep.) | >80 ms resto (por rep.) | max ms | ms_carga bloques |')
print('|---|---|---|---|---|---|---|---|---|')
for e in sys.argv[1:]:
    r = [json.load(open(f'{raiz}/{e}/c-f32-{i}.json', encoding='utf-8-sig')) for i in range(1, 6)]
    tg = [x['tps_generacion'] for x in r]; c = [x['ms_token_crudo'] for x in r]
    a = [sum(t > 80 for t in v[:32]) for v in c]; b = [sum(t > 80 for t in v[32:]) for v in c]
    carga = re.findall(r'\(\d+ bytes, (\d+) ms\)', leer(f'{raiz}/{e}/generar.err'))
    print(f"| {e} | {' / '.join(f'{x:.2f}' for x in tg)} | {st.median(tg):.2f} | {st.median(st.median(v) for v in c):.1f} | {st.median(p95(v) for v in c):.1f} | {' / '.join(map(str, a))} | {' / '.join(map(str, b))} | {max(max(v) for v in c):.0f} | {', '.join(carga)} |")
