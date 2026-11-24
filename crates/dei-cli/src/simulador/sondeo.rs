// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sondeo de GGUF candidatos (T0.10): lee solo el principio de un archivo (trozo bajado con
//! `curl -r 0-N`), saca metadatos y tensores, y calcula los bytes de cada tensor con
//! tipo x dimensiones (no con la diferencia de offsets: falta el final del archivo).
//! Despues agrupa los bytes por clase de tensor con reglas explicitas por nombre.

use std::collections::BTreeMap;

use serde::Serialize;

/// Error de lectura de un trozo.
#[derive(Debug, PartialEq)]
pub enum ErrorTrozo {
    /// El trozo termina antes que la cabecera: hay que bajar mas bytes.
    Truncado,
    /// El contenido no es un GGUF valido.
    Invalido(String),
}

impl std::fmt::Display for ErrorTrozo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncado => write!(f, "la cabecera GGUF no termina dentro del trozo"),
            Self::Invalido(m) => write!(f, "GGUF invalido: {m}"),
        }
    }
}

/// Tensor leido de la cabecera, con los bytes calculados por formula.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TensorSondeo {
    pub nombre: String,
    pub dims: Vec<u64>,
    pub tipo: u32,
    pub offset: u64,
    /// `None` si el tipo no esta en la tabla (ver `tipo_info`).
    pub bytes: Option<u64>,
}

impl TensorSondeo {
    pub fn elementos(&self) -> u64 {
        self.dims.iter().product()
    }
}

/// Cabecera de un archivo GGUF (un shard).
#[derive(Debug, Clone, PartialEq)]
pub struct CabeceraParcial {
    pub version: u32,
    pub n_tensores: u64,
    pub n_kv: u64,
    pub alineacion: u64,
    /// Metadatos no tokenizador, con el valor como texto corto.
    pub metadatos: Vec<(String, String)>,
    pub n_kv_tokenizador: u64,
    pub tensores: Vec<TensorSondeo>,
    pub fin_cabecera: u64,
}

impl CabeceraParcial {
    pub fn metadato(&self, clave: &str) -> Option<&str> {
        self.metadatos
            .iter()
            .find(|(k, _)| k == clave)
            .map(|(_, v)| v.as_str())
    }

    pub fn inicio_datos(&self) -> u64 {
        self.fin_cabecera.div_ceil(self.alineacion) * self.alineacion
    }

    /// Fin (relativo al inicio de datos) del tensor que mas lejos llega, por formula.
    /// `None` si algun tensor tiene un tipo sin tamano conocido.
    pub fn fin_de_datos(&self) -> Option<u64> {
        let mut fin = 0u64;
        for t in &self.tensores {
            fin = fin.max(t.offset.checked_add(t.bytes?)?);
        }
        Some(fin)
    }
}

