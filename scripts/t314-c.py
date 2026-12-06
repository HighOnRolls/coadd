# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# T3.14 C: "En reserva", "Salir" y espera del anfitrion con procesos reales (binarios del zip de release).
# Todo en 127.0.0.1, puertos 4175-4177 y 8140-8141. Mata solo por el PID de lo que lanza.
# Uso: python -I scripts/t314-c.py <zip> <crudos> [tope_anfitrion_gb]
#   anfitrion (tope dado) + nodo a (tope 0.1: no alcanza solo -> "esperando nodos") + app b (0.25: completa el
#   reparto) + app c tardia (0.25: de reserva) + pedido + POST /api/salir a la app b.
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile

TRABAJO = r"D:\dev\tmp\t314c"
MODELO = r"D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf"
SERVIDOR = r"D:\dev\dei-par\scripts\puerta3\servidor-rango-lan.py"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
DESPRENDIDO = 0x00000008 | 0x00000200
pids = {}
resultados = []


def lanzar(nombre, exe, args, crudos, env=None):
    e = open(os.path.join(crudos, nombre + ".err.log"), "ab")
    o = open(os.path.join(crudos, nombre + ".out.log"), "ab")
    p = subprocess.Popen([exe, *args], stdin=subprocess.DEVNULL, stdout=o, stderr=e, creationflags=DESPRENDIDO, env=env)
    pids[nombre] = p.pid
    return p


def vivo(pid):
    r = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True)
    return f'"{pid}"' in r.stdout


def matar(nombre):
    pid = pids.pop(nombre, None)
    if pid and vivo(pid):
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def hijos_de(pid):
    r = subprocess.run(["powershell", "-NoProfile", "-Command",
                        f"Get-CimInstance Win32_Process -Filter 'ParentProcessId={pid}' | ForEach-Object {{ $_.ProcessId }}"],
                       capture_output=True, text=True)
    return [int(x) for x in r.stdout.split()]


def leer(ruta):
    try:
        return open(ruta, encoding="utf-8", errors="replace").read()
    except FileNotFoundError:
        return ""


def esperar(f, seg, paso=1.0):
    t0 = time.time()
    while time.time() - t0 < seg:
        v = f()
        if v:
            return v
        time.sleep(paso)
    return None


