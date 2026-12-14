// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! R3: (1) el anfitrion tiene el modelo ENTERO: `red crear` no termina, el miembro queda de reserva
//! (conectado, con latido), chatea desde su app (pedido de usuario al anfitrion) y la red sigue a los
//! 60 s sin `NoReservation`. (2) La primera reserva falla (el relay todavia no existe): el anfitrion
//! reintenta, avisa a los 60 s en el estado de la app y, cuando el relay aparece, reserva y atiende.
//!
//! Relay local abierto (`dei relay` con los topes de Hetzner). Puertos 4185/4187/8166/8167 (test 1)
//! y 4186/4189/8168/8169 (test 2). Baja nada del modelo: todo corre con el GGUF local.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test relay_reserva --
//! --ignored --nocapture --test-threads=1` (debug; sin --release).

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
const URL_MODELO: &str =
    "https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf";

type Log = Arc<Mutex<Vec<String>>>;

/// Lanza `dei` (solo con los relays de la invitacion, sin el compilado) y junta stderr en un log.
fn lanzar(args: &[&str], etiqueta: &'static str) -> (Proceso, Log) {
    lanzar_con(args, etiqueta, &[])
}

fn lanzar_con(args: &[&str], etiqueta: &'static str, entorno: &[(&str, &Path)]) -> (Proceso, Log) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .envs(entorno.iter().copied())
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

fn pedir(puerto: u16, prompt: &str) -> Result<String, String> {
    let cuerpo = json!({
        "model": "x",
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 24,
        "temperature": 0,
        "chat_template_kwargs": {"enable_thinking": false}
    })
    .to_string();
    let mut s = TcpStream::connect(("127.0.0.1", puerto)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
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
fn pedir_con_espera(puerto: u16, segundos: u64, que: &str) -> String {
    let fin = Instant::now() + Duration::from_secs(segundos);
    loop {
        match pedir(puerto, "Nombra la capital de Francia en una palabra.") {
            // "!!!!" = el token 0 repetido: logits vacios (el bloque local no era el ultimo).
            Ok(r) if !r.trim().is_empty() && !r.contains("!!!!") => return r,
            Ok(_) => {}
            Err(e) if Instant::now() >= fin => panic!("{que}: {e}"),
            Err(_) => {}
        }
        assert!(Instant::now() < fin, "{que}: respuesta vacia");
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn lanzar_relay(clave: &Path, puerto: u16) -> (Proceso, Log) {
    lanzar(
        &[
            "relay",
            "--escuchar",
            &format!("/ip4/127.0.0.1/tcp/{puerto}"),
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

struct Escenario {
    base: PathBuf,
    anfitrion: PathBuf,
    datos_red: PathBuf,
    miembro: PathBuf,
    modelo: PathBuf,
    clave_relay: PathBuf,
    dir_relay: String,
}

fn escenario(nombre: &str, puerto_relay: u16) -> Escenario {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-r3-{nombre}-{}", std::process::id()));
    let anfitrion = base.join("anfitrion");
    let datos_red = anfitrion.join("redes").join("prueba");
    let miembro = base.join("miembro");
    std::fs::create_dir_all(&datos_red).unwrap();
    std::fs::create_dir_all(&miembro).unwrap();
    // Sin `equipo.json`: el anfitrion se mide solo (el caso comun) y el modelo entra entero.
    let clave_relay = base.join("relay.key");
    let id_relay = cargar_o_crear_clave(&clave_relay)
        .unwrap()
        .public()
        .to_peer_id();
    let dir_relay = format!("/ip4/127.0.0.1/tcp/{puerto_relay}/p2p/{id_relay}");
    Escenario {
        base,
        anfitrion,
        datos_red,
        miembro,
        modelo,
        clave_relay,
        dir_relay,
    }
}

fn lanzar_anfitrion(e: &Escenario, puerto_api: u16, puerto_directo: u16) -> (Proceso, Log) {
    lanzar(
        &[
            "red",
            "crear",
            "--modelo",
            &texto_ruta(&e.modelo),
            "--url-modelo",
            URL_MODELO,
            "--nombre",
            "prueba",
            "--carpeta",
            &texto_ruta(&e.anfitrion),
            "--nodos",
            "1",
            "--puerto-api",
            &puerto_api.to_string(),
            "--puerto-directo",
            &puerto_directo.to_string(),
            "--relay-abierto",
            &e.dir_relay,
        ],
        "anfitrion",
    )
}

/// Une al miembro (`dei unirme`) y arranca su app (carpeta vacia + invitacion y clave copiadas).
fn unir_miembro(e: &Escenario, puerto_app: u16) -> (Proceso, Log, Proceso, Log) {
    let invitacion = std::fs::read_to_string(e.datos_red.join("invitacion.txt")).unwrap();
    let codigo = invitacion
        .split_whitespace()
        .find(|p| p.starts_with("dei1."))
        .unwrap()
        .to_string();
    let (nodo, log_n) = lanzar(
        &[
            "unirme",
            &codigo,
            "--solo-relay",
            "--carpeta",
            &texto_ruta(&e.miembro),
        ],
        "miembro",
    );
    esperar_mas(&log_n, "presentado al coordinador", 0, 60, "miembro");
    let carpeta_app = e.base.join("app");
    std::fs::create_dir_all(&carpeta_app).unwrap();
    let conv = carpeta_app.join("conversaciones");
    let (app, log_a) = lanzar_con(
        &[
            "app",
            "--puerto",
            &puerto_app.to_string(),
            "--carpeta",
            &texto_ruta(&carpeta_app),
            "--sin-navegador",
        ],
        "app",
        &[
            ("DEI_RECEPCIONISTA_RUTA", &e.modelo),
            ("DEI_CONVERSACIONES", &conv),
        ],
    );
    esperar_mas(&log_a, "pagina local en", 0, 30, "app del miembro");
    for f in ["invitacion.json", "red.psk"] {
        std::fs::copy(e.miembro.join(f), carpeta_app.join(f)).unwrap();
    }
    (nodo, log_n, app, log_a)
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn modelo_entero_en_el_anfitrion_deja_al_miembro_de_reserva_y_la_red_sigue() {
    let e = escenario("entero", 4185);
    let (_relay, log_r) = lanzar_relay(&e.clave_relay, 4185);
    esperar_mas(&log_r, "escuchando en", 0, 30, "relay");
    let (mut host, log_h) = lanzar_anfitrion(&e, 8166, 4187);
    esperar_mas(&log_h, "coordinador escuchando", 0, 120, "anfitrion");
    let (mut nodo, log_n, _app, _log_a) = unir_miembro(&e, 8167);
    esperar_mas(&log_n, "me dejo de reserva", 0, 60, "miembro de reserva");
    assert!(cuenta(&log_n, "el anfitrion tiene el modelo entero") > 0);
    esperar_mas(&log_h, "listo para pedidos", 0, 300, "anfitrion");

    // El miembro chatea desde su app: el pedido viaja al anfitrion (`/dei/pedido-usuario/1`).
    let r1 = pedir_con_espera(8167, 120, "pedido del miembro de reserva");
    eprintln!("respuesta del miembro 1: {r1:?}");
    // El anfitrion tambien responde por su API.
    let r0 = pedir_con_espera(8166, 60, "pedido al anfitrion");
    eprintln!("respuesta del anfitrion: {r0:?}");

    // La red sigue a los 65 s: nadie termino, ni relay ni anfitrion perdieron nada.
    std::thread::sleep(Duration::from_secs(65));
    assert!(host.vivo(), "el anfitrion termino");
    assert!(nodo.vivo(), "el miembro termino");
    let r2 = pedir_con_espera(8167, 60, "pedido del miembro a los 65 s");
    eprintln!("respuesta del miembro 2: {r2:?}");
    assert_eq!(
        cuenta(&log_r, "NoReservation"),
        0,
        "el relay perdio reservas"
    );
    let _ = std::fs::remove_dir_all(&e.base);
}

/// R4: el anfitrion con el modelo entero sirve SIN ningun miembro (chatea desde su app); despues
/// llega un miembro, queda de reserva y tambien chatea.
#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn anfitrion_solo_con_modelo_entero_chatea_antes_de_que_llegue_un_miembro() {
    let e = escenario("solo", 4185);
    let (_relay, log_r) = lanzar_relay(&e.clave_relay, 4185);
    esperar_mas(&log_r, "escuchando en", 0, 30, "relay");
    let (mut host, log_h) = lanzar_anfitrion(&e, 8166, 4187);
    // Sin miembros: tiene que llegar a servir solo.
    esperar_mas(&log_h, "listo para pedidos", 0, 300, "anfitrion solo");
    let r0 = pedir_con_espera(8166, 60, "pedido al anfitrion sin miembros");
    eprintln!("respuesta del anfitrion solo: {r0:?}");
    // Llega un miembro: de reserva, y chatea por el anfitrion.
    let (mut nodo, log_n, _app, _log_a) = unir_miembro(&e, 8167);
    esperar_mas(&log_n, "me dejo de reserva", 0, 60, "miembro de reserva");
    assert!(cuenta(&log_n, "el anfitrion tiene el modelo entero") > 0);
    let r1 = pedir_con_espera(8167, 120, "pedido del miembro de reserva");
    eprintln!("respuesta del miembro: {r1:?}");
    assert!(host.vivo() && nodo.vivo());
    let _ = std::fs::remove_dir_all(&e.base);
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn si_la_primera_reserva_falla_el_anfitrion_reintenta_avisa_y_se_recupera() {
    let e = escenario("reintento", 4186);
    // Sin relay: el anfitrion no termina, reintenta y a los 60 s lo avisa en el estado de la app.
    let (mut host, log_h) = lanzar_anfitrion(&e, 8168, 4189);
    esperar_mas(&log_h, "coordinador: relay", 0, 90, "primer intento");
    std::thread::sleep(Duration::from_secs(62));
    assert!(host.vivo(), "el anfitrion termino sin relay");
    let estado = std::fs::read_to_string(e.datos_red.join("estado-red.log")).unwrap_or_default();
    assert!(
        estado.contains("no se pudo llegar al relay; reintentando"),
        "falta el aviso en el estado: {estado:?}"
    );
    // Aparece el relay: reserva, atiende y el miembro entra de reserva.
    let (_relay, log_r) = lanzar_relay(&e.clave_relay, 4186);
    esperar_mas(&log_r, "escuchando en", 0, 30, "relay");
    esperar_mas(
        &log_h,
        "coordinador escuchando",
        0,
        60,
        "reserva tras reintento",
    );
    let (_nodo, log_n, _app, _log_a) = unir_miembro(&e, 8169);
    esperar_mas(&log_n, "me dejo de reserva", 0, 60, "miembro de reserva");
    esperar_mas(&log_h, "listo para pedidos", 0, 300, "anfitrion");
    let r = pedir_con_espera(8169, 120, "pedido del miembro tras el reintento");
    eprintln!("respuesta tras reintento: {r:?}");
    let _ = std::fs::remove_dir_all(&e.base);
}
