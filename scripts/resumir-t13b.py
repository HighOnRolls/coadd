# Resume los crudos de T1.3b: tg (mediana de 5), ms/token mediana y p95, tokens > 80 ms y maximo.
import json, statistics as st, sys, os
raiz = 'docs/reportes/T1.3b-crudos'
def p95(v):
    s = sorted(v); return s[min(len(s) - 1, int(0.95 * len(s)))]
print('| Corrida | tg por repeticion (tok/s) | tg mediana | ms/token mediana | p95 ms | tokens > 80 ms (por rep.) | max ms |')
print('|---|---|---|---|---|---|---|')
for e in sys.argv[1:]:
    r = [json.load(open(f'{raiz}/{e}/c-f32-{i}.json', encoding='utf-8-sig')) for i in range(1, 6)]
    tg = [x['tps_generacion'] for x in r]
    c = [x['ms_token_crudo'] for x in r]
    n80 = [sum(t > 80 for t in v) for v in c]
    print(f"| {e} | {' / '.join(f'{x:.2f}' for x in tg)} | {st.median(tg):.2f} | {st.median(st.median(v) for v in c):.1f} | {st.median(p95(v) for v in c):.1f} | {' / '.join(map(str, n80))} | {max(max(v) for v in c):.0f} |")
