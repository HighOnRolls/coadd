// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Asignacion automatica del bloque (T3.6): el nodo se presenta al coordinador, este corre las
//! reglas de `planificar` y le dice que capas llevar; el nodo las baja y avisa `listo`.
//! Mensajes en docs/PROTOCOLO.md, seccion "Asignacion automatica".

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dei_red::mensajes::{
    Asignacion, BloqueTenido, ErrorMsg, Listo, Manifiesto as MsgManifiesto, Mensaje,
    PedirManifiesto, Presentacion,
};
use dei_red::{Conexion, Multiaddr, PeerId, Red};
use tokio::sync::mpsc;

use crate::manifiesto::Manifiesto;
use crate::plan::{NodoPlan, Plan, PrimerBloque};
use crate::planificar::{Equipo, EquipoJson, ModeloBytes, repartir};

/// Tope de espera de una respuesta del otro lado (la asignacion llega tras la ventana de espera).
const ESPERA_MENSAJE: Duration = Duration::from_secs(900);
/// Pausa entre reintentos del nodo que no encuentra al coordinador.
const PAUSA_REINTENTO: Duration = Duration::from_secs(3);
/// Cuanto insiste el nodo con el coordinador antes de rendirse.
const ESPERA_COORDINADOR: Duration = Duration::from_secs(600);

/// Detalle del `error` `reserva` (T3.13): lo que la pagina de `dei app` le muestra al dueno.
const MOTIVO_RESERVA: &str = "la red no necesita tu equipo por ahora";
/// R3: aviso en la app del anfitrion si ningun relay contesta en 60 s (se sigue intentando).
const MENSAJE_SIN_RELAY: &str = "no se pudo llegar al relay; reintentando";
/// R3: pausa entre rondas de reserva inicial si ningun relay contesto.
const PAUSA_RESERVA: Duration = Duration::from_secs(2);
/// R3: lo que se le dice al miembro cuando el modelo entra entero en el anfitrion.
const MOTIVO_ENTERO: &str =
    "el anfitrion tiene el modelo entero; tus pedidos de chat igual funcionan";

// ---------------------------------------------------------------- reparto (puro)

/// Un bloque a bajar: un corte del manifiesto o, con manifiesto v2 (T3.10), cualquier rango.
#[derive(Debug, Clone, PartialEq)]
pub struct BloqueElegido {
    pub archivo: String,
    pub desde: u32,
    pub hasta: u32,
    pub sin_cabeza: bool,
    /// Solo si el manifiesto lista este corte; si no, se informa al bajarlo.
    pub sha256: Option<String>,
}

/// Resultado de aplicar las reglas de `planificar` contra los cortes del manifiesto.
#[derive(Debug, PartialEq)]
pub struct Decision {
    /// Bloque del coordinador.
    pub propio: BloqueElegido,
    /// (candidato, bloque), en orden de capas.
    pub nodos: Vec<(usize, BloqueElegido)>,
    /// Candidatos sin bloque: quedan de reserva.
    pub reserva: Vec<usize>,
    pub reglas: Vec<String>,
}

/// El coordinador va primero; `candidatos` en orden de llegada. Con manifiesto v1 cada bloque del
/// reparto tiene que coincidir con un corte del manifiesto (T3.2); con v2 vale cualquier corte.
pub fn decidir(
    modelo: &ModeloBytes,
    propio: &Equipo,
    candidatos: &[Equipo],
    man: &Manifiesto,
) -> Result<Decision, String> {
    let mut eq = vec![propio.clone()];
    eq.extend(candidatos.iter().cloned());
    let r = repartir(modelo, &eq)?;
    if r.bloques.len() < 2 {
        // R3: el modelo entra entero en el coordinador: sirve solo y todos los demas quedan de reserva.
        return Ok(Decision {
            propio: BloqueElegido {
                archivo: String::new(),
                desde: 0,
                hasta: u32::try_from(modelo.capas.len().saturating_sub(1))
                    .map_err(|e| e.to_string())?,
                sin_cabeza: false,
                sha256: None,
            },
            nodos: Vec::new(),
            reserva: (0..candidatos.len()).collect(),
            reglas: r.reglas,
        });
    }
    let mut propio_i = None;
    let mut nodos = Vec::new();
    for b in &r.bloques {
        let elegido = match man
            .bloques
            .iter()
            .find(|m| m.desde as usize == b.desde && m.hasta as usize == b.hasta)
        {
            Some(m) => BloqueElegido {
                archivo: m.archivo.clone(),
                desde: m.desde,
                hasta: m.hasta,
                sin_cabeza: m.sin_cabeza,
                sha256: Some(m.sha256.to_ascii_lowercase()),
            },
            None if man.es_v2() => {
                let (desde, hasta) = (b.desde as u32, b.hasta as u32);
                // Como en el manifiesto: solo el ultimo bloque lleva la cabeza de salida.
                let sin_cabeza = b.hasta + 1 < modelo.capas.len();
                BloqueElegido {
                    archivo: man.archivo_de(desde, hasta, sin_cabeza),
                    desde,
                    hasta,
                    sin_cabeza,
                    sha256: None,
                }
            }
            None => {
                let cortes: Vec<String> = man
                    .bloques
                    .iter()
                    .map(|m| format!("{}-{}", m.desde, m.hasta))
                    .collect();
                return Err(format!(
                    "el reparto pide las capas {}..={} y el manifiesto (v1) solo tiene los cortes {}: \
                     regenerarlo con --por-tensor (vale cualquier corte) o con esos cortes (--cortes)",
                    b.desde,
                    b.hasta,
                    cortes.join(",")
                ));
            }
        };
        if b.equipo == 0 {
            propio_i = Some(elegido);
        } else {
            nodos.push((b.equipo - 1, elegido));
        }
    }
    let propio_i = propio_i.ok_or("el reparto no le dio bloque al coordinador")?;
    if propio_i.desde != 0 {
        return Err("el bloque del coordinador tiene que empezar en la capa 0".into());
    }
    let reserva = (0..candidatos.len())
        .filter(|c| !nodos.iter().any(|(n, _)| n == c))
        .collect();
    Ok(Decision {
        propio: propio_i,
        nodos,
        reserva,
        reglas: r.reglas,
    })
}

