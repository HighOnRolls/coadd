#!/usr/bin/env python3
# T2.8 - Conductor del ensayo de la fase 2 (PC + MELINA + servidor). Reusa pedir/coincide/evento de ensayo-t27.py.
# Partes: respuestas (20 seguidas, 256 tokens), muerto (x3, servidor), congelado (x3, servidor, kill -STOP 60 s),
# nulo (arranque en frio de servir con este plan), ram (muestreadores), tabla (tabla.md con codigo).
# Modos: --modo real  (servidor por SSH, relay y MELINA ya arrancados, plan ya completado)
#        --modo seco  (ensayo en seco: Qwen3-0.6B, relay + 2 nodos + servir, todo en la PC, nada de red real)
# Uso: python -I scripts/fase2/ensayo-fase2.py --modo seco todo --rep 1 --respuestas 3
#      python -I scripts/fase2/ensayo-fase2.py --modo real --plan plan.toml --crudos D:\dev\tmp\f2 \
#          --ssh-destino root@1.2.3.4 --ssh-clave C:\Users\Mateo\.ssh\dei_hetzner --relay <multiaddr> todo
# Cada pedido se guarda crudo (SSE) en <crudos>/pedidos/; cada muestra de RAM se escribe al archivo en el momento.
import argparse
import ctypes
import hashlib
import importlib.util
import json
import os
import re
import statistics
import subprocess
import sys
import threading
import time
import tomllib

sys.dont_write_bytecode = True  # el import de ensayo-t27.py no debe dejar __pycache__ en el repo

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location("ensayo_t27", os.path.join(REPO, "scripts", "ensayo-t27.py"))
t27 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(t27)
ahora_ms = t27.ahora_ms

DEI = os.environ.get("DEI_EXE") or os.path.join(os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "target"), "release", "dei.exe")
MODELO_SECO = r"D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf"
DESPRENDIDO = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
# Predicciones de Opus (spec T2.8): (punto, minimo, maximo). Nulo: arranque en frio de servir con este plan.
PRED = {"tps": (3.0, 2.0, 4.5), "muerto": (8.0, 3.0, 20.0), "congelado": (18.0, 12.0, 30.0)}


# ---------- plan ----------
def verificar_plan(ruta, capas=None):
    """Capas contiguas sin huecos en el principal y en cada respaldo; respaldos solo con nodos del principal y
    al menos uno menos; mismo bloque local en todos. Devuelve la lista de problemas (vacia = bien)."""
    with open(ruta, "rb") as f:
        p = tomllib.load(f)
    mal = []

    def tramos(pb, nodos, nombre):
        sig = pb["hasta"] + 1
        for n in nodos:
            if n["desde"] != sig:
                mal.append(f"{nombre}: hueco o solape en {n['desde']} (esperaba {sig})")
            sig = n["hasta"] + 1
        if capas and sig != capas:
            mal.append(f"{nombre}: termina en la capa {sig - 1}, el modelo tiene {capas}")
        return sig

    fin = tramos(p["primer_bloque"], p["nodos"], "principal")
    pares = {n["multiaddr"] for n in p["nodos"]}
    nombres = set()
    for r in p.get("respaldos", []):
        if r["nombre"] in nombres:
            mal.append(f"respaldo repetido {r['nombre']}")
        nombres.add(r["nombre"])
        if tramos(r["primer_bloque"], r["nodos"], r["nombre"]) != fin:
            mal.append(f"{r['nombre']}: no cubre las mismas capas que el principal")
        if r["primer_bloque"] != p["primer_bloque"]:
            mal.append(f"{r['nombre']}: el bloque local difiere del principal (la spec pide el mismo)")
        if any(n["multiaddr"] not in pares for n in r["nodos"]):
            mal.append(f"{r['nombre']}: tiene un nodo que no esta en el principal")
        if len(r["nodos"]) >= len(p["nodos"]):
            mal.append(f"{r['nombre']}: no tiene menos nodos que el principal")
    return mal


# ---------- RAM ----------
class _Mem(ctypes.Structure):
    _fields_ = [("largo", ctypes.c_ulong), ("carga", ctypes.c_ulong), ("total", ctypes.c_ulonglong),
                ("libre", ctypes.c_ulonglong), ("pf_total", ctypes.c_ulonglong), ("pf_libre", ctypes.c_ulonglong),
                ("v_total", ctypes.c_ulonglong), ("v_libre", ctypes.c_ulonglong), ("v_ext", ctypes.c_ulonglong)]


