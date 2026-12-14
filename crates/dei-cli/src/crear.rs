// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei red crear` (T3.12): el anfitrion arma la red con un solo comando.
//!
//! Decision: el relay corre como hilo del mismo proceso (con su propio runtime de tokio) y el
//! coordinador es `servir --automatico` en el hilo principal. Por que: al morir el proceso mueren
//! los dos, sin Job Object (que pediria `unsafe` fuera del crate de FFI) ni hijos huerfanos.

use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use clap::Parser;
use dei_ggml::Motor;
use dei_red::PeerId;
use dei_red::transporte::{cargar_o_crear_clave, guardar_clave_red};
use serde::{Deserialize, Serialize};

use crate::manifiesto::Manifiesto;

const PUERTO_RELAY_POR_DEFECTO: u16 = 4001;
const ARCHIVO_PSK: &str = "red.psk";
const ARCHIVO_CLAVE_RELAY: &str = "relay.key";
const ARCHIVO_CLAVE_COORD: &str = "coordinador.key";
pub const ARCHIVO_MANIFIESTO: &str = "manifiesto.toml";
const ARCHIVO_FUENTE: &str = "modelo-fuente.json";
pub const ARCHIVO_INVITACION: &str = "invitacion.txt";
/// Puerto de la API local del coordinador, para que `dei app` lea `/health` (K5).
pub const ARCHIVO_PUERTO_API: &str = "puerto-api.txt";
/// Linea que `crear` agrega a `estado-red.log` al arrancar: separa un arranque del siguiente.
const MARCA_REINICIO: &str = "--- crear arrancado ---";

#[derive(clap::Args)]
pub struct ArgsCrear {
    /// GGUF entero local (el que el anfitrion tiene en disco).
    #[arg(long)]
    modelo: PathBuf,
    /// URL de Hugging Face del mismo archivo (la que va en la invitacion).
    #[arg(long)]
    url_modelo: String,
    /// Nombre de la red (carpeta `<datos>/redes/<nombre>`).
    #[arg(long, default_value = "dei")]
    nombre: String,
    /// Direccion publica del relay, `host:puerto` (por ejemplo dei-casa.duckdns.org:4001): el de este
    /// equipo. Una multiaddr completa (`/dns4/<nombre>/tcp/<puerto>/p2p/<id>`) es un relay de otro
    /// servidor. Se puede repetir (T3.19): el orden es el de la invitacion. Sin ninguna se detecta
    /// la IP publica, que puede cambiar.
    #[arg(long)]
    relay_publico: Vec<String>,
    /// R1: usar el relay de este equipo (opcion avanzada; hace falta abrir el puerto). Sin esto, y con
    /// relays abiertos conocidos (el compartido de Coadd), la invitacion lleva esos y no se abre ningun
    /// puerto. Un `--relay-publico host:puerto` tambien pide el relay propio.
    #[arg(long)]
    relay_propio: bool,
    /// R1: un relay abierto mas (multiaddr con /p2p/<id>, sin clave de red); se suma a los conocidos.
    #[arg(long)]
    relay_abierto: Vec<String>,
    /// Puerto donde escucha el relay (por defecto, el de --relay-publico o 4001).
    #[arg(long)]
    puerto_relay: Option<u16>,
    /// Carpeta de datos (por defecto %LOCALAPPDATA%\Coadd); la red queda en `redes/<nombre>`.
    #[arg(long)]
    carpeta: Option<PathBuf>,
    /// Arrancar el reparto apenas se presenten `n` nodos.
    #[arg(long)]
    nodos: Option<usize>,
    /// Tope de RAM (GB) que este equipo presta.
    #[arg(long)]
    tope_ram_gb: Option<f64>,
    /// Puerto de la API (solo en 127.0.0.1).
    #[arg(long, default_value_t = 8080)]
    puerto_api: u16,
    /// Puerto TCP donde el coordinador escucha para conexiones directas de los nodos (T3.18);
    /// 0 = elegir uno. En una LAN con firewall conviene fijarlo y abrirlo. Si esta ocupado prueba
    /// los 3 siguientes (4176 -> 4177..=4179, T3.19).
    #[arg(long, default_value_t = 4176)]
    puerto_directo: u16,
    /// Tope de `max_tokens` por pedido de los otros miembros (T3.17); uno mayor se rechaza.
    #[arg(long, default_value_t = crate::api::TOPE_TOKENS_POR_DEFECTO)]
    max_tokens: u32,
    /// Largo maximo del prompt, en tokens, de un pedido de otro miembro (T3.17).
    #[arg(long, default_value_t = crate::api::TOPE_PROMPT_POR_DEFECTO)]
    max_prompt: u32,
}

