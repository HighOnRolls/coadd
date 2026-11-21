// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unica puerta a llama.cpp/ggml. Unico crate del workspace con `unsafe` permitido.

use std::ffi::CStr;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::Instant;

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;

/// Motor de llama.cpp: mantiene vivo el backend mientras exista.
pub struct Motor {
    backend: LlamaBackend,
}

/// Modelo GGUF cargado en memoria.
pub struct Modelo {
    modelo: LlamaModel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoModelo {
    /// Metadato `general.architecture`.
    pub arquitectura: String,
    pub parametros: u64,
    pub tamano_bytes: u64,
    /// `<arq>.block_count`.
    pub capas: u32,
    /// `<arq>.expert_count` (None si no es MoE).
    pub expertos: Option<u32>,
    /// `<arq>.expert_used_count`.
    pub expertos_usados: Option<u32>,
    pub contexto_entrenamiento: u32,
    pub vocabulario: u32,
}

#[derive(Debug, Clone)]
pub struct OpcionesGeneracion {
    pub max_tokens: u32,
    pub contexto: u32,
    /// 0 = lo que decida llama.cpp.
    pub hilos: u32,
}

impl Default for OpcionesGeneracion {
    fn default() -> Self {
        OpcionesGeneracion {
            max_tokens: 64,
            contexto: 2048,
            hilos: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Generacion {
    pub texto: String,
    /// Ids generados, sin el prompt.
    pub tokens: Vec<i32>,
    pub tokens_prompt: u32,
    /// Tiempo de procesar el prompt.
    pub ms_prompt: f64,
    /// Tiempo de generar los tokens nuevos.
    pub ms_generacion: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum ErrorGgml {
    #[error("no se pudo iniciar el motor de llama.cpp: {0}")]
    Inicio(String),
    #[error("no se pudo cargar el modelo: {0}")]
    Carga(String),
    #[error("no se pudo crear el contexto: {0}")]
    Contexto(String),
    #[error("no se pudo tokenizar el texto: {0}")]
    Tokenizacion(String),
    #[error("fallo al decodificar: {0}")]
    Decodificacion(String),
}

impl Motor {
    /// Inicia el backend de llama.cpp. Llamar una sola vez por proceso.
    pub fn iniciar() -> Result<Motor, ErrorGgml> {
        let backend = LlamaBackend::init().map_err(|e| ErrorGgml::Inicio(e.to_string()))?;
        Ok(Motor { backend })
    }

    /// Texto con la info del sistema que reporta llama.cpp (CPU, extensiones SIMD, backends).
    pub fn info_sistema(&self) -> String {
        // SAFETY: llama_print_system_info no recibe argumentos y devuelve un puntero a un
        // buffer estatico terminado en NUL, valido durante todo el proceso; se copia enseguida.
        unsafe {
            let ptr = llama_cpp_sys_2::llama_print_system_info();
            if ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }

    /// Carga un modelo GGUF solo en CPU.
    pub fn cargar_modelo(&self, ruta: &Path) -> Result<Modelo, ErrorGgml> {
        // llama-cpp-2 hace un debug_assert (panico) si la ruta no existe: se evita aca.
        if !ruta.is_file() {
            return Err(ErrorGgml::Carga(format!(
                "{} no existe o no es un archivo",
                ruta.display()
            )));
        }
        let params = LlamaModelParams::default().with_n_gpu_layers(0);
        let modelo = LlamaModel::load_from_file(&self.backend, ruta, &params)
            .map_err(|e| ErrorGgml::Carga(e.to_string()))?;
        Ok(Modelo { modelo })
    }
}

impl Modelo {
    fn meta_u32(&self, clave: &str) -> Option<u32> {
        self.modelo.meta_val_str(clave).ok()?.trim().parse().ok()
    }

    pub fn info(&self) -> InfoModelo {
        let arquitectura = self
            .modelo
            .meta_val_str("general.architecture")
            .unwrap_or_default();
        InfoModelo {
            parametros: self.modelo.n_params(),
            tamano_bytes: self.modelo.size(),
            capas: self
                .meta_u32(&format!("{arquitectura}.block_count"))
                .unwrap_or(0),
            expertos: self.meta_u32(&format!("{arquitectura}.expert_count")),
            expertos_usados: self.meta_u32(&format!("{arquitectura}.expert_used_count")),
            contexto_entrenamiento: self.modelo.n_ctx_train(),
            vocabulario: u32::try_from(self.modelo.n_vocab()).unwrap_or(0),
            arquitectura,
        }
    }

    /// Muestreo greedy (siempre el token mas probable): misma entrada -> misma salida.
    pub fn generar(
        &self,
        motor: &Motor,
        prompt: &str,
        opciones: &OpcionesGeneracion,
    ) -> Result<Generacion, ErrorGgml> {
        let contexto = NonZeroU32::new(opciones.contexto)
            .ok_or_else(|| ErrorGgml::Contexto("el contexto no puede ser 0".into()))?;
        let mut params = LlamaContextParams::default()
            .with_n_ctx(Some(contexto))
            .with_n_batch(opciones.contexto);
        if opciones.hilos > 0 {
            let hilos = i32::try_from(opciones.hilos)
                .map_err(|_| ErrorGgml::Contexto("cantidad de hilos fuera de rango".into()))?;
            params = params.with_n_threads(hilos).with_n_threads_batch(hilos);
        }
        let mut ctx = self
            .modelo
            .new_context(&motor.backend, params)
            .map_err(|e| ErrorGgml::Contexto(e.to_string()))?;

        let vocab = self.modelo.vocab();
        let del_prompt = vocab.tokenize(prompt.as_bytes(), vocab.should_add_bos(), false);
        if del_prompt.is_empty() {
            return Err(ErrorGgml::Tokenizacion("el prompt quedo sin tokens".into()));
        }
        let tokens_prompt = u32::try_from(del_prompt.len())
            .map_err(|_| ErrorGgml::Tokenizacion("prompt demasiado largo".into()))?;
        if tokens_prompt > opciones.contexto {
            return Err(ErrorGgml::Contexto(format!(
                "el prompt tiene {tokens_prompt} tokens y el contexto es {}",
                opciones.contexto
            )));
        }

        let mut lote = LlamaBatch::new(del_prompt.len().max(1), 1);
        let ultimo = del_prompt.len() - 1;
        for (i, token) in del_prompt.iter().enumerate() {
            let pos = i32::try_from(i).map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            lote.add(*token, pos, &[0], i == ultimo)
                .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        }
        let inicio = Instant::now();
        ctx.decode(&mut lote)
            .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        let ms_prompt = inicio.elapsed().as_secs_f64() * 1000.0;

        let mut muestreador = LlamaSampler::greedy();
        let mut generados: Vec<LlamaToken> = Vec::new();
        let mut pos = i32::try_from(del_prompt.len())
            .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
        let inicio = Instant::now();
        let mut indice = lote.n_tokens() - 1;
        while u32::try_from(generados.len()).unwrap_or(u32::MAX) < opciones.max_tokens {
            let token = muestreador.sample(&ctx, indice);
            if vocab.is_eog(token) {
                break;
            }
            generados.push(token);
            lote.clear();
            lote.add(token, pos, &[0], true)
                .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            ctx.decode(&mut lote)
                .map_err(|e| ErrorGgml::Decodificacion(e.to_string()))?;
            pos += 1;
            indice = 0;
        }
        let ms_generacion = inicio.elapsed().as_secs_f64() * 1000.0;

        let bytes = vocab.detokenize(&generados, false, false);
        Ok(Generacion {
            texto: String::from_utf8_lossy(&bytes).into_owned(),
            tokens: generados.iter().map(|t| t.0).collect(),
            tokens_prompt,
            ms_prompt,
            ms_generacion,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    const PROMPT: &str = "The three most important ideas in distributed computing are";

    /// Un solo Motor por proceso: llama.cpp no admite iniciar el backend dos veces.
    fn motor() -> &'static Motor {
        static MOTOR: OnceLock<Motor> = OnceLock::new();
        MOTOR.get_or_init(|| Motor::iniciar().expect("el motor debe iniciar"))
    }

    fn cargar_de_entorno() -> Modelo {
        let ruta = std::env::var("DEI_MODELO_PRUEBA")
            .expect("falta la variable DEI_MODELO_PRUEBA con la ruta del GGUF de OLMoE");
        motor()
            .cargar_modelo(Path::new(&ruta))
            .expect("el modelo debe cargar")
    }

    #[test]
    fn el_motor_inicia_y_reporta_info() {
        assert!(!motor().info_sistema().trim().is_empty());
    }

    #[test]
    fn cargar_ruta_inexistente_devuelve_error() {
        let r = motor().cargar_modelo(Path::new("no/existe.gguf"));
        assert!(matches!(r, Err(ErrorGgml::Carga(_))));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn info_de_olmoe() {
        let info = cargar_de_entorno().info();
        assert_eq!(info.arquitectura, "olmoe");
        assert_eq!(info.capas, 16);
        assert_eq!(info.expertos, Some(64));
        assert_eq!(info.expertos_usados, Some(8));
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn generacion_determinista() {
        let modelo = cargar_de_entorno();
        let opciones = OpcionesGeneracion {
            max_tokens: 32,
            ..OpcionesGeneracion::default()
        };
        let a = modelo.generar(motor(), PROMPT, &opciones).unwrap();
        let b = modelo.generar(motor(), PROMPT, &opciones).unwrap();
        assert_eq!(a.tokens, b.tokens);
    }

    #[test]
    #[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
    fn genera_texto_no_vacio() {
        let modelo = cargar_de_entorno();
        let g = modelo
            .generar(motor(), PROMPT, &OpcionesGeneracion::default())
            .unwrap();
        assert!(!g.tokens.is_empty());
        assert!(!g.texto.trim().is_empty());
    }
}
