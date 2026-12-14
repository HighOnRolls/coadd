// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use dei_cli::{
    PROMPT_POR_DEFECTO, analisis, app, bajar, bench, bloque, cargar, crear, equipo, estimador,
    generar, hilos_efectivos, iniciar_motor, iniciar_motor_repack, invitacion, manifiesto, nodo,
    planificar, red, referencia, relay, servir, simulador, trazar,
};

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use dei_ggml::{OpcionesGeneracion, PoliticaFlash};

#[derive(Parser)]
#[command(name = "dei", about = "DEI: inferencia distribuida de expertos")]
struct Cli {
    /// Muestra los logs de llama.cpp (por defecto se descartan).
    #[arg(long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum AccionEquipo {
    /// Imprime un JSON con nucleos, RAM, ancho de banda de memoria y, si se pasan, disco y techo.
    Medir {
        /// Archivo grande sobre el que medir el disco (lectura sin cache del sistema).
        #[arg(long)]
        archivo: Option<PathBuf>,
        /// GGUF del que calcular los bytes por token y el techo de tok/s.
        #[arg(long)]
        modelo: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum Comando {
    /// Imprime la info del sistema que reporta llama.cpp.
    Info,
    /// Verifica que un archivo sea GGUF y muestra su version.
    Verificar { ruta: PathBuf },
    /// Muestra los datos de arquitectura de un modelo GGUF.
    Modelo { ruta: PathBuf },
    /// Genera el JSON de referencia greedy (tokens, sha256 del modelo, CPU) y lo imprime.
    Referencia {
        ruta: PathBuf,
        /// De donde se bajo el modelo.
        #[arg(long)]
        origen: Option<String>,
        #[arg(long, default_value = PROMPT_POR_DEFECTO)]
        prompt: String,
        #[arg(long = "tokens", default_value_t = 64)]
        tokens: u32,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
    },
    /// Mide velocidad (pp512, tg128), RAM y tiempo de carga.
    Bench {
        ruta: PathBuf,
        #[arg(long, default_value_t = 3)]
        repeticiones: u32,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Imprime JSON en vez de tabla.
        #[arg(long)]
        json: bool,
    },
    /// Genera texto de forma determinista (greedy).
    Generar {
        ruta: PathBuf,
        #[arg(long, default_value = PROMPT_POR_DEFECTO)]
        prompt: String,
        #[arg(long = "tokens", default_value_t = 64)]
        tokens: u32,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Sin repack de pesos de llama.cpp: los expertos quedan en mmap (modelos mayores que la RAM, T1.31).
        #[arg(long)]
        sin_repack: bool,
        /// Flash attention del contexto: auto (el de llama.cpp), on u off (T1.38b).
        #[arg(long, default_value = "auto")]
        flash_attn: PoliticaFlash,
    },
    /// Mide el tiempo por capa y guarda que expertos elige el router en cada token.
    Trazar {
        ruta: PathBuf,
        /// JSON con los prompts (por defecto, docs/benchmarks/prompts-ruteo.json).
        #[arg(long)]
        prompts: Option<PathBuf>,
        /// Carpeta de las trazas .jsonl (se crea <salida>/<equipo>/). Por defecto, trazas/ en
        /// la raiz del repo.
        #[arg(long)]
        salida: Option<PathBuf>,
        /// Carpeta de los resumenes que se commitean. Por defecto, docs/benchmarks/ en la raiz
        /// del repo.
        #[arg(long)]
        docs: Option<PathBuf>,
        #[arg(long = "max-tokens", default_value_t = 128)]
        max_tokens: u32,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Sin repack de pesos: los expertos quedan en mmap (modelos mayores que la RAM).
        #[arg(long)]
        sin_repack: bool,
        /// Omite la medicion de sobrecarga y el sha256 final (modelos que no caben en RAM, E3a).
        #[arg(long)]
        sin_sobrecarga: bool,
    },
    /// Analiza las trazas de `trazar`: reutilizacion, popularidad y coactivacion de expertos.
    AnalizarRuteo {
        /// Carpeta con los .jsonl (por defecto, trazas/<equipo> en la raiz del repo).
        #[arg(long)]
        trazas: Option<PathBuf>,
        /// Carpeta de salida de ruteo-<equipo>.json y .md (por defecto, docs/benchmarks/).
        #[arg(long)]
        docs: Option<PathBuf>,
        /// Cantidad de expertos por capa; si no se da, sale de los datos (mayor id + 1).
        #[arg(long)]
        expertos: Option<usize>,
    },
    /// Conjunto de trabajo por conversacion, cobertura, etiquetas y localidad de expertos (E2).
    AnalizarConjunto {
        /// Carpeta con los .jsonl (por defecto, trazas/<equipo> en la raiz del repo).
        #[arg(long)]
        trazas: Option<PathBuf>,
        /// Carpeta de salida de conjunto-<equipo>.json y .md (por defecto, docs/benchmarks/).
        #[arg(long)]
        docs: Option<PathBuf>,
    },
    /// Bloques de capas contiguas (T1.1).
    Bloque {
        #[command(subcommand)]
        accion: AccionBloque,
    },
    /// Nodo de calculo: carga un bloque de capas y lo sirve por la red (T1.3).
    Nodo {
        /// Multiaddr donde escuchar (por ejemplo /ip4/127.0.0.1/tcp/4001). Opcional si hay --relay.
        #[arg(long, required_unless_present = "relay")]
        escuchar: Option<String>,
        /// Relay donde reservar un lugar (multiaddr con /p2p/<PeerId>): el nodo queda alcanzable por /p2p-circuit sin abrir puertos (T1.10).
        /// Se puede repetir (T3.19): reserva en todos los que respondan, probando en orden.
        #[arg(long)]
        relay: Vec<String>,
        /// Segundos que se espera a cada relay antes de pasar al siguiente (T3.19).
        #[arg(long, default_value_t = 5.0)]
        espera_conexion_relay_s: f64,
        /// Archivo de la identidad Ed25519 (se crea si no existe).
        #[arg(long)]
        clave: PathBuf,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Carpeta de bloques del nodo: ahi guarda (y verifica) el bloque que baja del
        /// coordinador cuando la asignacion no trae `ruta` (T1.11). Nunca borra bloques.
        #[arg(long)]
        bloques: Option<PathBuf>,
        /// Usa mmap en vez de cargar el bloque entero en RAM (solo para medir, T1.3c).
        #[arg(long)]
        mmap: bool,
        /// Verifica el bloque entero aunque ya haya un `.verificado` vigente (T2.2).
        #[arg(long)]
        verificar_siempre: bool,
        /// Sin repack de pesos de llama.cpp: los expertos quedan en mmap (modelos mayores que la RAM, T1.31).
        #[arg(long)]
        sin_repack: bool,
        /// Flash attention del contexto: auto (el de llama.cpp), on u off (T1.38b).
        #[arg(long, default_value = "auto")]
        flash_attn: PoliticaFlash,
        /// Prefetch del mapeo del bloque: auto (no si el bloque no entra en la memoria libre menos 2 GB
        /// o pasa el tope), si o no (T3.11).
        #[arg(long, default_value = "auto")]
        prefetch: dei_ggml::prefetch::ModoPrefetch,
        /// Prototipo T1.32: expertos por capa que el nodo lee del disco mientras espera el
        /// siguiente paso (los mas usados en los ultimos 16 tokens). 0 = apagado.
        #[arg(long, default_value_t = 0)]
        prefetch_expertos: usize,
        /// E3c: al ver el top-k del router, pide al sistema leer de una vez los expertos elegidos
        /// de esa capa (franjas grandes en paralelo). Apagado por defecto.
        #[arg(long)]
        lote_expertos: bool,
        /// E3c (especulativo, con --lote-expertos): pide tambien los mismos expertos de la capa
        /// siguiente.
        #[arg(long, requires = "lote_expertos")]
        lote_siguiente: bool,
        /// SOLO PARA PRUEBAS: RTT artificial (ms) que este nodo suma a su enlace entrante (L/2 al
        /// recibir y L/2 al enviar cada mensaje). Con N nodos en cadena el ciclo suma N*L.
        #[arg(long, default_value_t = 0.0)]
        latencia_artificial_ms: f64,
        /// SOLO PARA PRUEBAS: variacion uniforme +-V/2 ms de cada demora de --latencia-artificial-ms.
        #[arg(long, default_value_t = 0.0)]
        variacion_ms: f64,
        /// Segundos sin actividad tras los que el nodo libera una sesion (KV incluido) (T1.18).
        #[arg(long, default_value_t = 120.0)]
        inactividad_seg: f64,
        /// SOLO PARA PRUEBAS: sin conexion directa ni DCUtR; todo por /p2p-circuit (T1.28).
        #[arg(long)]
        solo_relay: bool,
        /// SOLO PARA PRUEBAS (T3.18): no marca directo por LAN (queda DCUtR).
        #[arg(long)]
        sin_lan_directa: bool,
        /// Archivo con la clave de red privada (`dei red generar-clave`) (T3.1).
        #[arg(long)]
        clave_red: Option<PathBuf>,
        /// Segundos sin relay antes de reconectar y reservar de nuevo (T2.16; K3b: 2 s).
        #[arg(long, default_value_t = 2.0)]
        espera_relay_s: f64,
        /// Intentos de reconexion al relay antes de terminar con error; 0 = infinito (T2.16).
        #[arg(long, default_value_t = 0)]
        reintentos_relay: u32,
        /// Tope de RAM (GB) que el dueno presta: limita la memoria del proceso, no el bloque (T3.5).
        #[arg(long)]
        tope_ram_gb: Option<f64>,
    },
    /// Estima tok/s de cada equipo solo y repartido, y recomienda (T1.12b).
    Estimar {
        /// GGUF del modelo.
        #[arg(long)]
        modelo: PathBuf,
        /// JSON de `dei equipo medir` (1 o 2; con 2, el primero es el coordinador).
        #[arg(long = "equipo", required = true)]
        equipos: Vec<PathBuf>,
        /// Latencia por mensaje del enlace entre los dos equipos, en ms.
        #[arg(long, default_value_t = 0.0)]
        latencia_ms: f64,
        /// Ultima capa del primer equipo; sin esto se busca el mejor corte.
        #[arg(long)]
        corte: Option<usize>,
        /// Cantidad de tokens iniciales para `tok_s_primeros_n` (incluye el arranque con mmap, T1.21).
        #[arg(long, default_value_t = 128)]
        primeros: u32,
        /// Con 2 equipos: lista todos los cortes (cada 2 capas) y las dos asignaciones de coordinador,
        /// ordenados por tok/s en regimen (T1.24). Reemplaza la salida normal.
        #[arg(long)]
        repartos: bool,
        /// Con --repartos: marca como `referencia` el corte dado con el primer equipo coordinando.
        #[arg(long)]
        marcar_corte: Option<usize>,
    },
    /// Reparte las capas entre equipos por reglas simples y escribe un esqueleto de plan (T3.3).
    Planificar {
        /// GGUF del modelo (solo se lee la cabecera).
        #[arg(long)]
        modelo: PathBuf,
        /// JSON de `dei equipo medir`; el primero es el coordinador.
        #[arg(long = "equipo", required = true)]
        equipos: Vec<PathBuf>,
        /// Tope de RAM del dueno en GB; uno por equipo, en el mismo orden (sin tope: RAM total - 3 GB).
        #[arg(long = "tope-ram-gb")]
        topes_gb: Vec<f64>,
        /// Escribe el esqueleto del plan (TOML) en este archivo.
        #[arg(long)]
        salida: Option<PathBuf>,
    },
    /// Mide el equipo: memoria, disco y techo de tok/s de un modelo (T1.12a).
    Equipo {
        #[command(subcommand)]
        accion: AccionEquipo,
    },
    /// Invitaciones: el codigo que un probador usa con `dei unirme` (T3.4).
    Invitacion {
        #[command(subcommand)]
        accion: AccionInvitacion,
    },
    /// Pagina local (127.0.0.1) para ver el estado, unirse con un codigo, fijar el tope de RAM y leer el log (T3.7).
    App {
        /// Puerto de la pagina.
        #[arg(long, default_value_t = 8140)]
        puerto: u16,
        /// Carpeta de datos (por defecto %LOCALAPPDATA%\Coadd).
        #[arg(long)]
        carpeta: Option<PathBuf>,
        /// No abrir el navegador (para pruebas).
        #[arg(long)]
        sin_navegador: bool,
    },
    /// Firma un `coadd-remoto.json` con la clave privada del proyecto, o genera un par de claves (K8).
    FirmarRemoto {
        /// Genera una clave privada nueva en este archivo (no pisa uno existente) e imprime la publica.
        #[arg(long, conflicts_with_all = ["clave", "entrada"])]
        generar: Option<PathBuf>,
        /// Archivo de la clave privada (fuera del repo).
        #[arg(long, requires = "entrada")]
        clave: Option<PathBuf>,
        /// JSON a firmar.
        #[arg(long)]
        entrada: Option<PathBuf>,
        /// Donde escribir el JSON firmado (por defecto, a la salida estandar).
        #[arg(long)]
        salida: Option<PathBuf>,
    },
    /// Se une a una red con un codigo de invitacion: guarda la configuracion y reserva un lugar en el relay (T3.4).
    Unirme {
        /// Codigo `dei1....` (de `dei invitacion crear`).
        codigo: String,
        /// Carpeta de datos (por defecto %LOCALAPPDATA%\Coadd).
        #[arg(long)]
        carpeta: Option<PathBuf>,
        /// Tope de RAM (GB) que el equipo ofrece; se guarda en la configuracion.
        #[arg(long)]
        tope_ram_gb: Option<f64>,
        /// Asignacion manual: primera capa del bloque; arranca `dei nodo` por el relay.
        #[arg(long, requires = "hasta")]
        desde: Option<u32>,
        /// Asignacion manual: ultima capa del bloque.
        #[arg(long, requires = "desde")]
        hasta: Option<u32>,
        /// Solo guarda la configuracion y reserva el lugar en el relay; no arranca el nodo (T3.4).
        #[arg(long, conflicts_with_all = ["desde", "hasta"])]
        solo_reservar: bool,
        /// Segundos que se espera a cada relay de la invitacion antes de pasar al siguiente (T3.19).
        #[arg(long, default_value_t = 5.0)]
        espera_conexion_relay_s: f64,
        /// SOLO PARA PRUEBAS (T3.19): sin DCUtR ni conexiones directas; todo por /p2p-circuit.
        #[arg(long)]
        solo_relay: bool,
    },
    /// Relay v2 de libp2p para atravesar NAT (T1.10). Los topes por defecto son los de un relay publico (T3.19).
    Relay {
        /// Multiaddr donde escuchar (por ejemplo /ip4/0.0.0.0/tcp/4001).
        #[arg(long)]
        escuchar: String,
        /// Archivo de la identidad Ed25519 (se crea si no existe).
        #[arg(long)]
        clave: PathBuf,
        /// Bytes maximos por circuito (por defecto 32 GiB; libp2p trae 128 KiB).
        #[arg(long, default_value_t = 32 << 30)]
        max_circuito_bytes: u64,
        /// Segundos maximos por circuito (por defecto 24 h; libp2p trae 120 s).
        #[arg(long, default_value_t = 24 * 3600)]
        max_circuito_seg: u64,
        /// Reservas simultaneas maximas.
        #[arg(long, default_value_t = 128)]
        max_reservas: usize,
        /// Reservas simultaneas maximas por par (libp2p trae 4).
        #[arg(long, default_value_t = 4)]
        max_reservas_por_par: usize,
        /// Circuitos simultaneos maximos en total (libp2p trae 16).
        #[arg(long, default_value_t = 64)]
        max_circuitos: usize,
        /// Circuitos simultaneos maximos por par (libp2p trae 4).
        #[arg(long, default_value_t = 8)]
        max_circuitos_por_par: usize,
        /// Archivo con la clave de red privada (`dei red generar-clave`): solo entra quien la tiene (T3.1).
        #[arg(long)]
        clave_red: Option<PathBuf>,
    },
    /// Capa de red (T1.2).
    Red {
        #[command(subcommand)]
        accion: red::AccionRed,
    },
    /// Simula el reparto entre dos nodos (T0.8). Sin subcomando corre todos los escenarios de
    /// sim/escenarios/ y escribe simulacion-dos-nodos.json y .md.
    Simular {
        #[command(subcommand)]
        accion: Option<AccionSimular>,
        /// Un archivo de escenarios en vez de todos los de sim/escenarios/.
        #[arg(long)]
        escenario: Option<PathBuf>,
        /// Carpeta de salida (por defecto, docs/benchmarks/ en la raiz del repo).
        #[arg(long)]
        docs: Option<PathBuf>,
        #[arg(long, default_value_t = simulador::SEMILLA_POR_DEFECTO)]
        semilla: u64,
    },
}

#[derive(Subcommand)]
enum AccionInvitacion {
    /// Escribe el codigo de invitacion (contiene la clave de la red: no publicarlo).
    Crear {
        /// Nombre de la red.
        #[arg(long)]
        red: String,
        /// Relay: multiaddr completa con /p2p/<id> (/ip4/.. o /dns4/..).
        #[arg(long)]
        relay: String,
        /// Relays alternativos (mismo formato), en orden, despues de --relay; se puede repetir (T3.19).
        #[arg(long)]
        relay_alternativo: Vec<String>,
        /// Cuales de los relays son abiertos (sin clave de red, R1); se puede repetir.
        #[arg(long)]
        relay_abierto: Vec<String>,
        /// PeerId del coordinador.
        #[arg(long)]
        coordinador: String,
        /// URL de Hugging Face del GGUF.
        #[arg(long)]
        url_modelo: String,
        /// TOML de `dei bloque manifiesto` (de ahi salen sha256 y bytes del modelo).
        #[arg(long)]
        manifiesto: PathBuf,
        /// Archivo de la clave de red (`dei red generar-clave`).
        #[arg(long)]
        clave_red: PathBuf,
        /// Escribe el codigo en este archivo en vez de la salida estandar.
        #[arg(long)]
        salida: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum AccionBloque {
    /// Escribe un GGUF con solo las capas desde..=hasta (renumeradas desde 0).
    Cortar {
        #[arg(long)]
        modelo: PathBuf,
        #[arg(long)]
        desde: u32,
        #[arg(long)]
        hasta: u32,
        #[arg(long)]
        salida: PathBuf,
        /// Sin cabeza de salida ni vocabulario (T1.1b); solo si no es el ultimo bloque.
        #[arg(long)]
        sin_cabeza: bool,
    },
    /// Baja por rangos HTTP solo lo que necesita el bloque, lo corta y lo verifica contra el
    /// sha256 del manifiesto (T3.2). Si el corte se interrumpe, volver a correr sigue donde quedo.
    Bajar {
        /// URL del GGUF entero (el servidor tiene que aceptar pedidos por rango).
        #[arg(long)]
        url: String,
        #[arg(long)]
        desde: u32,
        #[arg(long)]
        hasta: u32,
        #[arg(long)]
        sin_cabeza: bool,
        #[arg(long)]
        manifiesto: PathBuf,
        #[arg(long)]
        salida: PathBuf,
    },
    /// Escribe el manifiesto TOML (modelo de origen, y por bloque tamano y sha256) cortando cada
    /// bloque de `--cortes` (T1.11). Ejemplo: --cortes 0-17s,18-47 (`s` = sin cabeza).
    Manifiesto {
        #[arg(long)]
        modelo: PathBuf,
        /// Obligatorio salvo con `--por-tensor`.
        #[arg(long)]
        cortes: Option<String>,
        /// Manifiesto v2 (T3.10): ademas el sha256 de la cabecera y de cada tensor, leyendo el
        /// GGUF una vez de punta a punta; permite bajar y verificar cualquier rango de capas.
        #[arg(long)]
        por_tensor: bool,
        #[arg(long)]
        salida: PathBuf,
        /// Donde dejar los bloques cortados (por defecto se cortan en una carpeta temporal y se
        /// borran: solo se quiere el manifiesto).
        #[arg(long)]
        carpeta: Option<PathBuf>,
    },
    /// tg del modelo entero contra los bloques en serie (JSON crudo por repeticion).
    Medir {
        #[arg(long)]
        entero: PathBuf,
        /// Los bloques en orden (normales, T1.1).
        #[arg(long, num_args = 1..)]
        bloques: Vec<PathBuf>,
        /// Bloques cortados con --sin-cabeza (el primero lee el embedding de `--entero`); el
        /// ultimo tiene que ser un bloque normal.
        #[arg(long, num_args = 1..)]
        bloques_sin_cabeza: Vec<PathBuf>,
        #[arg(long = "tokens", default_value_t = 128)]
        tokens: u32,
        #[arg(long, default_value_t = 5)]
        repeticiones: u32,
        /// 0 = nucleos fisicos del equipo.
        #[arg(long, default_value_t = 0)]
        hilos: u32,
        /// Sin repack de pesos de llama.cpp: los expertos quedan en mmap (modelos mayores que la RAM, T1.31).
        #[arg(long)]
        sin_repack: bool,
        /// Flash attention del contexto: auto (el de llama.cpp), on u off (T1.38b).
        #[arg(long, default_value = "auto")]
        flash_attn: PoliticaFlash,
    },
}

#[derive(Subcommand)]
enum AccionSimular {
    /// Lee los archivos de benchmark del repo y escribe sim/calibracion.json (ruta y sha256 por
    /// valor; lo que falta queda null con el motivo).
    Calibrar {
        /// GGUF del que salen capas, n_embd y expertos (por defecto, DEI_MODELO_PRUEBA).
        #[arg(long)]
        modelo: Option<PathBuf>,
    },
    /// Lee la cabecera de un GGUF de OLMoE y escribe sim/modelos/olmoe-gguf.json (bytes por
    /// capa y categoria).
    Gguf {
        ruta: PathBuf,
        /// Archivo de salida (por defecto, sim/modelos/olmoe-gguf.json).
        #[arg(long)]
        destino: Option<PathBuf>,
    },
    /// P(remoto) y fragilidad desde las trazas de `dei trazar`: escribe sim/ruteo-OLMoE.json.
    Ruteo {
        /// Carpeta de los .jsonl (por defecto, trazas/<equipo>).
        #[arg(long)]
        trazas: Option<PathBuf>,
    },
    /// Simulador grande (T0.8b): escribe simulacion-grande.json y .md.
    Grande {
        /// Archivo de escenarios (por defecto, sim/escenarios/grande.toml).
        #[arg(long)]
        escenario: Option<PathBuf>,
        #[arg(long)]
        docs: Option<PathBuf>,
        #[arg(long, default_value_t = simulador::SEMILLA_POR_DEFECTO)]
        semilla: u64,
    },
    /// Modelos muy esparsos (T0.8d): escribe simulacion-esparsos.json y .md.
    Esparsos {
        /// Archivo de escenarios (por defecto, sim/escenarios/esparsos.toml).
        #[arg(long)]
        escenario: Option<PathBuf>,
        #[arg(long)]
        docs: Option<PathBuf>,
        #[arg(long, default_value_t = simulador::SEMILLA_POR_DEFECTO)]
        semilla: u64,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match ejecutar(cli.comando, cli.verbose) {
        Ok(()) => ExitCode::SUCCESS,
        Err(mensaje) => {
            eprintln!("{mensaje}");
            ExitCode::FAILURE
        }
    }
}

fn ejecutar(comando: Comando, verbose: bool) -> Result<(), String> {
    match comando {
        Comando::Info => {
            let motor = iniciar_motor(verbose)?;
            println!("{}", motor.info_sistema());
        }
        Comando::Verificar { ruta } => {
            let version = dei_carga::validar_gguf(&ruta).map_err(|e| e.to_string())?;
            println!("GGUF válido, versión {version}");
        }
        Comando::Modelo { ruta } => {
            let motor = iniciar_motor(verbose)?;
            let modelo = cargar(&motor, &ruta)?;
            let info = modelo.info();
            println!("arquitectura: {}", info.arquitectura);
            println!(
                "parámetros: {:.2} mil millones",
                info.parametros as f64 / 1e9
            );
            println!("tamaño: {:.2} GB", info.tamano_bytes as f64 / 1e9);
            println!("capas: {}", info.capas);
            println!("expertos: {}", opcional(info.expertos));
            println!(
                "expertos usados por token: {}",
                opcional(info.expertos_usados)
            );
            println!("contexto de entrenamiento: {}", info.contexto_entrenamiento);
            println!("vocabulario: {}", info.vocabulario);
        }
        Comando::Referencia {
            ruta,
            origen,
            prompt,
            tokens,
            hilos,
        } => {
            let motor = iniciar_motor(verbose)?;
            let r = referencia::generar(&motor, &ruta, origen, &prompt, tokens, hilos)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
            );
        }
        Comando::Bench {
            ruta,
            repeticiones,
            hilos,
            json,
        } => {
            let motor = iniciar_motor(verbose)?;
            let r = bench::medir(&motor, &ruta, hilos, repeticiones)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
                );
            } else {
                println!("{}", bench::tabla(&r));
            }
        }
        Comando::Generar {
            ruta,
            prompt,
            tokens,
            hilos,
            sin_repack,
            flash_attn,
        } => {
            let motor = iniciar_motor_repack(verbose, sin_repack, flash_attn)?;
            let modelo = cargar(&motor, &ruta)?;
            let opciones = OpcionesGeneracion {
                max_tokens: tokens,
                hilos: hilos_efectivos(hilos),
                ..OpcionesGeneracion::default()
            };
            let g = modelo
                .generar(&motor, &prompt, &opciones)
                .map_err(|e| e.to_string())?;
            println!("{prompt}{}", g.texto);
            println!();
            println!("tokens del prompt: {}", g.tokens_prompt);
            println!("tokens generados: {}", g.tokens.len());
            println!(
                "prompt: {:.1} tokens/s",
                por_segundo(u64::from(g.tokens_prompt), g.ms_prompt)
            );
            println!(
                "generación: {:.1} tokens/s",
                por_segundo(g.tokens.len() as u64, g.ms_generacion)
            );
        }
        Comando::Trazar {
            ruta,
            prompts,
            salida,
            docs,
            max_tokens,
            hilos,
            sin_repack,
            sin_sobrecarga,
        } => {
            let motor = iniciar_motor_repack(verbose, sin_repack, PoliticaFlash::default())?;
            let opciones = trazar::Opciones {
                prompts,
                salida,
                docs,
                max_tokens,
                hilos_pedidos: hilos,
                sin_sobrecarga,
            };
            trazar::ejecutar(&motor, &ruta, &opciones)?;
        }
        Comando::AnalizarRuteo {
            trazas,
            docs,
            expertos,
        } => analisis::ejecutar(&analisis::Opciones {
            trazas,
            docs,
            expertos,
        })?,
        Comando::AnalizarConjunto { trazas, docs } => {
            analisis::conjunto::ejecutar(&analisis::conjunto::Opciones { trazas, docs })?;
        }
        Comando::Red {
            accion: red::AccionRed::Generar(args),
        } => {
            let motor = iniciar_motor_repack(verbose, args.sin_repack, args.flash_attn)?;
            generar::ejecutar(&motor, &args.into_opciones())?;
        }
        Comando::Red {
            accion: red::AccionRed::Servir(args),
        } => {
            dei_ggml::prefetch::fijar_modo(args.prefetch);
            let motor = iniciar_motor_repack(verbose, args.sin_repack, args.flash_attn)?;
            servir::ejecutar(&motor, &(*args).into_opciones()?)?;
        }
        Comando::Red {
            accion: red::AccionRed::Crear(args),
        } => {
            let p = crear::preparar(&args)?;
            let motor = iniciar_motor_repack(verbose, false, PoliticaFlash::default())?;
            crear::correr(&motor, &p)?;
        }
        Comando::Equipo {
            accion: AccionEquipo::Medir { archivo, modelo },
        } => equipo::medir(archivo.as_deref(), modelo.as_deref())?,
        Comando::Planificar {
            modelo,
            equipos,
            topes_gb,
            salida,
        } => planificar::ejecutar(&modelo, &equipos, &topes_gb, salida.as_deref())?,
        Comando::Estimar {
            modelo,
            equipos,
            latencia_ms,
            corte,
            primeros,
            repartos,
            marcar_corte,
        } => estimador::ejecutar(
            &modelo,
            &equipos,
            latencia_ms,
            corte,
            primeros,
            repartos,
            marcar_corte,
        )?,
        Comando::Red { accion } => red::ejecutar(accion)?,
        Comando::Relay {
            escuchar,
            clave,
            max_circuito_bytes,
            max_circuito_seg,
            max_reservas,
            max_reservas_por_par,
            max_circuitos,
            max_circuitos_por_par,
            clave_red,
        } => relay::ejecutar(
            &escuchar,
            &clave,
            clave_red.as_deref(),
            dei_red::ConfigRelay {
                max_circuito_bytes,
                max_circuito_seg,
                max_reservas,
                max_reservas_por_par,
                max_circuitos,
                max_circuitos_por_par,
            },
        )?,
        Comando::Invitacion {
            accion:
                AccionInvitacion::Crear {
                    red,
                    relay,
                    relay_alternativo,
                    relay_abierto,
                    coordinador,
                    url_modelo,
                    manifiesto,
                    clave_red,
                    salida,
                },
        } => invitacion::crear(
            &red,
            &[vec![relay], relay_alternativo].concat(),
            &coordinador,
            &url_modelo,
            &manifiesto,
            &clave_red,
            salida.as_deref(),
            &relay_abierto,
        )?,
        Comando::App {
            puerto,
            carpeta,
            sin_navegador,
        } => app::ejecutar(app::OpcionesApp {
            puerto,
            carpeta,
            sin_navegador,
        })?,
        Comando::FirmarRemoto {
            generar,
            clave,
            entrada,
            salida,
        } => match (generar, clave, entrada) {
            (Some(g), _, _) => println!("{}", app::remoto::generar_clave(&g)?),
            (None, Some(c), Some(e)) => app::remoto::firmar_archivo(&c, &e, salida.as_deref())?,
            _ => return Err("uso: --generar <ruta>, o --clave <ruta> --entrada <json>".into()),
        },
        Comando::Unirme {
            codigo,
            carpeta,
            tope_ram_gb,
            desde,
            hasta,
            solo_reservar,
            espera_conexion_relay_s,
            solo_relay,
        } => invitacion::unirme(invitacion::OpcionesUnirme {
            codigo: &codigo,
            carpeta: carpeta.as_deref(),
            tope_ram_gb,
            bloque: desde.zip(hasta),
            solo_reservar,
            espera_conexion_relay_s,
            solo_relay,
            verbose,
        })?,
        Comando::Nodo {
            escuchar,
            relay,
            clave,
            hilos,
            bloques,
            mmap,
            verificar_siempre,
            sin_repack,
            flash_attn,
            prefetch,
            prefetch_expertos,
            lote_expertos,
            lote_siguiente,
            latencia_artificial_ms,
            variacion_ms,
            inactividad_seg,
            solo_relay,
            sin_lan_directa,
            clave_red,
            espera_relay_s,
            reintentos_relay,
            tope_ram_gb,
            espera_conexion_relay_s,
        } => {
            dei_ggml::prefetch::fijar_modo(prefetch);
            dei_ggml::lote::fijar_modo(match (lote_expertos, lote_siguiente) {
                (false, _) => dei_ggml::lote::ModoLote::No,
                (true, false) => dei_ggml::lote::ModoLote::Capa,
                (true, true) => dei_ggml::lote::ModoLote::Siguiente,
            });
            let demora = nodo::Demora {
                latencia_ms: latencia_artificial_ms,
                variacion_ms,
            };
            nodo::ejecutar(nodo::OpcionesNodo {
                escuchar: escuchar.as_deref(),
                relay: &relay,
                espera_conexion_relay_s,
                clave: &clave,
                hilos,
                precargar: !mmap,
                verificar_siempre,
                sin_repack,
                flash_attn,
                prefetch_expertos,
                bloques,
                verbose,
                demora,
                inactividad_seg,
                solo_relay,
                sin_lan_directa,
                clave_red: clave_red.as_deref(),
                espera_relay_s,
                reintentos_relay,
                tope_ram_gb,
                automatico: None,
            })?
        }
        Comando::Simular {
            accion: Some(AccionSimular::Calibrar { modelo }),
            ..
        } => {
            let motor = iniciar_motor(verbose)?;
            simulador::calibrar_comando(&motor, modelo)?;
        }
        Comando::Simular {
            accion: Some(AccionSimular::Gguf { ruta, destino }),
            ..
        } => simulador::grande_cmd::gguf_comando(&ruta, destino)?,
        Comando::Simular {
            accion: Some(AccionSimular::Ruteo { trazas }),
            ..
        } => simulador::grande_cmd::ruteo_comando(trazas)?,
        Comando::Simular {
            accion:
                Some(AccionSimular::Grande {
                    escenario,
                    docs,
                    semilla,
                }),
            ..
        } => simulador::grande_cmd::grande_comando(escenario, docs, semilla)?,
        Comando::Simular {
            accion:
                Some(AccionSimular::Esparsos {
                    escenario,
                    docs,
                    semilla,
                }),
            ..
        } => simulador::esparsos::esparsos_comando(escenario, docs, semilla)?,
        Comando::Bloque { accion } => match accion {
            AccionBloque::Cortar {
                modelo,
                desde,
                hasta,
                salida,
                sin_cabeza,
            } => bloque::cortar(&modelo, desde, hasta, &salida, sin_cabeza)?,
            AccionBloque::Bajar {
                url,
                desde,
                hasta,
                sin_cabeza,
                manifiesto,
                salida,
            } => {
                bajar::bajar(&url, (desde, hasta, sin_cabeza), &manifiesto, &salida)?;
            }
            AccionBloque::Manifiesto {
                modelo,
                cortes,
                por_tensor,
                salida,
                carpeta,
            } => manifiesto::generar(
                &modelo,
                cortes.as_deref(),
                por_tensor,
                &salida,
                carpeta.as_deref(),
            )?,
            AccionBloque::Medir {
                entero,
                bloques,
                bloques_sin_cabeza,
                tokens,
                repeticiones,
                hilos,
                sin_repack,
                flash_attn,
            } => {
                let motor = iniciar_motor_repack(verbose, sin_repack, flash_attn)?;
                let casos = bloque::Casos {
                    bloques: &bloques,
                    sin_cabeza: &bloques_sin_cabeza,
                };
                bloque::medir(&motor, &entero, casos, tokens, repeticiones, hilos)?;
            }
        },
        Comando::Simular {
            accion: None,
            escenario,
            docs,
            semilla,
        } => simulador::simular_comando(&simulador::Opciones {
            escenario,
            docs,
            semilla,
        })?,
    }
    Ok(())
}

fn opcional(valor: Option<u32>) -> String {
    valor.map_or_else(|| "no aplica".to_string(), |v| v.to_string())
}

fn por_segundo(cantidad: u64, ms: f64) -> f64 {
    if ms > 0.0 {
        cantidad as f64 / (ms / 1000.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hilos_explicitos_se_respetan_y_cero_son_nucleos_fisicos() {
        assert_eq!(hilos_efectivos(6), 6);
        assert_eq!(hilos_efectivos(1), 1);
        let fisicos = hilos_efectivos(0);
        assert!(fisicos >= 1);
        assert_eq!(fisicos as usize, num_cpus::get_physical().max(1));
    }

    /// T2.14: los limites por defecto del relay del CLI coinciden con `ConfigRelay::default`.
    #[test]
    fn limites_por_defecto_del_relay_coinciden_con_config_relay() {
        use clap::Parser;
        let cli = Cli::try_parse_from([
            "dei",
            "relay",
            "--escuchar",
            "/ip4/0.0.0.0/tcp/0",
            "--clave",
            "k",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        let Comando::Relay {
            max_circuito_bytes,
            max_circuito_seg,
            max_reservas,
            max_reservas_por_par,
            max_circuitos,
            max_circuitos_por_par,
            ..
        } = cli.comando
        else {
            panic!("comando inesperado")
        };
        let d = dei_red::ConfigRelay::default();
        assert_eq!(
            (
                max_circuito_bytes,
                max_circuito_seg,
                max_reservas,
                max_reservas_por_par,
                max_circuitos,
                max_circuitos_por_par
            ),
            (32 << 30, 86_400, 128, 4, 64, 8)
        );
        assert_eq!(
            (
                d.max_circuito_bytes,
                d.max_circuito_seg,
                d.max_reservas,
                d.max_reservas_por_par,
                d.max_circuitos,
                d.max_circuitos_por_par
            ),
            (32 << 30, 86_400, 128, 4, 64, 8)
        );
    }

    /// T3.19: los topes del relay se leen de los flags (los que no se pasan quedan por defecto).
    #[test]
    fn topes_del_relay_se_leen_de_los_flags() {
        use clap::Parser;
        let cli = Cli::try_parse_from([
            "dei",
            "relay",
            "--escuchar",
            "/ip4/0.0.0.0/tcp/0",
            "--clave",
            "k",
            "--max-reservas-por-par",
            "2",
            "--max-circuitos",
            "10",
            "--max-circuito-bytes",
            "1000",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        let Comando::Relay {
            max_circuito_bytes,
            max_circuito_seg,
            max_reservas,
            max_reservas_por_par,
            max_circuitos,
            max_circuitos_por_par,
            ..
        } = cli.comando
        else {
            panic!("comando inesperado")
        };
        assert_eq!(
            (
                max_circuito_bytes,
                max_circuito_seg,
                max_reservas,
                max_reservas_por_par,
                max_circuitos,
                max_circuitos_por_par
            ),
            (1000, 86_400, 128, 2, 10, 8)
        );
    }

    /// T3.19: `dei nodo` y `dei invitacion crear` aceptan varios relays, en orden.
    #[test]
    fn varios_relays_en_nodo_e_invitacion() {
        use clap::Parser;
        let cli = Cli::try_parse_from([
            "dei", "nodo", "--relay", "/a", "--relay", "/b", "--clave", "k",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        let Comando::Nodo { relay, .. } = cli.comando else {
            panic!("comando inesperado")
        };
        assert_eq!(relay, ["/a", "/b"]);
        let cli = Cli::try_parse_from([
            "dei",
            "invitacion",
            "crear",
            "--red",
            "r",
            "--relay",
            "/a",
            "--relay-alternativo",
            "/b",
            "--relay-alternativo",
            "/c",
            "--coordinador",
            "x",
            "--url-modelo",
            "u",
            "--manifiesto",
            "m",
            "--clave-red",
            "c",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        let Comando::Invitacion {
            accion:
                AccionInvitacion::Crear {
                    relay,
                    relay_alternativo,
                    ..
                },
        } = cli.comando
        else {
            panic!("comando inesperado")
        };
        assert_eq!(
            (relay.as_str(), relay_alternativo),
            ("/a", vec!["/b".to_string(), "/c".to_string()])
        );
    }

    /// T1.32: `--prefetch-expertos` esta en `nodo`, apagado por defecto.
    #[test]
    fn prefetch_expertos_se_parsea_en_nodo() {
        use clap::Parser;
        let base = [
            "dei",
            "nodo",
            "--escuchar",
            "/ip4/0.0.0.0/tcp/0",
            "--clave",
            "k",
        ];
        let m = |extra: &[&str]| match Cli::try_parse_from(base.iter().chain(extra))
            .unwrap_or_else(|e| panic!("{e}"))
            .comando
        {
            Comando::Nodo {
                prefetch_expertos, ..
            } => prefetch_expertos,
            _ => panic!("comando inesperado"),
        };
        assert_eq!(m(&[]), 0);
        assert_eq!(m(&["--prefetch-expertos", "16"]), 16);
    }

    /// T1.31: `--sin-repack` existe en los cinco comandos y por defecto el repack sigue encendido.
    #[test]
    fn sin_repack_se_parsea_en_los_cinco_comandos() {
        use clap::Parser;
        let casos: [&[&str]; 5] = [
            &["dei", "generar", "m.gguf"],
            &["dei", "bloque", "medir", "--entero", "m.gguf"],
            &[
                "dei",
                "nodo",
                "--escuchar",
                "/ip4/0.0.0.0/tcp/0",
                "--clave",
                "k",
            ],
            &[
                "dei", "red", "generar", "--plan", "p", "--prompt", "x", "--clave", "k",
            ],
            &["dei", "red", "servir", "--plan", "p", "--clave", "k"],
        ];
        for base in casos {
            let con: Vec<&str> = base.iter().copied().chain(["--sin-repack"]).collect();
            let sin = Cli::try_parse_from(base).unwrap_or_else(|e| panic!("{base:?}: {e}"));
            let con = Cli::try_parse_from(&con).unwrap_or_else(|e| panic!("{con:?}: {e}"));
            let bandera = |c: Cli| match c.comando {
                Comando::Generar { sin_repack, .. } => sin_repack,
                Comando::Nodo { sin_repack, .. } => sin_repack,
                Comando::Bloque {
                    accion: AccionBloque::Medir { sin_repack, .. },
                } => sin_repack,
                Comando::Red {
                    accion: red::AccionRed::Generar(a),
                } => a.sin_repack,
                Comando::Red {
                    accion: red::AccionRed::Servir(a),
                } => a.sin_repack,
                _ => panic!("comando inesperado"),
            };
            assert!(!bandera(sin), "{base:?}");
            assert!(bandera(con), "{base:?}");
        }
    }

    /// T1.38b: `--flash-attn` existe en los cinco comandos, por defecto auto.
    #[test]
    fn flash_attn_se_parsea_en_los_cinco_comandos() {
        use clap::Parser;
        let casos: [&[&str]; 5] = [
            &["dei", "generar", "m.gguf"],
            &["dei", "bloque", "medir", "--entero", "m.gguf"],
            &[
                "dei",
                "nodo",
                "--escuchar",
                "/ip4/0.0.0.0/tcp/0",
                "--clave",
                "k",
            ],
            &[
                "dei", "red", "generar", "--plan", "p", "--prompt", "x", "--clave", "k",
            ],
            &["dei", "red", "servir", "--plan", "p", "--clave", "k"],
        ];
        for base in casos {
            let con: Vec<&str> = base
                .iter()
                .copied()
                .chain(["--flash-attn", "off"])
                .collect();
            let valor = |c: Cli| match c.comando {
                Comando::Generar { flash_attn, .. } => flash_attn,
                Comando::Nodo { flash_attn, .. } => flash_attn,
                Comando::Bloque {
                    accion: AccionBloque::Medir { flash_attn, .. },
                } => flash_attn,
                Comando::Red {
                    accion: red::AccionRed::Generar(a),
                } => a.flash_attn,
                Comando::Red {
                    accion: red::AccionRed::Servir(a),
                } => a.flash_attn,
                _ => panic!("comando inesperado"),
            };
            let sin = Cli::try_parse_from(base).unwrap_or_else(|e| panic!("{base:?}: {e}"));
            let con = Cli::try_parse_from(&con).unwrap_or_else(|e| panic!("{con:?}: {e}"));
            assert_eq!(valor(sin), PoliticaFlash::Auto, "{base:?}");
            assert_eq!(valor(con), PoliticaFlash::Off, "{base:?}");
        }
    }
}