def ram_pc_mb():
    m = _Mem()
    m.largo = ctypes.sizeof(_Mem)
    ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m))
    return (m.total - m.libre) // (1024 * 1024)


class MuestreadorPC:
    """Una muestra por segundo, escrita y volcada al archivo en el momento (nada se acumula en memoria)."""

    def __init__(self, archivo):
        self.archivo, self.parar = archivo, threading.Event()
        self.hilo = threading.Thread(target=self._correr, daemon=True)

    def _correr(self):
        with open(self.archivo, "a", encoding="utf-8") as f:
            while not self.parar.is_set():
                f.write(f"{ahora_ms()},{ram_pc_mb()}\n")
                f.flush()
                self.parar.wait(1.0)

    def iniciar(self):
        self.hilo.start()

    def detener(self):
        self.parar.set()
        self.hilo.join(5)


def contar_lineas(archivo):
    try:
        with open(archivo, encoding="utf-8", errors="replace") as f:
            return sum(1 for _ in f)
    except FileNotFoundError:
        return 0


# ---------- control de las maquinas ----------
class ControlReal:
    """Servidor por SSH con los scripts de scripts/fase2 ya subidos a ~/dei-fase2. MELINA no se toca."""

    def __init__(self, a):
        self.a, self.procs = a, []
        self.ssh = ["ssh", "-i", a.ssh_clave, "-o", "ConnectTimeout=15", "-o", "ServerAliveInterval=10", a.ssh_destino]

    def remoto(self, cmd, timeout=180):
        r = subprocess.run(self.ssh + [cmd], capture_output=True, text=True, timeout=timeout)
        return (r.stdout + r.stderr).strip()

    def preparar(self):  # el relay y MELINA ya estan arriba (ver guion); el nodo del servidor puede estarlo o no (T2.14)
        vivo = self.remoto("p=$(cat ~/dei-fase2/nodo.pid 2>/dev/null) && kill -0 \"$p\" 2>/dev/null && echo VIVO || echo NOVIVO")
        if vivo.splitlines()[-1:] == ["VIVO"]:  # NOVIVO no coincide: la comparacion es de linea completa
            t27.evento(fase="preparar", servidor="ya vivo, no se relanza")
            return
        t27.evento(fase="preparar", servidor="no estaba vivo, se lanza")
        if not self.lanzar_servidor().startswith("LISTO"):  # "NO LISTO tras 120 s" contiene "LISTO"
            raise RuntimeError("el nodo del servidor no quedo LISTO")

    def parar_servidor(self):
        return self.remoto("bash ~/dei-fase2/servidor-parar.sh")

    def lanzar_servidor(self):
        return self.remoto(f"bash ~/dei-fase2/servidor-nodo.sh '{self.a.relay}'")

    def congelar_servidor(self, seg):
        # Todo del lado remoto y desprendido: aunque se corte el SSH el nodo se descongela solo.
        cmd = (f"setsid nohup sh -c 'p=$(cat ~/dei-fase2/nodo.pid); kill -STOP $p; sleep {seg}; kill -CONT $p' "
               ">/dev/null 2>&1 </dev/null & echo congelando")
        t = ahora_ms()
        self.remoto(cmd)
        return t

    def sampler_servidor(self, archivo):
        f = open(archivo, "a", encoding="utf-8")
        cmd = "while true; do echo \"$(date +%s%3N),$(free -m | awk '/Mem:/{print $3}')\"; sleep 1; done"
        p = subprocess.Popen(self.ssh + [cmd], stdout=f, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        self.procs.append(p)
        return p

    def ram_servidor_nota(self):
        return "servidor: RAM usada de toda la maquina (free -m), 1 muestra/s"

    def limpiar(self):
        for p in self.procs:
            p.kill()


class ControlSeco:
    """Qwen3-0.6B, relay + 'MELINA' + 'servidor' como procesos locales, todo por /p2p-circuit del relay local."""

    def __init__(self, a):
        self.a = a
        self.w = a.trabajo
        self.exe = os.path.join(self.w, "dei-f2seco.exe")
        self.pids, self.procs = {}, []
        self.puerto_relay = 4101
        self.logs = os.path.join(a.crudos, "logs")

    def lanzar(self, nombre, args, log):
        os.makedirs(self.logs, exist_ok=True)
        e = open(os.path.join(self.logs, log + ".err"), "ab")
        o = open(os.path.join(self.logs, log + ".out"), "ab")
        p = subprocess.Popen([self.exe, *args], stdin=subprocess.DEVNULL, stdout=o, stderr=e, creationflags=DESPRENDIDO)
        self.pids[nombre] = p.pid
        self.procs.append(p)
        return p

    def esperar_en_log(self, log, patron, seg=60):
        t0 = time.time()
        while time.time() - t0 < seg:
            try:
                txt = open(os.path.join(self.logs, log + ".err"), encoding="utf-8", errors="replace").read()
            except FileNotFoundError:
                txt = ""
            m = re.search(patron, txt)
            if m:
                return m
            time.sleep(0.3)
        raise RuntimeError(f"no aparecio {patron} en {log}")

    def preparar(self):
        os.makedirs(self.w, exist_ok=True)
        import shutil
        shutil.copyfile(DEI, self.exe)
        cortes = {"p-0-9-sc": (0, 9, True), "m-10-18": (10, 18, False), "s-19-27": (19, 27, False),
                  "m-10-27": (10, 27, False), "s-10-27": (10, 27, False)}
        sha = {}
        for nom, (d, h, sc) in cortes.items():
            ruta = os.path.join(self.w, nom + ".gguf")
            if not os.path.exists(ruta):
                cmd = [self.exe, "bloque", "cortar", "--modelo", MODELO_SECO, "--desde", str(d), "--hasta", str(h), "--salida", ruta]
                subprocess.run(cmd + (["--sin-cabeza"] if sc else []), check=True, capture_output=True)
            sha[nom] = hashlib.sha256(open(ruta, "rb").read()).hexdigest()
        self.lanzar("relay", ["relay", "--escuchar", f"/ip4/127.0.0.1/tcp/{self.puerto_relay}", "--clave", os.path.join(self.w, "relay.key")], "relay")
        m = self.esperar_en_log("relay", r"escuchando en (/ip4/127\.0\.0\.1/tcp/\d+/p2p/\w+)")
        self.relay = m.group(1)
        self.a.relay = self.relay
        peers = {}
        for nom in ("melina", "servidor"):
            peers[nom] = self.lanzar_nodo(nom)
        w = self.w.replace("\\", "/")
        r = self.relay
        bl = lambda n: f"{w}/{n}.gguf"  # noqa: E731
        nodo = lambda peer, n, d, h: (f"multiaddr = '{r}/p2p-circuit/p2p/{peers[peer]}'\nruta = '{bl(n)}'\ndesde = {d}\nhasta = {h}\nsha256 = '{sha[n]}'\n")  # noqa: E731
        txt = (f"modelo = '{MODELO_SECO}'\ncontexto_max = 1024\n[primer_bloque]\nruta = '{bl('p-0-9-sc')}'\nhasta = 9\n"
               f"[[nodos]]\n{nodo('melina', 'm-10-18', 10, 18)}[[nodos]]\n{nodo('servidor', 's-19-27', 19, 27)}"
               f"[[respaldos]]\nnombre = 'sin-servidor'\n[respaldos.primer_bloque]\nruta = '{bl('p-0-9-sc')}'\nhasta = 9\n"
               f"[[respaldos.nodos]]\n{nodo('melina', 'm-10-27', 10, 27)}"
               f"[[respaldos]]\nnombre = 'sin-melina'\n[respaldos.primer_bloque]\nruta = '{bl('p-0-9-sc')}'\nhasta = 9\n"
               f"[[respaldos.nodos]]\n{nodo('servidor', 's-10-27', 10, 27)}")
        self.a.plan = os.path.join(self.w, "plan-seco.toml")
        with open(self.a.plan, "w", encoding="utf-8") as f:
            f.write(txt)
        mal = verificar_plan(self.a.plan, 28)
        if mal:
            raise RuntimeError("plan seco mal armado: " + "; ".join(mal))

    def args_nodo(self, nombre):
        return ["nodo", "--relay", self.relay, "--solo-relay", "--hilos", "2", "--mmap", "--clave", os.path.join(self.w, nombre + ".key")]

    def lanzar_nodo(self, nombre, log=None):
        log = log or nombre
        self.lanzar(nombre, self.args_nodo(nombre), log)
        m = self.esperar_en_log(log, r"p2p-circuit/p2p/(\w+)")
        return m.group(1)

    def parar_servidor(self):
        subprocess.run(["taskkill", "/F", "/PID", str(self.pids["servidor"])], capture_output=True)
        return "parado"

    def lanzar_servidor(self):
        self.n_lanz = getattr(self, "n_lanz", 0) + 1
        self.lanzar_nodo("servidor", f"servidor-{self.n_lanz}")
        return "LISTO"

    def congelar_servidor(self, seg):
        t = ahora_ms()
        subprocess.Popen(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", t27.CONGELAR, "-Id", str(self.pids["servidor"]), "-Segundos", str(seg)],
                         stdout=open(os.path.join(self.logs, "congelar.log"), "ab"), stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)  # sin DETACHED_PROCESS: con esa bandera powershell no escribe nada
        return t

    def sampler_servidor(self, archivo):
        m = MuestreadorPC(archivo)  # en seco el "servidor" es esta misma PC
        m.iniciar()
        self.procs.append(m)
        return m

    def ram_servidor_nota(self):
        return "SECO: el servidor es la misma PC (misma cifra que la PC)"

    def limpiar(self):
        for n, pid in self.pids.items():
            subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)
        for p in self.procs:
            if isinstance(p, MuestreadorPC):
                p.detener()


