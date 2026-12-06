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
/// Espera maxima de la reserva en el relay.
const ESPERA_RESERVA: Duration = Duration::from_secs(20);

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
fn parsear_relay(t: &str) -> Result<Multiaddr, String> {
    let dir: Multiaddr = t
        .parse()
        .map_err(|e| format!("la direccion del relay no es valida ({t}): {e}"))?;
    match dir.iter().last() {
        Some(multiaddr::Protocol::P2p(_)) => Ok(dir),
        _ => Err(format!(
            "la direccion del relay no termina en /p2p/<id>: {t}"
        )),
    }
}

impl Invitacion {
    fn validar(&self) -> Result<(), String> {
        if self.red.trim().is_empty() {
            return Err("el nombre de la red esta vacio".into());
        }
        parsear_relay(&self.relay)?;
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

/// `dei invitacion crear`: imprime el codigo (o lo escribe en `salida`).
pub fn crear(
    red: &str,
    relay: &str,
    coordinador: &str,
    url_modelo: &str,
    manifiesto: &Path,
    clave_red: &Path,
    salida: Option<&Path>,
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
        relay: relay.to_string(),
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

/// Carpeta de datos: la forzada, `%LOCALAPPDATA%\DEI` o `~/.local/share/dei`.
pub fn carpeta_datos(forzada: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(c) = forzada {
        return Ok(c.to_path_buf());
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(l).join("DEI"));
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
    pub verbose: bool,
}

/// Se conecta al relay con la clave y reserva un lugar; devuelve el PeerId propio.
fn reservar(identidad: &Path, psk: &Path, relay: Multiaddr) -> Result<PeerId, String> {
    let clave = cargar_o_crear_clave(identidad).map_err(|e| e.to_string())?;
    let psk = cargar_clave_red(psk).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let red =
            Red::iniciar_con(clave, false, None, false, Some(psk)).map_err(|e| e.to_string())?;
        // Primero se marca el relay: con clave distinta el handshake falla con MSG_CLAVE_RED;
        // la reserva sola solo dice "el listener se cerro".
        let reserva = async {
            red.conectar(relay.clone()).await?;
            red.reservar(relay.clone()).await
        };
        match tokio::time::timeout(ESPERA_RESERVA, reserva).await {
            Ok(Ok(_)) => Ok(red.peer_id),
            Ok(Err(e)) => {
                let e = e.to_string();
                Err(if e.contains(MSG_CLAVE_RED) {
                    format!("clave rechazada: {MSG_CLAVE_RED} (pedir una invitacion nueva)")
                } else {
                    format!("relay inalcanzable ({relay}): {e}")
                })
            }
            Err(_) => Err(format!(
                "relay inalcanzable ({relay}): sin respuesta en {} s",
                ESPERA_RESERVA.as_secs()
            )),
        }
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
    let relay = parsear_relay(&inv.relay)?;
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
    let peer = reservar(&identidad, &psk, relay)?;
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
            relay: inv.relay.clone(),
            coordinador: inv.coordinador.clone(),
            url: inv.modelo.url.clone(),
            manifiesto: inv.manifiesto.clone(),
            carpeta: carpeta.clone(),
            tope_ram_gb,
        }),
    };
    crate::nodo::ejecutar(crate::nodo::OpcionesNodo {
        escuchar: None,
        relay: Some(&inv.relay),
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
        solo_relay: false,
        sin_lan_directa: false,
        clave_red: Some(&psk),
        espera_relay_s: 20.0,
        reintentos_relay: 0,
        tope_ram_gb,
        automatico,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ejemplo() -> Invitacion {
        Invitacion {
            v: 1,
            red: "prueba".into(),
            relay: format!("/dns4/relay.ejemplo.org/tcp/4001/p2p/{}", PeerId::random()),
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

    #[test]
    fn relay_ip4_y_dns4_pero_no_sin_p2p() {
        let id = PeerId::random();
        assert!(parsear_relay(&format!("/ip4/1.2.3.4/tcp/4001/p2p/{id}")).is_ok());
        assert!(parsear_relay(&format!("/dns4/localhost/tcp/4001/p2p/{id}")).is_ok());
        assert!(parsear_relay("/dns4/localhost/tcp/4001").is_err());
    }
}
