# Compara dos carpetas de salidas de `dei simular grande` (T0.12): numericos con tolerancia 1e-9.
# Uso: python scripts/comparar-json-t012.py <antes> <despues>
import json, sys, os, math
def planos(x, p=''):
    if isinstance(x, dict):
        for k, v in x.items(): yield from planos(v, f'{p}/{k}')
    elif isinstance(x, list):
        for i, v in enumerate(x): yield from planos(v, f'{p}[{i}]')
    else: yield p, x
a, d = sys.argv[1:3]
for c in sorted(os.listdir(a)):
    A = dict(planos(json.load(open(f'{a}/{c}/simulacion-grande.json', encoding='utf-8'))))
    B = dict(planos(json.load(open(f'{d}/{c}/simulacion-grande.json', encoding='utf-8'))))
    num = nd = 0; dif = []
    for k in sorted(set(A) | set(B)):
        x, y = A.get(k, '<falta>'), B.get(k, '<falta>')
        if isinstance(x, (int, float)) and isinstance(y, (int, float)) and not isinstance(x, bool):
            num += 1
            if not math.isclose(x, y, rel_tol=1e-9, abs_tol=1e-9): nd += 1; dif.append((k, x, y))
        elif x != y: dif.append((k, x, y))
    print(f'{c}: numericos {num}, numericos distintos {nd}, otros campos distintos {len(dif)-nd}')
    for k, x, y in dif: print(f'   {k}: {str(x)[:70]} -> {str(y)[:70]}')
