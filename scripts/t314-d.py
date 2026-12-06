# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# T3.14 D: prueba del kit de punta a punta, con el anfitrion arrancado por arrancar-anfitrion.ps1 y una app
# (dei-app.exe del zip, otra carpeta de datos) que se une por la IP de la LAN, no por 127.0.0.1.
# Uso: python -I scripts/t314-d.py <kit> <crudos>   (despues, parar.ps1 del kit)
import json
import os
import re
import subprocess
import sys
import time
import urllib.request

kit, crudos = sys.argv[1], sys.argv[2]
os.makedirs(crudos, exist_ok=True)
res = []


def anotar(paso, ok, detalle):
    res.append({"paso": paso, "pasa": ok, "detalle": detalle})
    print(f"[{'pasa' if ok else 'NO PASA'}] {paso}: {detalle}", flush=True)


def http(metodo, url, cuerpo=None, timeout=60):
    datos = json.dumps(cuerpo).encode() if cuerpo is not None else None
    rq = urllib.request.Request(url, datos, {"content-type": "application/json"}, method=metodo)
    try:
        with urllib.request.urlopen(rq, timeout=timeout) as r:
            return r.status, r.read().decode()
    except Exception as e:  # noqa: BLE001
        return getattr(e, "code", 0), str(e)


def esperar(f, seg, paso=1.0):
    t0 = time.time()
    while time.time() - t0 < seg:
        v = f()
        if v:
            return v
        time.sleep(paso)


pids = {}
try:
    # Salida a archivo y no a pipe: el dei del anfitrion hereda el pipe y subprocess.run no volveria hasta que muera.
    ruta_salida = os.path.join(crudos, "arrancar-anfitrion.out.txt")
    with open(ruta_salida, "w", encoding="utf-8") as f:
        p = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(kit, "arrancar-anfitrion.ps1")],
                           stdout=f, stderr=subprocess.STDOUT, timeout=300)
    p.stdout = open(ruta_salida, encoding="utf-8", errors="replace").read()
    ip = re.search(r"IP de la LAN: (\S+)", p.stdout)
    anotar("arrancar-anfitrion.ps1 termina bien", p.returncode == 0 and bool(ip), f"exit {p.returncode}, IP {ip.group(1) if ip else '?'}")
    codigo = open(os.path.join(kit, "invitacion.txt")).read().strip()
    inv = json.loads(__import__("base64").urlsafe_b64decode(codigo.split(".")[1] + "=" * (-len(codigo.split(".")[1]) % 4)))
    anotar("la invitacion apunta a la IP de la LAN y no a 127.0.0.1", ip and ip.group(1) in inv["relay"] and inv["modelo"]["url"].startswith("https://") and "127.0.0.1" not in inv["relay"],
           f"relay {inv['relay'].rsplit('/p2p/', 1)[0]}, modelo {inv['modelo']['url']}")
    pids_txt = open(os.path.join(kit, "pids.txt")).read().split("\n")
    anotar("pids.txt tiene el dei del anfitrion", len([l for l in pids_txt if l.strip()]) == 1, repr(pids_txt))

    app = next(os.path.join(r, "dei-app.exe") for r, _, fs in os.walk(os.path.join(kit, "app-anfitrion")) if "dei-app.exe" in fs)

    def lanzar_app(nombre, puerto):
        carpeta = os.path.join(r"D:\dev\tmp", "t314d-" + nombre)
        os.makedirs(carpeta, exist_ok=True)
        q = subprocess.Popen([app, "--carpeta", carpeta, "--puerto", str(puerto), "--sin-navegador"], stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=0x08000200)
        pids[nombre] = q.pid
        assert esperar(lambda: http("GET", f"http://127.0.0.1:{puerto}/api/estado", timeout=5)[0] == 200, 30), "la app no arranco"
        return f"http://127.0.0.1:{puerto}", carpeta

    # el kit tiene que funcionar por la IP de la LAN: se prueba con la IP en la invitacion (ya verificado arriba)
    url1, c1 = lanzar_app("app1", 8150)
    st, t = http("POST", url1 + "/api/espacio", {"codigo": codigo})
    open(os.path.join(crudos, "app1-espacio.json"), "w").write(t)
    anotar("aviso de disco con espacio suficiente", st == 200 and json.loads(t)["alcanza"], t[:160])
    st, t = http("POST", url1 + "/api/unirme", {"codigo": codigo})
    anotar("app 1 se une por la IP de la LAN", st == 200, f"HTTP {st} {t[:160]}")
    bloque = esperar(lambda: json.loads(http("GET", url1 + "/api/estado")[1]).get("bloque"), 240, 2)
    est = http("GET", url1 + "/api/estado")[1]
    open(os.path.join(crudos, "app1-estado.json"), "w").write(est)
    anotar("fila Bloque con capas", bool(bloque), str(bloque))
    anf = esperar(lambda: "listo para pedidos" in open(os.path.join(kit, "logs", "anfitrion.err.log"), encoding="utf-8", errors="replace").read(), 240, 2)
    anotar("el anfitrion llega a 'listo para pedidos'", bool(anf), "")
    st, t = http("POST", "http://127.0.0.1:4177/v1/chat/completions", {"model": "x", "messages": [{"role": "user", "content": "Di hola."}], "max_tokens": 16, "temperature": 0, "chat_template_kwargs": {"enable_thinking": False}}, 180)
    anotar("pedido por la red del kit", st == 200, f"HTTP {st}")
    # segunda app: de reserva
    url2, c2 = lanzar_app("app2", 8151)
    st, t = http("POST", url2 + "/api/unirme", {"codigo": codigo})
    anotar("app 2 se une", st == 200, f"HTTP {st}")
    r = esperar(lambda: json.loads(http("GET", url2 + "/api/estado")[1]).get("en_reserva"), 120, 2)
    open(os.path.join(crudos, "app2-estado.json"), "w").write(http("GET", url2 + "/api/estado")[1])
    anotar("app 2 en reserva", bool(r), f"en_reserva={r}")
    # salir
    hijos = [int(x) for x in subprocess.run(["powershell", "-NoProfile", "-Command", f"Get-CimInstance Win32_Process -Filter 'ParentProcessId={pids['app1']}' | % ProcessId"], capture_output=True, text=True).stdout.split()]
    st, t = http("POST", url1 + "/api/salir")
    time.sleep(3)

    def vivo(pid):
        return f'"{pid}"' in subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True).stdout
    anotar("Salir termina la app 1 y su nodo", st == 200 and not vivo(pids["app1"]) and not any(vivo(h) for h in hijos), f"HTTP {st}, hijos {hijos}")
    pids.pop("app1")
    lin = esperar(lambda: next((l for l in open(os.path.join(kit, "logs", "anfitrion.err.log"), encoding="utf-8", errors="replace").read().splitlines() if " caido " in l), None), 20)
    anotar("el anfitrion registra un nodo caido", bool(lin), (lin or "")[:160])
    st, _ = http("POST", url2 + "/api/salir")
    pids.pop("app2")
finally:
    for n, pid in pids.items():
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)
    json.dump(res, open(os.path.join(crudos, "resultados.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