def http(metodo, url, cuerpo=None, timeout=60):
    datos = json.dumps(cuerpo).encode() if cuerpo is not None else None
    rq = urllib.request.Request(url, datos, {"content-type": "application/json"}, method=metodo)
    try:
        with urllib.request.urlopen(rq, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")
    except Exception as e:  # noqa: BLE001
        return 0, f"{type(e).__name__}: {e}"


def anotar(prueba, paso, ok, detalle):
    resultados.append({"prueba": prueba, "paso": paso, "pasa": ok, "detalle": detalle})
    print(f"[{'pasa' if ok else 'NO PASA'}] {prueba} {paso}: {detalle}", flush=True)


def main(zip_ruta, crudos, tope_host):
    os.makedirs(crudos, exist_ok=True)
    shutil.rmtree(TRABAJO, ignore_errors=True)
    os.makedirs(TRABAJO)
    zip_dir = os.path.join(TRABAJO, "zip")
    zipfile.ZipFile(zip_ruta).extractall(zip_dir)
    dei = next(os.path.join(r, "dei.exe") for r, _, fs in os.walk(zip_dir) if "dei.exe" in fs)
    app = os.path.join(os.path.dirname(dei), "dei-app.exe")
    datos_host = os.path.join(TRABAJO, "host")
    estado_log = os.path.join(datos_host, "redes", "dei", "estado-red.log")
    # El tope de RAM real no sirve con un modelo tan chico: el runtime pide ~0.64 GiB privados (BASE_PRIVADA_BYTES en
    # dei-ggml/src/tope_ram.rs) y con topes menores ni el bloque carga. En su lugar cada equipo declara poca RAM libre en
    # su equipo.json (sin RAM total, el planificador usa la libre) y no se pasa --tope-ram-gb al anfitrion ni a los nodos.
    equipo = json.loads(subprocess.run([dei, "equipo", "medir"], capture_output=True, text=True, check=True).stdout)
    equipo["ram_total_bytes"] = None
    for d, gb in ((os.path.join(datos_host, "redes", "dei"), 0.3), (os.path.join(TRABAJO, "nodo-a"), 0.1),
                  (os.path.join(TRABAJO, "app-b"), 0.25), (os.path.join(TRABAJO, "app-c"), 0.25)):
        os.makedirs(d, exist_ok=True)
        equipo["ram_libre_bytes"] = int(gb * 1e9)
        json.dump(equipo, open(os.path.join(d, "equipo.json"), "w"))
    try:
        lanzar("modelo", "python", ["-I", SERVIDOR, MODELO, "127.0.0.1", "4176"], crudos)
        lanzar("host", dei, ["red", "crear", "--modelo", MODELO, "--url-modelo", "http://127.0.0.1:4176/modelo.gguf",
                             "--relay-publico", "127.0.0.1:4175", "--puerto-relay", "4175", "--carpeta", datos_host,
                             "--puerto-api", "4177"], crudos)
        inv_ruta = os.path.join(datos_host, "redes", "dei", "invitacion.txt")
        codigo = esperar(lambda: (leer(inv_ruta).strip() or None), 120)
        assert codigo and codigo.startswith("dei1."), "sin invitacion"
        # a: no alcanza solo
        lanzar("nodo-a", dei, ["unirme", codigo, "--carpeta", os.path.join(TRABAJO, "nodo-a")], crudos)
        esp = esperar(lambda: next((l for l in leer(estado_log).splitlines() if l.startswith("esperando nodos: ") and "GB de" in l), None), 90)
        anotar("C3", "espera con un nodo que no alcanza", bool(esp), esp or "no aparecio 'esperando nodos: X GB de Y GB' en estado-red.log")
        time.sleep(8)
        ya = "listo para pedidos" in leer(os.path.join(crudos, "host.err.log"))
        anotar("C3", "no arranca solo con ese nodo", not ya, "sigue esperando tras 8 s" if not ya else "arranco sin RAM suficiente")
        # b: app real (sin consola) que completa el reparto
        def lanzar_app(nombre, puerto):
            carpeta = os.path.join(TRABAJO, nombre)
            os.makedirs(carpeta, exist_ok=True)
            lanzar(nombre, app, ["--carpeta", carpeta, "--puerto", str(puerto), "--sin-navegador"], crudos)
            ok = esperar(lambda: http("GET", f"http://127.0.0.1:{puerto}/api/estado", timeout=5)[0] == 200, 30)
            assert ok, f"{nombre} no arranco"
            return f"http://127.0.0.1:{puerto}"
        url_b = lanzar_app("app-b", 8140)
        c, t = http("POST", url_b + "/api/unirme", {"codigo": codigo})
        anotar("C3", "app b se une", c == 200, f"HTTP {c} {t[:120]}")
        listo = esperar(lambda: "listo para pedidos" in leer(os.path.join(crudos, "host.err.log")) or "listo para pedidos" in leer(os.path.join(crudos, "host.out.log")), 240)
        anotar("C3", "arranca solo al sumarse el segundo", bool(listo), "el anfitrion llego a 'listo para pedidos'" if listo else "no llego a 'listo para pedidos' en 240 s")
        # c: tardio, de reserva
        url_c = lanzar_app("app-c", 8141)
        c, t = http("POST", url_c + "/api/unirme", {"codigo": codigo})
        anotar("C1", "app c se une", c == 200, f"HTTP {c} {t[:120]}")
        res = esperar(lambda: json.loads(http("GET", url_c + "/api/estado")[1]).get("en_reserva"), 120, 2)
        est = http("GET", url_c + "/api/estado")[1]
        open(os.path.join(crudos, "app-c-estado.json"), "w").write(est)
        anotar("C1", "API de la app c: en_reserva", bool(res), f"en_reserva={res}")
        dom = subprocess.run([EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={os.path.join(TRABAJO, 'edge')}",
                              "--virtual-time-budget=6000", "--dump-dom", url_c + "/"], capture_output=True, text=True, timeout=90).stdout
        open(os.path.join(crudos, "app-c-pagina.html"), "w", encoding="utf-8").write(dom)
        m = re.search(r'id="msg-reserva"[^>]*>([^<]*)<', dom)
        anotar("C1", "la pagina de c muestra 'En reserva'", bool(m and m.group(1).startswith("En reserva")), f"texto renderizado de #msg-reserva: {m.group(1)!r}" if m else "no hay #msg-reserva en el DOM")
        log_host = leer(os.path.join(crudos, "host.err.log")) + leer(estado_log)
        anotar("C1", "el anfitrion registra la reserva", ("de reserva" in log_host) or ("queda de reserva" in log_host), "linea 'de reserva' en el log del anfitrion")
        # pedido
        c, t = http("POST", "http://127.0.0.1:4177/v1/chat/completions", {"model": "x", "messages": [{"role": "user", "content": "Di hola."}], "max_tokens": 16, "temperature": 0, "chat_template_kwargs": {"enable_thinking": False}}, 120)
        anotar("C", "pedido con la red armada", c == 200, f"HTTP {c}")
        # C2: Salir en la app b
        pid_app = pids["app-b"]
        hijos = hijos_de(pid_app)
        anotar("C2", "la app b tiene un nodo hijo", len(hijos) >= 1, f"app PID {pid_app}, hijos {hijos}")
        antes = leer(os.path.join(crudos, "host.err.log"))
        c, t = http("POST", url_b + "/api/salir")
        anotar("C2", "POST /api/salir", c == 200, f"HTTP {c} {t[:60]}")
        cae = esperar(lambda: not vivo(pid_app) and not any(vivo(h) for h in hijos), 20, 0.5)
        anotar("C2", "terminan la app y su nodo hijo", bool(cae), f"app viva={vivo(pid_app)}, hijos vivos={[h for h in hijos if vivo(h)]}")
        pids.pop("app-b", None)
        nueva = esperar(lambda: leer(os.path.join(crudos, "host.err.log"))[len(antes):] if " caido " in leer(os.path.join(crudos, "host.err.log"))[len(antes):] else None, 30)
        linea = next((l for l in (nueva or "").splitlines() if " caido " in l), "")
        anotar("C2", "el anfitrion lo registra como nodo caido", bool(linea), linea[:200] or "sin linea 'caido' nueva en el log del anfitrion")
        # restos de este script: hijos de las apps vivas
        for n in ("app-c",):
            for h in hijos_de(pids[n]):
                pids[f"{n}-hijo-{h}"] = h
    finally:
        for nombre in list(pids):
            matar(nombre)
        shutil.copyfile(estado_log, os.path.join(crudos, "estado-red.log")) if os.path.exists(estado_log) else None
        for n in ("app-b", "app-c", "nodo-a"):
            d = os.path.join(TRABAJO, n)
            for f in ("dei-app.log", "nodo.log", "estado.log"):
                if os.path.exists(os.path.join(d, f)):
                    shutil.copyfile(os.path.join(d, f), os.path.join(crudos, f"{n}-{f}"))
        json.dump(resultados, open(os.path.join(crudos, "resultados.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 0.3)
