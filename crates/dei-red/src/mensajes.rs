// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Mensajes de PROTOCOLO.md seccion 5. Los nombres de campo son los del documento.

use serde::{Deserialize, Serialize};

/// Version mayor del protocolo (`/dei/pipeline/0`).
pub const VERSION_MAYOR: u32 = 0;

/// Todo mensaje lleva `v` y `tipo`; los campos desconocidos se ignoran (seccion 8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sobre {
    pub v: u32,
    #[serde(flatten)]
    pub mensaje: Mensaje,
}

impl Sobre {
    pub fn nuevo(mensaje: Mensaje) -> Self {
        Self {
            v: VERSION_MAYOR,
            mensaje,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Mensaje {
    Hola(Hola),
    AsignarBloque(AsignarBloque),
    BloqueListo(BloqueListo),
    PedirBloque(PedirBloque),
    TrozoBloque(TrozoBloque),
    Presentacion(Presentacion),
    Asignacion(Asignacion),
    Listo(Listo),
    PedirManifiesto(PedirManifiesto),
    Manifiesto(Manifiesto),
    Pedido(Pedido),
    AbrirSesion(AbrirSesion),
    CerrarSesion(CerrarSesion),
    Activaciones(Activaciones),
    Token(Token),
    Latido(Latido),
    Error(ErrorMsg),
    // T3.17: protocolo `/dei/pedido-usuario/1` (PROTOCOLO.md seccion 5.7).
    PedidoChat(PedidoChat),
    TrozoChat(TrozoChat),
    FinChat(FinChat),
}

/// Miembro -> coordinador: el JSON de `POST /v1/chat/completions`, tal cual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PedidoChat {
    pub cuerpo: String,
}

/// Coordinador -> miembro: un trozo de texto de la respuesta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrozoChat {
    pub texto: String,
}

/// Coordinador -> miembro: la respuesta termino.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinChat {
    pub razon: String,
    pub n_prompt: u32,
    pub n_generados: u32,
    pub prompt_ms: f64,
    pub generacion_ms: f64,
    pub tok_s: f64,
    /// K3a: lo que el coordinador aplico de verdad. Un coordinador viejo no los manda (0/false).
    #[serde(default)]
    pub max_tokens_aplicado: u32,
    #[serde(default)]
    pub contexto_aplicado: u32,
    #[serde(default)]
    pub descartados: u32,
    #[serde(default)]
    pub soporta_pensar: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeloRef {
    pub id: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Perfil {
    pub bw_bytes_ms: f64,
    pub flops_ms: f64,
    pub avx2: bool,
    pub enchufado: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hola {
    pub implementacion: String,
    pub roles: Vec<String>,
    pub ram_util_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perfil: Option<Perfil>,
    pub modelos: Vec<ModeloRef>,
    pub latido_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsignarBloque {
    pub modelo: ModeloRef,
    pub desde: u32,
    pub hasta: u32,
    pub embedding: bool,
    pub salida: bool,
    /// PeerId en texto (el documento dice solo "PeerId"; ver reporte T1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub siguiente: Option<String>,
    pub contexto_max: u32,
    /// Ruta local del archivo del bloque en el nodo. Si falta y el nodo tiene carpeta de bloques,
    /// lo baja del coordinador (T1.11, PROTOCOLO 5.6). `modelo.sha256` es el del archivo del
    /// bloque y `modelo.id` su nombre de archivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruta: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloqueListo {
    pub desde: u32,
    pub hasta: u32,
    pub bytes_cargados: u64,
    pub ms_carga: f64,
}

/// Nodo -> coordinador (T1.11, PROTOCOLO 5.6): pide hasta `max` bytes del bloque desde `desde`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PedirBloque {
    pub sha256: String,
    pub desde: u64,
    pub max: u32,
}

/// Coordinador -> nodo: los bytes `desde..desde+datos.len()` de un bloque de `total` bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrozoBloque {
    pub sha256: String,
    pub desde: u64,
    pub total: u64,
    #[serde(with = "serde_bytes")]
    pub datos: Vec<u8>,
}

/// Bloque que un nodo ya tiene en su carpeta (rango y sha256 del archivo).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloqueTenido {
    pub desde: u32,
    pub hasta: u32,
    pub sin_cabeza: bool,
    pub sha256: String,
}

/// Nodo -> coordinador (T3.6, PROTOCOLO "Asignacion automatica"): quien se une se presenta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presentacion {
    /// PeerId en texto.
    pub peer_id: String,
    /// JSON de `dei equipo medir`, como texto.
    pub equipo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tope_ram_gb: Option<f64>,
    pub bloques: Vec<BloqueTenido>,
}

