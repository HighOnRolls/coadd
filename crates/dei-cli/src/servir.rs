// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red servir` (T1.6): el coordinador de `dei red generar` que queda escuchando pedidos
//! HTTP con formato compatible con la API de OpenAI (ver `api.rs`).
//!
//! Los nodos se conectan una sola vez al arrancar; cada pedido abre una sesion nueva
//! (contexto KV limpio en el primer bloque y en los nodos) y la cierra al terminar.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dei_ggml::{ErrorGgml, Modelo, Motor, TablaEmbedding};
use dei_red::mensajes::Muestreo;
use dei_red::transporte::cargar_o_crear_clave;
use dei_red::{Conexion, Red};
use tokio::sync::{Semaphore, mpsc};

use crate::api::{self, ErrorApi, Estado, Evento, FiltroStop, Trabajo, Utf8Parcial};
use crate::generar::{
    Coordinador, LOTE_PREFILL, abrir_sesiones, cerrar_sesiones, conectar_nodos, id_de_sesion,
};
use crate::plan::Plan;

pub struct Opciones {
    pub plan: PathBuf,
    pub escuchar: SocketAddr,
    pub permitir_red: bool,
    pub formato: String,
    pub clave: PathBuf,
    pub hilos: u32,
    pub precargar: bool,
}

/// Todo lo que vive entre pedidos (no cruza hilos: llama.cpp corre en el hilo del trabajador).
struct Servidor<'m> {
    motor: &'m Motor,
    entero: &'m Modelo,
    primero: &'m Modelo,
    tabla: Option<TablaEmbedding>,
    /// Conexion con el primer nodo (`None` solo mientras la usa un pedido).
    primera: Option<Conexion>,
    resto: Vec<Conexion>,
    contexto_max: u32,
    hilos: u32,
    formato: String,
    n_embd: u32,
}