// ---------------------------------------------------------------- piezas compartidas

fn carpeta_bloques(carpeta: &Path) -> PathBuf {
    carpeta.join("bloques")
}

/// JSON de `dei equipo medir` guardado en `<carpeta>/equipo.json`; se mide una sola vez y sin
/// `--archivo` ni `--modelo` (solo memoria y nucleos).
pub fn equipo_local(carpeta: &Path) -> Result<String, String> {
    let ruta = carpeta.join("equipo.json");
    if let Ok(t) = std::fs::read_to_string(&ruta)
        && serde_json::from_str::<EquipoJson>(&t).is_ok()
    {
        return Ok(t);
    }
    eprintln!("midiendo el equipo (una sola vez)...");
    let t = crate::equipo::medir_json(None, None)?;
    std::fs::create_dir_all(carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;
    std::fs::write(&ruta, &t).map_err(|e| format!("{}: {e}", ruta.display()))?;
    Ok(t)
}

fn equipo_de(json: &str, tope_gb: Option<f64>) -> Result<Equipo, String> {
    let j: EquipoJson = serde_json::from_str(json).map_err(|e| format!("equipo invalido: {e}"))?;
    Equipo::desde_json(&j, tope_gb.map(|g| (g * 1e9) as u64), true)
}

/// Deja el bloque en `<carpeta>/bloques/<archivo>`: si ya esta con ese sha256 no baja nada; si
/// no, lo baja con la logica de `dei bloque bajar`. Devuelve si hizo falta bajarlo y el sha256.
fn asegurar_bloque(
    url: &str,
    ruta_manifiesto: &Path,
    b: &BloqueElegido,
    carpeta: &Path,
    local: Option<&Path>,
) -> Result<(bool, String), String> {
    let destino = carpeta_bloques(carpeta).join(&b.archivo);
    // Un rango fuera del manifiesto no tiene sha256 de referencia: vale el que quedo registrado al
    // bajarlo y verificarlo por tensor (si el archivo cambio, no coincide la huella y se rebaja).
    let conocido = match &b.sha256 {
        Some(sha) => {
            destino.is_file()
                && dei_carga::verificar_sha256(&destino, sha, false)
                    .is_ok_and(|(real, _)| real.eq_ignore_ascii_case(sha))
        }
        None => destino.is_file() && dei_carga::sha256_recordado(&destino).is_some(),
    };
    if conocido {
        let sha = b
            .sha256
            .clone()
            .or_else(|| dei_carga::sha256_recordado(&destino))
            .unwrap_or_default();
        eprintln!(
            "bloque {}..={} ya esta en {} (sha256 verificado): no se baja nada",
            b.desde,
            b.hasta,
            destino.display()
        );
        return Ok((false, sha));
    }
    std::fs::create_dir_all(carpeta_bloques(carpeta)).map_err(|e| e.to_string())?;
    // K3b: con el GGUF entero ya verificado en disco el bloque se corta de ahi, sin bajarlo.
    if let Some(modelo) = local {
        match cortar_de_local(modelo, b, &destino) {
            Ok(sha) => return Ok((false, sha)),
            Err(e) => eprintln!("no se pudo cortar del GGUF local ({e}); se baja"),
        }
    }
    eprintln!("bajando el bloque {}..={} de {url}", b.desde, b.hasta);
    let r = crate::bajar::bajar(
        url,
        (b.desde, b.hasta, b.sin_cabeza),
        ruta_manifiesto,
        &destino,
    )?;
    eprintln!(
        "bloque {}..={} listo: {} bytes bajados en {} pedidos (sha256 {})",
        b.desde, b.hasta, r.bytes_bajados, r.pedidos, r.sha256_bloque
    );
    dei_carga::registrar_verificado(&destino, &r.sha256_bloque);
    Ok((true, r.sha256_bloque))
}

/// K3b: corta `b` del GGUF local `modelo` en `destino` y devuelve su sha256. Si el manifiesto trae el
/// sha256 del corte y no coincide, borra el archivo y falla (el llamador baja el bloque).
fn cortar_de_local(modelo: &Path, b: &BloqueElegido, destino: &Path) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    dei_ggml::cortar_bloque(modelo, b.desde, b.hasta, destino, b.sin_cabeza)
        .map_err(|e| e.to_string())?;
    let sha = dei_carga::sha256_archivo(destino).map_err(|e| e.to_string())?;
    if let Some(esperado) = &b.sha256
        && !sha.eq_ignore_ascii_case(esperado)
    {
        let _ = std::fs::remove_file(destino);
        return Err(format!(
            "sha256 del corte {sha} distinto del manifiesto {esperado}"
        ));
    }
    dei_carga::registrar_verificado(destino, &sha);
    eprintln!(
        "bloque {}..={} cortado del GGUF local en {:.1} s (sha256 {sha}); no se baja nada",
        b.desde,
        b.hasta,
        t0.elapsed().as_secs_f64()
    );
    Ok(sha)
}

