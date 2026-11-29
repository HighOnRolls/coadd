# Resume T1.8 partes 2 y 4 (API y 4 nodos Q4): todo calculado con codigo.
# Uso: python scripts/resumir-t18b.py > docs/reportes/T1.8-crudos/resumen-api-q4.md
import json, statistics as st
R = 'docs/reportes/T1.8-crudos'
med = st.median


def leer(p):
    b = open(p, 'rb').read()
    return b.decode('utf-16' if b[:2] in (b'\xff\xfe', b'\xfe\xff') else 'utf-8-sig', 'replace')


def json_de(p):
    return json.loads([l for l in leer(p).splitlines() if l.startswith('{')][-1])


print('## Parte 2: API contra `generar --especiales` (Q6_K, 64 tokens, temperature 0, mismo prompt con plantilla)')
api = json.loads(leer(f'{R}/api/resp-sin-stream-1.txt').split('\nHTTP')[0])['choices'][0]['message']['content']
api2 = json.loads(leer(f'{R}/api/resp-sin-stream-2.txt').split('\nHTTP')[0])['choices'][0]['message']['content']
st_txt = [json.load(open(f'{R}/api/tps-stream-{i}.json', encoding='utf-8'))['texto'] for i in (1, 2, 3)]
gen_txt = []
for i in (1, 2):
    b = leer(f'{R}/api/generar-{i}.out')
    gen_txt.append(b[:b.index('{"formato"')])
print(f'- sin stream #1 == sin stream #2: {api == api2}; stream (3 corridas) == sin stream: {all(t == api for t in st_txt)}')
print(f'- generar (2 corridas) == API, ignorando el salto de linea final que imprime generar: {all(t.rstrip(chr(10)) == api for t in gen_txt)} (longitud {len(api)} caracteres)')
tps_api = [json.load(open(f'{R}/api/tps-stream-{i}.json', encoding='utf-8'))['tps_decode'] for i in (1, 2, 3)]
gj = [json_de(f'{R}/api/generar-{i}.out') for i in (1, 2)]
tps_gen = [g['tps_generacion'] for g in gj]
print(f"- n_prompt de generar: {gj[0]['n_prompt']}; prompt_tokens de la API: {json.loads(leer(f'{R}/api/resp-sin-stream-1.txt').split(chr(10) + 'HTTP')[0])['usage']['prompt_tokens']}")
print('\n| | corridas (tok/s) | mediana | vs generar |')
print('|---|---|---|---|')
print(f"| `generar` (tps_generacion) | {' / '.join(f'{x:.2f}' for x in tps_gen)} | {med(tps_gen):.2f} | nulo (= generar) |")
print(f"| API con stream (63 decodes entre primer y ultimo trozo) | {' / '.join(f'{x:.2f}' for x in tps_api)} | {med(tps_api):.2f} | {100 * (med(tps_api) - med(tps_gen)) / med(tps_gen):+.1f} % |")
tot = []
for i in (1, 2):
    l = leer(f'{R}/api/resp-sin-stream-{i}.txt').strip().splitlines()[-1]
    tot.append(float(l.split('total ')[1].rstrip('s')))
print(f"\nTiempo total curl sin stream (64 tokens, incluye prefill): {' / '.join(f'{x:.2f}' for x in tot)} s (la 1.a es la primera tras arrancar).")

print('\n## Parte 4: Q4_K_M por el cable, 2 nodos (corte T1.4 0..=25 / 26..=47, esta sesion) contra 4 nodos (0..=11 + 12..=23 local, 24..=35, 36..=47 en MELINA)')
res = {}
for nom, d in (('2 nodos', 'q4-2nodos/cable'), ('4 nodos', 'q4-4nodos')):
    r = [json_de(f'{R}/{d}/rep-{i}.out.txt') for i in (1, 2, 3)]
    tg = [x['tps_generacion'] for x in r]
    ms = [med(x['ms_token_crudo']) for x in r]
    res[nom] = (med(tg), med(ms), tg)
    print(f"- {nom}: tok/s {' / '.join(f'{x:.2f}' for x in tg)} (mediana {med(tg):.2f}, min {min(tg):.2f}, max {max(tg):.2f}); ms/token mediana {med(ms):.1f}")
d2, d4 = res['2 nodos'], res['4 nodos']
print(f'\n| | tok/s (mediana) | ms/token | vs 2 nodos |')
print('|---|---|---|---|')
print(f'| T1.4 (2 nodos, dato publicado) | 9.44 | {1000 / 9.44:.1f} | |')
print(f'| 2 nodos, esta sesion | {d2[0]:.2f} | {d2[1]:.1f} | nulo (= 2 nodos) |')
print(f'| 4 nodos | {d4[0]:.2f} | {d4[1]:.1f} | {100 * (d4[0] - d2[0]) / d2[0]:+.1f} % tok/s; +{d4[1] - d2[1]:.1f} ms/token por 2 saltos extra = {(d4[1] - d2[1]) / 2:.1f} ms/salto |')
t2 = json_de(f'{R}/q4-2nodos/cable/tokens32.out.txt')['tokens']
t4 = json_de(f'{R}/q4-4nodos/tokens32.out.txt')['tokens']
print(f'\nTokens (32, prompt fijo) 2 nodos == 4 nodos: {t2 == t4} ({len(t4)} tokens)')
print(f"Prediccion 8,0-9,2 tok/s para 4 nodos: medido {d4[0]:.2f} -> {'dentro' if 8.0 <= d4[0] <= 9.2 else 'fuera'} del rango; contra el nulo (= 2 nodos {d2[0]:.2f}): error del nulo {100 * (d2[0] - d4[0]) / d4[0]:+.1f} %, error de la prediccion (punto medio 8,6) {100 * (8.6 - d4[0]) / d4[0]:+.1f} %.")