# ---------- servir (coordinador, siempre en la PC) ----------
class Servir:
    def __init__(self, a):
        self.a, self.n, self.pid = a, 0, None

    def arrancar(self, etiqueta):
        self.n += 1
        self.log = f"servir-{etiqueta}"
        logs = os.path.join(self.a.crudos, "logs")
        os.makedirs(logs, exist_ok=True)
        args = [DEI, "red", "servir", "--plan", self.a.plan, "--escuchar", f"127.0.0.1:{self.a.puerto}", "--hilos", str(self.a.hilos),
                "--clave", os.path.join(self.a.trabajo, "servir.key"), "--registro-caidas", os.path.join(logs, "caidas.csv"),
                "--calentar", "8", "--espera-caida", "10"] + [x for x in self.a.servir_extra.split() if x]
        if self.a.modo == "real":
            args.append("--mmap")
        p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=open(os.path.join(logs, self.log + ".out"), "ab"),
                             stderr=open(os.path.join(logs, self.log + ".err"), "ab"), creationflags=DESPRENDIDO)
        self.pid = p.pid
        return p

    def parar(self):
        if self.pid:
            subprocess.run(["taskkill", "/F", "/PID", str(self.pid)], capture_output=True)
            self.pid = None

    def cuenta(self, texto):
        try:
            with open(os.path.join(self.a.crudos, "logs", self.log + ".err"), encoding="utf-8", errors="replace") as f:
                return sum(1 for l in f if texto in l)
        except FileNotFoundError:
            return 0

    def esperar_health(self, seg):
        import http.client
        t0 = ahora_ms()
        while ahora_ms() - t0 < seg * 1000:
            try:
                c = http.client.HTTPConnection("127.0.0.1", self.a.puerto, timeout=5)
                c.request("GET", "/health")
                if c.getresponse().status == 200:
                    return ahora_ms()
            except OSError:
                pass
            time.sleep(0.2)
        return None