/// K3b: `Some(modelo)` si el GGUF local es el mismo archivo del manifiesto (mismo tamano y sha256;
/// el sha256 se recuerda en `<modelo>.verificado`, asi que solo se lee entero la primera vez).
fn modelo_local_valido(modelo: &Path, man: &Manifiesto) -> Option<PathBuf> {
    let largo = std::fs::metadata(modelo).ok()?.len();
    if largo != man.modelo.bytes {
        return None;
    }
    dei_carga::verificar_sha256(modelo, &man.modelo.sha256, false)
        .ok()
        .filter(|(real, _)| real.eq_ignore_ascii_case(&man.modelo.sha256))
        .map(|_| modelo.to_path_buf())
}

fn error_msg(codigo: &str, detalle: impl std::fmt::Display) -> Mensaje {
    Mensaje::Error(ErrorMsg {
        codigo: codigo.into(),
        detalle: detalle.to_string(),
    })
}

async fn recibir(c: &mut Conexion, espera: Duration) -> Result<Mensaje, String> {
    match tokio::time::timeout(espera, c.recibir()).await {
        Err(_) => Err(format!("sin respuesta en {} s", espera.as_secs())),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(None)) => Err("la otra punta cerro la conexion".into()),
        Ok(Ok(Some(m))) => Ok(m),
    }
}

// ---------------------------------------------------------------- nodo

pub struct ConfigNodo {
    /// Relays de la invitacion, en orden (T3.19).
    pub relays: Vec<String>,
    pub coordinador: String,
    pub url: String,
    /// sha256 del manifiesto, el de la invitacion.
    pub manifiesto: String,
    pub carpeta: PathBuf,
    pub tope_ram_gb: Option<f64>,
}

/// Bloques del manifiesto que ya estan en la carpeta con su sha256.
fn bloques_que_tiene(man: &Manifiesto, carpeta: &Path) -> Vec<BloqueTenido> {
    man.bloques
        .iter()
        .filter(|b| {
            let ruta = carpeta_bloques(carpeta).join(&b.archivo);
            ruta.is_file()
                && dei_carga::verificar_sha256(&ruta, &b.sha256, false)
                    .is_ok_and(|(real, _)| real.eq_ignore_ascii_case(&b.sha256))
        })
        .map(|b| BloqueTenido {
            desde: b.desde,
            hasta: b.hasta,
            sin_cabeza: b.sin_cabeza,
            sha256: b.sha256.to_ascii_lowercase(),
        })
        .collect()
}

/// El bloque de una asignacion: un corte del manifiesto con ese sha256 o, si la asignacion no trae
/// sha256 (rango fuera del manifiesto), cualquier rango de un manifiesto v2.
fn elegir_asignado(man: &Manifiesto, a: &Asignacion) -> Result<BloqueElegido, String> {
    if a.sha256.is_empty() {
        if !man.es_v2() {
            return Err("la asignacion no trae sha256 y el manifiesto es v1".into());
        }
        return Ok(BloqueElegido {
            archivo: man.archivo_de(a.desde, a.hasta, a.sin_cabeza),
            desde: a.desde,
            hasta: a.hasta,
            sin_cabeza: a.sin_cabeza,
            sha256: None,
        });
    }
    man.bloques
        .iter()
        .find(|b| {
            (b.desde, b.hasta, b.sin_cabeza) == (a.desde, a.hasta, a.sin_cabeza)
                && b.sha256.eq_ignore_ascii_case(&a.sha256)
        })
        .map(|b| BloqueElegido {
            archivo: b.archivo.clone(),
            desde: b.desde,
            hasta: b.hasta,
            sin_cabeza: b.sin_cabeza,
            sha256: Some(b.sha256.to_ascii_lowercase()),
        })
        .ok_or_else(|| "la asignacion no coincide con ningun bloque del manifiesto".into())
}

