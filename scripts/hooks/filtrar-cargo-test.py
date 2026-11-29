# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Filtra la salida de `cargo test` (stdin): fallos, errores de compilacion y `test result:`.
Maximo 60 lineas (30 primeras + 30 ultimas si hay mas). Sale con 1 si vio un fallo."""
import re
import sys

MAX = 60
patron = re.compile(r"^(error|\s+-->)|FAILED|panicked|^test result:|^failures:|^---- |could not compile")
lineas = [l.rstrip() for l in sys.stdin.read().splitlines()]
fallo = any("FAILED" in l or l.startswith("error") for l in lineas)
sel = [l for l in lineas if patron.search(l)]
if not sel:
    sel = lineas[-5:]
if len(sel) > MAX:
    sel = sel[: MAX // 2] + [f"... ({len(sel) - MAX} lineas omitidas)"] + sel[-MAX // 2 :]
print("\n".join(sel))
sys.exit(1 if fallo else 0)