# ---------- partes ----------
def parte_respuestas(a, ctl, srv):
    for n in range(1, a.respuestas + 1):
        p = t27.pedir("base", n, max_tokens=256)
        ref = t27.referencia() if n > 1 else p["tokens"]
        ig, _, _ = t27.coincide(p["tokens"], ref)
        tt = p["t_tokens_ms"]
        tps = (len(tt) - 1) * 1000 / (tt[-1] - tt[0]) if len(tt) > 1 and tt[-1] > tt[0] else None
        t27.evento(fase="base", n=n, estado=p["estado"], tokens=len(p["tokens"]), igual_a_ref=ig, tps=tps,
                   t_primer_token_ms=(tt[0] - p["t_inicio_ms"]) if tt else None, hueco_max_ms=p["hueco_max_ms"],
                   total_ms=p["t_fin_ms"] - p["t_inicio_ms"])


def parte_falla(a, ctl, srv, tipo):
    ref = t27.referencia()
    for rep in range(1, a.rep + 1):
        et = f"{tipo}-{rep}"
        caidas0, vueltas0 = srv.cuenta("paso al respaldo"), srv.cuenta("vuelta al plan principal")
        volvio0 = srv.cuenta("volvio (latido)")
        estado = {}

        def al_chunk(k):
            if k == t27.CHUNK_DE_FALLA and "t" not in estado:
                estado["t"] = ahora_ms()
                if tipo == "muerto":
                    estado["info"] = ctl.parar_servidor()
                else:
                    estado["t_stop"] = ctl.congelar_servidor(a.congelar_seg)

        p1 = t27.pedir(et, "falla", al_chunk, max_tokens=a.tokens_falla)
        ig1, nig1, pref1 = t27.coincide(p1["tokens"], ref[:a.tokens_falla] if a.tokens_falla < len(ref) else ref)
        p2 = t27.pedir(et, "ausencia", max_tokens=a.tokens_falla)
        if tipo == "muerto":
            lis = ctl.lanzar_servidor()
            time.sleep(a.espera_post)
        else:
            t0 = time.time()  # el descongelado lo hace el propio servidor; espero el latido de vuelta
            while srv.cuenta("volvio (latido)") <= volvio0 and time.time() - t0 < a.congelar_seg + 60:
                time.sleep(0.5)
            lis = "descongelado"
        c0 = srv.cuenta("calculo paso")
        p3 = t27.pedir(et, "post", reintentos_503=30, max_tokens=a.tokens_falla)
        t27.evento(fase=tipo, rep=rep, t_disparo_ms=estado.get("t"), servidor=str(lis)[:80],
                   falla={"estado": p1["estado"], "tokens": len(p1["tokens"]), "hueco_max_ms": p1["hueco_max_ms"],
                          "prefijo_comun": pref1, "total_ms": p1["t_fin_ms"] - p1["t_inicio_ms"]},
                   ausencia={"estado": p2["estado"], "tokens": len(p2["tokens"]), "hueco_max_ms": p2["hueco_max_ms"]},
                   siguiente={"estado": p3["estado"], "tokens": len(p3["tokens"]), "n503": p3["n503"],
                              "hueco_max_ms": p3["hueco_max_ms"],
                              "vueltas_al_plan_principal": srv.cuenta("vuelta al plan principal") - vueltas0},
                   pasos_al_respaldo=srv.cuenta("paso al respaldo") - caidas0)


