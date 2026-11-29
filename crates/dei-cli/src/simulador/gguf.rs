// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cabecera GGUF (T0.8b): nombre, dimensiones y bytes de cada tensor, para sacar los bytes que
//! se leen por token sin cargar el modelo. Solo lee la cabecera (no los pesos).
//!
//! Los bytes de un tensor salen de la diferencia de offsets (el ultimo, del tamano del archivo);
//! incluyen el relleno de alineacion (menos de 32 bytes por tensor).

use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TensorGguf {
    pub nombre: String,
    pub dims: Vec<u64>,
    pub tipo: u32,
    pub bytes: u64,
}

impl TensorGguf {
    pub fn elementos(&self) -> u64 {
        self.dims.iter().product()
    }
}

fn leer<const N: usize, R: Read>(r: &mut R) -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    r.read_exact(&mut b)
        .map_err(|e| format!("GGUF truncado: {e}"))?;
    Ok(b)
}

fn u32_de<R: Read>(r: &mut R) -> Result<u32, String> {
    Ok(u32::from_le_bytes(leer(r)?))
}

fn u64_de<R: Read>(r: &mut R) -> Result<u64, String> {
    Ok(u64::from_le_bytes(leer(r)?))
}

fn texto<R: Read>(r: &mut R) -> Result<String, String> {
    let n = usize::try_from(u64_de(r)?).map_err(|e| e.to_string())?;
    if n > 1 << 24 {
        return Err(format!("GGUF: cadena de {n} bytes, no parece valida"));
    }
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)
        .map_err(|e| format!("GGUF truncado: {e}"))?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

/// Lee un valor de metadato; devuelve su valor si es entero (para `general.alignment`).
fn valor<R: Read + Seek>(r: &mut R, tipo: u32) -> Result<Option<u64>, String> {
    let salto = |r: &mut R, n: i64| {
        r.seek(SeekFrom::Current(n))
            .map(|_| None)
            .map_err(|e| e.to_string())
    };
    match tipo {
        0 | 1 | 7 => salto(r, 1),
        2 | 3 => salto(r, 2),
        4 => Ok(Some(u64::from(u32_de(r)?))),
        5 | 6 => salto(r, 4),
        10..=12 => salto(r, 8),
        8 => texto(r).map(|_| None),
        9 => {
            let t = u32_de(r)?;
            let n = u64_de(r)?;
            for _ in 0..n {
                valor(r, t)?;
            }
            Ok(None)
        }
        otro => Err(format!("GGUF: tipo de metadato {otro} desconocido")),
    }
}

/// Tensores de un GGUF (v2 o v3) con sus bytes.
pub fn leer_tensores(ruta: &Path) -> Result<Vec<TensorGguf>, String> {
    leer_cabecera(ruta).map(|c| c.0)
}

/// Tensores y metadatos enteros u32 (clave -> valor) de un GGUF.
pub fn leer_cabecera(ruta: &Path) -> Result<(Vec<TensorGguf>, HashMap<String, u64>), String> {
    let archivo = std::fs::File::open(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let tamano = archivo.metadata().map_err(|e| e.to_string())?.len();
    let mut r = BufReader::new(archivo);
    if &leer::<4, _>(&mut r)? != b"GGUF" {
        return Err(format!("{}: no es un GGUF", ruta.display()));
    }
    let version = u32_de(&mut r)?;
    if !(2..=3).contains(&version) {
        return Err(format!("GGUF version {version} no soportada"));
    }
    let n_tensores = u64_de(&mut r)?;
    let n_kv = u64_de(&mut r)?;
    let mut alineacion = 32u64;
    let mut enteros = HashMap::new();
    for _ in 0..n_kv {
        let clave = texto(&mut r)?;
        let tipo = u32_de(&mut r)?;
        let v = valor(&mut r, tipo)?;
        if clave == "general.alignment" {
            alineacion = v.filter(|a| *a > 0).unwrap_or(32);
        }
        if let Some(v) = v {
            enteros.insert(clave, v);
        }
    }
    let mut v: Vec<(TensorGguf, u64)> = Vec::new();
    for _ in 0..n_tensores {
        let nombre = texto(&mut r)?;
        let n_dims = u32_de(&mut r)?;
        if n_dims > 8 {
            return Err(format!("GGUF: tensor {nombre} con {n_dims} dimensiones"));
        }
        let dims = (0..n_dims)
            .map(|_| u64_de(&mut r))
            .collect::<Result<Vec<_>, _>>()?;
        let tipo = u32_de(&mut r)?;
        let offset = u64_de(&mut r)?;
        v.push((
            TensorGguf {
                nombre,
                dims,
                tipo,
                bytes: 0,
            },
            offset,
        ));
    }
    let fin_cabecera = r.stream_position().map_err(|e| e.to_string())?;
    let inicio_datos = fin_cabecera.div_ceil(alineacion) * alineacion;
    let mut offsets: Vec<u64> = v.iter().map(|x| x.1).collect();
    offsets.sort_unstable();
    for (t, off) in &mut v {
        let siguiente = offsets
            .iter()
            .find(|o| **o > *off)
            .map_or(tamano.saturating_sub(inicio_datos), |o| *o);
        t.bytes = siguiente.saturating_sub(*off);
    }
    Ok((v.into_iter().map(|x| x.0).collect(), enteros))
}

/// Parametros y bytes de un grupo de tensores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Parte {
    pub params: f64,
    pub bytes: f64,
}

