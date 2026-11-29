# T1.8: pide a `dei red servir` con stream, mide el tiempo de cada trozo SSE y calcula tok/s de decode
# (n-1 decodes entre el primer y el ultimo trozo, igual que tps_generacion de `generar`). Guarda el crudo.
import json, sys, time, urllib.request
archivo, salida = sys.argv[1], sys.argv[2]
req = urllib.request.Request('http://127.0.0.1:8080/v1/chat/completions', data=open(archivo, 'rb').read(), headers={'Content-Type': 'application/json'})
t0 = time.perf_counter()
trozos = []
with urllib.request.urlopen(req, timeout=600) as r:
    for l in r:
        l = l.decode('utf-8').strip()
        if not l.startswith('data: ') or l == 'data: [DONE]':
            continue
        d = json.loads(l[6:])['choices'][0]
        if d['delta'].get('content'):
            trozos.append((time.perf_counter() - t0, d['delta']['content']))
texto = ''.join(t for _, t in trozos)
n = len(trozos)
dec = (n - 1) / (trozos[-1][0] - trozos[0][0])
json.dump({'trozos': trozos, 'texto': texto, 'primer_trozo_s': trozos[0][0], 'total_s': trozos[-1][0], 'n_trozos': n, 'tps_decode': dec}, open(salida, 'w', encoding='utf-8'), ensure_ascii=False)
print(f'{n} trozos, primer trozo {trozos[0][0]:.2f} s, decode {dec:.2f} tok/s')
