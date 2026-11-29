# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Tabla de tokens por tarea a partir de los *-salida.jsonl (stream-json) de claude -p.

Uso: python scripts/medir-tokens.py [carpeta] [tarea ...]
Sin tareas, usa todas las que tengan *-salida.jsonl. Imprime una tabla markdown.
Si hay linea `result`, usa su modelUsage (totales de la sesion) y num_turns;
si no (corrida cortada), suma por message.id sin duplicar (se queda con el ultimo
usage de cada id) y marca la fila con `*`.
"""
import json
import sys
from pathlib import Path

CARPETA = r"D:\dev\dei-resultados\code"


def leer_lineas(ruta):
    crudo = ruta.read_bytes()
    # Algunas salidas se grabaron con PowerShell en UTF-16 LE con BOM.
    texto = crudo.decode("utf-16") if crudo[:2] == b"\xff\xfe" else crudo.decode("utf-8", "replace")
    for linea in texto.splitlines():
        linea = linea.strip()
        if linea.startswith("{"):
            try:
                yield json.loads(linea)
            except json.JSONDecodeError:
                pass


def resumir(ruta):
    resultado = None
    por_id = {}
    for ev in leer_lineas(ruta):
        if ev.get("type") == "result":
            resultado = ev
        elif ev.get("type") == "assistant":
            m = ev.get("message", {})
            if m.get("id"):
                por_id[m["id"]] = m
    if resultado and resultado.get("modelUsage"):
        for modelo, u in resultado["modelUsage"].items():
            return dict(modelo=modelo, turnos=resultado.get("num_turns"),
                        ent=u.get("inputTokens", 0), sal=u.get("outputTokens", 0),
                        cl=u.get("cacheReadInputTokens", 0), cc=u.get("cacheCreationInputTokens", 0),
                        costo=resultado.get("total_cost_usd"), parcial=False)
    if not por_id:
        return None
    t = dict(ent=0, sal=0, cl=0, cc=0)
    for m in por_id.values():
        u = m.get("usage", {})
        t["ent"] += u.get("input_tokens", 0)
        t["sal"] += u.get("output_tokens", 0)
        t["cl"] += u.get("cache_read_input_tokens", 0)
        t["cc"] += u.get("cache_creation_input_tokens", 0)
    modelo = next(iter(por_id.values())).get("model", "?")
    return dict(modelo=modelo, turnos=len(por_id), costo=None, parcial=True, **t)


def main():
    carpeta = Path(sys.argv[1] if len(sys.argv) > 1 else CARPETA)
    tareas = sys.argv[2:]
    rutas = [carpeta / f"{t}-salida.jsonl" for t in tareas] or sorted(carpeta.glob("*-salida.jsonl"))
    print("| Tarea | Modelo | Turnos | Entrada | Salida | Cache leida | Cache creada | Costo USD |")
    print("|---|---|---:|---:|---:|---:|---:|---:|")
    for r in rutas:
        s = resumir(r) if r.exists() else None
        nombre = r.name.removesuffix("-salida.jsonl")
        if not s:
            print(f"| {nombre} | (sin datos) | | | | | | |")
            continue
        costo = f"{s['costo']:.4f}" if s["costo"] is not None else "n/d"
        marca = "*" if s["parcial"] else ""
        print(f"| {nombre}{marca} | {s['modelo']} | {s['turnos']} | {s['ent']} | {s['sal']} | {s['cl']} | {s['cc']} | {costo} |")


if __name__ == "__main__":
    main()
