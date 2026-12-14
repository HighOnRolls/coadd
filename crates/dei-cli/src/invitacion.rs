// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei invitacion crear` y `dei unirme` (T3.4): un codigo de texto trae red, relay, coordinador,
//! modelo, manifiesto y clave de red. Formato en docs/PROTOCOLO.md, seccion "Invitacion".

use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use dei_red::transporte::{
    MSG_CLAVE_RED, cargar_clave_red, cargar_o_crear_clave, guardar_clave_red,
};
use dei_red::{Multiaddr, PeerId, Red, multiaddr};
use serde::{Deserialize, Serialize};

const PREFIJO: &str = "dei1.";
const VERSION: u64 = 1;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ModeloInvitacion {
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Invitacion {
    pub v: u64,
    pub red: String,
    pub relay: String,
    /// Relays alternativos (T3.19), en orden, despues de `relay`. Una invitacion vieja no lo trae.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relays: Vec<String>,
    /// R1: cuales de los relays son abiertos (sin clave de red: no se les hace pnet y no son
    /// miembros). Una invitacion vieja no lo trae: sus relays se tratan como hasta ahora.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abiertos: Vec<String>,
    pub coordinador: String,
    pub modelo: ModeloInvitacion,
    pub manifiesto: String,
    pub clave_red: String,
}

/// CRC32 (IEEE, el de zip/png), bit a bit: son pocos bytes y no vale una dependencia.
fn crc32(datos: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for b in datos {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn es_hex(s: &str, largo: usize) -> bool {
    s.len() == largo && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn de_hex_32(s: &str) -> [u8; 32] {
    let mut r = [0u8; 32];
    for (i, b) in r.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0);
    }
    r
}

/// Relay con `/p2p/<id>` al final (acepta `/ip4`, `/ip6`, `/dns4` y `/dns6`).
pub(crate) fn parsear_relay(t: &str) -> Result<Multiaddr, String> {
    let dir: Multiaddr = t
        .parse()
        .map_err(|e| format!("la direccion del relay no es valida ({t}): {e}"))?;
    // libp2p acepta cualquier texto como nombre DNS: se pide un nombre de host razonable (T3.19).
    for p in dir.iter() {
        if let multiaddr::Protocol::Dns4(n)
        | multiaddr::Protocol::Dns6(n)
        | multiaddr::Protocol::Dns(n) = p
            && !nombre_dns_valido(&n)
        {
            return Err(format!(
                "el nombre del relay no es un nombre de host valido ({n:?}): {t}"
            ));
        }
    }
    match dir.iter().last() {
        Some(multiaddr::Protocol::P2p(_)) => Ok(dir),
        _ => Err(format!(
            "la direccion del relay no termina en /p2p/<id>: {t}"
        )),
    }
}

/// Letras, digitos, `-` y `.`, sin etiquetas vacias ni de mas de 63 caracteres, 253 en total.
fn nombre_dns_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 253
        && n.split('.').all(|e| {
            !e.is_empty()
                && e.len() <= 63
                && !e.starts_with('-')
                && !e.ends_with('-')
                && e.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl Invitacion {
    /// `relay` y despues los alternativos, en orden de preferencia.
    pub fn todos_los_relays(&self) -> Vec<String> {
        std::iter::once(self.relay.clone())
            .chain(self.relays.iter().cloned())
            .collect()
    }

    fn validar(&self) -> Result<(), String> {
        if self.red.trim().is_empty() {
            return Err("el nombre de la red esta vacio".into());
        }
        let todos = self.todos_los_relays();
        for (i, r) in todos.iter().enumerate() {
            parsear_relay(r)?;
            if todos[..i].contains(r) {
                return Err(format!("el relay {r} esta repetido en la invitacion"));
            }
        }
        if let Some(a) = self.abiertos.iter().find(|a| !todos.contains(a)) {
            return Err(format!(
                "el relay abierto {a} no esta entre los relays de la invitacion"
            ));
        }
        self.coordinador
            .parse::<PeerId>()
            .map_err(|e| format!("el coordinador no es un PeerId valido: {e}"))?;
        // http solo hacia este mismo equipo (pruebas locales, T3.6); el resto, cifrado.
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|p| {
                self.modelo
                    .url
                    .strip_prefix(p)
                    .is_some_and(|r| r.is_empty() || r.starts_with([':', '/']))
            });
        if !self.modelo.url.starts_with("https://") && !local {
            return Err("la url del modelo tiene que empezar con https://".into());
        }
        if !es_hex(&self.modelo.sha256, 64) || !es_hex(&self.manifiesto, 64) {
            return Err(
                "el sha256 del modelo y el del manifiesto son 64 digitos hexadecimales".into(),
            );
        }
        if !es_hex(&self.clave_red, 64) {
            return Err("la clave de red son 64 digitos hexadecimales (32 bytes)".into());
        }
        Ok(())
    }

    pub fn codificar(&self) -> Result<String, String> {
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        Ok(format!(
            "{PREFIJO}{}.{:08x}",
            URL_SAFE_NO_PAD.encode(&json),
            crc32(json.as_bytes())
        ))
    }

    pub fn decodificar(texto: &str) -> Result<Invitacion, String> {
        let mal = "codigo mal copiado: revisar que este completo, sin espacios ni saltos de linea";
        let resto = texto
            .trim()
            .strip_prefix(PREFIJO)
            .ok_or("no parece un codigo de invitacion de DEI (tiene que empezar con dei1.)")?;
        let (b64, crc) = resto.rsplit_once('.').ok_or(mal)?;
        let json = URL_SAFE_NO_PAD.decode(b64).map_err(|_| mal)?;
        if format!("{:08x}", crc32(&json)) != crc.to_ascii_lowercase() {
            return Err(mal.into());
        }
        let valor: serde_json::Value = serde_json::from_slice(&json)
            .map_err(|e| format!("la invitacion no es un JSON valido: {e}"))?;
        let v = valor.get("v").and_then(|v| v.as_u64());
        if v != Some(VERSION) {
            return Err(format!(
                "version de invitacion desconocida ({}): actualizar dei",
                v.map_or("falta el campo v".to_string(), |v| v.to_string())
            ));
        }
        let inv: Invitacion = serde_json::from_value(valor)
            .map_err(|e| format!("invitacion incompleta o invalida: {e}"))?;
        inv.validar()?;
        Ok(inv)
    }
}

/// `dei invitacion crear`: imprime el codigo (o lo escribe en `salida`). `relays` en orden de
/// preferencia: el primero es `relay` de la invitacion y el resto va en `relays` (T3.19).
// shortcut: 8 argumentos; agrupar en una struct si se suma otro.
#[allow(clippy::too_many_arguments)]
pub fn crear(
    red: &str,
    relays: &[String],
    coordinador: &str,
    url_modelo: &str,
    manifiesto: &Path,
    clave_red: &Path,
    salida: Option<&Path>,
    abiertos: &[String],
) -> Result<(), String> {
    let texto = std::fs::read_to_string(manifiesto)
        .map_err(|e| format!("no se pudo leer {}: {e}", manifiesto.display()))?;
    let m: crate::manifiesto::Manifiesto = toml::from_str(&texto)
        .map_err(|e| format!("manifiesto invalido en {}: {e}", manifiesto.display()))?;
    m.validar()?;
    let sha_manifiesto = dei_carga::sha256_archivo(manifiesto).map_err(|e| e.to_string())?;
    let psk = cargar_clave_red(clave_red)
        .map_err(|e| e.to_string())?
        .to_string();
    let hex = psk.lines().last().unwrap_or_default().to_string();
    let inv = Invitacion {
        v: VERSION,
        red: red.to_string(),
        relay: relays.first().cloned().ok_or("falta al menos un relay")?,
        relays: relays.iter().skip(1).cloned().collect(),
        abiertos: abiertos.to_vec(),
        coordinador: coordinador.to_string(),
        modelo: ModeloInvitacion {
            url: url_modelo.to_string(),
            sha256: m.modelo.sha256.to_ascii_lowercase(),
            bytes: m.modelo.bytes,
        },
        manifiesto: sha_manifiesto,
        clave_red: hex,
    };
    inv.validar()?;
    let codigo = inv.codificar()?;
    eprintln!(
        "AVISO: el codigo da acceso a la red; no publicarlo ni mandarlo por canales abiertos."
    );
    match salida {
        Some(s) => std::fs::write(s, format!("{codigo}\n"))
            .map_err(|e| format!("no se pudo escribir {}: {e}", s.display()))?,
        None => println!("{codigo}"),
    }
    Ok(())
}

/// N1: `<base>\Coadd`; si solo existe la carpeta vieja `<base>\DEI`, la mueve una vez (renombre
/// atomico). Si no se puede mover (algo la tiene abierta), sigue usando la vieja: no se pierden datos.
pub fn carpeta_datos_en(base: &Path) -> PathBuf {
    let nueva = base.join("Coadd");
    let vieja = base.join("DEI");
    if !nueva.exists() && vieja.is_dir() && std::fs::rename(&vieja, &nueva).is_err() {
        return vieja;
    }
    nueva
}

/// Carpeta de datos: la forzada, `%LOCALAPPDATA%\Coadd` o `~/.local/share/dei`.
pub fn carpeta_datos(forzada: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(c) = forzada {
        return Ok(c.to_path_buf());
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        return Ok(carpeta_datos_en(Path::new(&l)));
    }
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local").join("share").join("dei"))
        .ok_or_else(|| "no hay carpeta de datos: pasar --carpeta".to_string())
}

/// Configuracion que `dei unirme` deja guardada (la clave de red va aparte, en `red.psk`).
#[derive(Serialize)]
struct Configuracion<'a> {
    red: &'a str,
    relay: &'a str,
    relays: &'a [String],
    /// R3: los relays abiertos de la invitacion (la app del miembro los necesita para llegar al coordinador).
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    abiertos: &'a [String],
    coordinador: &'a str,
    modelo: &'a ModeloInvitacion,
    manifiesto: &'a str,
    tope_ram_gb: Option<f64>,
}

pub struct OpcionesUnirme<'a> {
    pub codigo: &'a str,
    pub carpeta: Option<&'a Path>,
    pub tope_ram_gb: Option<f64>,
    pub bloque: Option<(u32, u32)>,
    /// Sin bloque manual: reservar y volver, sin esperar la asignacion automatica (T3.4).
    pub solo_reservar: bool,
    /// Segundos que se espera a cada relay antes de pasar al siguiente (T3.19).
    pub espera_conexion_relay_s: f64,
    /// SOLO PARA PRUEBAS (T3.19): sin DCUtR ni conexiones directas; todo por relay.
    pub solo_relay: bool,
    pub verbose: bool,
}

/// Se conecta a los relays con la clave, en orden, y reserva un lugar; devuelve el PeerId propio.
/// Sirve con que responda uno; los que no contestan en `espera` se anotan y se sigue (T3.19).
fn reservar(
    identidad: &Path,
    psk: &Path,
    relays: &[Multiaddr],
    espera: Duration,
) -> Result<PeerId, String> {
    let clave = cargar_o_crear_clave(identidad).map_err(|e| e.to_string())?;
    let psk = cargar_clave_red(psk).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let red =
            Red::iniciar_con(clave, false, None, false, Some(psk)).map_err(|e| e.to_string())?;
        let mut fallos = Vec::new();
        for relay in relays {
            // Primero se marca el relay: con clave distinta el handshake falla con MSG_CLAVE_RED;
            // la reserva sola solo dice "el listener se cerro".
            let reserva = async {
                red.conectar(relay.clone()).await?;
                red.reservar(relay.clone()).await
            };
            match tokio::time::timeout(espera, reserva).await {
                Ok(Ok(_)) => return Ok(red.peer_id),
                Ok(Err(e)) => {
                    let e = e.to_string();
                    if e.contains(MSG_CLAVE_RED) {
                        return Err(format!(
                            "clave rechazada: {MSG_CLAVE_RED} (pedir una invitacion nueva)"
                        ));
                    }
                    fallos.push(format!("relay inalcanzable ({relay}): {e}"));
                }
                Err(_) => fallos.push(format!(
                    "relay inalcanzable ({relay}): sin respuesta en {} s",
                    espera.as_secs_f64()
                )),
            }
            eprintln!("{}; pruebo el siguiente", fallos.last().map_or("", |f| f));
        }
        Err(fallos.join("; "))
    })
}

