# T1.5b: elige K (la principal corre 0..=K sin cabeza; MELINA K+1..=47 con la cabeza) desde los bytes por capa.
# Uso: python scripts/t15b-eleccion-k.py <gguf> <ram_libre_principal_gib> <ram_libre_melina_gib>
import sys, re, gguf
ruta, rp, rm = sys.argv[1], float(sys.argv[2]), float(sys.argv[3])
GIB = 2**30
por_capa, otros = {}, 0
for t in gguf.GGUFReader(ruta).tensors:
    m = re.match(r'blk\.(\d+)\.', t.name)
    if m: por_capa[int(m[1])] = por_capa.get(int(m[1]), 0) + int(t.n_bytes)
    else: otros += int(t.n_bytes); print('fuera de capas:', t.name, round(int(t.n_bytes)/GIB, 3))
n = len(por_capa)
print(f'capas {n}, capa media {sum(por_capa.values())/n/GIB:.3f} GiB, total {(sum(por_capa.values())+otros)/GIB:.2f} GiB')
print('K | GiB bloque principal (0..=K, sin cabeza) | GiB bloque MELINA (K+1..=47 + cabeza) | libre principal | libre MELINA | cumple')
ok = []
cabeza = sum(int(t.n_bytes) for t in gguf.GGUFReader(ruta).tensors if t.name.startswith('output')) / GIB
for k in range(0, n - 1):
    a = sum(por_capa[i] for i in range(k + 1)) / GIB
    b = sum(por_capa[i] for i in range(k + 1, n)) / GIB + cabeza
    lp, lm = rp - a, rm - b
    c = lp >= 1.5 and lm >= 1.5
    if c: ok.append(k)
    if 14 <= k <= 32: print(f'{k} | {a:.2f} | {b:.2f} | {lp:.2f} | {lm:.2f} | {c}')
print('K posibles:', ok, '-> elegido (mas capas en MELINA = K minimo):', min(ok) if ok else 'NINGUNO')