/// Coordinador -> nodo: el bloque que le toca llevar, segun el manifiesto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asignacion {
    pub desde: u32,
    pub hasta: u32,
    pub sin_cabeza: bool,
    pub sha256: String,
}

/// Nodo -> coordinador: ya tiene el bloque asignado (bajado y verificado).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listo {
    pub desde: u32,
    pub hasta: u32,
    /// sha256 del archivo del bloque que el nodo cortó (T3.10; vacío si no lo informa).
    #[serde(default)]
    pub sha256: String,
}

/// Nodo -> coordinador: pide el manifiesto de la red (el nodo verifica su sha256 contra el de la invitacion).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PedirManifiesto {}

/// Coordinador -> nodo: el texto TOML del manifiesto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifiesto {
    pub texto: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Muestreo {
    pub temperatura: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub semilla: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pedido {
    pub tokens: Vec<u32>,
    pub max_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muestreo: Option<Muestreo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbrirSesion {
    #[serde(with = "serde_bytes")]
    pub sesion: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muestreo: Option<Muestreo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CerrarSesion {
    #[serde(with = "serde_bytes")]
    pub sesion: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Activaciones {
    #[serde(with = "serde_bytes")]
    pub sesion: Vec<u8>,
    pub paso: u64,
    pub posicion: u32,
    pub n_tokens: u32,
    pub dim: u32,
    /// `"f32"` o `"f16"`.
    pub formato: String,
    /// `n_tokens x dim` valores little-endian.
    #[serde(with = "serde_bytes")]
    pub datos: Vec<u8>,
    /// `false` en los lotes intermedios del prefill: el ultimo nodo no muestrea ni responde.
    /// Si falta vale `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultimo: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Token {
    #[serde(with = "serde_bytes")]
    pub sesion: Vec<u8>,
    pub paso: u64,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Latido {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carga: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_libre_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorMsg {
    pub codigo: String,
    pub detalle: String,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::cuadro::{codificar, decodificar, decodificar_cuadro};

    fn ida_y_vuelta(m: Mensaje) {
        let s = Sobre::nuevo(m);
        let bytes = codificar(&s, 1 << 20).unwrap();
        assert_eq!(decodificar_cuadro(&bytes, 1 << 20).unwrap(), s);
    }

    #[test]
    fn todos_los_mensajes_hacen_ida_y_vuelta() {
        let modelo = ModeloRef {
            id: "olmoe".into(),
            sha256: "ab".into(),
        };
        let muestreo = Muestreo {
            temperatura: 0.5,
            top_p: 0.9,
            top_k: 40,
            semilla: 7,
        };
        for m in [
            Mensaje::Hola(Hola {
                implementacion: "dei 0.1.0".into(),
                roles: vec!["terminal".into(), "calculo".into()],
                ram_util_bytes: 1 << 30,
                perfil: Some(Perfil {
                    bw_bytes_ms: 1.5,
                    flops_ms: 2.5,
                    avx2: true,
                    enchufado: false,
                }),
                modelos: vec![modelo.clone()],
                latido_ms: 1000,
            }),
            Mensaje::Hola(Hola {
                implementacion: "x".into(),
                roles: vec![],
                ram_util_bytes: 0,
                perfil: None,
                modelos: vec![],
                latido_ms: 1000,
            }),
            Mensaje::AsignarBloque(AsignarBloque {
                modelo,
                desde: 0,
                hasta: 7,
                embedding: true,
                salida: false,
                siguiente: Some("12D3KooWabc".into()),
                contexto_max: 4096,
                ruta: Some("bloque.gguf".into()),
            }),
            Mensaje::BloqueListo(BloqueListo {
                desde: 0,
                hasta: 7,
                bytes_cargados: 99,
                ms_carga: 12.5,
            }),
            Mensaje::PedirBloque(PedirBloque {
                sha256: "ab".into(),
                desde: 1 << 33,
                max: 4 << 20,
            }),
            Mensaje::TrozoBloque(TrozoBloque {
                sha256: "ab".into(),
                desde: 8,
                total: 1 << 33,
                datos: vec![7; 5],
            }),
            Mensaje::Presentacion(Presentacion {
                peer_id: "12D3KooWabc".into(),
                equipo: "{\"equipo\":\"x\"}".into(),
                tope_ram_gb: Some(1.5),
                bloques: vec![BloqueTenido {
                    desde: 0,
                    hasta: 13,
                    sin_cabeza: true,
                    sha256: "ab".into(),
                }],
            }),
            Mensaje::Presentacion(Presentacion {
                peer_id: "x".into(),
                equipo: "{}".into(),
                tope_ram_gb: None,
                bloques: vec![],
            }),
            Mensaje::Asignacion(Asignacion {
                desde: 14,
                hasta: 27,
                sin_cabeza: false,
                sha256: "cd".into(),
            }),
            Mensaje::Listo(Listo {
                desde: 14,
                hasta: 27,
                sha256: "ef".into(),
            }),
            Mensaje::PedirManifiesto(PedirManifiesto {}),
            Mensaje::Manifiesto(Manifiesto {
                texto: "[modelo]
"
                .into(),
            }),
            Mensaje::Pedido(Pedido {
                tokens: vec![1, 2, 3],
                max_tokens: 16,
                muestreo: Some(muestreo.clone()),
            }),
            Mensaje::AbrirSesion(AbrirSesion {
                sesion: vec![9; 16],
                muestreo: Some(muestreo),
            }),
            Mensaje::CerrarSesion(CerrarSesion {
                sesion: vec![9; 16],
            }),
            Mensaje::Activaciones(Activaciones {
                sesion: vec![9; 16],
                paso: 3,
                posicion: 5,
                n_tokens: 1,
                dim: 2,
                formato: "f32".into(),
                datos: vec![0, 1, 2, 3, 4, 5, 6, 7],
                ultimo: Some(false),
            }),
            Mensaje::Token(Token {
                sesion: vec![9; 16],
                paso: 3,
                id: 42,
            }),
            Mensaje::Latido(Latido {
                carga: Some(0.5),
                ram_libre_bytes: None,
            }),
            Mensaje::Error(ErrorMsg {
                codigo: "version".into(),
                detalle: "x".into(),
            }),
            Mensaje::PedidoChat(PedidoChat {
                cuerpo: r#"{"messages":[]}"#.into(),
            }),
            Mensaje::TrozoChat(TrozoChat {
                texto: "hola".into(),
            }),
            Mensaje::FinChat(FinChat {
                razon: "stop".into(),
                n_prompt: 10,
                n_generados: 5,
                prompt_ms: 12.5,
                generacion_ms: 100.0,
                tok_s: 40.0,
                max_tokens_aplicado: 2048,
                contexto_aplicado: 8192,
                descartados: 3,
                soporta_pensar: true,
            }),
        ] {
            ida_y_vuelta(m);
        }
    }

    #[test]
    fn campo_desconocido_se_ignora() {
        use ciborium::value::Value;
        let t = |s: &str| Value::Text(s.into());
        let mapa = Value::Map(vec![
            (t("v"), Value::Integer(0.into())),
            (t("tipo"), t("token")),
            (t("sesion"), Value::Bytes(vec![1; 16])),
            (t("paso"), Value::Integer(1.into())),
            (t("id"), Value::Integer(5.into())),
            (t("campo_futuro"), t("hola")),
        ]);
        let mut cuerpo = Vec::new();
        ciborium::into_writer(&mapa, &mut cuerpo).unwrap();
        let s = decodificar(&cuerpo).unwrap();
        assert_eq!(
            s.mensaje,
            Mensaje::Token(Token {
                sesion: vec![1; 16],
                paso: 1,
                id: 5
            })
        );
    }

    #[test]
    fn fin_chat_de_un_coordinador_viejo_se_lee_con_valores_por_defecto() {
        use ciborium::value::Value;
        let t = |s: &str| Value::Text(s.into());
        let n = |x: i64| Value::Integer(x.into());
        let mapa = Value::Map(vec![
            (t("v"), n(0)),
            (t("tipo"), t("fin_chat")),
            (t("razon"), t("length")),
            (t("n_prompt"), n(3)),
            (t("n_generados"), n(4)),
            (t("prompt_ms"), Value::Float(1.0)),
            (t("generacion_ms"), Value::Float(2.0)),
            (t("tok_s"), Value::Float(3.0)),
        ]);
        let mut cuerpo = Vec::new();
        ciborium::into_writer(&mapa, &mut cuerpo).unwrap();
        let Mensaje::FinChat(f) = decodificar(&cuerpo).unwrap().mensaje else {
            panic!("no es fin_chat");
        };
        assert_eq!(
            (f.max_tokens_aplicado, f.descartados, f.soporta_pensar),
            (0, 0, false)
        );
    }
}
