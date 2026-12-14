// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! R2: el camino exacto de `red crear` (sin relay propio) + `unirme --solo-relay` contra un relay
//! abierto (`dei relay` sin clave de red, con los topes de Hetzner) y un pedido de chat a la API del
//! anfitrion que TIENE que pasar por el miembro (RAM declarada chica: el modelo no entra entero en el
//! coordinador; si entrara, `red crear` termina y la red desaparece, ver docs/reportes/R2.md).
//! Despues: sigue andando >= 60 s (latidos) y, matando el relay y levantandolo de nuevo, el
//! anfitrion y el miembro re-reservan y vuelve a responder.
//!
//! Puertos 4185 (relay), 4187 (directo del anfitrion) y 8166 (API). Baja el bloque del miembro de
//! Hugging Face (necesita internet). `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p
//! dei-cli --test relay_real -- --ignored --nocapture` (debug; sin --release).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use comun::{Proceso, texto_ruta};
use dei_red::transporte::cargar_o_crear_clave;
use serde_json::{Value, json};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO_RELAY: u16 = 4185;
const PUERTO_DIRECTO: u16 = 4187;
const PUERTO_API: u16 = 8166;
const URL_MODELO: &str =
    "https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf";
/// RAM libre declarada de cada equipo: Qwen3-0.6B (0,47 GB) no entra en uno solo.
const RAM_LIBRE_BYTES: u64 = 200_000_000;

type Log = Arc<Mutex<Vec<String>>>;

/// Lanza `dei` (solo con los relays de la invitacion, sin el compilado) y junta stderr en un log.
fn lanzar(args: &[&str], etiqueta: &'static str) -> (Proceso, Log) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .env("DEI_SOLO_RELAYS_REGISTRADOS", "1")
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let log: Log = Arc::default();
    let log2 = log.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {l}");
            log2.lock().unwrap().push(l);
        }
    });
    (Proceso::desde(hijo), log)
}

fn cuenta(log: &Log, texto: &str) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains(texto))
        .count()
}

