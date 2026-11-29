# Cuenta lineas de Rust sin tests: ignora tests/ y, en cada src/*.rs, desde `#[cfg(test)]` en adelante;
# no cuenta lineas en blanco ni comentarios `//`. Uso: python scripts/contar-lineas-rust.py [raiz]
import pathlib, sys

raiz = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".")
total = 0
por_crate = {}
for f in sorted((raiz / "crates").glob("*/src/**/*.rs")):
    n = 0
    for linea in f.read_text(encoding="utf-8").splitlines():
        s = linea.strip()
        if s.startswith("#[cfg(test)]"):
            break
        if s and not s.startswith("//"):
            n += 1
    c = f.relative_to(raiz / "crates").parts[0]
    por_crate[c] = por_crate.get(c, 0) + n
    total += n
for c, n in por_crate.items():
    print(f"{c} {n}")
print(f"total {total}")