/// Lo que se sabe del GGUF cuando se genero el manifiesto.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Fuente {
    bytes: u64,
    fecha_s: u64,
}

fn fuente_de(modelo: &Path) -> Result<Fuente, String> {
    let m = std::fs::metadata(modelo).map_err(|e| format!("{}: {e}", modelo.display()))?;
    let fecha_s = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(Fuente {
        bytes: m.len(),
        fecha_s,
    })
}

/// El nombre se usa como carpeta: nada de separadores ni `..`.
fn nombre_valido(n: &str) -> Result<(), String> {
    let mal = n.trim().is_empty()
        || n.starts_with('.')
        || n.contains(['/', '\\', ':'])
        || n.chars().any(char::is_control);
    if mal {
        Err(format!(
            "--nombre {n:?}: tiene que ser un nombre simple (sin barras, sin dos puntos, sin empezar con punto)"
        ))
    } else {
        Ok(())
    }
}

pub struct Claves {
    pub psk: PathBuf,
    pub relay: PathBuf,
    pub coordinador: PathBuf,
    pub creadas: bool,
}

/// Crea la clave de red y las identidades del relay y del coordinador si no existen; si existen,
/// las deja como estan (la invitacion sigue valiendo entre reinicios).
pub fn asegurar_claves(dir: &Path) -> Result<Claves, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let c = Claves {
        psk: dir.join(ARCHIVO_PSK),
        relay: dir.join(ARCHIVO_CLAVE_RELAY),
        coordinador: dir.join(ARCHIVO_CLAVE_COORD),
        creadas: !dir.join(ARCHIVO_PSK).exists(),
    };
    if c.creadas {
        let bytes: [u8; 32] = rand::random();
        guardar_clave_red(&c.psk, bytes).map_err(|e| e.to_string())?;
    }
    for k in [&c.relay, &c.coordinador] {
        cargar_o_crear_clave(k).map_err(|e| e.to_string())?;
    }
    Ok(c)
}

pub fn peer_de(clave: &Path) -> Result<PeerId, String> {
    Ok(cargar_o_crear_clave(clave)
        .map_err(|e| e.to_string())?
        .public()
        .to_peer_id())
}

