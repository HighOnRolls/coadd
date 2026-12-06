# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# T3.15 B: T2.20 despues de #120. Todo en la PC, relay local (puertos 4180-4189), Qwen3-0.6B.
# Mata solo por el PID de lo que lanza este script.
# Uso: python -I scripts/t315-b.py artificial|real <crudos> [repeticiones]
#   artificial: nodo con --inactividad-seg 1.1 y `servir --calentar 0` nuevo por repeticion (reproduccion de T2.20).
#   real: coordinador + 2 nodos; reinicio real (matar por PID y relanzar con la misma clave) entre dos
#         pedidos y a mitad de un pedido, N veces cada caso.
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

DEI_ORIG = r"D:\dev\cargo-target-f3\debug\dei.exe"
MODELO = r"D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf"
TRABAJO = r"D:\dev\tmp\t315"
PUERTO_RELAY = 4180
PUERTO_API = 4181
DESPRENDIDO = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP

# T315_DCUTR=1: diagnostico de DCUtR (punto 3): sin --solo-relay y solo el pedido base.
SOLO = [] if os.environ.get("T315_DCUTR") else ["--solo-relay"]
pids = {}


def lanzar(exe, nombre, args, crudos):
    e = open(os.path.join(crudos, nombre + ".log"), "ab")
    p = subprocess.Popen([exe, *args], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=e, creationflags=DESPRENDIDO)
    pids[nombre] = p.pid
    return p


def matar(nombre):
    pid = pids.pop(nombre, None)
    if pid:
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def leer(crudos, nombre):
    try:
        return open(os.path.join(crudos, nombre + ".log"), encoding="utf-8", errors="replace").read()
    except FileNotFoundError:
        return ""


def esperar(crudos, nombre, patron, seg=90, desde=0):
    t0 = time.time()
    while time.time() - t0 < seg:
        m = re.search(patron, leer(crudos, nombre)[desde:])
        if m:
            return m
        time.sleep(0.3)
    raise RuntimeError(f"no aparecio {patron} en {nombre}")


def cortar(exe, nombre, d, h, sin_cabeza):
    ruta = os.path.join(TRABAJO, nombre + ".gguf")
    if not os.path.exists(ruta):
        cmd = [exe, "bloque", "cortar", "--modelo", MODELO, "--desde", str(d), "--hasta", str(h), "--salida", ruta]
        subprocess.run(cmd + (["--sin-cabeza"] if sin_cabeza else []), check=True, capture_output=True)
    return ruta.replace("\\", "/"), hashlib.sha256(open(ruta, "rb").read()).hexdigest()