impl Servidor<'_> {
    /// Atiende un pedido. Devuelve el evento final; los trozos de texto salen por `eventos`.
    async fn atender(&mut self, t: &Trabajo) -> Result<(), ErrorApi> {
        let p = &t.pedido;
        let texto = self.entero.plantilla_chat(&p.mensajes).map_err(|e| match e {
            ErrorGgml::SinPlantilla => ErrorApi::pedido_invalido(
                "el modelo no trae plantilla de chat (tokenizer.chat_template): no se puede armar el prompt",
            ),
            otro => ErrorApi::interno(otro.to_string()),
        })?;
        let prompt = self.entero.tokenizar_chat(&texto);
        if prompt.is_empty() {
            return Err(ErrorApi::pedido_invalido("el prompt no tiene tokens"));
        }
        let n_prompt = u32::try_from(prompt.len()).unwrap_or(u32::MAX);
        if n_prompt >= self.contexto_max {
            return Err(ErrorApi {
                estado: 400,
                tipo: "context_length_exceeded",
                mensaje: format!(
                    "el prompt tiene {n_prompt} tokens y el contexto maximo del plan es {}",
                    self.contexto_max
                ),
            });
        }
        // Se recorta a lo que entra en el contexto; si se llega al tope, finish_reason = length.
        let max_tokens = p.max_tokens.min(self.contexto_max - n_prompt);

        let sesion = id_de_sesion();
        let semilla = p
            .semilla
            .unwrap_or_else(|| u64::from_le_bytes(sesion[..8].try_into().unwrap_or([0; 8])));
        let muestreo = (p.temperatura > 0.0).then_some(Muestreo {
            temperatura: p.temperatura,
            top_p: p.top_p,
            top_k: 40,
            semilla,
        });

        let (Some(tabla), Some(primera)) = (self.tabla.take(), self.primera.take()) else {
            return Err(ErrorApi::interno(
                "el servidor quedo sin conexion tras un error anterior: reinicialo",
            ));
        };
        // Las sesiones se abren en todos los nodos antes de tocar el primer bloque.
        let abierto = {
            let mut tmp = vec![primera];
            tmp.append(&mut self.resto);
            let r = abrir_sesiones(&mut tmp, &sesion, muestreo).await;
            let primera = tmp.remove(0);
            self.resto = tmp;
            (r, primera)
        };
        let (r, primera) = abierto;
        if let Err(e) = r {
            self.primera = Some(primera);
            self.tabla = Some(tabla);
            return Err(ErrorApi::interno(e));
        }
        let bloque =
            match self
                .primero
                .abrir_bloque(self.motor, self.contexto_max, self.hilos, false)
            {
                Ok(b) => b,
                Err(e) => {
                    self.primera = Some(primera);
                    self.tabla = Some(tabla);
                    return Err(ErrorApi::interno(e.to_string()));
                }
            };
        let mut coord = Coordinador {
            tabla,
            bloque,
            conn: primera,
            sesion: sesion.clone(),
            formato: self.formato.clone(),
            dim: self.n_embd,
            paso: 0,
            ms_local: Vec::new(),
        };
        let r = self
            .generar(&mut coord, t, &prompt, max_tokens, n_prompt)
            .await;
        // Se cierra siempre, haya salido bien o no.
        let Coordinador { tabla, conn, .. } = coord;
        let mut tmp = vec![conn];
        tmp.append(&mut self.resto);
        cerrar_sesiones(&mut tmp, &sesion).await;
        self.primera = Some(tmp.remove(0));
        self.resto = tmp;
        self.tabla = Some(tabla);
        r
    }

    async fn generar(
        &self,
        coord: &mut Coordinador<'_>,
        t: &Trabajo,
        prompt: &[i32],
        max_tokens: u32,
        n_prompt: u32,
    ) -> Result<(), ErrorApi> {
        let interno = |e: String| ErrorApi::interno(e);
        let mut pos = 0u32;
        let mut actual = 0u32;
        let lotes: Vec<&[i32]> = prompt.chunks(LOTE_PREFILL).collect();
        for (i, lote) in lotes.iter().enumerate() {
            let fin = i + 1 == lotes.len();
            if let Some(tok) = coord.avanzar(lote, pos, fin).await.map_err(interno)? {
                actual = tok;
            }
            pos += u32::try_from(lote.len()).unwrap_or(u32::MAX);
        }

        let mut utf8 = Utf8Parcial::default();
        let mut filtro = FiltroStop::nuevo(t.pedido.stop.clone());
        let mut generados = 0u32;
        let mut cortado = false;
        let razon = loop {
            let id = i32::try_from(actual).map_err(|e| interno(e.to_string()))?;
            if self.entero.es_fin_de_generacion(id) {
                break "stop";
            }
            generados += 1;
            let (emitir, corto) = filtro.empujar(&utf8.empujar(&self.entero.bytes_de_token(id)));
            // Si el cliente se fue, nadie escucha: se corta sin seguir calculando.
            if !emitir.is_empty() && t.eventos.send(Evento::Texto(emitir)).is_err() {
                return Ok(());
            }
            if corto {
                cortado = true;
                break "stop";
            }
            if generados >= max_tokens {
                break "length";
            }
            actual = coord
                .avanzar(&[id], pos, true)
                .await
                .map_err(interno)?
                .ok_or_else(|| interno("el ultimo paso no devolvio token".into()))?;
            pos += 1;
        };
        // Sin stop encontrado: se sueltan los bytes sueltos y lo retenido como posible stop.
        if !cortado {
            let (mut cola, _) = filtro.empujar(&utf8.terminar());
            cola.push_str(&filtro.terminar());
            if !cola.is_empty() {
                let _ = t.eventos.send(Evento::Texto(cola));
            }
        }
        let _ = t.eventos.send(Evento::Fin {
            razon,
            n_prompt,
            n_generados: generados,
        });
        Ok(())
    }
}

fn nombre_modelo(plan: &Path) -> String {
    plan.file_stem()
        .map_or_else(|| "dei".into(), |n| n.to_string_lossy().into_owned())
}