/// El manifiesto de la carpeta sigue valiendo para este GGUF: es v2, el tamano y la fecha son los
/// guardados y el sha256 de la cabecera coincide.
pub fn manifiesto_vigente(modelo: &Path, dir: &Path) -> bool {
    let vigente = || -> Result<bool, String> {
        let texto =
            std::fs::read_to_string(dir.join(ARCHIVO_MANIFIESTO)).map_err(|e| e.to_string())?;
        let m = Manifiesto::desde_texto(&texto)?;
        let Some(cab) = m.cabecera.as_ref() else {
            return Ok(false);
        };
        let guardada: Fuente = serde_json::from_str(
            &std::fs::read_to_string(dir.join(ARCHIVO_FUENTE)).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let actual = fuente_de(modelo)?;
        if actual != guardada || actual.bytes != m.modelo.bytes {
            return Ok(false);
        }
        let sha = dei_carga::sha256_rango(modelo, 0, cab.bytes).map_err(|e| e.to_string())?;
        Ok(sha.eq_ignore_ascii_case(&cab.sha256))
    };
    vigente().unwrap_or(false)
}

/// Devuelve la ruta del manifiesto y si hubo que generarlo.
pub fn asegurar_manifiesto(modelo: &Path, dir: &Path) -> Result<(PathBuf, bool), String> {
    let destino = dir.join(ARCHIVO_MANIFIESTO);
    if manifiesto_vigente(modelo, dir) {
        eprintln!("manifiesto vigente: se reutiliza {}", destino.display());
        return Ok((destino, false));
    }
    eprintln!("generando el manifiesto por tensor (lee el GGUF entero una vez)...");
    let fuente = fuente_de(modelo)?;
    let tmp = dir.join(format!("{ARCHIVO_MANIFIESTO}.tmp"));
    crate::manifiesto::generar(modelo, None, true, &tmp, None)?;
    std::fs::rename(&tmp, &destino).map_err(|e| format!("{}: {e}", destino.display()))?;
    std::fs::write(
        dir.join(ARCHIVO_FUENTE),
        serde_json::to_string(&fuente).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok((destino, true))
}

/// La URL sirve el mismo archivo: tamano total (Content-Range) y sha256 de la cabecera por rango.
pub fn verificar_url(url: &str, m: &Manifiesto) -> Result<(), String> {
    let cab = m
        .cabecera
        .as_ref()
        .ok_or("el manifiesto no es v2 (sin cabecera)")?;
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let (datos, total) = crate::bajar::pedir(&agente, url, 0, cab.bytes)
        .map_err(|e| format!("--url-modelo no se pudo leer por rango: {e}"))?;
    if total != m.modelo.bytes {
        return Err(format!(
            "--url-modelo sirve un archivo de {total} bytes y el modelo local tiene {}: no es el mismo archivo",
            m.modelo.bytes
        ));
    }
    let sha = dei_carga::sha256_bytes(&datos);
    if !sha.eq_ignore_ascii_case(&cab.sha256) {
        return Err(format!(
            "--url-modelo sirve otro contenido (sha256 de la cabecera {sha}, esperado {}): no es el mismo archivo",
            cab.sha256
        ));
    }
    Ok(())
}

/// `host:puerto` -> `(multiaddr sin /p2p, puerto)`. Un nombre se resuelve por DNS para avisar
/// ahora si no existe; en la invitacion queda el nombre (sobrevive a un cambio de IP).
pub fn multiaddr_publica(texto: &str, resolver: bool) -> Result<(String, u16), String> {
    let (host, puerto) = texto
        .trim()
        .rsplit_once(':')
        .ok_or_else(|| format!("--relay-publico {texto:?}: tiene que ser host:puerto"))?;
    let puerto: u16 = puerto
        .parse()
        .map_err(|_| format!("--relay-publico {texto:?}: puerto invalido"))?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return Err(format!("--relay-publico {texto:?}: falta el host"));
    }
    let dir = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(i)) => format!("/ip4/{i}/tcp/{puerto}"),
        Ok(std::net::IpAddr::V6(i)) => format!("/ip6/{i}/tcp/{puerto}"),
        Err(_) => {
            if resolver {
                (host, puerto)
                    .to_socket_addrs()
                    .map_err(|e| format!("{host} no resuelve por DNS: {e}"))?
                    .next()
                    .ok_or_else(|| format!("{host} no resuelve por DNS"))?;
            }
            format!("/dns4/{host}/tcp/{puerto}")
        }
    };
    Ok((dir, puerto))
}

fn ip_publica() -> Result<std::net::IpAddr, String> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let texto = agente
        .get("https://api.ipify.org")
        .call()
        .map_err(|e| e.to_string())?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    texto
        .trim()
        .parse()
        .map_err(|_| format!("respuesta inesperada: {texto:?}"))
}

/// Un relay de la invitacion: el que corre en este equipo (multiaddr sin `/p2p`) o uno ajeno completo.
#[derive(Debug, Clone, PartialEq)]
pub enum RelayPedido {
    Propio(String),
    Ajeno(String),
}

/// Separa los `--relay-publico`: `host:puerto` es el relay propio (a lo sumo uno) y lo que empieza
/// con `/` es un relay ajeno con `/p2p/<id>`. Devuelve los relays en orden y el puerto del propio.
pub fn relays_pedidos(textos: &[String]) -> Result<(Vec<RelayPedido>, Option<u16>), String> {
    let mut v = Vec::new();
    let mut puerto = None;
    for t in textos {
        if t.trim_start().starts_with('/') {
            let dir = crate::invitacion::parsear_relay(t.trim())
                .map_err(|e| format!("--relay-publico: {e}"))?;
            v.push(RelayPedido::Ajeno(dir.to_string()));
        } else {
            if puerto.is_some() {
                return Err(
                    "--relay-publico: solo un host:puerto (el relay de este equipo); los de otros servidores van como multiaddr completa con /p2p/<id>".into(),
                );
            }
            let (d, p) = multiaddr_publica(t, true)?;
            puerto = Some(p);
            v.push(RelayPedido::Propio(d));
        }
    }
    Ok((v, puerto))
}