/// `dei unirme <codigo>`.
pub fn unirme(o: OpcionesUnirme<'_>) -> Result<(), String> {
    let inv = Invitacion::decodificar(o.codigo)?;
    if let Some(t) = o.tope_ram_gb
        && !(t.is_finite() && t > 0.0)
    {
        return Err("--tope-ram-gb tiene que ser un numero > 0".into());
    }
    if !(o.espera_conexion_relay_s.is_finite() && o.espera_conexion_relay_s > 0.0) {
        return Err("--espera-conexion-relay-s tiene que ser un numero > 0".into());
    }
    let relays_inv = inv.todos_los_relays();
    // R1: los relays que la invitacion marca como abiertos se marcan sin pnet.
    let abiertos: Vec<Multiaddr> = inv.abiertos.iter().filter_map(|a| a.parse().ok()).collect();
    dei_red::transporte::fijar_relays_abiertos(&abiertos);
    let relays = relays_inv
        .iter()
        .map(|r| parsear_relay(r))
        .collect::<Result<Vec<_>, _>>()?;
    let carpeta = carpeta_datos(o.carpeta)?;
    // Opcion > tope.json de la pagina local (T3.7) > invitacion (sin campo todavia) (T3.5c).
    let tope_ram_gb = crate::app::tope_con_log(o.tope_ram_gb, &carpeta);
    std::fs::create_dir_all(&carpeta)
        .map_err(|e| format!("no se pudo crear {}: {e}", carpeta.display()))?;
    let psk = carpeta.join("red.psk");
    // Una invitacion de otra red reemplaza la clave anterior.
    if psk.exists() {
        let igual = cargar_clave_red(&psk)
            .map(|c| c.to_string().lines().last() == Some(inv.clave_red.as_str()))
            .unwrap_or(false);
        if !igual {
            std::fs::remove_file(&psk).map_err(|e| e.to_string())?;
        }
    }
    if !psk.exists() {
        guardar_clave_red(&psk, de_hex_32(&inv.clave_red.to_ascii_lowercase()))
            .map_err(|e| e.to_string())?;
    }
    let config = Configuracion {
        red: &inv.red,
        relay: &inv.relay,
        relays: &inv.relays,
        abiertos: &inv.abiertos,
        coordinador: &inv.coordinador,
        modelo: &inv.modelo,
        manifiesto: &inv.manifiesto,
        tope_ram_gb,
    };
    std::fs::write(
        carpeta.join("invitacion.json"),
        serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let identidad = carpeta.join("identidad.key");
    let peer = reservar(
        &identidad,
        &psk,
        &relays,
        Duration::from_secs_f64(o.espera_conexion_relay_s),
    )?;
    println!("red: {}", inv.red);
    println!("PeerId: {peer}");
    println!("configuracion guardada en {}", carpeta.display());
    println!("listo: esperando un bloque");
    let automatico = match o.bloque {
        Some((desde, hasta)) => {
            if desde > hasta {
                return Err("--desde tiene que ser <= --hasta".into());
            }
            // Asignacion manual: el nodo baja el bloque del coordinador al recibir la asignacion (T1.11).
            eprintln!(
                "capas {desde}..={hasta}: el bloque se baja del coordinador al recibir la asignacion"
            );
            None
        }
        None if o.solo_reservar => return Ok(()),
        // T3.6: sin capas a mano, el coordinador asigna el bloque.
        None => Some(crate::automatico::ConfigNodo {
            relays: relays_inv.clone(),
            coordinador: inv.coordinador.clone(),
            url: inv.modelo.url.clone(),
            manifiesto: inv.manifiesto.clone(),
            carpeta: carpeta.clone(),
            tope_ram_gb,
        }),
    };
    crate::nodo::ejecutar(crate::nodo::OpcionesNodo {
        escuchar: None,
        relay: &relays_inv,
        espera_conexion_relay_s: o.espera_conexion_relay_s,
        clave: &identidad,
        hilos: 0,
        precargar: true,
        verificar_siempre: false,
        sin_repack: false,
        flash_attn: Default::default(),
        prefetch_expertos: 0,
        bloques: Some(carpeta.join("bloques")),
        verbose: o.verbose,
        demora: Default::default(),
        inactividad_seg: 120.0,
        solo_relay: o.solo_relay,
        sin_lan_directa: false,
        clave_red: Some(&psk),
        espera_relay_s: 2.0,
        reintentos_relay: 0,
        tope_ram_gb,
        automatico,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn la_carpeta_vieja_dei_se_mueve_una_sola_vez_a_coadd() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir(t.path().join("DEI")).unwrap();
        std::fs::write(t.path().join("DEI").join("red.psk"), "x").unwrap();
        let c = carpeta_datos_en(t.path());
        assert_eq!(c, t.path().join("Coadd"));
        assert_eq!(std::fs::read_to_string(c.join("red.psk")).unwrap(), "x");
        assert!(!t.path().join("DEI").exists());
        // Segunda vez: ya existe Coadd, no se toca; con una DEI nueva tampoco se pisa.
        std::fs::create_dir(t.path().join("DEI")).unwrap();
        assert_eq!(carpeta_datos_en(t.path()), c);
        assert!(t.path().join("DEI").exists());
        // Instalacion limpia: ni una ni otra, devuelve la nueva sin crearla.
        let v = tempfile::tempdir().unwrap();
        assert_eq!(carpeta_datos_en(v.path()), v.path().join("Coadd"));
    }

    fn ejemplo() -> Invitacion {
        Invitacion {
            v: 1,
            red: "prueba".into(),
            relay: format!("/dns4/relay.ejemplo.org/tcp/4001/p2p/{}", PeerId::random()),
            relays: Vec::new(),
            abiertos: Vec::new(),
            coordinador: PeerId::random().to_string(),
            modelo: ModeloInvitacion {
                url: "https://huggingface.co/x/y/resolve/main/m.gguf".into(),
                sha256: "a".repeat(64),
                bytes: 123,
            },
            manifiesto: "b".repeat(64),
            clave_red: "c".repeat(64),
        }
    }

    #[test]
    fn crc32_conocido() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn ida_y_vuelta() {
        let i = ejemplo();
        let c = i.codificar().unwrap();
        assert!(c.starts_with("dei1."));
        assert_eq!(Invitacion::decodificar(&format!(" {c}\n")).unwrap(), i);
    }

    #[test]
    fn crc_malo_da_codigo_mal_copiado() {
        let c = ejemplo().codificar().unwrap();
        let (cuerpo, _) = c.rsplit_once('.').unwrap();
        let e = Invitacion::decodificar(&format!("{cuerpo}.00000000")).unwrap_err();
        assert!(e.contains("mal copiado"), "{e}");
        // un caracter cambiado en el cuerpo
        let mut malo = c.clone().into_bytes();
        malo[8] = if malo[8] == b'A' { b'B' } else { b'A' };
        let e = Invitacion::decodificar(&String::from_utf8(malo).unwrap()).unwrap_err();
        assert!(e.contains("mal copiado"), "{e}");
        assert!(
            Invitacion::decodificar("hola")
                .unwrap_err()
                .contains("dei1.")
        );
    }

    /// Arma un codigo con CRC valido a partir de un JSON a mano.
    fn con_json(json: &str) -> String {
        format!(
            "{PREFIJO}{}.{:08x}",
            URL_SAFE_NO_PAD.encode(json),
            crc32(json.as_bytes())
        )
    }

    #[test]
    fn version_2_y_campo_faltante() {
        let mut v: serde_json::Value = serde_json::to_value(ejemplo()).unwrap();
        v["v"] = 2.into();
        let e = Invitacion::decodificar(&con_json(&v.to_string())).unwrap_err();
        assert!(e.contains("version") && e.contains('2'), "{e}");
        v["v"] = 1.into();
        v.as_object_mut().unwrap().remove("clave_red");
        let e = Invitacion::decodificar(&con_json(&v.to_string())).unwrap_err();
        assert!(e.contains("clave_red"), "{e}");
    }

    #[test]
    fn http_solo_si_la_url_es_de_este_equipo() {
        let con = |url: &str| {
            let mut i = ejemplo();
            i.modelo.url = url.into();
            i.validar()
        };
        assert!(con("http://127.0.0.1:4131/m.gguf").is_ok());
        assert!(con("http://localhost/m.gguf").is_ok());
        assert!(con("http://127.0.0.1.evil.org/m.gguf").is_err());
        assert!(con("http://ejemplo.org/m.gguf").is_err());
    }

    fn dns4(nombre: &str) -> String {
        format!("/dns4/{nombre}/tcp/4001/p2p/{}", PeerId::random())
    }

    #[test]
    fn invitacion_con_y_sin_la_lista_de_relays() {
        // Sin lista: ida y vuelta, y el JSON no trae el campo (formato de siempre).
        let sin = ejemplo();
        let c = sin.codificar().unwrap();
        let json = String::from_utf8(
            URL_SAFE_NO_PAD
                .decode(c.split('.').nth(1).unwrap())
                .unwrap(),
        )
        .unwrap();
        assert!(!json.contains("relays"), "{json}");
        assert_eq!(sin.todos_los_relays(), vec![sin.relay.clone()]);
        // Una invitacion vieja (sin el campo) se decodifica con la lista vacia.
        let viejo = Invitacion::decodificar(&con_json(&json)).unwrap();
        assert!(viejo.relays.is_empty());
        // Con lista: el orden se conserva y `relay` queda primero.
        let mut con = ejemplo();
        con.relays = vec![
            dns4("dei-relay1.duckdns.org"),
            dns4("dei-relay2.duckdns.org"),
        ];
        let d = Invitacion::decodificar(&con.codificar().unwrap()).unwrap();
        assert_eq!(d, con);
        let todos = d.todos_los_relays();
        assert_eq!(todos.len(), 3);
        assert_eq!(todos[0], con.relay);
        assert_eq!(todos[1..], con.relays[..]);
    }

    #[test]
    fn la_lista_de_relays_valida_cada_direccion_y_los_repetidos() {
        let mut i = ejemplo();
        i.relays = vec!["/dns4/dei-relay1.duckdns.org/tcp/4001".into()]; // sin /p2p
        assert!(i.validar().unwrap_err().contains("/p2p/"));
        i.relays = vec!["no es una multiaddr".into()];
        assert!(i.validar().is_err());
        i.relays = vec![i.relay.clone()];
        assert!(i.validar().unwrap_err().contains("repetido"));
        i.relays = vec![dns4("a.duckdns.org")];
        assert!(i.validar().is_ok());
    }

    #[test]
    fn relay_ip4_y_dns4_pero_no_sin_p2p() {
        let id = PeerId::random();
        assert!(parsear_relay(&format!("/ip4/1.2.3.4/tcp/4001/p2p/{id}")).is_ok());
        assert!(parsear_relay(&format!("/dns4/localhost/tcp/4001/p2p/{id}")).is_ok());
        assert!(parsear_relay("/dns4/localhost/tcp/4001").is_err());
        assert!(parsear_relay(&format!("/dns4/dei-relay1.duckdns.org/tcp/4001/p2p/{id}")).is_ok());
        assert!(parsear_relay(&format!("/dns4/dei relay.org/tcp/4001/p2p/{id}")).is_err());
        assert!(parsear_relay(&format!("/dns4//tcp/4001/p2p/{id}")).is_err());
        assert!(parsear_relay(&format!("/dns4/x.org/tcp/70000/p2p/{id}")).is_err());
    }
}
