import os, subprocess, sys, time
R = r"D:\dev\dei-par"
A = r"D:\dev\cargo-target-par\release\dei.exe"
B = r"D:\dev\cargo-target\release\dei.exe"
orden = [("A", "muerto"), ("B", "muerto"), ("B", "congelado"), ("A", "congelado")]
for b, caso in orden:
    env = {**os.environ, "DEI_EXE": A if b == "A" else B, "TEMP": r"D:\dev\tmp", "CARGO_TARGET_DIR": r"D:\dev\cargo-target-par"}
    cr = rf"{R}\docs\reportes\T2.15c-crudos\{b}-{caso}"
    tr = rf"D:\dev\tmp\t215c\w-{b}-{caso}"
    open(r"D:\dev\tmp\t215c\progreso.txt", "a").write(f"{time.strftime('%H:%M:%S')} inicio {b} {caso}\n")
    subprocess.run([sys.executable, "-I", rf"{R}\scripts\fase2\ensayo-fase2.py", "--modo", "seco", caso, "--rep", "3", "--espera-post", "30",
                    "--crudos", cr, "--trabajo", tr, "--puerto", "8180"], env=env,
                   stdout=open(rf"D:\dev\tmp\t215c\{b}-{caso}.out", "w"), stderr=subprocess.STDOUT)
    open(r"D:\dev\tmp\t215c\progreso.txt", "a").write(f"{time.strftime('%H:%M:%S')} fin {b} {caso}\n")
open(r"D:\dev\tmp\t215c\progreso.txt", "a").write("TODO\n")

