# T3.15 punto 5: dei-app lanza su nodo hijo; se mata dei-app a la fuerza y el hijo tiene que morir en < 2 s.
# Uso: python -I scripts/t315-job.py <crudos> [segundos_de_muestreo]   (puertos 4182 relay, 8160 pagina)
# Con segundos_de_muestreo (punto 4) muestrea cada 200 ms los procesos hijos de dei-app y de su nodo antes de matarla;
# cada muestra se escribe al archivo en el momento (job-muestras.csv).
# Mata solo por PID propio. Lanza un relay local, dei-app (copia en la carpeta de trabajo) y le pide unirse.
import json, os, re, shutil, subprocess, sys, threading, time, urllib.request

BIN = r"D:\dev\cargo-target-f3\debug"
MODELO = r"D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf"
TRABAJO = r"D:\dev\tmp\t315job"
DESPRENDIDO = 0x00000008 | 0x00000200
SIN_VENTANA = 0x08000000


def vivo(pid):
    o = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True,
                       creationflags=SIN_VENTANA).stdout
    return f'"{pid}"' in o


def hijos(pid):
    o = subprocess.run(["powershell", "-NoProfile", "-Command",
                        f"(Get-CimInstance Win32_Process -Filter 'ParentProcessId={pid}').ProcessId"],
                       capture_output=True, text=True, creationflags=SIN_VENTANA).stdout
    return [int(x) for x in o.split()]


def main(crudos, seg_muestreo=0):
    os.makedirs(crudos, exist_ok=True)
    shutil.rmtree(TRABAJO, ignore_errors=True)
    os.makedirs(TRABAJO)
    for n in ("dei.exe", "dei-app.exe"):
        shutil.copyfile(os.path.join(BIN, n), os.path.join(TRABAJO, n))
    dei, app = os.path.join(TRABAJO, "dei.exe"), os.path.join(TRABAJO, "dei-app.exe")
    propios = []
    res = {}
    try:
        psk, man, inv = (os.path.join(TRABAJO, x) for x in ("red.psk", "man.toml", "inv.txt"))
        subprocess.run([dei, "red", "generar-clave", "--salida", psk], check=True, capture_output=True)
        rlog = os.path.join(crudos, "job-relay.log")
        r = subprocess.Popen([dei, "relay", "--escuchar", "/ip4/127.0.0.1/tcp/4182", "--clave", os.path.join(TRABAJO, "relay.key"), "--clave-red", psk],
                             stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=open(rlog, "wb"), creationflags=DESPRENDIDO)
        propios.append(r.pid)
        relay = None
        for _ in range(100):
            m = re.search(r"escuchando en (/ip4/127\.0\.0\.1/tcp/\d+/p2p/\w+)", open(rlog, encoding="utf-8", errors="replace").read())
            if m:
                relay = m.group(1)
                break
            time.sleep(0.2)
        assert relay, "el relay no arranco"
        subprocess.run([dei, "bloque", "manifiesto", "--modelo", MODELO, "--cortes", "0-27", "--salida", man], check=True, capture_output=True)
        subprocess.run([dei, "invitacion", "crear", "--red", "t315", "--relay", relay, "--coordinador", relay.rsplit("/", 1)[1],
                        "--url-modelo", "http://127.0.0.1:4183/m.gguf", "--manifiesto", man, "--clave-red", psk, "--salida", inv],
                       check=True, capture_output=True)
        codigo = open(inv, encoding="utf-8").read().strip()
        a = subprocess.Popen([app, "--puerto", "8160", "--carpeta", os.path.join(TRABAJO, "datos"), "--sin-navegador"],
                             stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=DESPRENDIDO)
        propios.append(a.pid)
        for _ in range(100):
            try:
                urllib.request.urlopen("http://127.0.0.1:8160/", timeout=1).read()
                break
            except Exception:
                time.sleep(0.2)
        req = urllib.request.Request("http://127.0.0.1:8160/api/unirme", data=json.dumps({"codigo": codigo}).encode(),
                                     headers={"Content-Type": "application/json"})
        try:
            res["unirme_http"] = urllib.request.urlopen(req, timeout=30).status
        except Exception as e:
            res["unirme_http"] = str(e)
        hs = []
        for _ in range(50):
            hs = hijos(a.pid)
            if hs:
                break
            time.sleep(0.2)
        res["hijos_de_dei_app"] = hs
        assert hs, "dei-app no tiene hijo"
        propios += hs
        if seg_muestreo:
            padres = ",".join(str(x) for x in [a.pid, *hs])
            ps = ("$p=@(" + padres + "); $f='" + os.path.join(crudos, "job-muestras.csv") + "'; $fin=(Get-Date).AddSeconds(" + str(seg_muestreo) + "); "
                  "while((Get-Date) -lt $fin){ $t=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); "
                  "Get-CimInstance Win32_Process | Where-Object { $p -contains $_.ParentProcessId } | ForEach-Object { Add-Content -Path $f -Value \"$t,$($_.ProcessId),$($_.ParentProcessId),$($_.Name)\" }; Start-Sleep -Milliseconds 200 }")
            # La pagina consulta /api/estado cada tanto: se la consulta cada 1 s durante el muestreo.
            seguir = threading.Event()

            def sondear():
                while not seguir.is_set():
                    try:
                        urllib.request.urlopen("http://127.0.0.1:8160/api/estado", timeout=2).read()
                    except Exception:
                        pass
                    seguir.wait(1.0)
            hilo = threading.Thread(target=sondear)
            hilo.start()
            subprocess.run(["powershell", "-NoProfile", "-Command", ps], creationflags=SIN_VENTANA)
            seguir.set()
            hilo.join()
            nuevos = {}
            try:
                for l in open(os.path.join(crudos, "job-muestras.csv"), encoding="utf-8"):
                    t, pid, ppid, nombre = l.strip().split(",", 3)
                    nuevos[(int(pid), nombre)] = int(ppid)
            except FileNotFoundError:
                pass
            res["procesos_hijos_vistos"] = sorted({n for (_, n) in nuevos})
        t0 = time.time()
        subprocess.run(["powershell", "-NoProfile", "-Command", f"Stop-Process -Id {a.pid} -Force"], creationflags=SIN_VENTANA)
        murio = {}
        while time.time() - t0 < 5:
            for h in hs:
                if h not in murio and not vivo(h):
                    murio[h] = round(time.time() - t0, 2)
            if len(murio) == len(hs):
                break
            time.sleep(0.05)
        res["segundos_hasta_morir_cada_hijo"] = murio
        res["ok"] = len(murio) == len(hs) and max(murio.values()) < 2.0
    finally:
        for p in propios:
            subprocess.run(["taskkill", "/F", "/PID", str(p)], capture_output=True, creationflags=SIN_VENTANA)
        json.dump(res, open(os.path.join(crudos, "job-resultado.json"), "w"), indent=1)
        print(json.dumps(res))


main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 0)
