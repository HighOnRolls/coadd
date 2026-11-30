# Resume los crudos de T1.22. Uso: python -I resumir-t122.py > resumen.md
import json, statistics as st, pathlib
D = pathlib.Path(__file__).parent / "crudos"
MOD = {"q6": "Qwen3-30B-A3B-Q6_K", "q4": "Qwen3.6-35B-A3B-Q4_K_M"}
HER = {"A": "A llama-bench d812350", "B": "B llama-bench master", "C": "C dei.exe (fijada)"}

def muestras(m, v, t):
    d = json.loads((D / f"{m}-v{v}-{t}.json").read_text(encoding="utf-8"))
    if t == "C":
        return d["tg_entero_tps"]
    assert len(d) == 1 and d[0]["n_prompt"] == 0 and d[0]["n_gen"] == 128, "llama-bench no midio solo generacion"
    return d[0]["samples_ts"]

def pct(x, ref): return 100 * (x - ref) / ref
S = {(m, v, t): muestras(m, v, t) for m in MOD for v in (1, 2) for t in HER}
out = ["# T1.22 resumen (generado por resumir-t122.py)", "",
       "tok/s de generacion; 6 muestras por celda (2 vueltas x 3 repeticiones).", "",
       "| modelo | herramienta | mediana | min | max | mediana v1 | mediana v2 | v1 vs v2 % |", "|---|---|---|---|---|---|---|---|"]
med = {}
for m in MOD:
    for t in HER:
        a = S[m, 1, t] + S[m, 2, t]; med[m, t] = st.median(a)
        m1, m2 = st.median(S[m, 1, t]), st.median(S[m, 2, t])
        out.append(f"| {MOD[m]} | {HER[t]} | {med[m,t]:.3f} | {min(a):.3f} | {max(a):.3f} | {m1:.3f} | {m2:.3f} | {pct(m2,m1):+.1f} |")
out += ["", "## Diferencias (mediana de 6). Nulo: master == d812350 (0 %); su error es |B-A|/A.", "",
        "| modelo | B vs A % | B vs C % | A v1 vs v2 % | error del nulo (B vs A) % | disparador +15 % (B vs C) | disparador +15 % (B vs A) |", "|---|---|---|---|---|---|---|"]
for m in MOD:
    ba, bc = pct(med[m, "B"], med[m, "A"]), pct(med[m, "B"], med[m, "C"])
    av = pct(st.median(S[m, 2, "A"]), st.median(S[m, 1, "A"]))
    out.append(f"| {MOD[m]} | {ba:+.1f} | {bc:+.1f} | {av:+.1f} | {abs(ba):.1f} | {'SI' if bc>15 else 'NO'} | {'SI' if ba>15 else 'NO'} |")
    if abs(av) > 5: out.append(f"\n**Ruido:** las dos vueltas de A difieren {av:+.1f} % en {MOD[m]} (> 5 %): el ruido es comparable al efecto.\n")
print("\n".join(out))