pub struct Preparada {
    pub dir: PathBuf,
    pub nombre: String,
    pub modelo: PathBuf,
    pub url_modelo: String,
    pub claves: Claves,
    pub manifiesto: PathBuf,
    /// Relays de la invitacion, en orden (el primero es el preferido).
    pub relays: Vec<RelayPedido>,
    /// R1: cuales de `relays` (como van en la invitacion) son abiertos.
    pub abiertos: Vec<String>,
    pub aviso_ip: bool,
    pub puerto_relay: u16,
    pub puerto_api: u16,
    pub puerto_directo: u16,
    pub nodos: Option<usize>,
    pub tope_ram_gb: Option<f64>,
    pub max_tokens: u32,
    pub max_prompt: u32,
}

/// Pasos 1 a 3 de la spec: carpeta y claves, manifiesto y verificacion de la URL.
pub fn preparar(a: &ArgsCrear) -> Result<Preparada, String> {
    nombre_valido(&a.nombre)?;
    let dir = crate::invitacion::carpeta_datos(a.carpeta.as_deref())?
        .join("redes")
        .join(&a.nombre);
    let claves = asegurar_claves(&dir)?;
    eprintln!(
        "red {:?} en {} ({})",
        a.nombre,
        dir.display(),
        if claves.creadas {
            "claves nuevas"
        } else {
            "claves reutilizadas"
        }
    );
    let (manifiesto, _) = asegurar_manifiesto(&a.modelo, &dir)?;
    let m = Manifiesto::desde_texto(
        &std::fs::read_to_string(&manifiesto)
            .map_err(|e| format!("{}: {e}", manifiesto.display()))?,
    )?;
    verificar_url(&a.url_modelo, &m)?;
    eprintln!("la URL sirve el mismo archivo (tamano y sha256 de la cabecera)");
    let (pedidos, puerto_propio) = relays_pedidos(&a.relay_publico)?;
    // R1: los relays abiertos conocidos van primero en la invitacion.
    let extra = a
        .relay_abierto
        .iter()
        .map(|t| {
            crate::invitacion::parsear_relay(t.trim()).map_err(|e| format!("--relay-abierto: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    dei_red::transporte::fijar_relays_abiertos(&extra);
    let abiertos: Vec<String> = dei_red::transporte::relays_abiertos()
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut relays: Vec<RelayPedido> = abiertos.iter().cloned().map(RelayPedido::Ajeno).collect();
    for p in pedidos {
        if !relays.contains(&p) {
            relays.push(p);
        }
    }
    let (puerto_pub, aviso_ip) = match (puerto_propio, a.relay_propio || relays.is_empty()) {
        (Some(p), _) => (p, false),
        // Solo relays ajenos o abiertos: el relay de este equipo no se anuncia.
        (None, false) => (a.puerto_relay.unwrap_or(PUERTO_RELAY_POR_DEFECTO), false),
        (None, true) => {
            let ip = ip_publica().map_err(|e| {
                format!(
                    "no se pudo detectar la IP publica ({e}): pasar --relay-publico host:puerto"
                )
            })?;
            let p = a.puerto_relay.unwrap_or(PUERTO_RELAY_POR_DEFECTO);
            relays.push(RelayPedido::Propio(
                multiaddr_publica(&format!("{ip}:{p}"), false)?.0,
            ));
            (p, true)
        }
    };
    Ok(Preparada {
        dir,
        nombre: a.nombre.clone(),
        modelo: a.modelo.clone(),
        url_modelo: a.url_modelo.clone(),
        claves,
        manifiesto,
        relays,
        abiertos,
        aviso_ip,
        puerto_relay: a.puerto_relay.unwrap_or(puerto_pub),
        puerto_api: a.puerto_api,
        puerto_directo: a.puerto_directo,
        nodos: a.nodos,
        tope_ram_gb: a.tope_ram_gb,
        max_tokens: a.max_tokens,
        max_prompt: a.max_prompt,
    })
}

#[derive(Parser)]
struct EnvoltorioServir {
    #[command(flatten)]
    args: crate::red::ArgsServir,
}

/// C1: verifica que el puerto TCP este libre con un bind exclusivo. libp2p escucha con SO_REUSEADDR y en
/// Windows eso deja bindear un puerto ya ocupado por otro `dei` sin error: el relay "arranca" pero los
/// pedidos siguen yendo al otro proceso y la reserva falla con "el listener se cerro".
pub fn puerto_libre(puerto: u16) -> Result<(), String> {
    std::net::TcpListener::bind(("0.0.0.0", puerto)).map(drop).map_err(|e| {
        format!(
            "el puerto {puerto} ya esta en uso ({e}): probablemente quedo otro dei corriendo; cerralo y volve a probar"
        )
    })
}

/// C1: una caida nunca es silenciosa. Si el SO pide cerrar el proceso (cerrar la consola, cerrar sesion,
/// apagar), se deja la causa en el log antes de salir. Un TerminateProcess no se puede registrar.
fn avisar_cierres() {
    std::thread::spawn(|| {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let causa = rt.block_on(async {
            #[cfg(windows)]
            {
                use tokio::signal::windows as w;
                let (Ok(mut c), Ok(mut cl), Ok(mut lo), Ok(mut sh), Ok(mut br)) = (
                    w::ctrl_c(),
                    w::ctrl_close(),
                    w::ctrl_logoff(),
                    w::ctrl_shutdown(),
                    w::ctrl_break(),
                ) else {
                    return None;
                };
                Some(tokio::select! {
                    _ = c.recv() => "Ctrl+C",
                    _ = cl.recv() => "cierre de la consola",
                    _ = lo.recv() => "cierre de sesion de Windows",
                    _ = sh.recv() => "apagado de Windows",
                    _ = br.recv() => "Ctrl+Break",
                })
            }
            #[cfg(not(windows))]
            {
                tokio::signal::ctrl_c().await.ok().map(|_| "Ctrl+C")
            }
        });
        if let Some(c) = causa {
            eprintln!("el anfitrion se cierra: el sistema pidio terminar el proceso ({c})");
            std::process::exit(1);
        }
    });
}

/// Pasos 4 a 6: relay en un hilo, invitacion y coordinador `--automatico` (bloquea).
pub fn correr(motor: &Motor, p: &Preparada) -> Result<(), String> {
    avisar_cierres();
    let hay_propio_relay = p.relays.iter().any(|r| matches!(r, RelayPedido::Propio(_)));
    if hay_propio_relay {
        puerto_libre(p.puerto_relay)?;
    }
    puerto_libre(p.puerto_directo)?;
    let relay_id = peer_de(&p.claves.relay)?;
    let coord_id = peer_de(&p.claves.coordinador)?;
    let hay_propio = p.relays.iter().any(|r| matches!(r, RelayPedido::Propio(_)));
    let escuchar = format!("/ip4/0.0.0.0/tcp/{}", p.puerto_relay);
    if hay_propio {
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (clave, psk) = (p.claves.relay.clone(), p.claves.psk.clone());
        std::thread::spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(r) => r,
                Err(e) => return drop(tx.send(Err(e.to_string()))),
            };
            rt.block_on(async {
                match crate::relay::iniciar(
                    &escuchar,
                    &clave,
                    Some(&psk),
                    dei_red::ConfigRelay::default(),
                )
                .await
                {
                    Ok((red, _)) => {
                        let _ = tx.send(Ok(()));
                        // La Red tiene que seguir viva: el hilo muere con el proceso.
                        let _red = red;
                        std::future::pending::<()>().await;
                    }
                    Err(e) => drop(tx.send(Err(e))),
                }
            });
        });
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| "el relay no arranco en 30 s".to_string())?
            .map_err(|e| format!("relay en el puerto {}: {e}", p.puerto_relay))?;
        eprintln!("relay escuchando en el puerto {}", p.puerto_relay);
    }

    // Direcciones como las ve la invitacion y, por separado, como las ve este coordinador.
    let mut para_invitacion = Vec::new();
    let mut para_coordinador = Vec::new();
    for r in &p.relays {
        match r {
            RelayPedido::Propio(d) => {
                para_invitacion.push(format!("{d}/p2p/{relay_id}"));
                para_coordinador.push(format!(
                    "/ip4/127.0.0.1/tcp/{}/p2p/{relay_id}",
                    p.puerto_relay
                ));
            }
            RelayPedido::Ajeno(d) => {
                para_invitacion.push(d.clone());
                para_coordinador.push(d.clone());
            }
        }
    }
    let salida = p.dir.join(ARCHIVO_INVITACION);
    crate::invitacion::crear(
        &p.nombre,
        &para_invitacion,
        &coord_id.to_string(),
        &p.url_modelo,
        &p.manifiesto,
        &p.claves.psk,
        Some(&salida),
        &p.abiertos
            .iter()
            .filter(|a| para_invitacion.contains(a))
            .cloned()
            .collect::<Vec<_>>(),
    )?;
    let codigo = std::fs::read_to_string(&salida).map_err(|e| e.to_string())?;
    println!(
        "\nInvitacion (tambien en {}):\n{}",
        salida.display(),
        codigo.trim()
    );
    for d in &para_invitacion {
        println!("Direccion publica del relay: {d}");
    }
    if p.aviso_ip {
        println!(
            "AVISO: la direccion es la IP publica detectada y puede cambiar; para una invitacion estable usar --relay-publico con un nombre DNS."
        );
    }
    println!("API local: http://127.0.0.1:{}", p.puerto_api);
    // K5: `dei app` consulta `/health` en este puerto (si no se puede escribir, usa 8080).
    let _ = std::fs::write(p.dir.join(ARCHIVO_PUERTO_API), p.puerto_api.to_string());
    // El estado se continua entre arranques (lo lee `dei app`); la marca separa uno de otro.
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p.dir.join(crate::automatico::ARCHIVO_ESTADO))
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{MARCA_REINICIO}")
        });

    let mut v: Vec<String> = vec![
        "dei".into(),
        "--automatico".into(),
        "--modelo".into(),
        p.modelo.display().to_string(),
        "--manifiesto".into(),
        p.manifiesto.display().to_string(),
        "--url-modelo".into(),
        p.url_modelo.clone(),
        "--carpeta".into(),
        p.dir.display().to_string(),
        "--clave".into(),
        p.claves.coordinador.display().to_string(),
        "--clave-red".into(),
        p.claves.psk.display().to_string(),
        "--escuchar".into(),
        format!("127.0.0.1:{}", p.puerto_api),
        "--tope-tokens".into(),
        p.max_tokens.to_string(),
        "--tope-prompt".into(),
        p.max_prompt.to_string(),
        "--puerto-directo".into(),
        p.puerto_directo.to_string(),
    ];
    for r in &para_coordinador {
        v.extend(["--relay".into(), r.clone()]);
    }
    if let Some(n) = p.nodos {
        v.extend(["--nodos".into(), n.to_string()]);
    }
    if let Some(g) = p.tope_ram_gb {
        v.extend(["--tope-ram-gb".into(), g.to_string()]);
    }
    let e = EnvoltorioServir::try_parse_from(v).map_err(|e| e.to_string())?;
    crate::servir::ejecutar(motor, &e.args.into_opciones()?)
}

