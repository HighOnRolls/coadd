import json, time, urllib.request, sys
URL = "http://127.0.0.1:8080/v1/chat/completions"
salida = open(r"D:\dev\tmp\f35\ped-" + sys.argv[1] + ".jsonl", "a", encoding="utf-8")
cuerpo = {"model": "x", "messages": [{"role": "user", "content": "Explica en detalle como funciona una red electrica domestica, desde el medidor hasta los enchufes."}],
          "max_tokens": 256, "temperature": 0, "stream": False}
T0 = time.time()
CAP = 840  # s: tope de tiempo por ronda (decision por el tope de la tarea)
for n in range(1, 6):
    if time.time() - T0 > CAP:
        salida.write(json.dumps({'n': n, 'omitido': 'tope de tiempo de la ronda'}) + chr(10)); salida.flush(); break
    t = time.time()
    try:
        r = urllib.request.urlopen(urllib.request.Request(URL, json.dumps(cuerpo).encode(), {"Content-Type": "application/json"}), timeout=max(60, CAP + 300 - (time.time() - T0)))
        d = json.loads(r.read())
        tok = d.get("usage", {}).get("completion_tokens", 0)
        fila = {"n": n, "estado": r.status, "tokens": tok, "s": round(time.time() - t, 2), "tps": round(tok / (time.time() - t), 3)}
    except Exception as e:
        fila = {"n": n, "error": str(e), "s": round(time.time() - t, 2)}
    salida.write(json.dumps(fila) + "\n"); salida.flush(); print(fila, flush=True)