def pedir(max_tokens, timeout=240):
    cuerpo = json.dumps({"model": "x", "messages": [{"role": "user", "content": "Cuenta del uno al veinte."}],
                         "max_tokens": max_tokens, "temperature": 0,
                         "chat_template_kwargs": {"enable_thinking": False}}).encode()
    rq = urllib.request.Request(f"http://127.0.0.1:{PUERTO_API}/v1/chat/completions", cuerpo, {"content-type": "application/json"})
    t0 = time.time()
    try:
        with urllib.request.urlopen(rq, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace"), time.time() - t0
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace"), time.time() - t0
    except Exception as e:  # noqa: BLE001
        return 0, f"{type(e).__name__}: {e}", time.time() - t0


def clasificar(codigo, cuerpo):
    if codigo == 200:
        try:
            ok = bool(json.loads(cuerpo)["choices"][0]["message"]["content"].strip())
        except Exception:  # noqa: BLE001
            ok = False
        return "completo" if ok else "200-vacio"
    return {503: "503-claro", 500: "500"}.get(codigo, f"otro-{codigo}")


def guardar(crudos, nombre, codigo, cuerpo):
    with open(os.path.join(crudos, nombre), "w", encoding="utf-8") as f:
        f.write(f"HTTP {codigo}\n{cuerpo}")


def preparar(crudos):
    os.makedirs(crudos, exist_ok=True)
    os.makedirs(TRABAJO, exist_ok=True)
    exe = os.path.join(TRABAJO, "dei-t315.exe")
    shutil.copyfile(DEI_ORIG, exe)
    lanzar(exe, "relay", ["relay", "--escuchar", f"/ip4/127.0.0.1/tcp/{PUERTO_RELAY}", "--clave", os.path.join(TRABAJO, "relay.key")], crudos)
    m = esperar(crudos, "relay", r"escuchando en (/ip4/127\.0\.0\.1/tcp/\d+/p2p/\w+)")
    return exe, m.group(1)


def lanzar_nodo(exe, relay, crudos, nombre, extra, log):
    args = ["nodo", "--relay", relay, "--clave", os.path.join(TRABAJO, nombre + ".key"), *SOLO, "--espera-relay-s", "5", "--hilos", "2"] + extra
    previo = len(leer(crudos, log))
    lanzar(exe, log, args, crudos)
    return esperar(crudos, log, r"p2p-circuit/p2p/(\w+)", 90, previo).group(1)


def artificial(crudos, n):
    exe, relay = preparar(crudos)
    try:
        b0, _ = cortar(exe, "q0-13-sc", 0, 13, True)
        b1, sha1 = cortar(exe, "q14-27", 14, 27, False)
        peer = lanzar_nodo(exe, relay, crudos, "nodoa", ["--inactividad-seg", os.environ.get("T315_INACT", "1.1")], "nodo")
        plan = os.path.join(TRABAJO, "plan-art.toml")
        with open(plan, "w", encoding="utf-8") as f:
            f.write(f"modelo = '{MODELO}'\n[primer_bloque]\nruta = '{b0}'\nhasta = 13\n[[nodos]]\n"
                    f"multiaddr = '{relay}/p2p-circuit/p2p/{peer}'\nruta = '{b1}'\ndesde = 14\nhasta = 27\nsha256 = '{sha1}'\n")
        filas = ["rep,resultado,http,segundos,sesion_desconocida_en_servir,nodo_liberadas_acum"]
        for i in range(1, n + 1):
            log = f"servir-{i}"
            lanzar(exe, log, ["red", "servir", "--plan", plan, "--escuchar", f"127.0.0.1:{PUERTO_API}", "--clave",
                              os.path.join(TRABAJO, "coord.key"), "--solo-relay", "--espera-caida", "5", "--calentar", "0"], crudos)
            esperar(crudos, log, "listo para pedidos", 180)
            codigo, cuerpo, seg = pedir(16)
            guardar(crudos, f"pedido-{i}.json", codigo, cuerpo)
            filas.append(f"{i},{clasificar(codigo, cuerpo)},{codigo},{seg:.1f},{leer(crudos, log).count('sesion_desconocida')},{leer(crudos, 'nodo').count('liberadas por inactividad')}")
            print(filas[-1], flush=True)
            matar(log)
            time.sleep(2)
        open(os.path.join(crudos, "tabla.csv"), "w", encoding="utf-8").write("\n".join(filas) + "\n")
    finally:
        for nombre in list(pids):
            matar(nombre)


def real(crudos, n):
    exe, relay = preparar(crudos)
    try:
        bp, _ = cortar(exe, "p-0-9-sc", 0, 9, True)
        ba, sha_a = cortar(exe, "m-10-18", 10, 18, False)
        bb, sha_b = cortar(exe, "s-19-27", 19, 27, False)
        peers = {k: lanzar_nodo(exe, relay, crudos, k, [], k) for k in ("nodoa", "nodob")}
        plan = os.path.join(TRABAJO, "plan-real.toml")

        def nodo(k, ruta, d, h, sha):
            return (f"[[nodos]]\nmultiaddr = '{relay}/p2p-circuit/p2p/{peers[k]}'\nruta = '{ruta}'\ndesde = {d}\nhasta = {h}\nsha256 = '{sha}'\n")
        with open(plan, "w", encoding="utf-8") as f:
            f.write(f"modelo = '{MODELO}'\n[primer_bloque]\nruta = '{bp}'\nhasta = 9\n" + nodo("nodoa", ba, 10, 18, sha_a) + nodo("nodob", bb, 19, 27, sha_b))
        lanzar(exe, "servir", ["red", "servir", "--plan", plan, "--escuchar", f"127.0.0.1:{PUERTO_API}", "--clave",
                               os.path.join(TRABAJO, "coord.key"), *SOLO, "--espera-caida", "20", "--calentar", "0"], crudos)
        esperar(crudos, "servir", "listo para pedidos", 180)
        filas = ["caso,rep,resultado,http,segundos"]

        def anotar(caso, i, codigo, cuerpo, seg):
            guardar(crudos, f"pedido-{caso}-{i}.json", codigo, cuerpo)
            filas.append(f"{caso},{i},{clasificar(codigo, cuerpo)},{codigo},{seg:.1f}")
            print(filas[-1], flush=True)

        codigo, cuerpo, seg = pedir(16)
        anotar("base", 0, codigo, cuerpo, seg)
        if os.environ.get("T315_DCUTR"):
            time.sleep(10)
            return
        for i in range(1, n + 1):  # reinicio entre dos pedidos
            codigo, cuerpo, seg = pedir(16)
            anotar("entre-antes", i, codigo, cuerpo, seg)
            matar("nodoa")
            time.sleep(1)
            lanzar_nodo(exe, relay, crudos, "nodoa", [], "nodoa")
            codigo, cuerpo, seg = pedir(16)
            anotar("entre-despues", i, codigo, cuerpo, seg)
        for i in range(1, n + 1):  # reinicio a mitad de un pedido
            res = {}
            h = threading.Thread(target=lambda: res.update(r=pedir(256)))
            h.start()
            time.sleep(1.0)
            matar("nodoa")
            time.sleep(1)
            lanzar_nodo(exe, relay, crudos, "nodoa", [], "nodoa")
            h.join()
            anotar("mitad", i, *res["r"])
            codigo, cuerpo, seg = pedir(16)
            anotar("mitad-siguiente", i, codigo, cuerpo, seg)
        open(os.path.join(crudos, "tabla.csv"), "w", encoding="utf-8").write("\n".join(filas) + "\n")
    finally:
        for nombre in list(pids):
            matar(nombre)


if __name__ == "__main__":
    modo, carpeta = sys.argv[1], sys.argv[2]
    cuantas = int(sys.argv[3]) if len(sys.argv) > 3 else (5 if modo == "artificial" else 3)
    (artificial if modo == "artificial" else real)(carpeta, cuantas)
