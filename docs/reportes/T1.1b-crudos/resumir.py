# Resumen de tg-olmoe-sin-cabeza.json (los crudos no se tocan). Uso: python resumir.py
import json
import statistics as st

carpeta = __file__.rsplit('resumir.py', 1)[0] or './'
d = json.load(open(carpeta + 'tg-olmoe-sin-cabeza.json'))
b = open(carpeta + 'tg-olmoe-quieta.json', 'rb').read()  # UTF-16 (redireccion de PowerShell)
q = json.loads(b.decode('utf-16'))
casos = ['tg_entero_tps', 'tg_bloques_tps', 'tg_sin_cabeza_tps']
for etiqueta, v in (('5 repeticiones', d), ('sin la repeticion 1', {k: d[k][1:] for k in casos})):
    m = {k: st.median(v[k]) for k in casos}
    print(etiqueta)
    for k in casos:
        print(f"  {k}: {[round(x, 2) for x in v[k]]} mediana {m[k]:.3f}  ms/token {1000 / m[k]:.3f}")
    for k in casos[1:]:
        print(f"  sobrecosto de {k} contra entero: {(m['tg_entero_tps'] / m[k] - 1) * 100:.2f} %")
for k in ('ms_token_bloques', 'ms_token_sin_cabeza'):
    print(k, 'bloque 0: ms/token capas', round(st.median(r[0][0] for r in d[k]), 3),
          'cabeza+resto', round(st.median(r[0][1] for r in d[k]), 3))
e, bl = st.median(q['tg_entero_tps']), st.median(q['tg_bloques_tps'])
print(f"remedicion de Opus (T1.1): entero {e:.3f}, bloques {bl:.3f}, sobrecosto {(e / bl - 1) * 100:.2f} %, "
      f"diferencia {1000 / bl - 1000 / e:.3f} ms/token")
