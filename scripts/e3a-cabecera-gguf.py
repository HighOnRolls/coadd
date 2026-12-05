# E3a: tamano de la franja de un experto de gpt-oss desde la cabecera del GGUF. Uso: python e3a-cabecera-gguf.py <gguf>
import struct, sys
TAM = {0:1,1:1,2:2,3:2,4:4,5:4,6:4,7:1,10:8,11:8,12:8}
def leer(f, t):
    if t == 8:
        n = struct.unpack('<Q', f.read(8))[0]; return f.read(n).decode()
    if t == 9:
        tt, n = struct.unpack('<IQ', f.read(12)); return [leer(f, tt) for _ in range(n)]
    return struct.unpack('<' + {0:'B',1:'b',2:'H',3:'h',4:'I',5:'i',6:'f',7:'B',10:'Q',11:'q',12:'d'}[t], f.read(TAM[t]))[0]
with open(sys.argv[1], 'rb') as f:
    f.read(4); _, nt, nk = struct.unpack('<IQQ', f.read(20))
    for _ in range(nk):
        k = leer(f, 8); t = struct.unpack('<I', f.read(4))[0]; v = leer(f, t)
        if not isinstance(v, list) and ('expert' in k or 'block_count' in k or 'embedding_length' in k): print(k, v)
    # tipo 39 = MXFP4: bloques de 32 pesos en 17 bytes
    for _ in range(nt):
        n = leer(f, 8); nd = struct.unpack('<I', f.read(4))[0]; dims = struct.unpack('<' + 'Q'*nd, f.read(8*nd)); ty, off = struct.unpack('<IQ', f.read(12))
        if n.startswith('blk.0.') or n.startswith('blk.35.ffn_gate_exps'): 
            if 'exps' in n:
                por_exp = dims[0]*dims[1]*17//32 if ty == 39 else None
                print(n, dims, 'tipo', ty, 'bytes/experto', por_exp)
