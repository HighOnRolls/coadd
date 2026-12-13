// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red`: comandos de la capa de red (T1.2).

use std::path::PathBuf;

use clap::Subcommand;
use dei_red::Red;
use dei_red::eco;
use dei_red::transporte::cargar_o_crear_clave;

#[derive(Subcommand)]
pub enum AccionRed {
    /// Prueba de eco entre dos procesos: uno escucha, el otro manda activaciones al azar.
    Eco {
        /// Multiaddr donde escuchar (por ejemplo /ip4/127.0.0.1/tcp/4001).
        #[arg(
            long,
            conflicts_with = "conectar",
            required_unless_present = "conectar"
        )]
        escuchar: Option<String>,
        /// Multiaddr del nodo que escucha.
        #[arg(long)]
        conectar: Option<String>,
        /// Archivo de la identidad Ed25519 (se crea si no existe).
        #[arg(long)]
        clave: PathBuf,
        #[arg(long, default_value_t = 100)]
        pasos: u32,
        #[arg(long, default_value_t = 2048)]
        dim: u32,
        #[arg(long, default_value_t = 1)]
        semilla: u64,
        /// Descubrimiento por mDNS ademas de la direccion fija.
        #[arg(long)]
        mdns: bool,
    },
    /// Genera texto repartiendo el modelo entre este proceso (primer bloque) y los nodos del plan.
    Generar(ArgsGenerar),
    /// Igual que `generar` pero queda escuchando pedidos HTTP compatibles con la API de OpenAI (T1.6).
    Servir(Box<ArgsServir>),
    /// El anfitrion arma la red con un solo comando: claves, manifiesto, relay, invitacion y coordinador (T3.12).
    Crear(crate::crear::ArgsCrear),
    /// Crea una clave de red privada (32 bytes al azar, formato pnet de libp2p) para `--clave-red` (T3.1).
    GenerarClave {
        /// Archivo donde guardarla; no pisa uno existente.
        #[arg(long)]
        salida: PathBuf,
    },
}

