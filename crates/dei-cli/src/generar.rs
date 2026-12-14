// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red generar`: coordinador + terminal en un proceso. Corre el primer bloque de capas
//! (sin cabeza, con el embedding en Rust) y manda las activaciones por la red al resto del plan.

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use dei_ggml::{EntradaBloque, Motor, SesionBloque, TablaEmbedding};
use dei_red::datos::a_bytes;
use dei_red::eco::percentil;
use dei_red::mensajes::{
    AbrirSesion, Activaciones, AsignarBloque, CerrarSesion, Hola, Mensaje, Muestreo,
};
use dei_red::transporte::cargar_o_crear_clave;
use dei_red::{Conexion, Red};
use serde_json::json;

use crate::plan::{NodoPlan, Plan};
use crate::respaldo::{Recuperador, armar_entrada};

/// Tokens maximos por lote de prefill (PROTOCOLO seccion 5.4).
pub(crate) const LOTE_PREFILL: usize = 512;

pub struct Opciones {
    pub plan: PathBuf,
    pub prompt: String,
    pub tokens: u32,
    pub formato: String,
    pub clave: PathBuf,
    pub hilos: u32,
    pub temperatura: f32,
    pub top_k: u32,
    pub top_p: f32,
    pub semilla: u64,
    pub precargar: bool,
    /// El prompt ya viene armado con la plantilla de chat: se leen los marcadores como tokens
    /// especiales (igual que `dei red servir`).
    pub especiales: bool,
    /// Generaciones seguidas en el mismo proceso: el bloque se carga una vez (T1.18).
    pub repeticiones: u32,
    pub solo_relay: bool,
    pub espera_caida_s: u64,
    /// CSV de pasos al respaldo (T2.4).
    pub registro_caidas: Option<PathBuf>,
    /// T3.1: clave de red privada (pnet).
    pub clave_red: Option<PathBuf>,
}

/// 16 bytes que no se repiten entre corridas (hora + proceso, mezclados con SplitMix64).
pub(crate) fn id_de_sesion() -> Vec<u8> {
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut s = ns ^ (u64::from(std::process::id()) << 32);
    let mut siguiente = || {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let (a, b) = (siguiente(), siguiente());
    [a.to_le_bytes(), b.to_le_bytes()].concat()
}

/// Siguiente mensaje del nodo; un `error` remoto o un cierre son `Err`.
pub(crate) async fn esperar(c: &mut Conexion, de: &str) -> Result<Mensaje, String> {
    match c.recibir().await.map_err(|e| format!("{de}: {e}"))? {
        Some(Mensaje::Error(e)) => Err(format!("{de} respondio error {}: {}", e.codigo, e.detalle)),
        Some(m) => Ok(m),
        None => Err(format!("{de} cerro la conexion")),
    }
}

/// Primer bloque local + stream hacia el primer nodo remoto.
pub(crate) struct Coordinador<'m> {
    pub(crate) tabla: TablaEmbedding,
    /// `None` solo mientras se cambia de bloque (T2.5: el viejo se suelta antes de cargar el nuevo).
    pub(crate) bloque: Option<SesionBloque<'m>>,
    /// `None` solo con el modelo entero en el coordinador (R3): no hay nodo al que enviar.
    pub(crate) conn: Option<Conexion>,
    /// R3: con el modelo entero local, el token sale de los logits del propio bloque.
    pub(crate) local: Option<crate::muestreo::Muestreador>,
    pub(crate) sesion: Vec<u8>,
    pub(crate) formato: String,
    pub(crate) dim: u32,
    pub(crate) paso: u64,
    /// ms de calculo del primer bloque por paso (T1.4).
    pub(crate) ms_local: Vec<f64>,
}