def parte_nulo(a, ctl, srv):
    for rep in range(1, a.rep + 1):
        srv.parar()
        time.sleep(2)
        t0 = ahora_ms()
        srv.arrancar(f"nulo-{rep}")
        listo = srv.esperar_health(a.espera_arranque)
        p = t27.pedir("nulo", rep, max_tokens=8)
        t27.evento(fase="nulo", rep=rep, ms_hasta_health=(listo - t0) if listo else None,
                   ms_primer_token=(p["t_tokens_ms"][0] - t0) if p["t_tokens_ms"] else None, estado=p["estado"])


# ---------- tabla ----------
def leer_eventos(crudos):
    ruta = os.path.join(crudos, "eventos.jsonl")
    if not os.path.exists(ruta):
        return []
    return [json.loads(l) for l in open(ruta, encoding="utf-8") if l.strip()]


def ram_max(archivo):
    v = []
    if os.path.exists(archivo):
        for l in open(archivo, encoding="utf-8"):
            try:
                v.append(int(l.strip().split(",")[1]))
            except (IndexError, ValueError):
                pass
    return (min(v), max(v), len(v)) if v else None


def dentro(x, lo, hi):
    return "si" if lo <= x <= hi else "NO"


def tabla(a):
    ev = leer_eventos(a.crudos)
    out = ["# Ensayo fase 2 (generado por scripts/fase2/ensayo-fase2.py tabla)", ""]
    if a.modo == "seco":
        out += ["> ENSAYO EN SECO (Qwen3-0.6B, todo en la PC): las cifras no validan nada, solo prueban el conductor.", ""]
    base = [e for e in ev if e.get("fase") == "base"]
    if base:
        ok = [e for e in base if e["estado"] == 200 and e["tokens"] > 0]
        tps = [e["tps"] for e in ok if e.get("tps")]
        huecos = [e["hueco_max_ms"] for e in ok if e.get("hueco_max_ms")]
        sinerr = len(ok)
        mediana = statistics.median(tps) if tps else float("nan")
        pt, lo, hi = PRED["tps"]
        out += ["## (a) Respuestas seguidas", "", "| respuestas sin error | tok/s mediana | min | max | mayor silencio (ms) | igual a la 1.a |", "|---|---|---|---|---|---|",
                f"| {sinerr}/{len(base)} | {mediana:.2f} | {min(tps):.2f} | {max(tps):.2f} | {max(huecos) if huecos else 'n/d'} | {sum(1 for e in ok if e['igual_a_ref'])}/{len(ok)} |" if tps else f"| {sinerr}/{len(base)} | n/d | | | | |",
                "", f"Prediccion: {pt} tok/s [{lo}-{hi}] y 20/20 sin error. Mediana dentro del rango: {dentro(mediana, lo, hi) if tps else 'n/d'}.", ""]
    nulos = [e["ms_primer_token"] for e in ev if e.get("fase") == "nulo" and e.get("ms_primer_token")]
    nulo_s = statistics.mean(nulos) / 1000 if nulos else None
    for tipo, tit in (("muerto", "(b) Proceso muerto del servidor"), ("congelado", "(c) Servidor congelado 60 s")):
        es = [e for e in ev if e.get("fase") == tipo]
        if not es:
            continue
        pt, lo, hi = PRED[tipo]
        pausas = [e["falla"]["hueco_max_ms"] / 1000 for e in es if e["falla"].get("hueco_max_ms")]
        med = statistics.mean(pausas) if pausas else None
        out += [f"## {tit}", "", "| rep | falla (estado) | pausa vista por el cliente (s) | ausencia (estado) | siguiente (estado, 503, vuelta al principal) | pasos al respaldo |", "|---|---|---|---|---|---|"]
        for e in es:
            out.append(f"| {e['rep']} | {e['falla']['estado']} | {e['falla']['hueco_max_ms'] / 1000 if e['falla']['hueco_max_ms'] else float('nan'):.1f} | "
                       f"{e['ausencia']['estado']} | {e['siguiente']['estado']}, {e['siguiente']['n503']}, {e['siguiente']['vueltas_al_plan_principal']} | {e['pasos_al_respaldo']} |")
        if med is not None:
            fila = [f"| modelo de Opus | {pt:.1f} | {abs(pt - med):.1f} | {dentro(med, lo, hi)} |"]
            if nulo_s is not None:
                fila.append(f"| nulo (arranque en frio de servir) | {nulo_s:.1f} | {abs(nulo_s - med):.1f} | - |")
                gana = "el modelo le gana al nulo" if abs(pt - med) < abs(nulo_s - med) else "EL MODELO NO LE GANA AL NULO: pasar el rango no cuenta como validacion"
            else:
                fila.append("| nulo (arranque en frio de servir) | sin medir (correr la parte `nulo`) | | |")
                gana = "falta el nulo"
            out += ["", f"Pausa media medida: {med:.1f} s.", "", "| modelo | prediccion (s) | error absoluto (s) | medida dentro del rango [" + f"{lo}-{hi}] |", "|---|---|---|---|", *fila, "", f"Conclusion: {gana}.", ""]
    out += ["## (d) RAM maxima por maquina (RAM usada de toda la maquina, MB, 1 muestra/s)", "", "| maquina | minima (base) | maxima | muestras |", "|---|---|---|---|"]
    for nom, arch in (("PC", "ram-pc.csv"), ("servidor", "ram-servidor.csv")):
        r = ram_max(os.path.join(a.crudos, arch))
        out.append(f"| {nom} | {r[0]} | {r[1]} | {r[2]} |" if r else f"| {nom} | sin datos | | |")
    out += ["| MELINA | no se mide (nadie la maneja ese dia) | | |", ""]
    txt = "\n".join(out)
    with open(os.path.join(a.crudos, "tabla.md"), "w", encoding="utf-8") as f:
        f.write(txt)
    print(txt)


