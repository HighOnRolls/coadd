# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""T1.17: tablas de los crudos sueltos (Opus, 28-29/11).

Lee docs/reportes/T1.17-crudos/<carpeta> y escribe resumen.md en esa misma carpeta.
Prioridad para tok/s: dato del JSON (tps_generacion o timings.predicted_per_second);
si el JSON no lo trae, tokens / segundos de marcas (tiempo de pared, incluye arranque).
"""
import csv
import json
import re
import statistics
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent / "docs" / "reportes" / "T1.17-crudos"
TOKENS_T110 = 129  # --tokens 129 en t110-melina.ps1
TOKENS_T20 = 200  # max_tokens 200 en t20s-melina.ps1 y t20m-melina.ps1

FUENTE_JSON = "json"
FUENTE_PARED = "pared (incluye arranque)"


def leer_json(ruta):
    """Objeto JSON del archivo: entero si empieza con '{' (llama-server); si no, la ultima
    linea que empieza con '{"' (los .out.txt de dei traen antes el texto generado, que puede tener llaves)."""
    texto = ruta.read_text(encoding="utf-8-sig", errors="replace")
    candidatos = [texto] if texto.lstrip().startswith("{") else []
    candidatos += [l for l in reversed(texto.splitlines()) if l.startswith('{"')]
    for c in candidatos:
        try:
            return json.loads(c)
        except json.JSONDecodeError:
            continue
    return None


def filas_t110():
    filas = []
    for modo in sorted(p for p in (RAIZ / "t110").glob("*-d") if p.is_dir()):  # *-d = corrida valida (spec T1.19)
        seg = {}
        marcas = modo / "marcas.txt"
        if marcas.exists():
            for linea in marcas.read_text(encoding="utf-8", errors="replace").splitlines():
                m = re.search(r"(rep-\d+\.out\.txt) codigo 0 ([\d.]+) s", linea)
                if m:
                    seg[m.group(1)] = float(m.group(2))
        for f in sorted(modo.glob("rep-*.out.txt")):
            j = leer_json(f)
            if j and "tps_generacion" in j:
                tps, fuente = j["tps_generacion"], FUENTE_JSON
            elif f.name in seg:
                tps, fuente = TOKENS_T110 / seg[f.name], FUENTE_PARED
            else:
                tps, fuente = None, "sin dato"
            filas.append({"grupo": modo.name, "corrida": f.name, "tps": tps,
                          "fuente": fuente, "borrador": None, "aceptados": None})
    return filas


def filas_llama(carpeta, patron):
    """Respuestas de llama-server (<variante>-p<k>.json o <id>-r<k>.json) + segundos de marcas.csv."""
    filas = []
    seg = {}
    marcas = RAIZ / carpeta / "marcas.csv"
    if marcas.exists() and carpeta in ("t20s", "t20m"):
        with marcas.open(encoding="utf-8", newline="") as h:
            for fila in csv.DictReader(h):
                if fila.get("segundos", "").replace(".", "", 1).isdigit():
                    seg[(fila["variante"], fila["prompt"])] = float(fila["segundos"])
    for f in sorted((RAIZ / carpeta).glob(patron)):
        variante, k = f.stem.rsplit("-", 1)
        j = leer_json(f) or {}
        t = j.get("timings") or {}
        if "predicted_per_second" in t:
            tps, fuente = t["predicted_per_second"], FUENTE_JSON
        elif (variante, k[1:]) in seg:
            tps, fuente = TOKENS_T20 / seg[(variante, k[1:])], FUENTE_PARED
        else:
            tps, fuente = None, "sin dato"
        filas.append({"grupo": variante, "corrida": f.name, "tps": tps, "fuente": fuente,
                      "borrador": t.get("draft_n"), "aceptados": t.get("draft_n_accepted")})
    return filas


def filas_llama_bench():
    """A.json de llama-bench (-o json): lista de pruebas con avg_ts."""
    ruta = RAIZ / "s1" / "A.json"
    if not ruta.exists():
        return []
    try:
        pruebas = json.loads(ruta.read_text(encoding="utf-8", errors="replace"))
    except json.JSONDecodeError:
        return [{"grupo": "llama-bench", "corrida": "A.json", "tps": None,
                 "fuente": "JSON invalido", "borrador": None, "aceptados": None}]
    return [{"grupo": "llama-bench", "corrida": f"n_gen={p.get('n_gen')} n_prompt={p.get('n_prompt')}",
             "tps": p.get("avg_ts"), "fuente": "llama-bench avg_ts", "borrador": None, "aceptados": None}
            for p in pruebas]


def fmt(x, dec=2):
    return "—" if x is None else f"{x:.{dec}f}"


def tabla_experimento(titulo, filas, nota=""):
    out = [f"## {titulo}", ""]
    if nota:
        out += [nota, ""]
    if not filas:
        out += ["Sin crudos en la carpeta.", ""]
        return out
    out += ["| grupo | corrida | tok/s | fuente | borrador | aceptados | aceptacion |",
            "|---|---|---:|---|---:|---:|---:|"]
    for f in filas:
        acep = None
        if f["borrador"]:
            acep = f["aceptados"] / f["borrador"]
        out.append(f"| {f['grupo']} | {f['corrida']} | {fmt(f['tps'])} | {f['fuente']} | "
                   f"{fmt(f['borrador'], 0)} | {fmt(f['aceptados'], 0)} | "
                   f"{'—' if acep is None else f'{acep:.1%}'} |")
    out.append("")
    out += ["Medianas por grupo:", "", "| grupo | corridas | mediana tok/s | aceptacion agregada |",
            "|---|---:|---:|---:|"]
    grupos = {}
    for f in filas:
        grupos.setdefault(f["grupo"], []).append(f)
    for g, fs in grupos.items():
        tps = [f["tps"] for f in fs if f["tps"] is not None]
        sb = sum(f["borrador"] or 0 for f in fs)
        sa = sum(f["aceptados"] or 0 for f in fs)
        acep = f"{sa / sb:.1%}" if sb else "—"
        mediana = statistics.median(tps) if tps else None
        out.append(f"| {g} | {len(tps)} | {fmt(mediana)} | {acep} |")
    out.append("")
    return out


def main():
    if not RAIZ.exists():
        RAIZ.mkdir(parents=True)
    secciones = [
        tabla_experimento("T1.10 — internet real (t110, por el hotspot)",
                          [f for f in filas_t110() if f["grupo"] == "internet-d"]),
        tabla_experimento("T1.10 — cable directo (t110)",
                          [f for f in filas_t110() if f["grupo"] == "cable-d"]),
        tabla_experimento("T2.0 especulacion, sondeo (t20s)",
                          filas_llama("t20s", "*-p*.json"),
                          "Variantes: base, borr3, borr6, ngram. Aceptacion desde timings del servidor."),
        tabla_experimento("T2.0 especulacion, medicion (t20m)",
                          filas_llama("t20m", "*-p*.json")),
        tabla_experimento("InferSSD s1", filas_llama("s1", "*-r*.json") + filas_llama_bench()),
        tabla_experimento("InferSSD s1b", filas_llama("s1b", "*-r*.json")),
    ]
    cab = ["# T1.17 — resumen de crudos sueltos", "",
           "Generado por `scripts/resumir-t117.py`. No se editan a mano.", ""]
    texto = "\n".join(cab + [linea for s in secciones for linea in s])
    (RAIZ / "resumen.md").write_text(texto, encoding="utf-8")
    print(f"escrito {RAIZ / 'resumen.md'}")


if __name__ == "__main__":
    main()
