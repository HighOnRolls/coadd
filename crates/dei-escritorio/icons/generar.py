# Genera icon.png e icon.ico (provisorio, propio: disco azul con anillo blanco). Sin dependencias.
# Uso: python generar.py   (escribe junto a este archivo)
import struct
import zlib
from pathlib import Path

N = 256


def pixel(x, y):
    dx, dy = x - (N - 1) / 2, y - (N - 1) / 2
    r = (dx * dx + dy * dy) ** 0.5
    if r > 120:
        return (0, 0, 0, 0)
    if 60 < r < 90:
        return (255, 255, 255, 255)
    return (30, 90, 180, 255)


def png():
    filas = b"".join(b"\x00" + b"".join(bytes(pixel(x, y)) for x in range(N)) for y in range(N))

    def trozo(tipo, datos):
        c = tipo + datos
        return struct.pack(">I", len(datos)) + c + struct.pack(">I", zlib.crc32(c))

    return (
        b"\x89PNG\r\n\x1a\n"
        + trozo(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0))
        + trozo(b"IDAT", zlib.compress(filas, 9))
        + trozo(b"IEND", b"")
    )


def main():
    aqui = Path(__file__).parent
    p = png()
    (aqui / "icon.png").write_bytes(p)
    # ICO con una sola imagen PNG de 256x256 (ancho/alto 0 = 256).
    cabecera = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(p), 22)
    (aqui / "icon.ico").write_bytes(cabecera + p)


main()