pub fn ejecutar(motor: &Motor, o: &Opciones) -> Result<(), String> {
    if o.formato != "f32" && o.formato != "f16" {
        return Err(format!("--formato {:?}: solo f32 o f16", o.formato));
    }
    if !o.escuchar.ip().is_loopback() {
        if !o.permitir_red {
            return Err(format!(
                "{} no es una direccion local: DEI no tiene autenticacion y cualquiera que llegue \
                 a ese puerto usaria tu equipo. Si de verdad queres abrirlo, agrega --permitir-red",
                o.escuchar
            ));
        }
        eprintln!(
            "AVISO: escuchando en {}, accesible desde otros equipos y SIN autenticacion.",
            o.escuchar
        );
    }
    let plan = Plan::leer(&o.plan)?;
    let hilos = crate::hilos_efectivos(o.hilos);
    let entero = motor
        .cargar_vocabulario(&plan.modelo)
        .map_err(|e| e.to_string())?;
    let info = entero.info();
    let ultima = plan.nodos.last().map_or(0, |n| n.hasta);
    if ultima + 1 != info.capas {
        return Err(format!(
            "el plan llega hasta la capa {ultima} y el modelo tiene {} capas",
            info.capas
        ));
    }
    if matches!(
        entero.plantilla_chat(&[("user".into(), "hola".into())]),
        Err(ErrorGgml::SinPlantilla)
    ) {
        eprintln!(
            "AVISO: el modelo no trae plantilla de chat; /v1/chat/completions va a responder error."
        );
    }
    let tabla = TablaEmbedding::abrir(&plan.modelo).map_err(|e| e.to_string())?;
    let primero = motor
        .cargar_modelo_con(&plan.primer_bloque.ruta, o.precargar)
        .map_err(|e| e.to_string())?;
    if primero.info().capas != plan.primer_bloque.hasta + 1 {
        return Err("el primer bloque no tiene las capas que dice el plan".into());
    }
    let modelo_id = nombre_modelo(&plan.modelo);

    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(&o.clave).map_err(|e| e.to_string())?;
        let red = Red::iniciar(clave, false).map_err(|e| e.to_string())?;
        let mut conns = conectar_nodos(&red, &plan).await?;
        let listener = tokio::net::TcpListener::bind(o.escuchar)
            .await
            .map_err(|e| format!("no se pudo escuchar en {}: {e}", o.escuchar))?;
        let (tx, mut rx) = mpsc::channel::<Trabajo>(1);
        let estado = Estado {
            trabajos: tx,
            libre: Arc::new(Semaphore::new(1)),
            modelo: modelo_id.clone().into(),
        };
        let http = tokio::spawn(axum::serve(listener, api::router(estado)).into_future());
        // Linea que esperan los scripts y las pruebas, igual que `dei nodo`.
        eprintln!(
            "sirviendo {modelo_id} en http://{}/v1 (un pedido a la vez; Ctrl+C para terminar)",
            o.escuchar
        );
        let mut srv = Servidor {
            motor,
            entero: &entero,
            primero: &primero,
            tabla: Some(tabla),
            primera: Some(conns.remove(0)),
            resto: conns,
            contexto_max: plan.contexto_max,
            hilos,
            formato: o.formato.clone(),
            n_embd: info.n_embd,
        };
        loop {
            tokio::select! {
                trabajo = rx.recv() => {
                    let Some(trabajo) = trabajo else { break };
                    if let Err(e) = srv.atender(&trabajo).await {
                        eprintln!("pedido {} con error: {}", trabajo.id, e.mensaje);
                        let _ = trabajo.eventos.send(Evento::Error(e));
                    } else {
                        eprintln!("pedido {} atendido", trabajo.id);
                    }
                }
                _ = tokio::signal::ctrl_c() => break,
            }
        }
        http.abort();
        Ok(())
    })
}