/// Una vuelta: conecta con el coordinador, trae y verifica el manifiesto, se presenta, espera la
/// asignacion, baja el bloque y avisa `listo`. `Ok(false)`: el coordinador lo dejo de reserva.
async fn una_vuelta(red: &Arc<Red>, cfg: &ConfigNodo, coord: PeerId) -> Result<bool, String> {
    // T3.19: el coordinador esta reservado en todos los relays; se prueba en orden.
    let mut ultimo = "la invitacion no trae relays".to_string();
    let mut conectado = false;
    for (k, relay) in cfg.relays.iter().enumerate() {
        let dir: Multiaddr = format!("{relay}/p2p-circuit/p2p/{}", cfg.coordinador)
            .parse()
            .map_err(|e| format!("direccion del coordinador invalida: {e}"))?;
        match tokio::time::timeout(Duration::from_secs(10), red.conectar(dir)).await {
            Ok(Ok(_)) => {
                conectado = true;
                break;
            }
            Ok(Err(e)) => ultimo = e.to_string(),
            Err(_) => ultimo = "sin respuesta en 10 s".to_string(),
        }
        if k + 1 < cfg.relays.len() {
            eprintln!("coordinador por {relay}: {ultimo}; pruebo el relay siguiente");
        }
    }
    if !conectado {
        return Err(ultimo);
    }
    let mut c = red.abrir(coord).await.map_err(|e| e.to_string())?;

    c.enviar(Mensaje::PedirManifiesto(PedirManifiesto {}))
        .await
        .map_err(|e| e.to_string())?;
    let texto = match recibir(&mut c, ESPERA_MENSAJE).await? {
        Mensaje::Manifiesto(m) => m.texto,
        Mensaje::Error(e) => return Err(format!("{}: {}", e.codigo, e.detalle)),
        otro => return Err(format!("se esperaba el manifiesto, llego {otro:?}")),
    };
    let ruta_man = cfg.carpeta.join("manifiesto.toml");
    std::fs::write(&ruta_man, &texto).map_err(|e| e.to_string())?;
    let sha = dei_carga::sha256_archivo(&ruta_man).map_err(|e| e.to_string())?;
    if !sha.eq_ignore_ascii_case(&cfg.manifiesto) {
        let _ = std::fs::remove_file(&ruta_man);
        return Err(format!(
            "el manifiesto del coordinador (sha256 {sha}) no es el de la invitacion ({}): se descarta",
            cfg.manifiesto
        ));
    }
    let man = Manifiesto::desde_texto(&texto)?;

    let carpeta = cfg.carpeta.clone();
    let equipo = tokio::task::spawn_blocking(move || equipo_local(&carpeta))
        .await
        .map_err(|e| e.to_string())??;
    c.enviar(Mensaje::Presentacion(Presentacion {
        peer_id: red.peer_id.to_string(),
        equipo,
        tope_ram_gb: cfg.tope_ram_gb,
        bloques: bloques_que_tiene(&man, &cfg.carpeta),
    }))
    .await
    .map_err(|e| e.to_string())?;
    eprintln!("presentado al coordinador; esperando la asignacion");

    let a = match recibir(&mut c, ESPERA_MENSAJE).await? {
        Mensaje::Asignacion(a) => a,
        Mensaje::Error(e) if e.codigo == "reserva" => {
            eprintln!("el coordinador me dejo de reserva: {}", e.detalle);
            return Ok(false);
        }
        Mensaje::Error(e) => return Err(format!("{}: {}", e.codigo, e.detalle)),
        otro => return Err(format!("se esperaba la asignacion, llego {otro:?}")),
    };
    eprintln!(
        "asignacion: capas {}..={}{}",
        a.desde,
        a.hasta,
        if a.sin_cabeza { " (sin cabeza)" } else { "" }
    );
    let elegido = elegir_asignado(&man, &a)?;
    let (url, carpeta) = (cfg.url.clone(), cfg.carpeta.clone());
    let (_, sha256) = tokio::task::spawn_blocking(move || {
        asegurar_bloque(&url, &ruta_man, &elegido, &carpeta, None)
    })
    .await
    .map_err(|e| e.to_string())??;
    c.enviar(Mensaje::Listo(Listo {
        desde: a.desde,
        hasta: a.hasta,
        sha256,
    }))
    .await
    .map_err(|e| e.to_string())?;
    eprintln!(
        "listo: bloque {}..={} en su lugar; sirviendo",
        a.desde, a.hasta
    );
    Ok(true)
}

/// Tarea del nodo (`dei unirme`): reintenta hasta encontrar al coordinador.
pub async fn unirse(red: Arc<Red>, cfg: ConfigNodo) {
    let Ok(coord) = cfg.coordinador.parse::<PeerId>() else {
        eprintln!("asignacion automatica: el coordinador no es un PeerId valido");
        return;
    };
    let t0 = std::time::Instant::now();
    loop {
        match una_vuelta(&red, &cfg, coord).await {
            Ok(_) => return,
            Err(e) => {
                if t0.elapsed() > ESPERA_COORDINADOR {
                    eprintln!("asignacion automatica: me rindo tras reintentar: {e}");
                    return;
                }
                eprintln!(
                    "asignacion automatica: {e}; reintento en {} s",
                    PAUSA_REINTENTO.as_secs()
                );
                tokio::time::sleep(PAUSA_REINTENTO).await;
            }
        }
    }
}

// ---------------------------------------------------------------- coordinador

/// Nombre del registro de estado del coordinador (lo lee `dei app` en modo anfitrion, T3.12).
pub const ARCHIVO_ESTADO: &str = "estado-red.log";