impl Coordinador<'_> {
    /// Un paso: embedding + primer bloque + red. Con `ultimo` devuelve el token que sigue;
    /// si no (lote intermedio del prefill) no espera respuesta.
    pub(crate) async fn avanzar(
        &mut self,
        tokens: &[i32],
        pos: u32,
        ultimo: bool,
    ) -> Result<Option<u32>, String> {
        let emb = self.tabla.filas(tokens).map_err(|e| e.to_string())?;
        let t = Instant::now();
        let salida = self
            .bloque
            .as_mut()
            .ok_or("el coordinador no tiene bloque local")?
            .avanzar(EntradaBloque::Oculto(&emb), pos)
            .map_err(|e| e.to_string())?;
        self.ms_local.push(t.elapsed().as_secs_f64() * 1000.0);
        if let Some(m) = &mut self.local {
            self.paso += 1;
            return Ok(ultimo.then(|| m.elegir(&salida.logits)));
        }
        let datos = a_bytes(&salida.oculto, &self.formato).map_err(|e| e.to_string())?;
        let paso = self.paso;
        self.paso += 1;
        let conn = self
            .conn
            .as_mut()
            .ok_or("el coordinador no tiene conexion")?;
        conn.enviar(Mensaje::Activaciones(Activaciones {
            sesion: self.sesion.clone(),
            paso,
            posicion: pos,
            n_tokens: u32::try_from(tokens.len()).map_err(|e| e.to_string())?,
            dim: self.dim,
            formato: self.formato.clone(),
            datos,
            ultimo: (!ultimo).then_some(false),
        }))
        .await
        .map_err(|e| e.to_string())?;
        if !ultimo {
            return Ok(None);
        }
        match esperar(conn, "el primer nodo").await? {
            Mensaje::Token(t) if t.paso == paso && t.sesion == self.sesion => Ok(Some(t.id)),
            otro => Err(format!(
                "se esperaba el token del paso {paso}, llego {otro:?}"
            )),
        }
    }
}

/// "el nodo 1 (<multiaddr>, capas 8..=15)": como se nombra un nodo en los errores. Con `publico`
/// (la API escucha fuera de loopback, T1.7) no lleva la multiaddr ni la identidad: "el nodo 1 (capas 8..=15)".
pub(crate) fn nombre_nodo(plan: &Plan, i: usize, publico: bool) -> String {
    nombre_de(&plan.nodos, i, publico)
}

/// Igual que `nombre_nodo` para cualquier reparto (el principal o un respaldo, T2.4).
pub(crate) fn nombre_de(nodos: &[NodoPlan], i: usize, publico: bool) -> String {
    let n = &nodos[i];
    if publico {
        return format!("el nodo {i} (capas {}..={})", n.desde, n.hasta);
    }
    format!(
        "el nodo {i} ({}, capas {}..={})",
        n.multiaddr, n.desde, n.hasta
    )
}

/// `hola` del coordinador; tambien sirve de ping (el nodo siempre contesta con el suyo).
pub(crate) fn hola_coordinador() -> Mensaje {
    Mensaje::Hola(Hola {
        implementacion: format!("dei {}", env!("CARGO_PKG_VERSION")),
        roles: vec!["terminal".into(), "calculo".into()],
        ram_util_bytes: 0,
        perfil: None,
        modelos: vec![],
        latido_ms: 1000,
    })
}

/// Espera por direccion antes de pasar a la alternativa de otro relay (T3.19).
const ESPERA_POR_RELAY: std::time::Duration = std::time::Duration::from_secs(10);

/// Conecta con el nodo `i` del plan, le asigna su bloque y espera `bloque_listo`.
/// Si el nodo contesta con otra identidad que la del plan, es un error (no se acepta en silencio).
/// Devuelve la conexion y si el nodo cargo el bloque en esta conexion (`ms_carga` > 0: proceso nuevo).
pub(crate) async fn conectar_nodo(
    red: &Red,
    plan: &Plan,
    i: usize,
) -> Result<(Conexion, bool), String> {
    // T2.5: reusa la conexion viva (al volver al principal el nodo 0 sigue conectado).
    conectar_en(red, &plan.nodos, plan.contexto_max, i, true).await
}

