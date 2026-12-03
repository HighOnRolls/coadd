#!/usr/bin/env python3
# Conductor del ensayo T2.7 (caidas en casa). Corre contra el `servir` ya armado con
# scripts/armar-t27.ps1. Guarda cada pedido tal como llego (lineas SSE crudas) en
# <crudos>/pedidos/<fase>-<n>.json y los eventos de cada falla en <crudos>/eventos.jsonl.
# Uso: python -I scripts/ensayo-t27.py <base|muerto|congelado|nulo> [--rep N]
import argparse
import http.client
import json
import os
import subprocess
import sys
import threading
import time

REPO = r"D:\dev\dei"
W = r"D:\dev\tmp\t27w"
CRUDOS = os.environ.get("T27_CRUDOS") or os.path.join(REPO, "docs", "reportes", "T2.7-crudos")
LOGS = os.path.join(W, "logs")  # se copian a CRUDOS/logs al final
ARMAR = os.path.join(REPO, "scripts", "armar-t27.ps1")
CONGELAR = os.path.join(REPO, "scripts", "congelar.ps1")
PUERTO = 8080
CHUNK_DE_FALLA = 40  # la falla se dispara cuando llego el token 40 de 128
PROMPT = ("Write a very long story about a dragon and a train journey. The dragon is old and tired, "
          "the train crosses the mountains at night, and the passengers slowly discover who the dragon "
          "really is. Keep writing at least 600 words.")


def ahora_ms():
    return int(time.time() * 1000)


def ps(*args, **kw):
    return subprocess.run(["powershell", "-NoProfile", "-File", *args], capture_output=True, text=True, **kw)


def armar(accion, **env):
    r = ps(ARMAR, "-Accion", accion, env={**os.environ, **env})
    if r.returncode != 0:
        raise RuntimeError(f"armar {accion}: {r.stdout}\n{r.stderr}")
    return r.stdout.strip()


def pedir(fase, n, al_chunk=None, reintentos_503=0, max_tokens=128):
    """Pide por streaming. `al_chunk(k)` se llama en el hilo del lector con el numero de token k.
    Guarda el crudo. Devuelve el dict del pedido."""
    cuerpo = json.dumps({"messages": [{"role": "user", "content": PROMPT}], "temperature": 0,
                         "max_tokens": max_tokens, "stream": True})
    t_ini = ahora_ms()
    n503 = 0
    while True:
        c = http.client.HTTPConnection("127.0.0.1", PUERTO, timeout=600)
        c.request("POST", "/v1/chat/completions", cuerpo, {"Content-Type": "application/json"})
        r = c.getresponse()
        if r.status == 503 and n503 < reintentos_503:
            r.read()
            n503 += 1
            time.sleep(1)
            continue
        break
    crudo, tokens, tiempos = [], [], []
    texto_error = ""
    if r.status != 200:
        texto_error = r.read().decode("utf-8", "replace")
    else:
        for linea in r:
            linea = linea.decode("utf-8", "replace").rstrip("\r\n")
            if not linea:
                continue
            crudo.append([ahora_ms(), linea])
            if linea.startswith("data: ") and linea != "data: [DONE]":
                try:
                    v = json.loads(linea[6:])
                except ValueError:
                    continue
                ch = v.get("choices") or [{}]
                d = (ch[0].get("delta") or {}).get("content")
                if d:
                    tokens.append(d)
                    tiempos.append(ahora_ms())
                    if al_chunk:
                        al_chunk(len(tokens))
    t_fin = ahora_ms()
    huecos = [b - a for a, b in zip(tiempos, tiempos[1:])]
    p = {"fase": fase, "n": n, "estado": r.status, "t_inicio_ms": t_ini, "t_fin_ms": t_fin,
         "n503": n503, "error": texto_error, "tokens": tokens, "t_tokens_ms": tiempos,
         "hueco_max_ms": max(huecos) if huecos else None, "crudo_sse": crudo}
    os.makedirs(os.path.join(CRUDOS, "pedidos"), exist_ok=True)
    with open(os.path.join(CRUDOS, "pedidos", f"{fase}-{n}.json"), "w", encoding="utf-8") as f:
        json.dump(p, f, ensure_ascii=False)
    return p