/// (nombre, elementos por bloque, bytes por bloque) de un tipo de ggml. Los tamanos salen de
/// los `static_assert(sizeof(block_*))` de `ggml/src/ggml-common.h` del llama.cpp fijado.
/// El tipo 43 no existe en ese ggml (`GGML_TYPE_COUNT = 43`): 33 B por 32 elementos
/// (MXFP8, un byte de escala y 32 de fp8) es una inferencia que cierra con el tamano exacto
/// del archivo de Engram; por eso se marca aparte.
pub fn tipo_info(tipo: u32) -> Option<(&'static str, u64, u64)> {
    Some(match tipo {
        0 => ("F32", 1, 4),
        1 => ("F16", 1, 2),
        2 => ("Q4_0", 32, 18),
        3 => ("Q4_1", 32, 20),
        6 => ("Q5_0", 32, 22),
        7 => ("Q5_1", 32, 24),
        8 => ("Q8_0", 32, 34),
        9 => ("Q8_1", 32, 36),
        10 => ("Q2_K", 256, 84),
        11 => ("Q3_K", 256, 110),
        12 => ("Q4_K", 256, 144),
        13 => ("Q5_K", 256, 176),
        14 => ("Q6_K", 256, 210),
        15 => ("Q8_K", 256, 292),
        16 => ("IQ2_XXS", 256, 66),
        17 => ("IQ2_XS", 256, 74),
        18 => ("IQ3_XXS", 256, 98),
        19 => ("IQ1_S", 256, 50),
        20 => ("IQ4_NL", 32, 18),
        21 => ("IQ3_S", 256, 110),
        22 => ("IQ2_S", 256, 82),
        23 => ("IQ4_XS", 256, 136),
        24 => ("I8", 1, 1),
        25 => ("I16", 1, 2),
        26 => ("I32", 1, 4),
        27 => ("I64", 1, 8),
        28 => ("F64", 1, 8),
        29 => ("IQ1_M", 256, 56),
        30 => ("BF16", 1, 2),
        34 => ("TQ1_0", 256, 54),
        35 => ("TQ2_0", 256, 66),
        39 => ("MXFP4", 32, 17),
        40 => ("NVFP4", 64, 36),
        41 => ("Q1_0", 128, 18),
        42 => ("Q2_0", 64, 18),
        43 => ("MXFP8*", 32, 33),
        _ => return None,
    })
}

/// Bytes de un tensor: filas x bytes por fila.
pub fn bytes_de_tensor(tipo: u32, dims: &[u64]) -> Option<u64> {
    let (_, bloque, bytes_bloque) = tipo_info(tipo)?;
    let (ne0, resto) = dims.split_first()?;
    if ne0 % bloque != 0 {
        return None;
    }
    let filas = resto.iter().try_fold(1u64, |a, d| a.checked_mul(*d))?;
    (ne0 / bloque).checked_mul(bytes_bloque)?.checked_mul(filas)
}

struct Cursor<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cursor<'a> {
    fn tomar(&mut self, n: usize) -> Result<&'a [u8], ErrorTrozo> {
        let fin = self.p.checked_add(n).ok_or(ErrorTrozo::Truncado)?;
        let s = self.b.get(self.p..fin).ok_or(ErrorTrozo::Truncado)?;
        self.p = fin;
        Ok(s)
    }

    fn arreglo<const N: usize>(&mut self) -> Result<[u8; N], ErrorTrozo> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.tomar(N)?);
        Ok(a)
    }

    fn u32(&mut self) -> Result<u32, ErrorTrozo> {
        Ok(u32::from_le_bytes(self.arreglo()?))
    }

    fn u64(&mut self) -> Result<u64, ErrorTrozo> {
        Ok(u64::from_le_bytes(self.arreglo()?))
    }

    fn texto(&mut self) -> Result<String, ErrorTrozo> {
        let n = usize::try_from(self.u64()?).map_err(|e| ErrorTrozo::Invalido(e.to_string()))?;
        if n > 1 << 24 {
            return Err(ErrorTrozo::Invalido(format!("cadena de {n} bytes")));
        }
        Ok(String::from_utf8_lossy(self.tomar(n)?).into_owned())
    }
}

fn acortar(mut s: String) -> String {
    if s.chars().count() > 120 {
        s = s.chars().take(120).collect::<String>() + "...";
    }
    s.replace(['\n', '\r'], " ")
}