/// Cuenta lineas del registro del coordinador: (presentados, asignados, listos). Lo usa `dei app`.
pub fn contar_estado(log: &str) -> (usize, usize, usize) {
    // Solo cuenta el ultimo arranque de `crear`.
    let log = log
        .rsplit_once(MARCA_REINICIO)
        .map_or(log, |(_, resto)| resto);
    let c = |f: &dyn Fn(&str) -> bool| log.lines().filter(|l| f(l)).count();
    (
        c(&|l| l.contains(" presentado (")),
        c(&|l| l.contains(": capas ") && l.starts_with("nodo ")),
        c(&|l| l.contains(": listo con las capas")),
    )
}

/// Ultima linea `esperando nodos: X GB de Y GB` si despues no se repartio nada (T3.13).
pub fn esperando_nodos(log: &str) -> Option<String> {
    let log = log
        .rsplit_once(MARCA_REINICIO)
        .map_or(log, |(_, resto)| resto);
    let lineas: Vec<&str> = log.lines().collect();
    let i = lineas
        .iter()
        .rposition(|l| l.starts_with("esperando nodos: "))?;
    let repartido = lineas[i + 1..]
        .iter()
        .any(|l| l.starts_with("nodo ") && l.contains(": capas "));
    (!repartido).then(|| lineas[i].to_string())
}