def referencia():
    with open(os.path.join(CRUDOS, "pedidos", "base-1.json"), encoding="utf-8") as f:
        return json.load(f)["tokens"]


def coincide(tokens, ref):
    """(texto igual, tokens iguales posicion a posicion, largo del prefijo comun)."""
    iguales = sum(1 for a, b in zip(tokens, ref) if a == b)
    pref = 0
    for a, b in zip(tokens, ref):
        if a != b:
            break
        pref += 1
    return tokens == ref, iguales, pref


def evento(**kv):
    with open(os.path.join(CRUDOS, "eventos.jsonl"), "a", encoding="utf-8") as f:
        f.write(json.dumps(kv, ensure_ascii=False) + "\n")
    print(json.dumps(kv, ensure_ascii=False), flush=True)


def cuenta(archivo, texto):
    try:
        with open(os.path.join(LOGS, archivo), encoding="utf-8", errors="replace") as f:
            return sum(1 for l in f if texto in l)
    except FileNotFoundError:
        return 0


def servir_log():
    return os.environ.get("T27_LOGS", "servir") + ".err"


def con_falla(fase, rep, disparar):
    """Un pedido con falla a mitad: `disparar()` devuelve el dict de la falla (hora de disparo)."""
    estado = {}

    def al_chunk(k):
        if k == CHUNK_DE_FALLA and "t" not in estado:
            estado["t"] = ahora_ms()
            estado["info"] = disparar()

    return al_chunk, estado


def fase_base(_):
    for n in range(1, 6):
        p = pedir("base", n)
        ref = referencia() if n > 1 else p["tokens"]
        ig, nigual, _ = coincide(p["tokens"], ref)
        evento(fase="base", n=n, estado=p["estado"], tokens=len(p["tokens"]), igual_a_ref=ig,
               t_primer_token_ms=(p["t_tokens_ms"][0] - p["t_inicio_ms"]) if p["t_tokens_ms"] else None,
               hueco_max_ms=p["hueco_max_ms"], total_ms=p["t_fin_ms"] - p["t_inicio_ms"])


def paso_3_nodos(fase, rep, log, log_b):
    """Pide (con reintentos de 503) el pedido siguiente a la vuelta. Devuelve los pasos de calculo
    que hicieron A y B durante ese pedido (si los dos calcularon, uso los 3 nodos)."""
    calc_a0 = cuenta("nodoa.err", "calculo paso")
    calc_b0 = cuenta(log_b, "calculo paso")
    p = pedir(fase, f"{rep}-post", reintentos_503=30)
    return p, cuenta("nodoa.err", "calculo paso") - calc_a0, cuenta(log_b, "calculo paso") - calc_b0