/// `conectar_nodo` sobre una lista de nodos cualquiera (el reparto principal o un respaldo).
pub(crate) async fn conectar_en(
    red: &Red,
    nodos: &[NodoPlan],
    contexto_max: u32,
    i: usize,
    reusar: bool,
) -> Result<(Conexion, bool), String> {
    let n = &nodos[i];
    let (_, peer) = n.direccion()?;
    let de = nombre_de(nodos, i, false);
    // T2.4: con un nodo ya conectado (paso a un respaldo) no se vuelve a marcar: `conectar` falla.
    let viva = if reusar {
        tokio::time::timeout(std::time::Duration::from_secs(1), red.abrir(peer))
            .await
            .ok()
            .and_then(Result::ok)
    } else {
        None
    };
    let mut c = if let Some(c) = viva {
        eprintln!("{de}: conexion existente");
        c
    } else {
        // T3.19: se prueba cada direccion del nodo (una por relay); con alternativas, un relay
        // que no contesta en `ESPERA_POR_RELAY` deja pasar a la siguiente.
        let dirs = n.direcciones()?;
        let total = dirs.len();
        let mut ultimo = String::new();
        let mut conectado = None;
        for (k, dir) in dirs.into_iter().enumerate() {
            let por_relay = dir
                .iter()
                .any(|p| matches!(p, dei_red::multiaddr::Protocol::P2pCircuit));
            let t0 = std::time::Instant::now();
            // T3.15: tras un intento con conexion vieja (nodo reiniciado) se rehace la conexion en vez de marcar encima.
            let intento = red.reconectar(dir.clone());
            let r = if k + 1 < total {
                tokio::time::timeout(ESPERA_POR_RELAY, intento)
                    .await
                    .unwrap_or_else(|_| {
                        Err(dei_red::ErrorRed::Transporte(format!(
                            "sin respuesta en {} s",
                            ESPERA_POR_RELAY.as_secs()
                        )))
                    })
            } else {
                intento.await
            };
            match r {
                Ok(real) => {
                    conectado = Some((real, por_relay, t0.elapsed().as_secs_f64() * 1000.0));
                    break;
                }
                Err(e) => {
                    ultimo = format!("{de}: {e}");
                    if k + 1 < total {
                        eprintln!("{de}: {dir} fallo ({e}); pruebo la direccion siguiente");
                    }
                }
            }
        }
        let Some((real, por_relay, ms)) = conectado else {
            return Err(ultimo);
        };
        if real != peer {
            return Err(format!(
                "{de}: contesto otra identidad ({real}) que la del plan ({peer})"
            ));
        }
        if por_relay && red.solo_relay {
            eprintln!("{de}: conectado por relay (--solo-relay); circuito en {ms:.0} ms");
        } else if por_relay {
            // DCUtR corre solo apenas hay circuito; se le dan unos segundos antes de abrir el stream.
            let via = match red
                .esperar_directo(peer, std::time::Duration::from_secs(5))
                .await
            {
                Some(true) => "directo",
                Some(false) => "por relay (DCUtR fallo)",
                None => "por relay (DCUtR sin resultado)",
            };
            eprintln!("{de}: conectado {via}; circuito en {ms:.0} ms");
        } else {
            eprintln!("{de}: conectado directo en {ms:.0} ms");
        }
        red.abrir(peer).await.map_err(|e| format!("{de}: {e}"))?
    };
    c.enviar(hola_coordinador())
        .await
        .map_err(|e| e.to_string())?;
    match esperar(&mut c, &de).await? {
        Mensaje::Hola(_) => {}
        otro => return Err(format!("{de}: se esperaba hola, llego {otro:?}")),
    }
    let es_ultimo = i + 1 == nodos.len();
    c.enviar(Mensaje::AsignarBloque(AsignarBloque {
        modelo: n.modelo_ref(),
        desde: n.desde,
        hasta: n.hasta,
        embedding: false,
        salida: es_ultimo,
        siguiente: nodos.get(i + 1).map(|s| s.multiaddr.clone()),
        contexto_max,
        ruta: n.ruta.clone(),
    }))
    .await
    .map_err(|e| e.to_string())?;
    let mut enviado = 0u64;
    let reiniciado = loop {
        match esperar(&mut c, &de).await? {
            Mensaje::BloqueListo(b) => {
                eprintln!(
                    "{de}: capas {}..={} cargadas ({} bytes, {:.0} ms)",
                    b.desde, b.hasta, b.bytes_cargados, b.ms_carga
                );
                break b.ms_carga > 0.0;
            }
            // T1.11: el nodo no tiene el bloque y lo pide por trozos.
            Mensaje::PedirBloque(p) => {
                let origen = n
                    .origen
                    .as_deref()
                    .ok_or_else(|| format!("{de}: pide el bloque y el plan no tiene `origen`"))?;
                let r = crate::transferencia::responder_pedido(Path::new(origen), &n.sha256, &p);
                if let Mensaje::TrozoBloque(t) = &r {
                    enviado += t.datos.len() as u64;
                    if enviado > 0 && t.desde + t.datos.len() as u64 == t.total {
                        eprintln!(
                            "{de}: bloque entregado ({} bytes en esta conexion)",
                            enviado
                        );
                    }
                }
                c.enviar(r).await.map_err(|e| e.to_string())?;
            }
            otro => return Err(format!("{de}: se esperaba bloque_listo, llego {otro:?}")),
        }
    };
    Ok((c, reiniciado))
}