/// Lee un valor de metadato y lo devuelve como texto corto. Los arreglos de mas de 8
/// elementos se resumen como `arreglo<tipo>[n]` (no se guardan).
fn valor(c: &mut Cursor, tipo: u32) -> Result<String, ErrorTrozo> {
    Ok(match tipo {
        0 => c.arreglo::<1>()?[0].to_string(),
        1 => i8::from_le_bytes(c.arreglo()?).to_string(),
        2 => u16::from_le_bytes(c.arreglo()?).to_string(),
        3 => i16::from_le_bytes(c.arreglo()?).to_string(),
        4 => c.u32()?.to_string(),
        5 => i32::from_le_bytes(c.arreglo()?).to_string(),
        6 => f32::from_le_bytes(c.arreglo()?).to_string(),
        7 => (c.arreglo::<1>()?[0] != 0).to_string(),
        8 => acortar(c.texto()?),
        9 => {
            let t = c.u32()?;
            let n = c.u64()?;
            let mut elementos = Vec::new();
            for i in 0..n {
                let v = valor(c, t)?;
                if i < 8 {
                    elementos.push(v);
                }
            }
            if n <= 8 {
                format!("[{}]", elementos.join(", "))
            } else {
                format!("arreglo<{t}>[{n}]")
            }
        }
        10 => c.u64()?.to_string(),
        11 => i64::from_le_bytes(c.arreglo()?).to_string(),
        12 => f64::from_le_bytes(c.arreglo()?).to_string(),
        otro => return Err(ErrorTrozo::Invalido(format!("tipo de metadato {otro}"))),
    })
}

/// Lee la cabecera (metadatos y lista de tensores) del principio de un GGUF v2 o v3.
pub fn leer_cabecera(trozo: &[u8]) -> Result<CabeceraParcial, ErrorTrozo> {
    let mut c = Cursor { b: trozo, p: 0 };
    if &c.arreglo::<4>()? != b"GGUF" {
        return Err(ErrorTrozo::Invalido("no empieza con GGUF".to_string()));
    }
    let version = c.u32()?;
    if !(2..=3).contains(&version) {
        return Err(ErrorTrozo::Invalido(format!("version {version}")));
    }
    let n_tensores = c.u64()?;
    let n_kv = c.u64()?;
    let mut metadatos = Vec::new();
    let mut n_kv_tokenizador = 0;
    let mut alineacion = 32u64;
    for _ in 0..n_kv {
        let clave = c.texto()?;
        let tipo = c.u32()?;
        let v = valor(&mut c, tipo)?;
        if clave == "general.alignment" {
            alineacion = v.parse::<u64>().ok().filter(|a| *a > 0).unwrap_or(32);
        }
        if clave.starts_with("tokenizer.") {
            n_kv_tokenizador += 1;
        } else {
            metadatos.push((clave, v));
        }
    }
    let mut tensores = Vec::new();
    for _ in 0..n_tensores {
        let nombre = c.texto()?;
        let n_dims = c.u32()?;
        if n_dims > 8 {
            return Err(ErrorTrozo::Invalido(format!(
                "tensor {nombre} con {n_dims} dimensiones"
            )));
        }
        let dims = (0..n_dims)
            .map(|_| c.u64())
            .collect::<Result<Vec<_>, _>>()?;
        let tipo = c.u32()?;
        let offset = c.u64()?;
        let bytes = bytes_de_tensor(tipo, &dims);
        tensores.push(TensorSondeo {
            nombre,
            dims,
            tipo,
            offset,
            bytes,
        });
    }
    Ok(CabeceraParcial {
        version,
        n_tensores,
        n_kv,
        alineacion,
        metadatos,
        n_kv_tokenizador,
        tensores,
        fin_cabecera: c.p as u64,
    })
}

/// Clase de un tensor para el reparto de bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Clase {
    ExpertosRouted,
    ExpertoCompartido,
    Atencion,
    EngramMemoria,
    EmbeddingsYSalida,
    NormasYOtros,
}

impl Clase {
    pub const TODAS: [Clase; 6] = [
        Clase::ExpertosRouted,
        Clase::ExpertoCompartido,
        Clase::Atencion,
        Clase::EngramMemoria,
        Clase::EmbeddingsYSalida,
        Clase::NormasYOtros,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::ExpertosRouted => "expertos (routed)",
            Self::ExpertoCompartido => "experto compartido",
            Self::Atencion => "atencion",
            Self::EngramMemoria => "Engram/memoria de consulta",
            Self::EmbeddingsYSalida => "embeddings y salida",
            Self::NormasYOtros => "normas y otros",
        }
    }
}

