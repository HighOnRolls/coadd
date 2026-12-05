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

/// Espera por defecto de presentaciones (`--espera-nodos-s`).
pub const ESPERA_NODOS_S: u64 = 60;
/// Tope de espera de una respuesta del otro lado (la asignacion llega tras la ventana de espera).
const ESPERA_MENSAJE: Duration = Duration::from_secs(900);
/// Pausa entre reintentos del nodo que no encuentra al coordinador.
const PAUSA_REINTENTO: Duration = Duration::from_secs(3);
/// Cuanto insiste el nodo con el coordinador antes de rendirse.
const ESPERA_COORDINADOR: Duration = Duration::from_secs(600);

// ---------------------------------------------------------------- reparto (puro)

/// Resultado de aplicar las reglas de `planificar` contra los cortes del manifiesto.
#[derive(Debug, PartialEq)]
pub struct Decision {
    /// Indice (en `manifiesto.bloques`) del bloque del coordinador.
    pub propio: usize,
    /// (candidato, indice en `manifiesto.bloques`), en orden de capas.
    pub nodos: Vec<(usize, usize)>,
    /// Candidatos sin bloque: quedan de reserva.
    pub reserva: Vec<usize>,
    pub reglas: Vec<String>,
}

/// El coordinador va primero; `candidatos` en orden de llegada. Cada bloque del reparto tiene
/// que coincidir con un corte del manifiesto (no se corta nada a medida, T3.2).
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
        return Err(
            "con los equipos presentes el modelo entra en el coordinador: no hay nada que repartir"
                .into(),
        );
    }
    let mut propio_i = None;
    let mut nodos = Vec::new();
    for b in &r.bloques {
        let i = man
            .bloques
            .iter()
            .position(|m| m.desde as usize == b.desde && m.hasta as usize == b.hasta)
            .ok_or_else(|| {
                let cortes: Vec<String> = man
                    .bloques
                    .iter()
                    .map(|m| format!("{}-{}", m.desde, m.hasta))
                    .collect();
                format!(
                    "el reparto pide las capas {}..={} y el manifiesto solo tiene los cortes {}: \
                     regenerarlo con esos cortes (dei bloque manifiesto --cortes)",
                    b.desde,
                    b.hasta,
                    cortes.join(",")
                )
            })?;
        if b.equipo == 0 {
            propio_i = Some(i);
        } else {
            nodos.push((b.equipo - 1, i));
        }
    }
    let propio_i = propio_i.ok_or("el reparto no le dio bloque al coordinador")?;
    if man.bloques[propio_i].desde != 0 {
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
/// no, lo baja con la logica de `dei bloque bajar`. Devuelve si hizo falta bajarlo.
fn asegurar_bloque(
    url: &str,
    ruta_manifiesto: &Path,
    man: &Manifiesto,
    indice: usize,
    carpeta: &Path,
) -> Result<bool, String> {
    let b = &man.bloques[indice];
    let destino = carpeta_bloques(carpeta).join(&b.archivo);
    if destino.is_file()
        && dei_carga::verificar_sha256(&destino, &b.sha256, false)
            .is_ok_and(|(real, _)| real.eq_ignore_ascii_case(&b.sha256))
    {
        eprintln!(
            "bloque {}..={} ya esta en {} (sha256 verificado): no se baja nada",
            b.desde,
            b.hasta,
            destino.display()
        );
        return Ok(false);
    }
    std::fs::create_dir_all(carpeta_bloques(carpeta)).map_err(|e| e.to_string())?;
    eprintln!("bajando el bloque {}..={} de {url}", b.desde, b.hasta);
    let r = crate::bajar::bajar(
        url,
        (b.desde, b.hasta, b.sin_cabeza),
        ruta_manifiesto,
        &destino,
    )?;
    eprintln!(
        "bloque {}..={} listo: {} bytes bajados en {} pedidos",
        b.desde, b.hasta, r.bytes_bajados, r.pedidos
    );
    Ok(true)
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
    pub relay: String,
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

/// Una vuelta: conecta con el coordinador, trae y verifica el manifiesto, se presenta, espera la
/// asignacion, baja el bloque y avisa `listo`. `Ok(false)`: el coordinador lo dejo de reserva.
async fn una_vuelta(red: &Arc<Red>, cfg: &ConfigNodo, coord: PeerId) -> Result<bool, String> {
    let dir: Multiaddr = format!("{}/p2p-circuit/p2p/{}", cfg.relay, cfg.coordinador)
        .parse()
        .map_err(|e| format!("direccion del coordinador invalida: {e}"))?;
    red.conectar(dir).await.map_err(|e| e.to_string())?;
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
    let i = man
        .bloques
        .iter()
        .position(|b| {
            (b.desde, b.hasta, b.sin_cabeza) == (a.desde, a.hasta, a.sin_cabeza)
                && b.sha256.eq_ignore_ascii_case(&a.sha256)
        })
        .ok_or("la asignacion no coincide con ningun bloque del manifiesto")?;
    let (url, carpeta) = (cfg.url.clone(), cfg.carpeta.clone());
    tokio::task::spawn_blocking(move || asegurar_bloque(&url, &ruta_man, &man, i, &carpeta))
        .await
        .map_err(|e| e.to_string())??;
    c.enviar(Mensaje::Listo(Listo {
        desde: a.desde,
        hasta: a.hasta,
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

pub struct OpcionesCoord {
    pub relay: String,
    pub nodos: Option<usize>,
    pub espera_nodos: Duration,
    pub espera_bloques: Duration,
    pub manifiesto: PathBuf,
    pub url: String,
    pub modelo: PathBuf,
    pub carpeta: PathBuf,
    pub tope_ram_gb: Option<f64>,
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
                let _ = c.enviar(error_msg("reserva", "llegaste despues del reparto; quedas de reserva")).await;
            }
        }
    }
}

/// Espera presentaciones hasta `nodos` o `espera_nodos`; un mismo nodo que se presenta de nuevo
/// reemplaza a su presentacion anterior.
async fn juntar(
    entrantes: &mut mpsc::Receiver<(PeerId, Conexion)>,
    presentadas: &mut mpsc::Receiver<Presentada>,
    tx: &mpsc::Sender<Presentada>,
    manifiesto: &Arc<String>,
    o: &OpcionesCoord,
) -> Vec<Presentada> {
    let mut juntas: Vec<Presentada> = Vec::new();
    let limite = tokio::time::sleep(o.espera_nodos);
    tokio::pin!(limite);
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
                eprintln!("nodo {} presentado ({} de {})", p.0, juntas.len() + 1,
                    o.nodos.map_or("?".into(), |n| n.to_string()));
                juntas.retain(|j| j.0 != p.0);
                juntas.push(p);
            }
        }
    }
    juntas
}