/// Conecta con cada nodo del plan en orden.
pub(crate) async fn conectar_nodos(red: &Red, plan: &Plan) -> Result<Vec<Conexion>, String> {
    let mut conns = Vec::new();
    for i in 0..plan.nodos.len() {
        conns.push(conectar_nodo(red, plan, i).await?.0);
    }
    Ok(conns)
}

/// Abre la sesion en cada nodo; el muestreo solo lo usa el ultimo (el que tiene la cabeza).
pub(crate) async fn abrir_sesiones(
    conns: &mut [Conexion],
    sesion: &[u8],
    muestreo: Option<Muestreo>,
) -> Result<(), String> {
    let n = conns.len();
    for (i, c) in conns.iter_mut().enumerate() {
        c.enviar(Mensaje::AbrirSesion(AbrirSesion {
            sesion: sesion.to_vec(),
            muestreo: if i + 1 == n { muestreo.clone() } else { None },
        }))
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Sin respuesta en el protocolo: se manda `cerrar_sesion` a cada nodo.
pub(crate) async fn cerrar_sesiones(conns: &mut [Conexion], sesion: &[u8]) {
    for c in conns {
        let _ = c
            .enviar(Mensaje::CerrarSesion(CerrarSesion {
                sesion: sesion.to_vec(),
            }))
            .await;
    }
}

pub fn ejecutar(motor: &Motor, o: &Opciones) -> Result<(), String> {
    if o.formato != "f32" && o.formato != "f16" {
        return Err(format!("--formato {:?}: solo f32 o f16", o.formato));
    }
    if o.tokens == 0 {
        return Err("--tokens tiene que ser al menos 1".into());
    }
    if o.repeticiones == 0 {
        return Err("--repeticiones tiene que ser al menos 1".into());
    }
    let plan = Plan::leer(&o.plan)?;
    let hilos = crate::hilos_efectivos(o.hilos);
    // Solo el vocabulario: cargar el modelo entero (con su repack) agotaria la RAM del coordinador.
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
    let prompt = if o.especiales {
        entero.tokenizar_chat(&o.prompt)
    } else {
        entero.tokenizar(&o.prompt)
    };
    if prompt.is_empty() {
        return Err("el prompt no tiene tokens".into());
    }
    if prompt.len() + o.tokens as usize > plan.contexto_max as usize {
        return Err(format!(
            "prompt ({}) + tokens ({}) superan contexto_max ({})",
            prompt.len(),
            o.tokens,
            plan.contexto_max
        ));
    }
    let tabla = TablaEmbedding::abrir(&plan.modelo).map_err(|e| e.to_string())?;
    let primero = motor
        .cargar_modelo_con(&plan.primer_bloque.ruta, o.precargar)
        .map_err(|e| e.to_string())?;
    if primero.info().capas != plan.primer_bloque.hasta + 1 {
        return Err("el primer bloque no tiene las capas que dice el plan".into());
    }
    let muestreo = (o.temperatura > 0.0).then_some(Muestreo {
        temperatura: o.temperatura,
        top_p: o.top_p,
        top_k: o.top_k,
        semilla: o.semilla,
    });

    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(&o.clave).map_err(|e| e.to_string())?;
        let clave_red = o
            .clave_red
            .as_deref()
            .map(|r| dei_red::transporte::cargar_clave_red(r).map_err(|e| e.to_string()))
            .transpose()?;
        let red = Red::iniciar_con(clave, false, None, o.solo_relay, clave_red)
            .map_err(|e| e.to_string())?;
        red.fijar_espera_caida(std::time::Duration::from_secs(o.espera_caida_s));
        let mut conns = conectar_nodos(&red, &plan).await?;
        let mut tabla = Some(tabla);
        let celda = std::cell::OnceCell::new();
        let mut rec = Recuperador {
            red: &red,
            plan: &plan,
            motor,
            principal: &primero,
            celda: &celda,
            hilos,
            precargar: o.precargar,
            muestreo: muestreo.clone(),
            registro: o.registro_caidas.clone(),
            usado: None,
            faltantes: String::new(),
        };
        for _ in 0..o.repeticiones {
        let sesion = id_de_sesion();
        abrir_sesiones(&mut conns, &sesion, muestreo.clone()).await?;
        let bloque = primero
            .abrir_bloque(motor, plan.contexto_max, hilos, false)
            .map_err(|e| e.to_string())?;
        let mut coord = Coordinador {
            tabla: tabla.take().ok_or("la tabla de embedding no volvio")?,
            bloque: Some(bloque),
            conn: Some(conns.remove(0)),
            local: None,
            sesion: sesion.clone(),
            formato: o.formato.clone(),
            dim: info.n_embd,
            paso: 0,
            ms_local: Vec::new(),
        };

        // Prefill por lotes; solo el ultimo devuelve token.
        let t0 = Instant::now();
        let mut pos = 0u32;
        let mut actual = rec.prefill(&mut coord, &mut conns, &prompt).await?;
        pos += u32::try_from(prompt.len()).map_err(|e| e.to_string())?;
        let ms_prefill = t0.elapsed().as_secs_f64() * 1000.0;

        let mut generados = vec![actual];
        let mut ms_token = Vec::new();
        for _ in 1..o.tokens {
            let t = Instant::now();
            let id = rec
                .decodificar(
                    &mut coord,
                    &mut conns,
                    i32::try_from(actual).map_err(|e| e.to_string())?,
                    pos,
                    || armar_entrada(&prompt, &generados),
                )
                .await?;
            ms_token.push(t.elapsed().as_secs_f64() * 1000.0);
            pos += 1;
            actual = id;
            generados.push(id);
        }

        // Sin respuesta en el protocolo: se manda `cerrar_sesion`; las conexiones se reusan.
        // Tras un paso al respaldo la sesion es otra.
        let coord_sesion = coord.sesion.clone();
        for c in coord.conn.iter_mut().chain(conns.iter_mut()) {
            let _ = c
                .enviar(Mensaje::CerrarSesion(CerrarSesion {
                    sesion: coord_sesion.clone(),
                }))
                .await;
        }
        let Coordinador {
            tabla: t, conn, ms_local, ..
        } = coord;
        tabla = Some(t);
        if let Some(c) = conn {
            conns.insert(0, c);
        }
        let recuperado = rec.usado.is_some();

        let texto: String = generados
            .iter()
            .map(|t| entero.texto_de_token(*t as i32))
            .collect();
        println!("{texto}");
        let total_ms: f64 = ms_token.iter().sum();
        let mut orden = ms_token.clone();
        orden.sort_by(f64::total_cmp);
        let resumen = json!({
            "tokens": generados,
            "n_prompt": prompt.len(),
            "formato": o.formato,
            "ms_prefill": ms_prefill,
            // `tokens - 1` decodes: el primer token sale del prefill.
            "tps_generacion": if total_ms > 0.0 { ms_token.len() as f64 / (total_ms / 1000.0) } else { 0.0 },
            "ms_token": { "mediana": percentil(&orden, 0.5), "p95": percentil(&orden, 0.95) },
            "ms_token_crudo": ms_token,
            // ms de calculo del primer bloque: uno por paso (el primero es el prefill).
            "ms_local_crudo": ms_local,
        });
        println!("{resumen}");
        if recuperado {
            // El nodo caido no vuelve en este proceso (reincorporacion: R3b): no hay plan al que volver.
            eprintln!("se paso a un respaldo: no se hacen las repeticiones que quedan");
            break;
        }
        }
        for c in &mut conns {
            let _ = c.cerrar().await;
        }
        Ok(())
    })
}