#[derive(clap::Args)]
pub struct ArgsServir {
    /// Plan TOML (el mismo de `generar`). Sin plan, `--automatico` reparte el modelo entre los
    /// nodos que se presenten.
    #[arg(
        long,
        required_unless_present = "automatico",
        conflicts_with = "automatico"
    )]
    plan: Option<PathBuf>,
    /// Asignacion automatica (T3.6): espera a los nodos que hicieron `dei unirme`, corre las reglas
    /// de `planificar` y les dice que capas llevar. Pide --modelo, --manifiesto, --url-modelo y --relay.
    #[arg(
        long,
        requires_all = ["modelo", "manifiesto", "url_modelo", "relay"]
    )]
    automatico: bool,
    /// GGUF entero (tokenizador, tabla de embedding y tamanos de capa para el reparto).
    #[arg(long)]
    modelo: Option<PathBuf>,
    /// Manifiesto de la red (el de la invitacion).
    #[arg(long)]
    manifiesto: Option<PathBuf>,
    /// URL del GGUF entero, la de la invitacion (el servidor tiene que aceptar `Range`).
    #[arg(long)]
    url_modelo: Option<String>,
    /// Relay (multiaddr con /p2p/<id>) donde el coordinador reserva su lugar; se puede repetir (T3.19).
    #[arg(long)]
    relay: Vec<String>,
    /// R1: cuales de los `--relay` son abiertos (sin clave de red; el compartido de Coadd ya viene compilado).
    #[arg(long)]
    relay_abierto: Vec<String>,
    /// Carpeta de datos del coordinador (bloques, equipo.json).
    #[arg(long)]
    carpeta: Option<PathBuf>,
    /// Tope de RAM (GB) que este equipo presta: limita el proceso (T3.5) y entra al reparto.
    #[arg(long)]
    tope_ram_gb: Option<f64>,
    /// Con --automatico: arrancar el reparto apenas se presenten `n` nodos.
    #[arg(long)]
    nodos: Option<usize>,
    /// Con --automatico: cortar la espera de nodos a los `n` segundos. Sin esto se espera sin
    /// limite de tiempo, hasta que la RAM utilizable sumada alcance para el modelo.
    #[arg(long)]
    espera_nodos_s: Option<u64>,
    /// Con --automatico: segundos que se espera a que cada nodo baje su bloque.
    #[arg(long, default_value_t = 1800)]
    espera_bloques_s: u64,
    /// Direccion HTTP donde escuchar. Solo local por defecto.
    #[arg(long, default_value = "127.0.0.1:8080")]
    escuchar: std::net::SocketAddr,
    /// Permite escuchar en una direccion que no es local (no hay autenticacion).
    #[arg(long)]
    permitir_red: bool,
    /// Formato de las activaciones por la red: f32 o f16.
    #[arg(long, default_value = "f32")]
    formato: String,
    /// Archivo de la identidad Ed25519 de este proceso (se crea si no existe).
    #[arg(long)]
    clave: PathBuf,
    /// 0 = nucleos fisicos del equipo.
    #[arg(long, default_value_t = 0)]
    hilos: u32,
    /// Usa mmap en vez de cargar el primer bloque entero en RAM.
    #[arg(long)]
    mmap: bool,
    /// Sin repack de pesos de llama.cpp: los expertos quedan en mmap (modelos mayores que la RAM, T1.31).
    #[arg(long)]
    pub sin_repack: bool,
    /// Flash attention del contexto: auto (el de llama.cpp), on u off (T1.38b).
    #[arg(long, default_value = "auto")]
    pub flash_attn: dei_ggml::PoliticaFlash,
    /// Prefetch del mapeo del bloque: auto (no si el bloque no entra en la memoria libre menos 2 GB
    /// o pasa el tope), si o no (T3.11).
    #[arg(long, default_value = "auto")]
    pub prefetch: dei_ggml::prefetch::ModoPrefetch,
    /// Segundos maximos que `servir` insiste en reconectar con un nodo caido antes de responder 503.
    #[arg(long, default_value_t = 15.0)]
    reconexion_s: f64,
    /// Deja el pensamiento encendido por defecto en modelos con bloque <think> (Qwen3). Un pedido
    /// lo cambia con `chat_template_kwargs.enable_thinking`.
    #[arg(long)]
    pensar: bool,
    /// Tokens de respuesta si el pedido no trae `max_tokens`.
    #[arg(long, default_value_t = crate::api::MAX_TOKENS_POR_DEFECTO)]
    max_tokens_defecto: u32,
    /// Tope de `max_tokens` por pedido de otro miembro (T3.17); uno mayor se acota a este valor (K3a).
    #[arg(long, default_value_t = crate::api::TOPE_TOKENS_POR_DEFECTO)]
    tope_tokens: u32,
    /// Tope del largo del prompt, en tokens, de un pedido de otro miembro (T3.17).
    #[arg(long, default_value_t = crate::api::TOPE_PROMPT_POR_DEFECTO)]
    tope_prompt: u32,
    /// Archivo de texto con un mensaje de sistema fijo, que se antepone si el pedido no trae uno.
    #[arg(long)]
    sistema: Option<PathBuf>,
    /// Tokens de calentamiento al arrancar y tras reiniciarse un nodo (0 = apagado). Los pedidos
    /// y `/health` dan 503 mientras tanto.
    #[arg(long, default_value_t = 64)]
    calentar: u32,
    /// SOLO PARA PRUEBAS: sin conexion directa ni DCUtR; todo por /p2p-circuit (T1.28).
    #[arg(long)]
    solo_relay: bool,
    /// Puerto TCP donde escucha para conexiones directas de los nodos (T3.18); 0 = elegir uno.
    /// Si esta ocupado prueba los 3 siguientes (4176 -> 4177..=4179, T3.19).
    #[arg(long, default_value_t = 4176)]
    puerto_directo: u16,
    /// SOLO PARA PRUEBAS (T3.18): no marca directo por LAN (queda DCUtR).
    #[arg(long)]
    sin_lan_directa: bool,
    /// Segundos sin latido tras los que un nodo mudo se declara caido (T2.3).
    #[arg(long, default_value_t = 10)]
    espera_caida: u64,
    /// CSV donde se agrega una fila por cada paso a un respaldo (T2.4).
    #[arg(long)]
    registro_caidas: Option<PathBuf>,
    /// Segundos que `servir` reintenta el sondeo de un nodo del plan principal que no contesta,
    /// antes de quedarse en el respaldo (T2.7b).
    #[arg(long, default_value_t = 5.0)]
    espera_vuelta: f64,
    /// Archivo con la clave de la API: sin ella, `/v1/*` da 401 (T3.1). Tambien `DEI_CLAVE_API_ARCHIVO`.
    #[arg(long, env = "DEI_CLAVE_API_ARCHIVO")]
    clave_api: Option<PathBuf>,
    /// Archivo con la clave de red privada (`dei red generar-clave`): solo entra quien la tiene (T3.1).
    #[arg(long)]
    clave_red: Option<PathBuf>,
}

