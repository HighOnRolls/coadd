# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T3.16: capturas de la pagina de `dei app` en cada estado, con Edge sin pantalla.

La pagina real (crates/dei-cli/src/pagina.html) se abre como archivo con un `fetch` simulado que
devuelve el JSON de /api/estado de cada escenario (los mismos campos que arma `estado_json`).
Uso: python scripts/t316-capturas.py <carpeta de salida>
"""
import json
import os
import subprocess
import sys
import tempfile

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
PAGINA = os.path.join(os.path.dirname(__file__), "..", "crates", "dei-cli", "src", "pagina.html")

BASE = {
    "paso": 0, "asignado": False, "fallo": None, "reconectado_solo": False, "aporte_s": None,
    "encuesta_pendiente": False, "bajada": None, "en_reserva": False, "anfitrion": None,
    "rol": "usuario", "unido": False, "conectado": False, "bloque": None, "tok_s": None,
    "memoria_gb": None, "tope_gb": 9.6, "tope_guardado": False, "ram_total_gb": 16.0,
    "ofrecer_acceso": False,
}
BLOQUE = {"desde": 4, "hasta": 9, "gb": 3.2}
ESCENARIOS = {
    "1-conectando": dict(paso=1, unido=True, rol="nodo", reconectado_solo=True),
    "2-bajando": dict(paso=2, unido=True, rol="nodo", conectado=True, asignado=True, bloque=None,
                      bajada={"bajados_gb": 1.4, "total_gb": 3.2}, memoria_gb=0.4),
    "3-preparando": dict(paso=3, unido=True, rol="nodo", conectado=True, asignado=True, memoria_gb=3.5),
    "4-listo": dict(paso=4, unido=True, rol="nodo", conectado=True, asignado=True, bloque=BLOQUE,
                    aporte_s=185, memoria_gb=3.6, encuesta_pendiente=True),
    "5-en-reserva": dict(paso=2, unido=True, rol="nodo", conectado=True, en_reserva=True, memoria_gb=0.2),
    "6-error": dict(paso=0, unido=True, fallo="relay inalcanzable (/dns4/x/tcp/4001): sin respuesta en 20 s"),
}


def main(salida):
    os.makedirs(salida, exist_ok=True)
    html = open(PAGINA, encoding="utf-8").read()
    with tempfile.TemporaryDirectory() as tmp:
        for nombre, campos in ESCENARIOS.items():
            est = {**BASE, **campos}
            falso = (
                "<script>window.fetch=async(r)=>({ok:true,json:async()=>"
                + "(r==='/api/estado'?%s:r==='/api/log'?{lineas:['(log simulado)']}:{activo:false,disponible:true})});</script>"
                % json.dumps(est)
            )
            ruta = os.path.join(tmp, nombre + ".html")
            open(ruta, "w", encoding="utf-8").write(html.replace("<script>", falso + "<script>", 1))
            png = os.path.join(os.path.abspath(salida), nombre + ".png")
            subprocess.run(
                [EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--window-size=760,1250",
                 "--virtual-time-budget=3000", f"--screenshot={png}", "file:///" + ruta.replace("\\", "/")],
                check=True, timeout=60, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            print(nombre, os.path.getsize(png))


if __name__ == "__main__":
    main(sys.argv[1])
