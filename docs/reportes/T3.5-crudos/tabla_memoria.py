# Tabla de memoria_bloques (T3.5b) desde los muestreos crudos t35b-*-muestreo.csv.
import csv, glob, re
from datetime import datetime
def t(h): return datetime.strptime(h, "%H:%M:%S.%f")
print("| corrida | tope | disp. min MB | comprometido max MB | comprometido max - base MB | pagefile uso % max | C: libre min GB | WS max MB | privado max MB | carga 18-47 s (marca CARGAR 1 -> CARGADO 1) |")
print("|---|---|---|---|---|---|---|---|---|---|")
for f in sorted(glob.glob("t35b-*-muestreo.csv")):
    nom = f[5:-13]
    r = [x for x in csv.DictReader(open(f, encoding="utf-8-sig")) if "error" not in x.values()]
    g = lambda k: [float(x[k]) for x in r]
    def primero(pat):
        for x in r:
            if re.match(pat, x["marca"]): return t(x["hora"])
    a, b = primero(r"CARGAR 1 "), primero(r"CARGADO 1")
    carga = f"{(b-a).total_seconds():.1f}" if a and b else "-"
    tope = "10 GB" if "con" in nom else "sin"
    print(f"| {nom} | {tope} | {min(g('disponible_mb')):.0f} | {max(g('comprometido_mb')):.0f} | {max(g('comprometido_mb'))-min(g('comprometido_mb')):.0f} | {max(g('pf_uso_pct')):.1f} | {min(g('c_libre_gb')):.2f} | {max(g('ws_mb')):.0f} | {max(g('priv_mb')):.0f} | {carga} |")
