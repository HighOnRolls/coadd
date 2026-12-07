# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# T3.18 (b y c): Qwen3-30B-A3B Q6_K repartido PC + MELINA, relay (4175) y coordinador `red servir`
# (4176) en la PC, MELINA de nodo. Alternado R, D, R, D, R, D (R = --solo-relay, D = LAN directa) y
# una corrida C (--sin-lan-directa en los dos: ve si DCUtR conecta). Nada mas corre mientras mide.
# Mata solo por PID lo que lanza (PC); en MELINA, solo `dei-t318` por nombre (nombre propio de esta tarea):
# matar el ssh local no mata el nodo remoto (se acumulaban con la misma identidad).
# Uso (desprendido, con Start-Process): python -I scripts/medir-t318.py <exe_pc> <crudos> [configs]
#   configs: lista separada por comas, por defecto R,D,R,D,R,D,C
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

IP_PC = "192.168.1.85"
IP_MELINA = "192.168.1.166"
LLAVE = os.path.join(os.environ["USERPROFILE"], ".ssh", "dei_melina")
EXE_REMOTO = r"C:\DEI\dei-t318.exe"
CLAVE_NODO = r"C:\DEI\nodo318.key"
TRABAJO = r"D:\dev\tmp\t318"
PLAN_BASE = r"D:\dev\dei-f3\scripts\planes-t139\q6.toml"
P_RELAY, P_COORD, P_API = 4175, 4176, 8160
DESPRENDIDO = 0x00000008 | 0x00000200
PROMPT = ("Write a very long story about a dragon and a train journey. The dragon is old and tired, "
          "the train crosses the mountains at night, and the passengers slowly discover who the dragon "
          "really is. Keep writing at least 600 words.")
SSH = ["ssh.exe", "-n", "-q", "-i", LLAVE, "-o", "BatchMode=yes", "-o", "ServerAliveInterval=30", f"dei@{IP_MELINA}"]
pids = {}


def lanzar(nombre, args, crudos):
    e = open(os.path.join(crudos, nombre + ".log"), "wb")
    p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=e, stderr=e, creationflags=DESPRENDIDO)
    pids[nombre] = p.pid
    return p


def matar(nombre):
    pid = pids.pop(nombre, None)
    if pid:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)


def leer(crudos, nombre):
    try:
        return open(os.path.join(crudos, nombre + ".log"), encoding="utf-8", errors="replace").read()
    except FileNotFoundError:
        return ""


def esperar(crudos, nombre, patron, seg):
    t0 = time.time()
    while time.time() - t0 < seg:
        m = re.search(patron, leer(crudos, nombre))
        if m:
            return m
        time.sleep(0.5)
    raise RuntimeError(f"no aparecio {patron!r} en {nombre} tras {seg} s")


def remoto(cmd):
    return subprocess.run(SSH + [cmd], capture_output=True, text=True, timeout=60).stdout.strip()


def parar_remoto():
    # Matar el ssh local NO mata el nodo remoto: se para por nombre (dei-t318 es de esta tarea) y se verifica.
    for _ in range(5):
        n = remoto("Stop-Process -Name dei-t318 -Force -EA 0; Start-Sleep 2; (Get-Process dei-t318 -EA 0 | Measure-Object).Count")
        if n.endswith("0"):
            return
    raise RuntimeError("quedan nodos dei-t318 en MELINA")


def pedir(max_tokens=128, timeout=900):
    cuerpo = json.dumps({"model": "x", "messages": [{"role": "user", "content": PROMPT}],
                         "max_tokens": max_tokens, "temperature": 0,
                         "chat_template_kwargs": {"enable_thinking": False}}).encode()
    rq = urllib.request.Request(f"http://127.0.0.1:{P_API}/v1/chat/completions", cuerpo,
                                {"content-type": "application/json"})
    t0 = time.time()
    try:
        with urllib.request.urlopen(rq, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace"), time.time() - t0
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace"), time.time() - t0


def corrida(n, cfg, exe, crudos, relay):
    nombre = f"{n}-{cfg}"
    solo = ["--solo-relay"] if cfg == "R" else []
    sin_lan = ["--sin-lan-directa"] if cfg == "C" else []
    nodo = f"nodo-{nombre}"
    servir = f"servir-{nombre}"
    cmd = (f"cmd /c {EXE_REMOTO} nodo --relay {relay} --clave {CLAVE_NODO} --hilos 6 --mmap "
           + " ".join(solo + sin_lan))
    parar_remoto()
    lanzar(nodo, SSH[:1] + SSH[2:] + [cmd], crudos)  # sin -n: stdin NUL lo pone Popen
    peer = esperar(crudos, nodo, r"p2p-circuit/p2p/(\w+)", 120).group(1)
    circuito = f"{relay}/p2p-circuit/p2p/{peer}"
    plan = os.path.join(crudos, f"plan-{nombre}.toml")
    base = open(PLAN_BASE, encoding="utf-8").read().replace("{DIR}", circuito)
    open(plan, "w", encoding="utf-8", newline="\n").write(base)
    extra = ["--puerto-directo", str(P_COORD)] if cfg != "R" else []
    lanzar(servir, [exe, "red", "servir", "--plan", plan, "--clave", os.path.join(TRABAJO, "coord.key"),
                    "--escuchar", f"127.0.0.1:{P_API}", "--calentar", "32", *solo, *sin_lan, *extra], crudos)
    esperar(crudos, servir, r"listo para pedidos", 900)
    if cfg == "C":
        time.sleep(20)  # tiempo para que DCUtR diga algo antes del pedido
    codigo, cuerpo, seg = pedir()
    open(os.path.join(crudos, f"pedido-{nombre}.json"), "w", encoding="utf-8").write(f"HTTP {codigo}\n{cuerpo}")
    time.sleep(1.5)  # deja que servir imprima los bytes del pedido
    matar(servir)
    matar(nodo)
    parar_remoto()
    print(f"{nombre}: HTTP {codigo} en {seg:.1f} s", flush=True)


def main():
    exe, crudos = sys.argv[1], sys.argv[2]
    configs = (sys.argv[3] if len(sys.argv) > 3 else "R,D,R,D,R,D,C").split(",")
    os.makedirs(crudos, exist_ok=True)
    os.makedirs(TRABAJO, exist_ok=True)
    lanzar("relay", [exe, "relay", "--escuchar", f"/ip4/0.0.0.0/tcp/{P_RELAY}", "--clave",
                     os.path.join(TRABAJO, "relay.key")], crudos)
    try:
        m = esperar(crudos, "relay", r"escuchando en (/ip4/[\d.]+/tcp/\d+/p2p/\w+)", 30)
        relay = re.sub(r"/ip4/[\d.]+/", f"/ip4/{IP_PC}/", m.group(1))
        print("relay", relay, flush=True)
        for n, cfg in enumerate(configs, 1):
            corrida(n, cfg, exe, crudos, relay)
    finally:
        for nombre in list(pids):
            matar(nombre)
        parar_remoto()
        print("FIN", flush=True)


main()