/// Espera `listo` de un nodo (la conexion sigue abierta desde la presentacion).
async fn esperar_listo(peer: PeerId, mut c: Conexion, espera: Duration) -> Result<(), String> {
    match recibir(&mut c, espera).await {
        Ok(Mensaje::Listo(l)) => {
            eprintln!("nodo {peer}: listo con las capas {}..={}", l.desde, l.hasta);
            Ok(())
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
    let modelo = ModeloBytes::desde_gguf(&o.modelo)?;
    let carpeta = o.carpeta.clone();
    let json_propio = tokio::task::spawn_blocking(move || equipo_local(&carpeta))
        .await
        .map_err(|e| e.to_string())??;
    let propio = equipo_de(&json_propio, o.tope_ram_gb)?;

    let relay: Multiaddr = o
        .relay
        .parse()
        .map_err(|e| format!("--relay invalido: {e}"))?;
    let circuito = tokio::time::timeout(Duration::from_secs(30), red.reservar(relay))
        .await
        .map_err(|_| "relay inalcanzable: sin respuesta en 30 s".to_string())?
        .map_err(|e| e.to_string())?;
    eprintln!("coordinador escuchando en {circuito}");
    let mut entrantes = red.aceptar().map_err(|e| e.to_string())?;
    let (tx, mut presentadas) = mpsc::channel::<Presentada>(16);
    let manifiesto = Arc::new(texto);
    eprintln!(
        "esperando nodos ({} s{})",
        o.espera_nodos.as_secs(),
        o.nodos.map_or(String::new(), |n| format!(" o {n} nodos"))
    );
    let juntas = juntar(&mut entrantes, &mut presentadas, &tx, &manifiesto, o).await;
    // Desde aca, quien llegue queda de reserva.
    tokio::spawn(reserva_tardia(entrantes, presentadas, tx, manifiesto));
    if juntas.is_empty() {
        return Err(format!(
            "ningun nodo se presento en {} s",
            o.espera_nodos.as_secs()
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
    let d = decidir(&modelo, &propio, &equipos, &man)?;
    for r in &d.reglas {
        eprintln!("{r}");
    }
    let b0 = &man.bloques[d.propio];
    eprintln!("coordinador: capas {}..={}", b0.desde, b0.hasta);
    let mut conns: Vec<Option<(PeerId, Conexion)>> = Vec::new();
    let mut asignados: Vec<(PeerId, usize)> = Vec::new();
    let mut por_nodo: Vec<Option<Conexion>> = validas.iter().map(|_| None).collect();
    let mut peers: Vec<PeerId> = Vec::new();
    for (peer, _, c) in validas {
        peers.push(peer);
        conns.push(Some((peer, c)));
    }
    for (cand, i) in &d.nodos {
        let b = &man.bloques[*i];
        let (peer, mut c) = conns[*cand].take().ok_or("candidato repetido")?;
        eprintln!("nodo {peer}: capas {}..={}", b.desde, b.hasta);
        c.enviar(Mensaje::Asignacion(Asignacion {
            desde: b.desde,
            hasta: b.hasta,
            sin_cabeza: b.sin_cabeza,
            sha256: b.sha256.to_ascii_lowercase(),
        }))
        .await
        .map_err(|e| format!("nodo {peer}: {e}"))?;
        asignados.push((peer, *i));
        por_nodo[*cand] = Some(c);
    }
    for (peer, c) in conns.iter_mut().filter_map(|c| c.as_mut()) {
        eprintln!("nodo {peer}: de reserva (el modelo ya esta repartido)");
        let _ = c
            .enviar(error_msg("reserva", "el reparto no necesito este equipo"))
            .await;
    }

    // Mi bloque y el de los nodos se bajan a la vez.
    let (url, ruta_man, carpeta) = (o.url.clone(), o.manifiesto.clone(), o.carpeta.clone());
    let man2 = man.clone();
    let propio_i = d.propio;
    let mio = tokio::task::spawn_blocking(move || {
        asegurar_bloque(&url, &ruta_man, &man2, propio_i, &carpeta)
    });
    let esperas: Vec<_> = por_nodo
        .into_iter()
        .zip(&peers)
        .filter_map(|(c, p)| c.map(|c| tokio::spawn(esperar_listo(*p, c, o.espera_bloques))))
        .collect();
    mio.await.map_err(|e| e.to_string())??;
    for e in esperas {
        e.await.map_err(|e| e.to_string())??;
    }

    let relay = &o.relay;
    let nodos = asignados
        .iter()
        .map(|(peer, i)| {
            let b = &man.bloques[*i];
            NodoPlan {
                multiaddr: format!("{relay}/p2p-circuit/p2p/{peer}"),
                ruta: None,
                origen: Some(b.archivo.clone()),
                desde: b.desde,
                hasta: b.hasta,
                sha256: b.sha256.to_ascii_lowercase(),
            }
        })
        .collect();
    let plan = Plan {
        modelo: o.modelo.clone(),
        contexto_max: crate::plan::contexto_por_defecto(),
        primer_bloque: PrimerBloque {
            ruta: carpeta_bloques(&o.carpeta).join(&b0.archivo),
            hasta: b0.hasta,
        },
        nodos,
        respaldos: Vec::new(),
    };
    plan.validar()?;
    Ok(plan)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::manifiesto::{BloqueManifiesto, ModeloOrigen};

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
        }
    }

    /// T3.3 con un solo equipo: el modelo entra en el coordinador y no hay reparto.
    #[test]
    fn con_un_equipo_no_hay_nada_que_repartir() {
        let m = manifiesto(&[(0, 47)]);
        let e = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[], &m).unwrap_err();
        assert!(e.contains("entra en el coordinador"), "{e}");
    }

    /// T3.3 `q6_pc_y_melina`: 0-18 | 19-47.
    #[test]
    fn con_dos_equipos_da_el_reparto_de_t33() {
        let m = manifiesto(&[(0, 18), (19, 47)]);
        let d = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap();
        assert_eq!((d.propio, d.nodos, d.reserva), (0, vec![(0, 1)], vec![]));
    }

    /// T3.3 `gptoss_con_tres_equipos...`: 0-3 | 4-29 | 30-35, en orden de llegada.
    #[test]
    fn con_tres_equipos_da_el_reparto_de_t33() {
        let m = manifiesto(&[(0, 3), (4, 29), (30, 35)]);
        let mo = modelo(GPTOSS_CAPA, 36, GPTOSS_EXTRA);
        let d = decidir(&mo, &pc(), &[servidor(), melina()], &m).unwrap();
        assert_eq!((d.propio, d.nodos), (0, vec![(0, 1), (1, 2)]));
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
        assert_eq!((d.nodos, d.reserva), (vec![(0, 1)], vec![1]));
    }

    #[test]
    fn un_manifiesto_sin_el_corte_del_reparto_da_error_claro() {
        let m = manifiesto(&[(0, 23), (24, 47)]);
        let e = decidir(&modelo(Q6_CAPA, 48, Q6_EXTRA), &pc(), &[melina()], &m).unwrap_err();
        assert!(e.contains("0..=18") && e.contains("0-23,24-47"), "{e}");
    }
}