/// Escribe en stderr y agrega al registro de estado de la carpeta del coordinador.
fn anotar(carpeta: &Path, mensaje: &str) {
    eprintln!("{mensaje}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(carpeta.join(ARCHIVO_ESTADO))
    {
        use std::io::Write;
        let _ = writeln!(f, "{mensaje}");
    }
}

pub struct OpcionesCoord {
    /// Relays donde reservar, en orden; los nodos se ven por cualquiera de los que respondan (T3.19).
    pub relays: Vec<String>,
    pub nodos: Option<usize>,
    /// `None` (por defecto): sin limite, hasta que la RAM utilizable sumada alcance para el modelo.
    pub espera_nodos: Option<Duration>,
    pub espera_bloques: Duration,
    pub manifiesto: PathBuf,
    pub url: String,
    pub modelo: PathBuf,
    pub carpeta: PathBuf,
    pub tope_ram_gb: Option<f64>,
    /// Contexto (n_ctx) de todos los bloques: tiene que alcanzar para `tope_prompt + tope_tokens` (K3a).
    pub contexto_max: u32,
}

type Presentada = (PeerId, Presentacion, Conexion);

/// Atiende un stream entrante: manifiesto y presentacion; la presentacion sigue por `tx`.
async fn atender_entrante(
    peer: PeerId,
    mut c: Conexion,
    manifiesto: Arc<String>,
    tx: mpsc::Sender<Presentada>,
) {
    loop {
        match recibir(&mut c, ESPERA_MENSAJE).await {
            Ok(Mensaje::PedirManifiesto(_)) => {
                let m = Mensaje::Manifiesto(MsgManifiesto {
                    texto: manifiesto.to_string(),
                });
                if c.enviar(m).await.is_err() {
                    return;
                }
            }
            Ok(Mensaje::Presentacion(p)) => {
                let _ = tx.send((peer, p, c)).await;
                return;
            }
            Ok(otro) => {
                let _ = c.enviar(error_msg("inesperado", format!("{otro:?}"))).await;
                return;
            }
            Err(_) => return,
        }
    }
}

/// Nodos que llegan despues del reparto: se anotan en el log y quedan de reserva.
async fn reserva_tardia(
    mut entrantes: mpsc::Receiver<(PeerId, Conexion)>,
    mut presentadas: mpsc::Receiver<Presentada>,
    tx: mpsc::Sender<Presentada>,
    manifiesto: Arc<String>,
    motivo: &'static str,
) {
    loop {
        tokio::select! {
            e = entrantes.recv() => {
                let Some((peer, c)) = e else { return };
                tokio::spawn(atender_entrante(peer, c, manifiesto.clone(), tx.clone()));
            }
            p = presentadas.recv() => {
                let Some((peer, _, mut c)) = p else { return };
                eprintln!("nodo {peer} llego tarde: queda de reserva (sin replanificar en caliente)");
                let _ = c.enviar(error_msg("reserva", motivo)).await;
            }
        }
    }
}

/// RAM utilizable sumada (coordinador + presentados) y pesos del modelo, en bytes (regla 2).
fn ram_y_pesos(modelo: &ModeloBytes, propio: &Equipo, juntas: &[Presentada]) -> (f64, f64) {
    let nodos: f64 = juntas
        .iter()
        .filter_map(|j| equipo_de(&j.1.equipo, j.1.tope_ram_gb).ok())
        .map(|e| e.usable as f64)
        .sum();
    (propio.usable as f64 + nodos, modelo.pesos())
}

/// El modelo entra entero en el coordinador (el reparto no tiene mas de un bloque).
fn entra_solo(modelo: &ModeloBytes, propio: &Equipo) -> bool {
    repartir(modelo, std::slice::from_ref(propio)).is_ok_and(|r| r.bloques.len() < 2)
}

fn linea_espera(suma: f64, pesos: f64) -> String {
    format!(
        "esperando nodos: {:.1} GB de {:.1} GB",
        suma / 1e9,
        pesos / 1e9
    )
}

/// Espera presentaciones hasta que la RAM sumada alcance para el modelo, `nodos` o `espera_nodos`
/// (lo que ocurra primero; sin `espera_nodos` no hay limite de tiempo). Un mismo nodo que se
/// presenta de nuevo reemplaza a su presentacion anterior.
async fn juntar(
    entrantes: &mut mpsc::Receiver<(PeerId, Conexion)>,
    presentadas: &mut mpsc::Receiver<Presentada>,
    tx: &mpsc::Sender<Presentada>,
    manifiesto: &Arc<String>,
    o: &OpcionesCoord,
    (modelo, propio): (&ModeloBytes, &Equipo),
) -> Vec<Presentada> {
    let mut juntas: Vec<Presentada> = Vec::new();
    // R4: si el modelo entra entero en el anfitrion no se espera a nadie: sirve ya y los que
    // lleguen despues quedan de reserva (`reserva_tardia`).
    if entra_solo(modelo, propio) {
        anotar(
            &o.carpeta,
            "el modelo entra entero en este equipo: sirviendo sin esperar nodos",
        );
        return juntas;
    }
    let limite = tokio::time::sleep(o.espera_nodos.unwrap_or(Duration::MAX / 4));
    tokio::pin!(limite);
    anotar(&o.carpeta, &{
        let (s, p) = ram_y_pesos(modelo, propio, &juntas);
        linea_espera(s, p)
    });
    loop {
        if o.nodos.is_some_and(|n| juntas.len() >= n) {
            break;
        }
        tokio::select! {
            _ = &mut limite => break,
            e = entrantes.recv() => {
                let Some((peer, c)) = e else { break };
                tokio::spawn(atender_entrante(peer, c, manifiesto.clone(), tx.clone()));
            }
            p = presentadas.recv() => {
                let Some(p) = p else { break };
                anotar(&o.carpeta, &format!("nodo {} presentado ({} de {})", p.0, juntas.len() + 1,
                    o.nodos.map_or("?".into(), |n| n.to_string())));
                juntas.retain(|j| j.0 != p.0);
                juntas.push(p);
                let (suma, pesos) = ram_y_pesos(modelo, propio, &juntas);
                if suma >= pesos {
                    break;
                }
                anotar(&o.carpeta, &linea_espera(suma, pesos));
            }
        }
    }
    juntas
}

/// Espera `listo` de un nodo (la conexion sigue abierta desde la presentacion).
async fn esperar_listo(
    peer: PeerId,
    mut c: Conexion,
    espera: Duration,
    carpeta: PathBuf,
) -> Result<(PeerId, String), String> {
    match recibir(&mut c, espera).await {
        Ok(Mensaje::Listo(l)) => {
            anotar(
                &carpeta,
                &format!(
                    "nodo {peer}: listo con las capas {}..={} (sha256 {})",
                    l.desde, l.hasta, l.sha256
                ),
            );
            Ok((peer, l.sha256.to_ascii_lowercase()))
        }
        Ok(Mensaje::Error(e)) => Err(format!("nodo {peer}: {}: {}", e.codigo, e.detalle)),
        Ok(otro) => Err(format!("nodo {peer}: se esperaba listo, llego {otro:?}")),
        Err(e) => Err(format!("nodo {peer}: {e}")),
    }
}

/// Fase automatica del coordinador: reserva en el relay, junta presentaciones, reparte, baja su
/// propio bloque, espera los `listo` y devuelve el plan para el flujo normal de `servir`.
pub async fn coordinar(red: &Arc<Red>, o: &OpcionesCoord) -> Result<Plan, String> {
    let texto = std::fs::read_to_string(&o.manifiesto)
        .map_err(|e| format!("{}: {e}", o.manifiesto.display()))?;
    let man = Arc::new(Manifiesto::desde_texto(&texto)?);
    let modelo = ModeloBytes::desde_gguf(&o.modelo)?.con_contexto(o.contexto_max);
    let carpeta = o.carpeta.clone();
    let json_propio = tokio::task::spawn_blocking(move || equipo_local(&carpeta))
        .await
        .map_err(|e| e.to_string())??;
    let propio = equipo_de(&json_propio, o.tope_ram_gb)?;

    // T3.19: reserva en todos los relays que contesten; hace falta al menos uno.
    // R3: si ninguno contesta, se reintenta (no se termina); a los 60 s se avisa en la app.
    let mut reservados: Vec<&String> = Vec::new();
    if o.relays.is_empty() {
        return Err("no hay relays".into());
    }
    let inicio_reserva = std::time::Instant::now();
    let mut avisado = false;
    while reservados.is_empty() {
        let mut ultimo = String::new();
        for t in &o.relays {
            let relay: Multiaddr = t.parse().map_err(|e| format!("--relay invalido: {e}"))?;
            match tokio::time::timeout(Duration::from_secs(15), red.reservar(relay.clone())).await {
                Ok(Ok(circuito)) => {
                    eprintln!("coordinador escuchando en {circuito}");
                    reservados.push(t);
                    // R2: si el relay se cae o se pierde la reserva, el coordinador reserva de nuevo
                    // (hasta ahora solo lo hacia `nodo`); sin esto la red queda inalcanzable.
                    tokio::spawn(crate::nodo::vigilar_relay(
                        red.clone(),
                        relay,
                        Duration::from_secs(2),
                        0,
                    ));
                }
                Ok(Err(e)) => ultimo = format!("relay {t}: {e}"),
                Err(_) => ultimo = format!("relay inalcanzable ({t}): sin respuesta en 15 s"),
            }
            if reservados.last() != Some(&t) {
                eprintln!("coordinador: {ultimo}");
            }
        }
        if reservados.is_empty() {
            if !avisado && inicio_reserva.elapsed() >= Duration::from_secs(60) {
                avisado = true;
                anotar(&o.carpeta, MENSAJE_SIN_RELAY);
            }
            tokio::time::sleep(PAUSA_RESERVA).await;
        }
    }
    let mut entrantes = red.aceptar().map_err(|e| e.to_string())?;
    let (tx, mut presentadas) = mpsc::channel::<Presentada>(16);
    let manifiesto = Arc::new(texto);
    eprintln!(
        "esperando nodos ({}{})",
        o.espera_nodos
            .map_or("sin limite de tiempo".to_string(), |d| format!(
                "{} s",
                d.as_secs()
            )),
        o.nodos.map_or(String::new(), |n| format!(" o {n} nodos"))
    );
    let juntas = juntar(
        &mut entrantes,
        &mut presentadas,
        &tx,
        &manifiesto,
        o,
        (&modelo, &propio),
    )
    .await;
    // Desde aca, quien llegue queda de reserva.
    let motivo = if entra_solo(&modelo, &propio) {
        MOTIVO_ENTERO
    } else {
        MOTIVO_RESERVA
    };
    tokio::spawn(reserva_tardia(
        entrantes,
        presentadas,
        tx,
        manifiesto,
        motivo,
    ));
    if juntas.is_empty() && !entra_solo(&modelo, &propio) {
        return Err(format!(
            "ningun nodo se presento en {} s",
            o.espera_nodos.map_or(0, |d| d.as_secs())
        ));
    }

    // Una presentacion que no se entiende deja afuera a ese nodo, no a toda la red.
    let mut validas: Vec<(PeerId, Equipo, Conexion)> = Vec::new();
    for (peer, p, mut c) in juntas {
        match equipo_de(&p.equipo, p.tope_ram_gb) {
            Ok(e) => {
                let tiene: Vec<String> = p
                    .bloques
                    .iter()
                    .map(|b| format!("{}..={}", b.desde, b.hasta))
                    .collect();
                eprintln!(
                    "nodo {peer}: {} · RAM utilizable {:.2} GB · ya tiene [{}]",
                    e.nombre,
                    e.usable as f64 / 1e9,
                    tiene.join(", ")
                );
                validas.push((peer, e, c));
            }
            Err(e) => {
                eprintln!("nodo {peer}: presentacion invalida ({e}); queda afuera");
                let _ = c.enviar(error_msg("presentacion", &e)).await;
            }
        }
    }
    let equipos: Vec<Equipo> = validas.iter().map(|v| v.1.clone()).collect();
    let d = match decidir(&modelo, &propio, &equipos, &man) {
        Ok(d) => d,
        Err(e) => {
            // Nadie queda esperando para siempre: los nodos presentados pasan a reserva.
            for (peer, _, c) in &mut validas {
                eprintln!("nodo {peer}: de reserva ({e})");
                let _ = c.enviar(error_msg("reserva", MOTIVO_RESERVA)).await;
            }
            return Err(e);
        }
    };
    for r in &d.reglas {
        eprintln!("{r}");
    }
    if d.nodos.is_empty() {
        // R3: el modelo entra entero aca. La red sigue viva: los miembros quedan de reserva (la
        // conexion sigue abierta y sus pedidos de chat llegan igual) y no se baja ningun bloque.
        for (peer, _, c) in &mut validas {
            anotar(
                &o.carpeta,
                &format!("nodo {peer}: de reserva (el anfitrion tiene el modelo entero)"),
            );
            let _ = c.enviar(error_msg("reserva", MOTIVO_ENTERO)).await;
        }
        let plan = Plan {
            modelo: o.modelo.clone(),
            contexto_max: o.contexto_max,
            primer_bloque: PrimerBloque {
                ruta: o.modelo.clone(),
                hasta: d.propio.hasta,
            },
            nodos: Vec::new(),
            respaldos: Vec::new(),
            solo: true,
        };
        plan.validar()?;
        return Ok(plan);
    }
    let b0 = &d.propio;
    eprintln!("coordinador: capas {}..={}", b0.desde, b0.hasta);
    let mut conns: Vec<Option<(PeerId, Conexion)>> = Vec::new();
    let mut asignados: Vec<(PeerId, BloqueElegido)> = Vec::new();
    let mut por_nodo: Vec<Option<Conexion>> = validas.iter().map(|_| None).collect();
    let mut peers: Vec<PeerId> = Vec::new();
    for (peer, _, c) in validas {
        peers.push(peer);
        conns.push(Some((peer, c)));
    }
    for (cand, b) in &d.nodos {
        let (peer, mut c) = conns[*cand].take().ok_or("candidato repetido")?;
        anotar(
            &o.carpeta,
            &format!("nodo {peer}: capas {}..={}", b.desde, b.hasta),
        );
        c.enviar(Mensaje::Asignacion(Asignacion {
            desde: b.desde,
            hasta: b.hasta,
            sin_cabeza: b.sin_cabeza,
            sha256: b.sha256.clone().unwrap_or_default(),
        }))
        .await
        .map_err(|e| format!("nodo {peer}: {e}"))?;
        asignados.push((peer, b.clone()));
        por_nodo[*cand] = Some(c);
    }
    for (peer, c) in conns.iter_mut().filter_map(|c| c.as_mut()) {
        eprintln!("nodo {peer}: de reserva (el modelo ya esta repartido)");
        let _ = c.enviar(error_msg("reserva", MOTIVO_RESERVA)).await;
    }

    // Mi bloque y el de los nodos se bajan a la vez.
    let (url, ruta_man, carpeta) = (o.url.clone(), o.manifiesto.clone(), o.carpeta.clone());
    let propio_b = d.propio.clone();
    let (modelo_ruta, man_local) = (o.modelo.clone(), man.clone());
    let mio = tokio::task::spawn_blocking(move || {
        let local = modelo_local_valido(&modelo_ruta, &man_local);
        asegurar_bloque(&url, &ruta_man, &propio_b, &carpeta, local.as_deref())
    });
    let esperas: Vec<_> = por_nodo
        .into_iter()
        .zip(&peers)
        .filter_map(|(c, p)| {
            c.map(|c| tokio::spawn(esperar_listo(*p, c, o.espera_bloques, o.carpeta.clone())))
        })
        .collect();
    mio.await.map_err(|e| e.to_string())??;
    let mut shas_listos = Vec::new();
    for e in esperas {
        shas_listos.push(e.await.map_err(|e| e.to_string())??);
    }

    let nodos = asignados
        .iter()
        .map(|(peer, b)| {
            // Si el manifiesto no lista el corte, el sha256 es el que informo el nodo al bajarlo.
            let sha256 = match (&b.sha256, shas_listos.iter().find(|l| l.0 == *peer)) {
                (Some(s), _) => s.clone(),
                (None, Some(l)) => l.1.clone(),
                (None, None) => String::new(),
            };
            NodoPlan {
                multiaddr: format!("{}/p2p-circuit/p2p/{peer}", reservados[0]),
                alternativas: reservados[1..]
                    .iter()
                    .map(|r| format!("{r}/p2p-circuit/p2p/{peer}"))
                    .collect(),
                ruta: None,
                origen: Some(b.archivo.clone()),
                desde: b.desde,
                hasta: b.hasta,
                sha256,
            }
        })
        .collect();
    let plan = Plan {
        modelo: o.modelo.clone(),
        contexto_max: o.contexto_max,
        primer_bloque: PrimerBloque {
            ruta: carpeta_bloques(&o.carpeta).join(&b0.archivo),
            hasta: b0.hasta,
        },
        nodos,
        respaldos: Vec::new(),
        solo: false,
    };
    plan.validar()?;
    Ok(plan)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::manifiesto::{BloqueManifiesto, CabeceraManifiesto, ModeloOrigen, TensorManifiesto};

    /// K3b: corta un bloque del GGUF local y mide el tiempo (`DEI_MODELO_PRUEBA`, `DEI_K3B_HASTA`).
    #[test]
    #[ignore = "necesita un modelo real en DEI_MODELO_PRUEBA"]
    fn cortar_de_local_mide_el_tiempo() {
        let modelo = PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").unwrap());
        let hasta = std::env::var("DEI_K3B_HASTA")
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(21);
        let dir = tempfile::tempdir_in(std::env::var("TEMP").unwrap()).unwrap();
        let b = BloqueElegido {
            archivo: "b.gguf".into(),
            desde: 0,
            hasta,
            sin_cabeza: false,
            sha256: None,
        };
        let t0 = std::time::Instant::now();
        let sha = cortar_de_local(&modelo, &b, &dir.path().join("b.gguf")).unwrap();
        eprintln!(
            "K3b: corte 0..={hasta} en {:.1} s sha {sha}",
            t0.elapsed().as_secs_f64()
        );
        assert_eq!(sha.len(), 64);
        assert_eq!(
            dei_carga::sha256_recordado(&dir.path().join("b.gguf")).as_deref(),
            Some(sha.as_str())
        );
    }

    const Q6_CAPA: f64 = 512_001_024.0;
    const Q6_EXTRA: f64 = 255_260_672.0;
    const GPTOSS_CAPA: f64 = 1_726_212_608.0;
    const GPTOSS_EXTRA: f64 = 615_340_800.0;

    fn equipo(f: &str) -> Equipo {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes");
        let j: EquipoJson =
            serde_json::from_str(&std::fs::read_to_string(raiz.join(f)).unwrap()).unwrap();
        Equipo::desde_json(&j, None, true).unwrap()
    }
    fn pc() -> Equipo {
        equipo("T1.26-crudos/equipo-principal.json")
    }
    fn servidor() -> Equipo {
        equipo("T3.3-crudos/equipo-servidor.json")
    }
    fn melina() -> Equipo {
        equipo("T1.26-crudos/equipo-melina.json")
    }
    fn modelo(capa: f64, n: usize, extra: f64) -> ModeloBytes {
        ModeloBytes {
            capas: vec![capa; n],
            extra,
            ..Default::default()
        }
    }
    fn manifiesto(cortes: &[(u32, u32)]) -> Manifiesto {
        let ultimo = cortes.len() - 1;
        Manifiesto {
            modelo: ModeloOrigen {
                nombre: "m.gguf".into(),
                sha256: "ab".repeat(32),
                bytes: 1,
            },
            bloques: cortes
                .iter()
                .enumerate()
                .map(|(i, (d, h))| BloqueManifiesto {
                    archivo: format!("b-{d}-{h}.gguf"),
                    desde: *d,
                    hasta: *h,
                    sin_cabeza: i != ultimo,
                    bytes: 1,
                    sha256: format!("{i:02x}").repeat(32),
                })
                .collect(),
            cabecera: None,
            tensores: Vec::new(),
        }
    }

    /// Un v2 con cortes cualesquiera: lo unico que importa es que `es_v2`.
    fn manifiesto_v2(cortes: &[(u32, u32)]) -> Manifiesto {
        let h = "ab".repeat(32);
        Manifiesto {
            cabecera: Some(CabeceraManifiesto {
                bytes: 1,
                sha256: h.clone(),
            }),
            tensores: vec![TensorManifiesto {
                nombre: "t".into(),
                capa: None,
                offset: 1,
                bytes: 1,
                sha256: h,
            }],
            ..manifiesto(cortes)
        }
    }

    fn rangos(d: &Decision) -> (u32, u32, Vec<(usize, u32, u32)>) {
        (
            d.propio.hasta,
            d.propio.desde,
            d.nodos
                .iter()
                .map(|(c, b)| (*c, b.desde, b.hasta))
                .collect(),
        )
    }

    /// R3: si el modelo entra en el coordinador no hay reparto: sirve solo y los candidatos quedan
    /// de reserva (antes era un error y la red desaparecia).
    #[test]
    fn si_el_modelo_entra_en_el_coordinador_sirve_solo_y_los_demas_quedan_de_reserva() {
        let m = manifiesto(&[(0, 3)]);
        let d = decidir(&modelo(Q6_CAPA, 4, Q6_EXTRA), &pc(), &[melina()], &m).unwrap();
        assert!(d.nodos.is_empty());
        assert_eq!((d.propio.desde, d.propio.hasta, d.reserva), (0, 3, vec![0]));
    }

    /// T3.3 `q6_pc_y_melina`: 0-18 | 19-47.
    #[test]
    fn con_dos_equipos_da_el_reparto_de_t33() {
        let m = manifiesto(&[(0, 18), (19, 47)]);
        let d = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap();
        assert_eq!(
            (rangos(&d), d.reserva),
            ((18, 0, vec![(0, 19, 47)]), vec![])
        );
    }

    /// T3.3 `gptoss_con_tres_equipos...`: 0-3 | 4-29 | 30-35, en orden de llegada.
    #[test]
    fn con_tres_equipos_da_el_reparto_de_t33() {
        let m = manifiesto(&[(0, 3), (4, 29), (30, 35)]);
        let mo = modelo(GPTOSS_CAPA, 36, GPTOSS_EXTRA);
        let d = decidir(&mo, &pc(), &[servidor(), melina()], &m).unwrap();
        assert_eq!(rangos(&d), (3, 0, vec![(0, 4, 29), (1, 30, 35)]));
        assert!(d.reserva.is_empty());
    }

    /// T3.3 `q6_con_tres_equipos_elige_dos`: el tercero queda de reserva.
    #[test]
    fn el_equipo_que_sobra_queda_de_reserva() {
        let m = manifiesto(&[(0, 5), (6, 47)]);
        let d = decidir(
            &modelo(Q6_CAPA, 48, Q6_EXTRA),
            &pc(),
            &[servidor(), melina()],
            &m,
        )
        .unwrap();
        // El servidor (mas RAM) es el unico nodo; MELINA queda de reserva.
        assert_eq!((rangos(&d).2, d.reserva), (vec![(0, 6, 47)], vec![1]));
    }

    #[test]
    fn un_manifiesto_sin_el_corte_del_reparto_da_error_claro() {
        let m = manifiesto(&[(0, 23), (24, 47)]);
        let e = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap_err();
        assert!(e.contains("0..=18") && e.contains("0-23,24-47"), "{e}");
    }

    /// T3.10: con v2 el reparto cae donde sea; sin sha256 de referencia y con la cabeza solo al final.
    #[test]
    fn un_manifiesto_v2_acepta_cualquier_corte() {
        let m = manifiesto_v2(&[(0, 23), (24, 47)]);
        let d = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap();
        assert_eq!(rangos(&d), (18, 0, vec![(0, 19, 47)]));
        assert_eq!(d.propio.sha256, None);
        assert!(d.propio.sin_cabeza && !d.nodos[0].1.sin_cabeza);
        assert_eq!(d.propio.archivo, "m-0-18-sc.gguf");
        assert_eq!(d.nodos[0].1.archivo, "m-19-47.gguf");
        // Un corte que si esta en el manifiesto conserva su sha256.
        let m = manifiesto_v2(&[(0, 18), (19, 47)]);
        let d = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap();
        assert!(d.propio.sha256.is_some());
    }
}
