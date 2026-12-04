# T2.14 - Prueba sin red de ControlReal.preparar: nodo ya vivo (no relanza) y nodo caido (lanza y exige LISTO).
# Correr: python -I scripts/fase2/test_preparar.py
import importlib.util
import json
import os
import sys
import tempfile
import subprocess
import types
import unittest

sys.dont_write_bytecode = True
AQUI = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("ensayo_fase2", os.path.join(AQUI, "ensayo-fase2.py"))
f2 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(f2)


class Falso(f2.ControlReal):
    def __init__(self, respuesta_vivo, respuesta_lanzar="LISTO pid 1"):
        self.a = types.SimpleNamespace(relay="r")
        self.respuesta_vivo, self.respuesta_lanzar, self.llamadas = respuesta_vivo, respuesta_lanzar, []

    def remoto(self, cmd, timeout=180):
        self.llamadas.append(cmd)
        return self.respuesta_vivo if "kill -0" in cmd and "servidor-nodo" not in cmd else self.respuesta_lanzar


class PruebasPreparar(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        f2.t27.CRUDOS = self.dir

    def eventos(self):
        with open(os.path.join(self.dir, "eventos.jsonl"), encoding="utf-8") as f:
            return [json.loads(x) for x in f]

    def test_vivo_no_relanza_y_lo_registra(self):
        c = Falso("VIVO")
        c.preparar()
        self.assertEqual(len(c.llamadas), 1)
        self.assertIn("ya vivo", self.eventos()[0]["servidor"])

    def test_no_vivo_lanza_y_exige_listo(self):
        c = Falso("NOVIVO")
        c.preparar()
        self.assertEqual(len(c.llamadas), 2)
        self.assertIn("servidor-nodo.sh", c.llamadas[1])
        with self.assertRaises(RuntimeError):
            Falso("NOVIVO", "NO LISTO tras 120 s").preparar()


class PruebaBat(unittest.TestCase):
    def test_el_control_del_bat_no_lleva_el_relay(self):
        relay = "/ip4/1.2.3.4/tcp/4001/p2p/12D3KooWPrueba"
        d = tempfile.mkdtemp()
        subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                        os.path.join(AQUI, "instalar-en-melina.ps1"), "-Relay", relay, "-SoloBat", "-Escritorio", d],
                       check=True, capture_output=True)
        with open(os.path.join(d, "DEI-unirme.bat"), "rb") as f:
            lineas = f.read().decode("ascii").split("\r\n")
        self.assertIn(f"set RELAY={relay}", lineas)
        control = next(x for x in lineas if x.startswith('if "%RELAY%"'))
        self.assertEqual(control.split(" ")[1], '"%RELAY%"==""')
        self.assertNotIn(relay, control)
        self.assertNotIn("RELAY_MULTIADDR", "\n".join(lineas))


if __name__ == "__main__":
    unittest.main()
