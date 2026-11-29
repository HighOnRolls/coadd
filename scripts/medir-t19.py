# T1.9: costo en tok/s de `servir` con los cambios. A/B alternado entre el binario de main (viejo) y el de la rama
# (nuevo), mismo nodo local, mismo plan (Qwen3-0.6B Q8_0 en 2 bloques), pedidos con stream, temperatura 0, 64 tokens.
# tok/s = (n-1) decodes entre el primer y el ultimo trozo SSE (igual que scripts/api-tps-t18.py). Nada corre en
# paralelo con los pedidos. Guarda el crudo completo de cada pedido en <salida>/crudo.jsonl (una linea por pedido).
# Uso: python scripts/medir-t19.py <dei-viejo.exe> <dei-nuevo.exe> <Qwen3-0.6B.gguf> <carpeta-de-trabajo> <salida> [rondas]
import json, os, subprocess, sys, threading, time, urllib.request

viejo, nuevo, modelo, trabajo, salida = sys.argv[1:6]
rondas = int(sys.argv[6]) if len(sys.argv) > 6 else 4
PEDIDOS = 6  # el primero de cada arranque es de calentamiento y se marca como tal
PUERTO = 18090
os.makedirs(trabajo, exist_ok=True)
os.makedirs(salida, exist_ok=True)
ruta = lambda p: p.replace('\\', '/')


def lanzar(args, marca):
    p = subprocess.Popen(args, stderr=subprocess.PIPE, text=True, encoding='utf-8', errors='replace')
    hallado = threading.Event()
    resto = []

    def leer():
        for l in p.stderr:
            if l.startswith(marca) and not hallado.is_set():
                resto.append(l[len(marca):].strip())
                hallado.set()
    threading.Thread(target=leer, daemon=True).start()
    if not hallado.wait(300):
        p.kill()
        raise SystemExit(f'no dijo {marca!r}: {args}')
    return p, resto[0]


def cortar(desde, hasta, salida_g, sin_cabeza):
    a = [nuevo, 'bloque', 'cortar', '--modelo', modelo, '--desde', str(desde), '--hasta', str(hasta), '--salida', salida_g]
    if sin_cabeza:
        a.append('--sin-cabeza')
    subprocess.run(a, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


b1, b2 = os.path.join(trabajo, 'b-0-13-sc.gguf'), os.path.join(trabajo, 'b-14-27.gguf')
cortar(0, 13, b1, True)
cortar(14, 27, b2, False)
import hashlib
sha = hashlib.sha256(open(b2, 'rb').read()).hexdigest()
nodo, dir_ = lanzar([nuevo, 'nodo', '--escuchar', '/ip4/127.0.0.1/tcp/0', '--hilos', '4', '--clave', os.path.join(trabajo, 'nodo.key')], 'escuchando en ')
plan = os.path.join(trabajo, 'plan.toml')
open(plan, 'w').write(f"modelo = '{ruta(modelo)}'\ncontexto_max = 512\n[primer_bloque]\nruta = '{ruta(b1)}'\nhasta = 13\n[[nodos]]\nmultiaddr = '{dir_}'\nruta = '{ruta(b2)}'\ndesde = 14\nhasta = 27\nsha256 = '{sha}'\n")
cuerpo = json.dumps({'messages': [{'role': 'user', 'content': 'Explicame en detalle que es la fotosintesis'}], 'temperature': 0, 'max_tokens': 64, 'stream': True}).encode()


def pedir():
    req = urllib.request.Request(f'http://127.0.0.1:{PUERTO}/v1/chat/completions', data=cuerpo, headers={'Content-Type': 'application/json'})
    t0 = time.perf_counter()
    trozos, timings = [], None
    with urllib.request.urlopen(req, timeout=600) as r:
        for l in r:
            l = l.decode('utf-8').strip()
            if not l.startswith('data: ') or l == 'data: [DONE]':
                continue
            d = json.loads(l[6:])
            if 'timings' in d:
                timings = d['timings']
            if d['choices'][0]['delta'].get('content'):
                trozos.append((time.perf_counter() - t0, d['choices'][0]['delta']['content']))
    n = len(trozos)
    return {'trozos': trozos, 'n_trozos': n, 'tps_decode': (n - 1) / (trozos[-1][0] - trozos[0][0]), 'timings': timings,
            'texto': ''.join(t for _, t in trozos)}


f = open(os.path.join(salida, 'crudo.jsonl'), 'a', encoding='utf-8')
try:
    for ronda in range(rondas):
        orden = [('viejo', viejo), ('nuevo', nuevo)] if ronda % 2 == 0 else [('nuevo', nuevo), ('viejo', viejo)]
        for nombre, exe in orden:
            srv, _ = lanzar([exe, 'red', 'servir', '--plan', plan, '--escuchar', f'127.0.0.1:{PUERTO}', '--hilos', '4', '--clave', os.path.join(trabajo, 'servir.key')], 'sirviendo ')
            try:
                for i in range(PEDIDOS):
                    r = pedir()
                    r.update(variante=nombre, ronda=ronda, pedido=i, calentamiento=(i == 0))
                    f.write(json.dumps(r, ensure_ascii=False) + '\n')
                    f.flush()
                    print(nombre, ronda, i, f"{r['tps_decode']:.2f}", flush=True)
            finally:
                srv.kill()
                srv.wait()
finally:
    nodo.kill()
    nodo.wait()