/// Red creada en esta carpeta de datos (la primera con `invitacion.txt`): (nombre, codigo, carpeta).
pub fn red_creada(datos: &Path) -> Option<(String, String, PathBuf)> {
    let mut redes: Vec<_> = std::fs::read_dir(datos.join("redes"))
        .ok()?
        .flatten()
        .collect();
    redes.sort_by_key(std::fs::DirEntry::file_name);
    redes.into_iter().find_map(|e| {
        let codigo = std::fs::read_to_string(e.path().join(ARCHIVO_INVITACION)).ok()?;
        Some((
            e.file_name().to_string_lossy().into_owned(),
            codigo.trim().to_string(),
            e.path(),
        ))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::bajar::tests::{gguf_chico, servidor};

    fn modelo_en(dir: &Path) -> PathBuf {
        let m = dir.join("m.gguf");
        std::fs::write(&m, gguf_chico()).unwrap();
        m
    }

    #[test]
    fn relay_publico_repetido_separa_el_propio_de_los_ajenos() {
        let id = dei_red::PeerId::random();
        let ajeno = format!("/dns4/dei-relay2.duckdns.org/tcp/4001/p2p/{id}");
        let (v, p) = relays_pedidos(&["203.0.113.5:4001".into(), ajeno.clone()]).unwrap();
        assert_eq!(p, Some(4001));
        assert_eq!(
            v,
            [
                RelayPedido::Propio("/ip4/203.0.113.5/tcp/4001".into()),
                RelayPedido::Ajeno(ajeno.clone())
            ]
        );
        // Solo ajenos: no hay relay propio. El orden pedido se conserva.
        let (v, p) = relays_pedidos(std::slice::from_ref(&ajeno)).unwrap();
        assert_eq!((v.len(), p), (1, None));
        // `/dns4/` invalido (sin /p2p, sin nombre) y dos relays propios son errores.
        assert!(relays_pedidos(&["/dns4/dei-relay2.duckdns.org/tcp/4001".into()]).is_err());
        assert!(relays_pedidos(&[format!("/dns4//tcp/4001/p2p/{id}")]).is_err());
        assert!(relays_pedidos(&["203.0.113.5:4001".into(), "203.0.113.6:4001".into()]).is_err());
        assert!(relays_pedidos(&[]).unwrap().0.is_empty());
    }

    #[test]
    fn puerto_ocupado_se_detecta_aunque_el_otro_use_reuseaddr() {
        // C1: dos listeners en el mismo puerto (como libp2p en Windows) no deben dejar arrancar al segundo.
        let ocupado = std::net::TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let puerto = ocupado.local_addr().unwrap().port();
        let e = puerto_libre(puerto).unwrap_err();
        assert!(
            e.contains(&puerto.to_string()) && e.contains("ya esta en uso"),
            "{e}"
        );
        drop(ocupado);
        assert!(puerto_libre(puerto).is_ok());
    }

    #[test]
    fn claves_se_reutilizan() {
        let d = tempfile::tempdir().unwrap();
        let a = asegurar_claves(d.path()).unwrap();
        assert!(a.creadas);
        let (psk, rel, coord) = (
            std::fs::read(&a.psk).unwrap(),
            peer_de(&a.relay).unwrap(),
            peer_de(&a.coordinador).unwrap(),
        );
        assert_ne!(rel, coord);
        let b = asegurar_claves(d.path()).unwrap();
        assert!(!b.creadas);
        assert_eq!(std::fs::read(&b.psk).unwrap(), psk);
        assert_eq!(peer_de(&b.relay).unwrap(), rel);
        assert_eq!(peer_de(&b.coordinador).unwrap(), coord);
    }

    #[test]
    fn manifiesto_se_reutiliza_y_detecta_gguf_cambiado() {
        let d = tempfile::tempdir().unwrap();
        let m = modelo_en(d.path());
        let red = d.path().join("red");
        std::fs::create_dir_all(&red).unwrap();
        assert!(!manifiesto_vigente(&m, &red));
        let (ruta, generado) = asegurar_manifiesto(&m, &red).unwrap();
        assert!(generado);
        let antes = std::fs::read(&ruta).unwrap();
        let (_, generado) = asegurar_manifiesto(&m, &red).unwrap();
        assert!(!generado, "mismo GGUF: no se regenera");
        assert_eq!(std::fs::read(&ruta).unwrap(), antes);

        // Cambia un byte de la cabecera sin cambiar el tamano; la fecha tambien cambia.
        let mut datos = std::fs::read(&m).unwrap();
        datos[20] ^= 1;
        std::fs::write(&m, &datos).unwrap();
        let f = std::fs::File::options().write(true).open(&m).unwrap();
        f.set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert!(!manifiesto_vigente(&m, &red));

        // Cambio de tamano.
        std::fs::write(&m, gguf_chico()).unwrap();
        asegurar_manifiesto(&m, &red).unwrap();
        assert!(manifiesto_vigente(&m, &red));
        let mut mas = gguf_chico();
        mas.extend([0u8; 64]);
        std::fs::write(&m, mas).unwrap();
        assert!(!manifiesto_vigente(&m, &red));
    }

    #[test]
    fn url_igual_pasa_y_distinta_falla() {
        let d = tempfile::tempdir().unwrap();
        let m = modelo_en(d.path());
        let red = d.path().join("red");
        std::fs::create_dir_all(&red).unwrap();
        let (ruta, _) = asegurar_manifiesto(&m, &red).unwrap();
        let man = Manifiesto::desde_texto(&std::fs::read_to_string(ruta).unwrap()).unwrap();

        verificar_url(&servidor(gguf_chico(), true, usize::MAX), &man).unwrap();

        // Mismo tamano, otro contenido en la cabecera.
        let mut otro = gguf_chico();
        otro[20] ^= 1;
        let e = verificar_url(&servidor(otro, true, usize::MAX), &man).unwrap_err();
        assert!(e.contains("otro contenido"), "{e}");

        // Otro tamano.
        let mut mas = gguf_chico();
        mas.extend([0u8; 32]);
        let e = verificar_url(&servidor(mas, true, usize::MAX), &man).unwrap_err();
        assert!(e.contains("no es el mismo archivo"), "{e}");

        // Sin soporte de Range.
        let e = verificar_url(&servidor(gguf_chico(), false, usize::MAX), &man).unwrap_err();
        assert!(e.contains("206"), "{e}");
    }

    #[test]
    fn direccion_publica() {
        assert_eq!(
            multiaddr_publica("203.0.113.5:4001", false).unwrap(),
            ("/ip4/203.0.113.5/tcp/4001".into(), 4001)
        );
        assert_eq!(
            multiaddr_publica("dei-casa.duckdns.org:4170", false).unwrap(),
            ("/dns4/dei-casa.duckdns.org/tcp/4170".into(), 4170)
        );
        assert_eq!(
            multiaddr_publica("[::1]:4001", false).unwrap().0,
            "/ip6/::1/tcp/4001"
        );
        for mal in ["sin-puerto", "host:abc", ":4001", "h:70000"] {
            assert!(multiaddr_publica(mal, false).is_err(), "{mal}");
        }
    }

    #[test]
    fn nombres_de_red() {
        for ok in ["dei", "red-1", "mi red"] {
            assert!(nombre_valido(ok).is_ok(), "{ok}");
        }
        for mal in ["", " ", "..", ".x", "a/b", "a\\b", "c:x"] {
            assert!(nombre_valido(mal).is_err(), "{mal}");
        }
    }

    #[test]
    fn estado_del_registro() {
        let log = "nodo A presentado (1 de ?)\nnodo B presentado (2 de ?)\ncoordinador: capas 0..=3\nnodo A: capas 4..=9\nnodo B: capas 10..=15\nnodo A: listo con las capas 4..=9 (sha256 x)\n";
        assert_eq!(contar_estado(log), (2, 2, 1));
        assert_eq!(contar_estado(""), (0, 0, 0));
        // Un reinicio de crear continua el archivo y cuenta desde su marca.
        let seguido = format!(
            "{log}{MARCA_REINICIO}
nodo B presentado (1 de ?)
"
        );
        assert_eq!(contar_estado(&seguido), (1, 0, 0));
    }

    #[test]
    fn estado_de_espera_de_nodos() {
        let e = "esperando nodos: 3.0 GB de 8.0 GB";
        assert_eq!(
            esperando_nodos(&format!(
                "{e}
"
            ))
            .as_deref(),
            Some(e)
        );
        assert_eq!(
            esperando_nodos(&format!(
                "{e}
nodo A: capas 0..=3
"
            )),
            None
        );
        assert_eq!(
            esperando_nodos(&format!(
                "{e}
{MARCA_REINICIO}
"
            )),
            None
        );
        assert_eq!(esperando_nodos(""), None);
    }
}