# ---------- principal ----------
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--modo", choices=["real", "seco"], default="real")
    ap.add_argument("parte", choices=["respuestas", "muerto", "congelado", "nulo", "tabla", "todo", "verificar-plan", "muestreador"])
    ap.add_argument("--crudos", default=os.path.join(os.environ.get("TEMP", r"D:\dev\tmp"), "f2-crudos"))
    ap.add_argument("--trabajo", default=os.path.join(os.environ.get("TEMP", r"D:\dev\tmp"), "f2seco"))
    ap.add_argument("--plan", default=None)
    ap.add_argument("--relay", default=None, help="multiaddr del relay con /p2p/<id> (real)")
    ap.add_argument("--ssh-destino", default=None)
    ap.add_argument("--ssh-clave", default=None)
    ap.add_argument("--puerto", type=int, default=8080)
    ap.add_argument("--hilos", type=int, default=4)
    ap.add_argument("--servir-extra", default="")
    ap.add_argument("--rep", type=int, default=3)
    ap.add_argument("--respuestas", type=int, default=20)
    ap.add_argument("--tokens-falla", type=int, default=128)
    ap.add_argument("--congelar-seg", type=int, default=60)
    ap.add_argument("--espera-post", type=float, default=10.0)
    ap.add_argument("--espera-arranque", type=int, default=900)
    ap.add_argument("--capas", type=int, default=48)
    a = ap.parse_args()
    a.crudos = os.path.abspath(a.crudos)
    os.makedirs(a.crudos, exist_ok=True)
    t27.CRUDOS, t27.PUERTO = a.crudos, a.puerto
    t27.CONGELAR = os.path.join(REPO, "scripts", "congelar.ps1")
    if a.parte == "tabla":
        return tabla(a)
    if a.parte == "verificar-plan":
        mal = verificar_plan(a.plan, a.capas)
        print("plan OK" if not mal else "\n".join(mal))
        return 1 if mal else 0
    if a.modo == "real":
        faltan = [n for n in ("plan", "relay", "ssh_destino", "ssh_clave") if not getattr(a, n)]
        if faltan:
            sys.exit("modo real: faltan " + ", ".join("--" + n.replace("_", "-") for n in faltan))
    ctl = ControlSeco(a) if a.modo == "seco" else ControlReal(a)
    srv = Servir(a)
    pc = MuestreadorPC(os.path.join(a.crudos, "ram-pc.csv"))
    try:
        ctl.preparar()
        if a.modo == "real":
            mal = verificar_plan(a.plan, a.capas)
            if mal:
                sys.exit("plan con problemas: " + "; ".join(mal))
        # El muestreador se prueba 10 s antes de la corrida larga (regla del repo).
        prueba = os.path.join(a.crudos, "ram-prueba.csv")
        mp, ms = MuestreadorPC(prueba), ctl.sampler_servidor(os.path.join(a.crudos, "ram-servidor-prueba.csv"))
        mp.iniciar()
        time.sleep(10)
        mp.detener()
        n = contar_lineas(prueba)
        print(f"prueba del muestreador PC: {n} muestras en 10 s", flush=True)
        if n < 8:
            sys.exit("el muestreador de la PC no escribe cada segundo")
        if a.parte == "muestreador":
            return 0
        if hasattr(ms, "kill"):
            ms.kill()
        pc.iniciar()
        ctl.sampler_servidor(os.path.join(a.crudos, "ram-servidor.csv"))
        srv.arrancar("principal")
        if not srv.esperar_health(a.espera_arranque):
            sys.exit("servir no llego a /health (ver logs)")
        partes = ["respuestas", "muerto", "congelado", "nulo"] if a.parte == "todo" else [a.parte]
        for parte in partes:
            print(f"== {parte}", flush=True)
            if parte == "respuestas":
                parte_respuestas(a, ctl, srv)
            elif parte == "nulo":
                parte_nulo(a, ctl, srv)
            else:
                if not os.path.exists(os.path.join(a.crudos, "pedidos", "base-1.json")):
                    parte_respuestas(argparse.Namespace(**{**vars(a), "respuestas": 1}), ctl, srv)
                parte_falla(a, ctl, srv, parte)
    finally:
        pc.detener()
        srv.parar()
        ctl.limpiar()
    tabla(a)


if __name__ == "__main__":
    sys.exit(main() or 0)