/// Reglas por nombre de tensor. El orden importa: la primera que coincide gana.
/// Atencion incluye la lineal (`ssm_*`, Gated DeltaNet), el indexador y el compresor de
/// DeepSeek. Router (`ffn_gate_inp`), hyper-connections (`hc_*`) y FFN densa van a otros.
pub fn clase_de(nombre: &str) -> Clase {
    let base = nombre
        .strip_prefix("blk.")
        .and_then(|r| r.split_once('.'))
        .map_or(nombre, |(_, r)| r);
    if base.contains("engram") || base.starts_with("per_layer_token_embd") {
        Clase::EngramMemoria
    } else if base.contains("_exps.") {
        Clase::ExpertosRouted
    } else if base.contains("_shexp") {
        Clase::ExpertoCompartido
    } else if base.contains("norm") {
        Clase::NormasYOtros
    } else if base.starts_with("attn_") || base.starts_with("ssm_") || base.starts_with("indexer.")
    {
        Clase::Atencion
    } else if base == "token_embd.weight" || base == "output.weight" {
        Clase::EmbeddingsYSalida
    } else {
        Clase::NormasYOtros
    }
}

/// Totales de una clase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct TotalClase {
    pub tensores: u64,
    pub bytes: u64,
    pub params: u64,
}

/// Suma bytes y parametros por clase y por tipo. Los tensores sin tamano conocido van a la
/// lista `sin_tamano`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reparto {
    pub clases: BTreeMap<Clase, TotalClase>,
    pub tipos: BTreeMap<String, u64>,
    pub sin_tamano: Vec<String>,
}

impl Reparto {
    pub fn sumar(&mut self, t: &TensorSondeo) {
        let Some(bytes) = t.bytes else {
            self.sin_tamano.push(t.nombre.clone());
            return;
        };
        let e = self.clases.entry(clase_de(&t.nombre)).or_default();
        e.tensores += 1;
        e.bytes += bytes;
        e.params += t.elementos();
        let nombre_tipo =
            tipo_info(t.tipo).map_or_else(|| format!("tipo{}", t.tipo), |i| i.0.to_string());
        *self.tipos.entry(nombre_tipo).or_default() += bytes;
    }

    pub fn bytes_total(&self) -> u64 {
        self.clases.values().map(|c| c.bytes).sum()
    }

    pub fn params_total(&self) -> u64 {
        self.clases.values().map(|c| c.params).sum()
    }
}