impl Parte {
    pub fn sumar(&mut self, t: &TensorGguf) {
        self.params += t.elementos() as f64;
        self.bytes += t.bytes as f64;
    }
}

/// Costos de una capa, por categoria.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CapaCosto {
    pub atencion: Parte,
    pub router: Parte,
    /// Experto compartido y MLP denso: siempre activos.
    pub fijo: Parte,
    /// Los E expertos juntos.
    pub expertos: Parte,
    /// Normas y otros (despreciable; cuenta en el total).
    pub otros: Parte,
}

/// Perfil de costos de un modelo: por capa y la salida.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Costos {
    pub capas: Vec<CapaCosto>,
    /// Matriz de salida (se lee entera en cada token).
    pub salida: Parte,
    /// Embedding de entrada (por token se lee una fila: no cuenta en los bytes activos).
    pub embedding: Parte,
    /// Normas finales y otros fuera de las capas.
    pub otros: Parte,
}

impl Costos {
    pub fn parametros(&self) -> f64 {
        let capas: f64 = self
            .capas
            .iter()
            .map(|c| {
                c.atencion.params
                    + c.router.params
                    + c.fijo.params
                    + c.expertos.params
                    + c.otros.params
            })
            .sum();
        capas + self.salida.params + self.embedding.params + self.otros.params
    }

    pub fn bytes(&self) -> f64 {
        let capas: f64 = self
            .capas
            .iter()
            .map(|c| {
                c.atencion.bytes + c.router.bytes + c.fijo.bytes + c.expertos.bytes + c.otros.bytes
            })
            .sum();
        capas + self.salida.bytes + self.embedding.bytes + self.otros.bytes
    }

    pub fn bits_por_peso(&self) -> f64 {
        self.bytes() * 8.0 / self.parametros()
    }
}

/// Clasifica los tensores de un GGUF de OLMoE (`blk.N.<tensor>`).
pub fn costos_de_tensores(tensores: &[TensorGguf]) -> Result<Costos, String> {
    let mut c = Costos {
        capas: Vec::new(),
        salida: Parte::default(),
        embedding: Parte::default(),
        otros: Parte::default(),
    };
    for t in tensores {
        let n = t.nombre.as_str();
        if let Some(resto) = n.strip_prefix("blk.") {
            let (i, nombre) = resto
                .split_once('.')
                .ok_or_else(|| format!("tensor {n} con nombre raro"))?;
            let i: usize = i
                .parse()
                .map_err(|_| format!("tensor {n}: capa no numerica"))?;
            if c.capas.len() <= i {
                c.capas.resize(i + 1, CapaCosto::default());
            }
            let capa = &mut c.capas[i];
            match nombre {
                "attn_q.weight" | "attn_k.weight" | "attn_v.weight" | "attn_output.weight" => {
                    capa.atencion.sumar(t);
                }
                "ffn_gate_inp.weight" => capa.router.sumar(t),
                "ffn_gate_exps.weight" | "ffn_up_exps.weight" | "ffn_down_exps.weight" => {
                    capa.expertos.sumar(t);
                }
                _ => capa.otros.sumar(t),
            }
        } else {
            match n {
                "token_embd.weight" => c.embedding.sumar(t),
                "output.weight" => c.salida.sumar(t),
                _ => c.otros.sumar(t),
            }
        }
    }
    if c.capas.is_empty() {
        return Err("el GGUF no tiene tensores blk.N".to_string());
    }
    Ok(c)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// GGUF sintetico: 1 kv entero, 2 tensores.
    fn gguf_minimo() -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(2u64.to_le_bytes());
        b.extend(1u64.to_le_bytes());
        let cad = |b: &mut Vec<u8>, s: &str| {
            b.extend((s.len() as u64).to_le_bytes());
            b.extend(s.as_bytes());
        };
        cad(&mut b, "general.alignment");
        b.extend(4u32.to_le_bytes());
        b.extend(32u32.to_le_bytes());
        for (nombre, dims, off) in [
            ("blk.0.attn_q.weight", vec![4u64, 8], 0u64),
            ("output.weight", vec![8, 2], 64),
        ] {
            cad(&mut b, nombre);
            b.extend((dims.len() as u32).to_le_bytes());
            for d in dims {
                b.extend(d.to_le_bytes());
            }
            b.extend(0u32.to_le_bytes());
            b.extend(off.to_le_bytes());
        }
        while !b.len().is_multiple_of(32) {
            b.push(0);
        }
        b.extend(vec![0u8; 64 + 32]);
        b
    }

    #[test]
    fn lee_tensores_y_bytes_de_un_gguf_sintetico() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("x.gguf");
        std::fs::write(&ruta, gguf_minimo()).unwrap();
        let t = leer_tensores(&ruta).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].elementos(), 32);
        assert_eq!(t[0].bytes, 64);
        assert_eq!(t[1].bytes, 32);
        let c = costos_de_tensores(&t).unwrap();
        assert_eq!(c.capas.len(), 1);
        assert_eq!(c.capas[0].atencion.params, 32.0);
        assert_eq!(c.salida.params, 16.0);
    }

    #[test]
    fn un_archivo_que_no_es_gguf_falla() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("x.gguf");
        std::fs::write(&ruta, b"NOPE0000000000000000").unwrap();
        assert!(leer_tensores(&ruta).unwrap_err().contains("no es un GGUF"));
    }
}
