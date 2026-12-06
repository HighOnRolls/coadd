# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# T3.14: servidor HTTP con Range para la prueba de la puerta 3 (solo GET de rangos), escuchando en la IP dada.
# Uso: python -I servidor-rango-lan.py <archivo> <ip> <puerto>
import os
import re
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ruta, ip, puerto = sys.argv[1], sys.argv[2], int(sys.argv[3])
total = os.path.getsize(ruta)


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def do_GET(self):
        m = re.match(r"bytes=(\d+)-(\d+)", self.headers.get("Range", ""))
        if not m:
            self.send_response(200)
            self.send_header("Content-Length", str(total))
            self.end_headers()
            return
        a, b = int(m.group(1)), min(int(m.group(2)), total - 1)
        self.send_response(206)
        self.send_header("Content-Range", f"bytes {a}-{b}/{total}")
        self.send_header("Content-Length", str(b - a + 1))
        self.end_headers()
        with open(ruta, "rb") as f:
            f.seek(a)
            n = b - a + 1
            while n > 0:
                d = f.read(min(1 << 20, n))
                self.wfile.write(d)
                n -= len(d)


ThreadingHTTPServer((ip, puerto), H).serve_forever()