/// Espera a que `texto` aparezca mas de `antes` veces.
fn esperar_mas(log: &Log, texto: &str, antes: usize, segundos: u64, que: &str) {
    let fin = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < fin {
        if cuenta(log, texto) > antes {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{que}: no aparecio {texto:?} en {segundos} s");
}

fn pedir(prompt: &str) -> Result<String, String> {
    let cuerpo = json!({
        "model": "x",
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 24,
        "temperature": 0,
        "chat_template_kwargs": {"enable_thinking": false}
    })
    .to_string();
    let mut s = TcpStream::connect(("127.0.0.1", PUERTO_API)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{PUERTO_API}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
        cuerpo.len()
    )
    .map_err(|e| e.to_string())?;
    let mut t = String::new();
    s.read_to_string(&mut t).map_err(|e| e.to_string())?;
    if t.get(9..12) != Some("200") {
        return Err(t);
    }
    let v: Value = serde_json::from_str(t.split_once("\r\n\r\n").ok_or("sin cuerpo")?.1)
        .map_err(|e| e.to_string())?;
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| t.clone())
}

/// Reintenta el pedido hasta `segundos`; falla con el ultimo error. Solo se exige que responda algo
/// (la calidad de un modelo de 0,6 B no es lo que se prueba aca).
fn pedir_con_espera(segundos: u64, que: &str) -> String {
    let fin = Instant::now() + Duration::from_secs(segundos);
    loop {
        match pedir("Nombra la capital de Francia en una palabra.") {
            Ok(r) if !r.trim().is_empty() => return r,
            Ok(_) => {}
            Err(e) if Instant::now() >= fin => panic!("{que}: {e}"),
            Err(_) => {}
        }
        assert!(Instant::now() < fin, "{que}: respuesta vacia");
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn lanzar_relay(clave: &Path) -> (Proceso, Log) {
    lanzar(
        &[
            "relay",
            "--escuchar",
            &format!("/ip4/127.0.0.1/tcp/{PUERTO_RELAY}"),
            "--clave",
            &texto_ruta(clave),
            "--max-circuitos-por-par",
            "4",
            "--max-reservas-por-par",
            "2",
        ],
        "relay",
    )
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA e internet"]
fn crear_y_unirme_por_relay_abierto_responde_y_re_reserva() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-r2-{}", std::process::id()));
    let t = texto_ruta;
    let anfitrion = base.join("anfitrion");
    let miembro = base.join("miembro");
    let datos_red = anfitrion.join("redes").join("prueba");
    std::fs::create_dir_all(&datos_red).unwrap();
    std::fs::create_dir_all(&miembro).unwrap();

    // Dos equipos con poca RAM libre: el modelo se reparte entre anfitrion y miembro. El anfitrion
    // lee su `equipo.json` de la carpeta de la red y el miembro de la suya.
    let medido = Command::new(DEI)
        .args(["equipo", "medir"])
        .output()
        .unwrap();
    let mut equipo: Value = serde_json::from_slice(&medido.stdout).unwrap();
    equipo["ram_total_bytes"] = Value::Null;
    equipo["ram_libre_bytes"] = json!(RAM_LIBRE_BYTES);
    for d in [&datos_red, &miembro] {
        std::fs::write(d.join("equipo.json"), equipo.to_string()).unwrap();
    }

    // Relay abierto: `dei relay` sin clave de red y con los topes del de Hetzner.
    let clave_relay = base.join("relay.key");
    let id_relay = cargar_o_crear_clave(&clave_relay)
        .unwrap()
        .public()
        .to_peer_id();
    let dir_relay = format!("/ip4/127.0.0.1/tcp/{PUERTO_RELAY}/p2p/{id_relay}");
    let (mut relay, log_r) = lanzar_relay(&clave_relay);
    esperar_mas(&log_r, "escuchando en", 0, 30, "relay");

    let (_host, log_h) = lanzar(
        &[
            "red",
            "crear",
            "--modelo",
            &t(&modelo),
            "--url-modelo",
            URL_MODELO,
            "--nombre",
            "prueba",
            "--carpeta",
            &t(&anfitrion),
            "--nodos",
            "1",
            "--puerto-api",
            &PUERTO_API.to_string(),
            "--puerto-directo",
            &PUERTO_DIRECTO.to_string(),
            "--relay-abierto",
            &dir_relay,
        ],
        "anfitrion",
    );
    esperar_mas(&log_h, "coordinador escuchando", 0, 120, "anfitrion");
    let invitacion = std::fs::read_to_string(datos_red.join("invitacion.txt")).unwrap();
    let codigo = invitacion
        .split_whitespace()
        .find(|p| p.starts_with("dei1."))
        .unwrap()
        .to_string();
    let (_miembro, log_m) = lanzar(
        &["unirme", &codigo, "--solo-relay", "--carpeta", &t(&miembro)],
        "miembro",
    );
    esperar_mas(&log_m, "presentado al coordinador", 0, 60, "miembro");
    esperar_mas(&log_h, "listo para pedidos", 0, 600, "anfitrion");
    assert!(
        cuenta(&log_h, "listo con las capas") > 0,
        "el reparto no incluyo al miembro"
    );

    // 1) Responde pasando por el miembro.
    let r1 = pedir_con_espera(120, "primer pedido");
    eprintln!("respuesta 1: {r1:?}");
    eprintln!("respuesta r1: {r1:?}");

    // 2) Sigue andando mas de 60 s (latidos); ni el relay ni el anfitrion perdieron nada.
    std::thread::sleep(Duration::from_secs(65));
    let r2 = pedir_con_espera(60, "pedido a los 65 s");
    eprintln!("respuesta r2: {r2:?}");
    assert_eq!(cuenta(&log_h, "queda afuera"), 0);
    assert_eq!(
        cuenta(&log_r, "NoReservation"),
        0,
        "el relay perdio reservas"
    );

    // 3) Se pierde la conexion con el relay (se mata y se vuelve a levantar con la misma identidad):
    // el anfitrion y el miembro re-reservan y el pedido vuelve a pasar.
    let (re_h, re_m) = (
        cuenta(&log_h, "reconectado al relay"),
        cuenta(&log_m, "reconectado al relay"),
    );
    relay.matar();
    std::thread::sleep(Duration::from_secs(4));
    let (_relay2, _log_r2) = lanzar_relay(&clave_relay);
    esperar_mas(&log_h, "reconectado al relay", re_h, 90, "anfitrion");
    esperar_mas(&log_m, "reconectado al relay", re_m, 90, "miembro");
    let r3 = pedir_con_espera(120, "pedido tras reiniciar el relay");
    eprintln!("respuesta r3: {r3:?}");
    let _ = std::fs::remove_dir_all(&base);
}