impl ArgsServir {
    pub fn into_opciones(self) -> Result<crate::servir::Opciones, String> {
        let abiertos = self
            .relay_abierto
            .iter()
            .map(|t| {
                crate::invitacion::parsear_relay(t.trim())
                    .map_err(|e| format!("--relay-abierto: {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        dei_red::transporte::fijar_relays_abiertos(&abiertos);
        let sistema = match &self.sistema {
            Some(ruta) => Some(
                std::fs::read_to_string(ruta)
                    .map_err(|e| format!("--sistema {}: {e}", ruta.display()))?
                    .trim()
                    .to_string(),
            ),
            None => None,
        };
        let tope_ram_gb = if self.automatico {
            let carpeta = crate::invitacion::carpeta_datos(self.carpeta.as_deref())?;
            crate::app::tope_con_log(self.tope_ram_gb, &carpeta)
        } else {
            self.tope_ram_gb
        };
        let automatico = if self.automatico {
            let falta = |c: &str| format!("--automatico necesita {c}");
            Some(crate::automatico::OpcionesCoord {
                relays: if self.relay.is_empty() {
                    return Err(falta("--relay"));
                } else {
                    self.relay
                },
                nodos: self.nodos,
                espera_nodos: self.espera_nodos_s.map(std::time::Duration::from_secs),
                espera_bloques: std::time::Duration::from_secs(self.espera_bloques_s),
                manifiesto: self.manifiesto.ok_or_else(|| falta("--manifiesto"))?,
                url: self.url_modelo.ok_or_else(|| falta("--url-modelo"))?,
                modelo: self.modelo.ok_or_else(|| falta("--modelo"))?,
                carpeta: crate::invitacion::carpeta_datos(self.carpeta.as_deref())?,
                tope_ram_gb,
                contexto_max: self.tope_prompt.saturating_add(self.tope_tokens),
            })
        } else {
            None
        };
        Ok(crate::servir::Opciones {
            plan: self.plan,
            automatico,
            escuchar: self.escuchar,
            permitir_red: self.permitir_red,
            formato: self.formato,
            clave: self.clave,
            hilos: self.hilos,
            precargar: !self.mmap,
            reconexion_s: self.reconexion_s,
            pensar: self.pensar,
            max_tokens_defecto: self.max_tokens_defecto,
            topes: crate::api::Topes {
                max_tokens: self.tope_tokens,
                max_prompt: self.tope_prompt,
            },
            sistema,
            calentar: self.calentar,
            solo_relay: self.solo_relay,
            puerto_directo: self.puerto_directo,
            sin_lan_directa: self.sin_lan_directa,
            espera_caida_s: self.espera_caida,
            registro_caidas: self.registro_caidas,
            espera_vuelta_s: self.espera_vuelta,
            clave_api: self.clave_api,
            clave_red: self.clave_red,
            tope_ram_gb,
        })
    }
}

#[derive(clap::Args)]
pub struct ArgsGenerar {
    /// Plan TOML: GGUF entero, primer bloque local y nodos (ver `plan.rs`).
    #[arg(long)]
    plan: PathBuf,
    #[arg(long)]
    prompt: String,
    /// Tokens a generar (el primero sale del prefill; hay `tokens - 1` decodes).
    #[arg(long, default_value_t = 32)]
    tokens: u32,
    /// Formato de las activaciones por la red: f32 o f16.
    #[arg(long, default_value = "f32")]
    formato: String,
    /// Archivo de la identidad Ed25519 de este proceso (se crea si no existe).
    #[arg(long)]
    clave: PathBuf,
    /// 0 = nucleos fisicos del equipo.
    #[arg(long, default_value_t = 0)]
    hilos: u32,
    /// 0 = greedy.
    #[arg(long, default_value_t = 0.0)]
    temperatura: f32,
    #[arg(long, default_value_t = 40)]
    top_k: u32,
    #[arg(long, default_value_t = 0.95)]
    top_p: f32,
    #[arg(long, default_value_t = 1)]
    semilla: u64,
    /// Usa mmap en vez de cargar el primer bloque entero en RAM (solo para medir, T1.3c).
    #[arg(long)]
    mmap: bool,
    /// Sin repack de pesos de llama.cpp: los expertos quedan en mmap (modelos mayores que la RAM, T1.31).
    #[arg(long)]
    pub sin_repack: bool,
    /// Flash attention del contexto: auto (el de llama.cpp), on u off (T1.38b).
    #[arg(long, default_value = "auto")]
    pub flash_attn: dei_ggml::PoliticaFlash,
    /// El prompt ya trae los marcadores de la plantilla de chat: leerlos como tokens especiales.
    #[arg(long)]
    especiales: bool,
    /// Generaciones seguidas en el mismo proceso (el bloque se carga una sola vez).
    #[arg(long, default_value_t = 1)]
    repeticiones: u32,
    /// SOLO PARA PRUEBAS: sin conexion directa ni DCUtR; todo por /p2p-circuit (T1.28).
    #[arg(long)]
    solo_relay: bool,
    /// Segundos sin latido tras los que un nodo mudo se declara caido (T2.3).
    #[arg(long, default_value_t = 10)]
    espera_caida: u64,
    /// CSV donde se agrega una fila por cada paso a un respaldo (T2.4).
    #[arg(long)]
    registro_caidas: Option<PathBuf>,
    /// Archivo con la clave de red privada (`dei red generar-clave`) (T3.1).
    #[arg(long)]
    clave_red: Option<PathBuf>,
}

impl ArgsGenerar {
    pub fn into_opciones(self) -> crate::generar::Opciones {
        crate::generar::Opciones {
            plan: self.plan,
            prompt: self.prompt,
            tokens: self.tokens,
            formato: self.formato,
            clave: self.clave,
            hilos: self.hilos,
            temperatura: self.temperatura,
            top_k: self.top_k,
            top_p: self.top_p,
            semilla: self.semilla,
            precargar: !self.mmap,
            especiales: self.especiales,
            repeticiones: self.repeticiones,
            solo_relay: self.solo_relay,
            espera_caida_s: self.espera_caida,
            registro_caidas: self.registro_caidas,
            clave_red: self.clave_red,
        }
    }
}

pub fn ejecutar(accion: AccionRed) -> Result<(), String> {
    if let AccionRed::GenerarClave { salida } = &accion {
        let bytes: [u8; 32] = rand::random();
        dei_red::transporte::guardar_clave_red(salida, bytes).map_err(|e| e.to_string())?;
        println!("clave de red guardada en {}", salida.display());
        return Ok(());
    }
    let AccionRed::Eco {
        escuchar,
        conectar,
        clave,
        pasos,
        dim,
        semilla,
        mdns,
    } = accion
    else {
        return Err("`red generar`, `red servir` y `red crear` se atienden en main".into());
    };
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let clave = cargar_o_crear_clave(&clave).map_err(|e| e.to_string())?;
        let red = Red::iniciar(clave, mdns).map_err(|e| e.to_string())?;
        if let Some(dir) = escuchar {
            let real = red
                .escuchar(
                    dir.parse()
                        .map_err(|e| format!("multiaddr invalida: {e}"))?,
                )
                .await
                .map_err(|e| e.to_string())?;
            eprintln!("escuchando en {real}/p2p/{}", red.peer_id);
            let entrantes = red.aceptar().map_err(|e| e.to_string())?;
            tokio::select! {
                _ = eco::servir(entrantes) => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        } else if let Some(dir) = conectar {
            let peer = red
                .conectar(
                    dir.parse()
                        .map_err(|e| format!("multiaddr invalida: {e}"))?,
                )
                .await
                .map_err(|e| e.to_string())?;
            let informe = eco::cliente(&red, peer, pasos, dim, semilla)
                .await
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())?
            );
        }
        Ok(())
    })
}