def fase_falla(tipo, reps, espera_post=0.0, etiqueta=None):
    ref = referencia()
    log = servir_log()
    for rep in range(1, reps + 1):
        ref_n = f"{etiqueta or tipo}-{rep}"
        caidas0 = cuenta(log, "paso al respaldo")
        vueltas0 = cuenta(log, "vuelta al plan principal")
        log_b = f"nodob-{ref_n}.err" if tipo == "muerto" else "nodob-muerto-3.err"
        if tipo == "muerto":
            disparar = lambda: {"accion": "matar B", "salida": armar("matarb")}  # noqa: E731
        else:
            pid_a = open(os.path.join(W, "nodoa.pid")).read().strip()

            def disparar():
                h = subprocess.Popen(["powershell", "-NoProfile", "-File", CONGELAR, "-Id", pid_a, "-Segundos", "60"],
                                     stdout=subprocess.PIPE, text=True)
                return {"accion": "congelar A", "proc": h}
        al_chunk, est = con_falla(tipo, rep, disparar)
        p1 = pedir(ref_n, "falla", al_chunk)
        t_disp = est.get("t")
        ig, nig, pref = coincide(p1["tokens"], ref)
        # Durante la ausencia: se atiende con el respaldo.
        p2 = pedir(ref_n, "ausencia")
        ig2, nig2, _ = coincide(p2["tokens"], ref)
        t_p2_fin = p2["t_fin_ms"]
        if tipo == "muerto":
            armar("nodob", T27_RELAY=os.environ["T27_RELAY"], T27_LOGB=f"nodob-{ref_n}")
            # Espera a que B diga que esta escuchando (log remoto).
            t0 = time.time()
            while time.time() - t0 < 90:
                if "LISTO" in armar("listob", T27_LOGB=f"nodob-{ref_n}"):
                    break
                time.sleep(1)
        else:
            salida = est["info"]["proc"].communicate()[0]
            t0 = time.time()
            while cuenta(log, "volvio (latido)") < rep and time.time() - t0 < 30:
                time.sleep(0.2)
        time.sleep(espera_post)  # solo en las corridas extra: margen entre "B listo" y el pedido
        p3, calc_a, calc_b = paso_3_nodos(ref_n, rep, log, log_b)
        ig3, nig3, _ = coincide(p3["tokens"], ref)
        evento(fase=etiqueta or tipo, rep=rep, t_disparo_ms=t_disp, info=str(est.get("info", {}).get("salida", "")),
               falla={"estado": p1["estado"], "igual": ig, "tokens_iguales": nig, "prefijo_comun": pref,
                      "tokens": len(p1["tokens"]), "hueco_max_ms": p1["hueco_max_ms"],
                      "total_ms": p1["t_fin_ms"] - p1["t_inicio_ms"]},
               ausencia={"estado": p2["estado"], "igual": ig2, "tokens_iguales": nig2, "tokens": len(p2["tokens"]),
                         "hueco_max_ms": p2["hueco_max_ms"], "fin_ms": t_p2_fin,
                         "ms_desde_disparo_al_fin": (t_p2_fin - t_disp) if t_disp else None},
               siguiente={"estado": p3["estado"], "igual": ig3, "tokens_iguales": nig3, "n503": p3["n503"],
                          "vueltas_al_plan_principal": cuenta(log, "vuelta al plan principal") - vueltas0,
                          "pasos_calculo_nodo_a": calc_a, "pasos_calculo_nodo_b": calc_b,
                          "hueco_max_ms": p3["hueco_max_ms"]},
               pasos_al_respaldo=cuenta(log, "paso al respaldo") - caidas0)


def fase_nulo(reps):
    for rep in range(1, reps + 1):
        pid = int(open(os.path.join(W, "servir.pid")).read().strip())
        subprocess.run(["powershell", "-NoProfile", "-Command", f"Stop-Process -Id {pid} -Force -ErrorAction SilentlyContinue"])
        time.sleep(2)
        t0 = ahora_ms()
        armar("servir", T27_LOGS=f"servir-nulo-{rep}")
        listo = None
        while ahora_ms() - t0 < 300000:
            try:
                c = http.client.HTTPConnection("127.0.0.1", PUERTO, timeout=5)
                c.request("GET", "/health")
                if c.getresponse().status == 200:
                    listo = ahora_ms()
                    break
            except OSError:
                pass
            time.sleep(0.1)
        p = pedir(f"nulo", rep)
        evento(fase="nulo", rep=rep, t_lanzar_ms=t0, ms_hasta_health=(listo - t0) if listo else None,
               ms_primer_token=p["t_tokens_ms"][0] - t0 if p["t_tokens_ms"] else None, estado=p["estado"])


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("fase", choices=["base", "muerto", "congelado", "nulo"])
    ap.add_argument("--rep", type=int, default=3)
    ap.add_argument("--espera-post", type=float, default=0.0)
    ap.add_argument("--etiqueta", default=None)
    a = ap.parse_args()
    if a.fase == "base":
        fase_base(a)
    elif a.fase == "nulo":
        fase_nulo(a.rep)
    else:
        fase_falla(a.fase, a.rep, a.espera_post, a.etiqueta)