/// Total del archivo a partir de las cabeceras HTTP guardadas (`Content-Range: bytes a-b/total`).
/// Toma la ultima aparicion (la de la respuesta final tras las redirecciones).
pub fn total_de_content_range(cabeceras: &str) -> Option<u64> {
    cabeceras
        .lines()
        .rev()
        .find(|l| l.to_ascii_lowercase().starts_with("content-range:"))
        .and_then(|l| l.rsplit_once('/'))
        .and_then(|(_, t)| t.trim().parse().ok())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn cad(b: &mut Vec<u8>, s: &str) {
        b.extend((s.len() as u64).to_le_bytes());
        b.extend(s.as_bytes());
    }

    /// GGUF sintetico con un kv de texto, un arreglo largo y dos tensores.
    fn gguf_sintetico() -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(2u64.to_le_bytes());
        b.extend(3u64.to_le_bytes());
        cad(&mut b, "general.architecture");
        b.extend(8u32.to_le_bytes());
        cad(&mut b, "prueba");
        cad(&mut b, "tokenizer.ggml.tokens");
        b.extend(9u32.to_le_bytes());
        b.extend(8u32.to_le_bytes());
        b.extend(20u64.to_le_bytes());
        for i in 0..20 {
            cad(&mut b, &format!("t{i}"));
        }
        cad(&mut b, "x.lista");
        b.extend(9u32.to_le_bytes());
        b.extend(4u32.to_le_bytes());
        b.extend(2u64.to_le_bytes());
        b.extend(7u32.to_le_bytes());
        b.extend(9u32.to_le_bytes());
        for (nombre, dims, tipo, off) in [
            ("blk.0.ffn_up_exps.weight", vec![256u64, 2, 3], 12u32, 0u64),
            ("output.weight", vec![64, 4], 39, 864),
        ] {
            cad(&mut b, nombre);
            b.extend((dims.len() as u32).to_le_bytes());
            for d in dims {
                b.extend(d.to_le_bytes());
            }
            b.extend(tipo.to_le_bytes());
            b.extend(off.to_le_bytes());
        }
        b
    }

    #[test]
    fn lee_cabecera_sintetica_y_calcula_bytes_por_formula() {
        let b = gguf_sintetico();
        let h = leer_cabecera(&b).unwrap();
        assert_eq!(h.metadato("general.architecture"), Some("prueba"));
        assert_eq!(h.metadato("x.lista"), Some("[7, 9]"));
        assert_eq!(h.n_kv_tokenizador, 1);
        assert_eq!(h.tensores[0].bytes, Some(144 * 2 * 3));
        assert_eq!(h.tensores[1].bytes, Some(2 * 17 * 4));
        assert_eq!(h.fin_cabecera, b.len() as u64);
        assert_eq!(h.fin_de_datos(), Some(864 + 136));
    }

    #[test]
    fn un_trozo_cortado_se_reporta_como_truncado() {
        let b = gguf_sintetico();
        assert_eq!(leer_cabecera(&b[..b.len() - 3]), Err(ErrorTrozo::Truncado));
        assert!(matches!(
            leer_cabecera(b"NOPE0000000000000000"),
            Err(ErrorTrozo::Invalido(_))
        ));
    }

    #[test]
    fn bytes_de_tensor_exige_bloque_entero_y_tipo_conocido() {
        assert_eq!(bytes_de_tensor(30, &[3, 5]), Some(30));
        assert_eq!(bytes_de_tensor(12, &[100, 2]), None);
        assert_eq!(bytes_de_tensor(99, &[32]), None);
        assert_eq!(
            bytes_de_tensor(20, &[256_u64, 768_022_850]),
            Some(8 * 18 * 768_022_850)
        );
    }

    #[test]
    fn clasifica_por_nombre() {
        let casos = [
            ("blk.3.ffn_up_exps.weight", Clase::ExpertosRouted),
            ("blk.3.ffn_down_shexp.weight", Clase::ExpertoCompartido),
            ("blk.3.ffn_gate_inp_shexp.weight", Clase::ExpertoCompartido),
            ("blk.3.attn_q.weight", Clase::Atencion),
            ("blk.3.ssm_out.weight", Clase::Atencion),
            ("blk.3.indexer.proj.weight", Clase::Atencion),
            ("blk.3.attn_norm.weight", Clase::NormasYOtros),
            ("blk.3.indexer.k_norm.weight", Clase::NormasYOtros),
            ("blk.3.engram_kv.weight", Clase::EngramMemoria),
            ("per_layer_token_embd.weight", Clase::EngramMemoria),
            ("token_embd.weight", Clase::EmbeddingsYSalida),
            ("output.weight", Clase::EmbeddingsYSalida),
            ("output_norm.weight", Clase::NormasYOtros),
            ("blk.3.ffn_gate_inp.weight", Clase::NormasYOtros),
            ("blk.3.hc_attn_fn.weight", Clase::NormasYOtros),
        ];
        for (n, c) in casos {
            assert_eq!(clase_de(n), c, "{n}");
        }
    }

    #[test]
    fn total_desde_content_range_toma_la_ultima_respuesta() {
        let h = "HTTP/2 302\r\ncontent-range: bytes 0-1/5\r\n\r\nHTTP/2 206\r\ncontent-range: bytes 0-16777215/63387346208\r\n";
        assert_eq!(total_de_content_range(h), Some(63_387_346_208));
        assert_eq!(total_de_content_range("HTTP/2 200\r\n"), None);
    }

    /// Valida la lectura parcial contra el GGUF completo de OLMoE (`DEI_MODELO_PRUEBA`): bytes
    /// por formula contra diferencia de offsets, tolerancia 32 B por tensor (relleno).
    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn lectura_parcial_coincide_con_olmoe_completo() {
        use std::io::Read;
        let ruta = std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA");
        let completo = crate::simulador::gguf::leer_tensores(std::path::Path::new(&ruta)).unwrap();
        // Solo el principio del archivo, como un trozo bajado por HTTP de rango.
        let mut trozo = Vec::new();
        std::fs::File::open(&ruta)
            .unwrap()
            .take(16 * 1024 * 1024)
            .read_to_end(&mut trozo)
            .unwrap();
        let h = leer_cabecera(&trozo).unwrap();
        assert_eq!(h.tensores.len(), completo.len());
        let mut maximo = 0u64;
        for (p, c) in h.tensores.iter().zip(&completo) {
            assert_eq!(p.nombre, c.nombre);
            assert_eq!(p.dims, c.dims);
            let formula = p.bytes.unwrap();
            assert!(
                c.bytes >= formula,
                "{}: offsets {} < formula {formula}",
                p.nombre,
                c.bytes
            );
            let dif = c.bytes - formula;
            assert!(dif <= 32, "{}: diferencia {dif} B", p.nombre);
            maximo = maximo.max(dif);
        }
        eprintln!(
            "OLMoE: {} tensores, diferencia maxima {maximo} B",
            completo.len()
        );
    }

    /// Genera `docs/benchmarks/sondeo-d17.json` desde los trozos que baja `curl -r` en
    /// `DEI_TROZOS_SONDEO` (carpeta con `trozo-*.bin` y `cab-*.txt`). Salida: `DEI_SONDEO_SALIDA`
    /// o `docs/benchmarks/sondeo-d17.json`.
    #[test]
    #[ignore = "necesita los trozos bajados con curl en DEI_TROZOS_SONDEO"]
    fn sondeo_d17_desde_trozos() {
        use serde_json::json;
        let dir = std::path::PathBuf::from(
            std::env::var("DEI_TROZOS_SONDEO").expect("falta DEI_TROZOS_SONDEO"),
        );
        let modelos = [
            (
                "gpt-oss-120b",
                "ggml-org/gpt-oss-120b-GGUF",
                "MXFP4",
                "gpt-oss-120b-MXFP4",
            ),
            (
                "Qwen3-Next-80B-A3B-Instruct",
                "unsloth/Qwen3-Next-80B-A3B-Instruct-GGUF",
                "Q4_K_M",
                "Instruct-Q4_K_M",
            ),
            (
                "DeepSeek-V4.1-Flash-1017",
                "unsloth/DeepSeek-V4.1-Flash-1017-GGUF",
                "UD-IQ1_S",
                "UD-IQ1_S",
            ),
            (
                "DeepSeek-V4.1-Flash-1017",
                "unsloth/DeepSeek-V4.1-Flash-1017-GGUF",
                "UD-Q4_K_XL",
                "UD-Q4_K_XL",
            ),
        ];
        let gib = |b: u64| b as f64 / (1u64 << 30) as f64;
        let mut salida = Vec::new();
        let mut md = String::new();
        for (modelo, repo, cuant, patron) in modelos {
            let mut nombres: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("trozo-") && n.ends_with(".bin") && n.contains(patron))
                .collect();
            nombres.sort();
            assert!(!nombres.is_empty(), "sin trozos para {patron}");
            let mut reparto = Reparto::default();
            let mut archivos = Vec::new();
            let mut total_archivos = 0u64;
            let mut meta: Vec<(String, String)> = Vec::new();
            let mut patrones: BTreeMap<(String, String), u64> = BTreeMap::new();
            let mut engram = Vec::new();
            for n in &nombres {
                let trozo = std::fs::read(dir.join(n)).unwrap();
                let base = n.trim_start_matches("trozo-").trim_end_matches(".bin");
                let cab = std::fs::read_to_string(dir.join(format!("cab-{base}.txt"))).unwrap();
                let total = total_de_content_range(&cab).expect("sin Content-Range");
                let h = leer_cabecera(&trozo).unwrap_or_else(|e| panic!("{n}: {e}"));
                total_archivos += total;
                if h.metadatos.len() > meta.len() {
                    meta.clone_from(&h.metadatos);
                }
                let cierre = h
                    .fin_de_datos()
                    .map(|f| i128::from(total) - i128::from(h.inicio_datos()) - i128::from(f));
                for t in &h.tensores {
                    reparto.sumar(t);
                    let generico: Vec<&str> = t
                        .nombre
                        .split('.')
                        .map(|p| {
                            if p.chars().all(|c| c.is_ascii_digit()) {
                                "N"
                            } else {
                                p
                            }
                        })
                        .collect();
                    let tipo = tipo_info(t.tipo)
                        .map_or_else(|| format!("tipo{}", t.tipo), |i| i.0.to_string());
                    *patrones.entry((generico.join("."), tipo)).or_default() += 1;
                    if clase_de(&t.nombre) == Clase::EngramMemoria {
                        engram.push(json!({"nombre": t.nombre, "dims": t.dims,
                            "tipo": t.tipo, "bytes": t.bytes}));
                    }
                }
                archivos.push(json!({
                    "archivo": base, "total_bytes": total, "trozo_bytes": trozo.len(),
                    "n_tensores": h.n_tensores, "n_kv": h.n_kv,
                    "n_kv_tokenizador": h.n_kv_tokenizador,
                    "fin_cabecera": h.fin_cabecera, "inicio_datos": h.inicio_datos(),
                    "cierre_bytes": cierre.map(|c| c.to_string()),
                }));
            }
            let bytes_tensores = reparto.bytes_total();
            let params = reparto.params_total();
            let clases: Vec<_> = Clase::TODAS
                .iter()
                .map(|c| {
                    let t = reparto.clases.get(c).copied().unwrap_or_default();
                    json!({
                        "clase": c.nombre(), "tensores": t.tensores, "bytes": t.bytes,
                        "gb": t.bytes as f64 / 1e9, "gib": gib(t.bytes),
                        "pct_del_archivo": 100.0 * t.bytes as f64 / total_archivos as f64,
                        "params": t.params,
                        "bits_por_peso": if t.params > 0 {
                            t.bytes as f64 * 8.0 / t.params as f64
                        } else {
                            0.0
                        },
                    })
                })
                .collect();
            let bpw = bytes_tensores as f64 * 8.0 / params as f64;
            md.push_str(&format!(
                "\n### {modelo} {cuant}: {} archivos, total {:.2} GB ({:.2} GiB), \
                 bits/peso medios {bpw:.3}\n\n| clase | GB | % del archivo | bits/peso |\n|---|---|---|---|\n",
                nombres.len(),
                total_archivos as f64 / 1e9,
                gib(total_archivos),
            ));
            for c in &clases {
                md.push_str(&format!(
                    "| {} | {:.2} | {:.2} | {:.3} |\n",
                    c["clase"].as_str().unwrap_or(""),
                    c["gb"].as_f64().unwrap_or(0.0),
                    c["pct_del_archivo"].as_f64().unwrap_or(0.0),
                    c["bits_por_peso"].as_f64().unwrap_or(0.0)
                ));
            }
            let tipos: BTreeMap<_, _> = reparto
                .tipos
                .iter()
                .map(|(k, v)| (k.clone(), json!({"bytes": v, "gb": *v as f64 / 1e9})))
                .collect();
            let patrones_json: Vec<_> = patrones
                .iter()
                .map(|((n, t), c)| json!({"patron": n, "tipo": t, "cantidad": c}))
                .collect();
            salida.push(json!({
                "modelo": modelo, "repo": repo, "cuantizacion": cuant,
                "arquitectura": meta.iter().find(|(k, _)| k == "general.architecture")
                    .map(|x| x.1.clone()),
                "total_bytes_archivos": total_archivos,
                "total_gb": total_archivos as f64 / 1e9, "total_gib": gib(total_archivos),
                "bytes_tensores_por_formula": bytes_tensores,
                "bits_por_peso_medios": bpw, "params": params,
                "archivos": archivos, "clases": clases, "bytes_por_tipo": tipos,
                "tensores_sin_tamano_conocido": reparto.sin_tamano,
                "tensores_engram": engram, "patrones_de_tensor": patrones_json,
                "metadatos": meta.iter().map(|(k, v)| json!({"clave": k, "valor": v}))
                    .collect::<Vec<_>>(),
            }));
        }
        let ruta = std::env::var("DEI_SONDEO_SALIDA").map_or_else(
            |_| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../docs/benchmarks/sondeo-d17.json")
            },
            std::path::PathBuf::from,
        );
        // Soporte en el llama.cpp de llama-cpp-sys-2 0.1.161 (rutas relativas a su `llama.cpp/`),
        // verificado con grep; los listados completos estan en dei-resultados/sondeo-d17.
        let soporte: Vec<_> = [
            (
                "gpt-oss-120b",
                "arquitectura gpt-oss",
                "si",
                "src/llama-arch.cpp:128",
            ),
            (
                "gpt-oss-120b",
                "tipo MXFP4",
                "si",
                "ggml/include/ggml.h:429; ggml/src/ggml.c:752",
            ),
            (
                "gpt-oss-120b",
                "attention sinks",
                "si",
                "src/models/openai-moe.cpp:42,113; ggml/include/ggml.h:2511",
            ),
            (
                "Qwen3-Next-80B",
                "arquitectura qwen3next",
                "si",
                "src/llama-arch.cpp:38",
            ),
            (
                "Qwen3-Next-80B",
                "tipos Q4_K/Q5_K/Q6_K",
                "si",
                "ggml/include/ggml.h:402-404",
            ),
            (
                "Qwen3-Next-80B",
                "Gated DeltaNet",
                "si",
                "ggml/include/ggml.h:583; ggml/src/ggml.c:6419; src/models/delta-net-base.cpp:402",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "arquitectura deepseek41",
                "no (solo deepseek4)",
                "src/llama-arch.cpp:84,1096-1103; src/llama-model.cpp:373",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "tipos IQ1_S/IQ2_XXS/IQ4_NL/Q5_K/Q6_K/MXFP4",
                "si",
                "ggml/include/ggml.h:409,406,410,403,404,429",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "tipo 43 (MXFP8, engram de Q4_K_XL)",
                "no",
                "ggml/include/ggml.h:433; ggml/src/gguf.cpp:730-731",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "hyper-connections",
                "si",
                "src/llama-arch.cpp:308-312,559-564",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "PLE per_layer_token_embd",
                "si",
                "src/llama-arch.cpp:314-320,583",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "Engram (tensores engram_gate/engram_kv, claves engram.*)",
                "no",
                "sin coincidencias en src/ y ggml/ salvo el comentario src/llama-model-loader.h:88",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "DSpark (claves dspark.*)",
                "no",
                "tensores en src/llama-arch.cpp:727-729, claves sin definir",
            ),
            (
                "DeepSeek-V4.1-Flash",
                "claves kv_source_layers, indexer.source_layers, indexer.candidate_*",
                "no",
                "sin coincidencias en src/llama-arch.cpp",
            ),
        ]
        .iter()
        .map(|(m, a, r, e)| json!({"modelo": m, "aspecto": a, "soporta": r, "evidencia": e}))
        .collect();
        let json = serde_json::to_string_pretty(
            &json!({"tarea": "T0.10", "soporte": soporte, "modelos": salida}),
        );
        std::fs::write(&ruta, json.unwrap()).unwrap();
        std::fs::write(dir.join("tablas-clases.md"), &md).unwrap();
        eprintln!("{md}");
    }
}
