#!/usr/bin/env python3
"""T1.12b: corre `dei estimar` sobre los casos medidos y arma la tabla predicho/medido/nulo.
Uso: python scripts/validar-t112b.py <dei.exe> > docs/reportes/T1.12b-crudos/validacion.md
Los JSON de equipo se derivan de los crudos de T1.12a (ver crear_equipos)."""
import json, subprocess, sys, pathlib

RAIZ = pathlib.Path(__file__).resolve().parent.parent
CRUDOS = RAIZ / "docs/reportes/T1.12b-crudos"
MOD = pathlib.Path("D:/dev/modelos")
Q = {q: MOD / f"Qwen3-30B-A3B-{q}.gguf" for q in ("Q4_K_M", "Q5_K_M", "Q6_K")}
RAM_MELINA = int(12.4 * 2**30)  # T1.5b: 12,4 GiB libres en MELINA (la RAM sale null por SSH)

def crear_equipos():
    a = json.load(open(RAIZ / "docs/reportes/T1.12a-crudos/principal-Qwen3-30B-A3B-Q4_K_M.json"))
    m = json.load(open(RAIZ / "docs/reportes/T1.12a-crudos/melina-Qwen3-30B-A3B-Q4_K_M.json"))
    m["ram_libre_bytes"] = RAM_MELINA
    m["disco"] = {"clase": "NVMe"}  # T1.12a: 1814 MB/s secuencial, medido en la corrida de Q4
    for n, d in (("principal", a), ("melina", m)):
        d.pop("techo", None)
        json.dump(d, open(CRUDOS / f"equipo-{n}.json", "w"), indent=2)

def estimar(dei, q, latencia=0.0, corte=None, solo_melina=False):
    cmd = [dei, "estimar", "--modelo", str(Q[q]), "--latencia-ms", str(latencia)]
    eq = ["equipo-melina.json"] if solo_melina else ["equipo-principal.json", "equipo-melina.json"]
    for e in eq: cmd += ["--equipo", str(CRUDOS / e)]
    if corte is not None: cmd += ["--corte", str(corte)]
    out = subprocess.run(cmd, check=True, capture_output=True, text=True).stdout
    return json.loads(out), out

def main():
    dei = sys.argv[1]
    crear_equipos()
    filas = []  # (caso, rol, predicho, medido, nulo, nombre_nulo)
    for q, med, rol in (("Q4_K_M", 9.60, "ajuste"), ("Q5_K_M", 9.56, "VALIDACION"), ("Q6_K", 3.69, "ajuste")):
        j, out = estimar(dei, q, solo_melina=True)
        (CRUDOS / f"est-solo-{q}.json").write_text(out)
        s = j["solo"][0]
        filas.append((f"{q} sola en MELINA (r={s['residente_sobre_ram']:.2f})", rol, s["tok_s"], med, s["techo_tok_s"], "techo"))
    # Repartido Q6, corte 17 (principal 0..=17, MELINA 18..=47). Nulo: MELINA sola, DEI --entero 3,82 (T1.8).
    NULO = 3.82
    casos = [
        ("Q6 cable, L=0 (9 corridas)", "ajuste", 0.0, 7.68),
        ("Q6 Wi-Fi, L=12,1 (red+resto 15,1 de T1.4c menos salto)", "ajuste (L derivada del medido)", 12.1, 7.15),
    ]
    for L, med in ((20, 6.75), (50, 5.61), (100, 4.33), (200, 2.99)):
        casos.append((f"Q6 cable + demora artificial L={L} ms (T1.7b)", "VALIDACION", float(L), med))
    casos.append(("Q6 internet real, L=65 ms, 4,04 tok/s (modelo y corte ASUMIDOS: Q6, 17)", "VALIDACION (supuesto)", 65.0, 4.04))
    for nombre, rol, L, med in casos:
        j, out = estimar(dei, "Q6_K", latencia=L, corte=17)
        (CRUDOS / f"est-rep-L{L}.json").write_text(out)
        filas.append((nombre, rol, j["repartido"]["tok_s"], med, NULO, "MELINA sola (DEI 3,82)"))
    j, out = estimar(dei, "Q6_K", latencia=0.0)
    (CRUDOS / "est-rep-Q6-mejor-corte.json").write_text(out)
    print("| caso | rol | predicho | medido | error modelo | nulo | error nulo |\n|---|---|---|---|---|---|---|")
    for c, rol, p, m, n, nn in filas:
        print(f"| {c} | {rol} | {p:.2f} | {m:.2f} | {100*(p-m)/m:+.1f} % | {n:.2f} ({nn}) | {100*(n-m)/m:+.1f} % |")
    print(f"\nMejor corte para Q6 con L=0: {j['repartido']['corte']} ({j['repartido']['tok_s']:.2f} tok/s); recomendacion: {j['recomendacion']}")

main()
