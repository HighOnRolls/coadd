// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! R1: relay **abierto** (sin clave de red) + anfitrion (`red servir --automatico`) + un miembro
//! (`unirme --solo-relay`), con Qwen3-0.6B y puertos 4187-4189. El pedido completo pasa por el relay
//! (el coordinador tambien va `--solo-relay`: nada directo). Despues llega por el mismo relay un
//! tercer nodo con una clave de red equivocada: no pasa el desafio de membresia, el anfitrion lo
//! deja afuera con un log claro y el miembro sigue respondiendo.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test relay_abierto
//! -- --ignored --nocapture` (debug; sin --release).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use comun::{Proceso, texto_ruta};
use dei_red::transporte::{cargar_o_crear_clave, guardar_clave_red};
use dei_red::{ConfigRelay, Red, multiaddr};
use serde_json::{Value, json};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO_RELAY: u16 = 4187;
const PUERTO_HTTP: u16 = 4188;
const PUERTO_API: u16 = 4189;
/// RAM libre declarada de cada equipo: Qwen3-0.6B (0,47 GB) no entra en uno solo.
const RAM_LIBRE_BYTES: u64 = 200_000_000;

/// Servidor HTTP minimo con `Range` (solo GET; el unico que usa `dei bloque bajar`).
fn servidor_rango(archivo: PathBuf, pedidos: Arc<Mutex<u32>>) {
    let l = TcpListener::bind(("127.0.0.1", PUERTO_HTTP)).unwrap();
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let (archivo, pedidos) = (archivo.clone(), pedidos.clone());
            std::thread::spawn(move || {
                let _ = atender(s, &archivo, &pedidos);
            });
        }
    });
}

fn atender(mut s: TcpStream, archivo: &Path, pedidos: &Mutex<u32>) -> std::io::Result<()> {
    let mut lector = BufReader::new(s.try_clone()?);
    loop {
        let mut rango = None;
        let mut linea = String::new();
        if lector.read_line(&mut linea)? == 0 {
            return Ok(());
        }
        loop {
            let mut h = String::new();
            lector.read_line(&mut h)?;
            if h.trim().is_empty() {
                break;
            }
            if let Some(r) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                let (a, b) = r.trim().split_once('-').unwrap();
                rango = Some((a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap()));
            }
        }
        *pedidos.lock().unwrap() += 1;
        let total = std::fs::metadata(archivo)?.len();
        let (a, b) = rango.map_or((0, total - 1), |(a, b)| (a, b.min(total - 1)));
        let mut f = std::fs::File::open(archivo)?;
        f.seek(SeekFrom::Start(a))?;
        let mut datos = vec![0u8; (b - a + 1) as usize];
        f.read_exact(&mut datos)?;
        write!(
            s,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{total}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
            datos.len()
        )?;
        s.write_all(&datos)?;
    }
}

fn pedir(prompt: &str) -> String {
    let cuerpo = json!({
        "model": "x",
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 24,
        "temperature": 0,
        "chat_template_kwargs": {"enable_thinking": false}
    })
    .to_string();
    let mut s = TcpStream::connect(("127.0.0.1", PUERTO_API)).unwrap();
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{PUERTO_API}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
        cuerpo.len()
    )
    .unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    assert_eq!(&t[9..12], "200", "{t}");
    let v: Value = serde_json::from_str(t.split_once("\r\n\r\n").unwrap().1).unwrap();
    v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Lanza `dei` y junta stderr en un log compartido (y lo repite con la etiqueta).
fn lanzar(args: &[&str], etiqueta: &'static str) -> (Proceso, Arc<Mutex<Vec<String>>>) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {l}");
            log2.lock().unwrap().push(l);
        }
    });
    (Proceso::desde(hijo), log)
}

fn esperar_linea(log: &Arc<Mutex<Vec<String>>>, texto: &str, segundos: u64, que: &str) {
    for _ in 0..segundos * 10 {
        if log.lock().unwrap().iter().any(|l| l.contains(texto)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{que}: no aparecio {texto:?} en {segundos} s");
}

fn salida(args: &[&str]) -> String {
    let o = Command::new(DEI).args(args).output().unwrap();
    assert!(
        o.status.success(),
        "dei {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

fn invitacion(
    base: &Path,
    nombre: &str,
    relay: &str,
    coord: &str,
    manifiesto: &Path,
    clave: [u8; 32],
) -> String {
    let psk = base.join(format!("{nombre}.psk"));
    guardar_clave_red(&psk, clave).unwrap();
    salida(&[
        "invitacion",
        "crear",
        "--red",
        "prueba-r1",
        "--relay",
        relay,
        "--relay-abierto",
        relay,
        "--coordinador",
        coord,
        "--url-modelo",
        &format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
        "--manifiesto",
        &texto_ruta(manifiesto),
        "--clave-red",
        &texto_ruta(&psk),
    ])
    .trim()
    .to_string()
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn relay_abierto_miembro_responde_e_intruso_queda_afuera() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-r1-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let t = texto_ruta;
    servidor_rango(modelo.clone(), Arc::new(Mutex::new(0u32)));

    // Relay ABIERTO: sin clave de red (lo comparten todas las redes).
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_relay, dir_relay) = rt.block_on(async {
        let k = cargar_o_crear_clave(&base.join("relay.key")).unwrap();
        let red = Red::iniciar_con(k, false, Some(ConfigRelay::default()), false, None).unwrap();
        let real = red
            .escuchar(
                format!("/ip4/127.0.0.1/tcp/{PUERTO_RELAY}")
                    .parse()
                    .unwrap(),
            )
            .await
            .unwrap();
        let dir = real.with(multiaddr::Protocol::P2p(red.peer_id));
        (red, dir)
    });
    let relay = dir_relay.to_string();

    // Dos equipos con poca RAM libre: el modelo se reparte entre anfitrion y miembro.
    let equipo = base.join("equipo.json");
    let mut datos: Value = serde_json::from_str(&salida(&["equipo", "medir"])).unwrap();
    datos["ram_total_bytes"] = Value::Null;
    datos["ram_libre_bytes"] = json!(RAM_LIBRE_BYTES);
    std::fs::write(&equipo, datos.to_string()).unwrap();
    for d in ["coord", "nodo-a", "nodo-x"] {
        std::fs::create_dir_all(base.join(d)).unwrap();
        std::fs::copy(&equipo, base.join(d).join("equipo.json")).unwrap();
    }
    let e = t(&equipo);
    let plan = salida(&[
        "planificar",
        "--modelo",
        &t(&modelo),
        "--equipo",
        &e,
        "--equipo",
        &e,
    ]);
    let rangos: Vec<String> = plan
        .lines()
        .filter_map(|l| {
            l.split_once(": capas ")?
                .1
                .split(' ')
                .next()
                .map(String::from)
        })
        .collect();
    assert_eq!(rangos.len(), 2, "se esperaban 2 bloques:\n{plan}");
    let cortes = format!("{}s,{}", rangos[0], rangos[1]);
    let manifiesto = base.join("manifiesto.toml");
    salida(&[
        "bloque",
        "manifiesto",
        "--modelo",
        &t(&modelo),
        "--cortes",
        &cortes,
        "--salida",
        &t(&manifiesto),
    ]);

    let coord_peer = cargar_o_crear_clave(&base.join("coord.key"))
        .unwrap()
        .public()
        .to_peer_id()
        .to_string();
    // La clave buena es la de red.psk del coordinador; el intruso arma su invitacion con otra.
    let codigo = invitacion(&base, "red", &relay, &coord_peer, &manifiesto, [7u8; 32]);
    let codigo_intruso = invitacion(&base, "otra", &relay, &coord_peer, &manifiesto, [9u8; 32]);

    let (_coord, log_c) = lanzar(
        &[
            "red",
            "servir",
            "--automatico",
            "--modelo",
            &t(&modelo),
            "--manifiesto",
            &t(&manifiesto),
            "--url-modelo",
            &format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
            "--relay",
            &relay,
            "--relay-abierto",
            &relay,
            "--solo-relay",
            "--clave",
            &t(&base.join("coord.key")),
            "--clave-red",
            &t(&base.join("red.psk")),
            "--carpeta",
            &t(&base.join("coord")),
            "--nodos",
            "1",
            "--espera-nodos-s",
            "120",
            "--escuchar",
            &format!("127.0.0.1:{PUERTO_API}"),
            "--calentar",
            "0",
            "--hilos",
            "4",
        ],
        "coord",
    );
    esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
    let (_nodo, log_n) = lanzar(
        &[
            "unirme",
            &codigo,
            "--solo-relay",
            "--carpeta",
            &t(&base.join("nodo-a")),
        ],
        "nodo-a",
    );
    esperar_linea(&log_n, "presentado al coordinador", 60, "miembro");
    esperar_linea(&log_c, "listo para pedidos", 600, "coordinador");

    // Pedido completo por el relay.
    let r = pedir("Cuanto es 2 mas 3? Responde solo el numero.");
    eprintln!("respuesta: {r:?}");
    assert!(!r.trim().is_empty());
    assert!(
        !log_c
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("queda afuera")),
        "el miembro bueno quedo afuera"
    );

    // Intruso: llega por el mismo relay con otra clave de red y queda afuera.
    let (_intruso, log_i) = lanzar(
        &[
            "unirme",
            &codigo_intruso,
            "--solo-relay",
            "--carpeta",
            &t(&base.join("nodo-x")),
        ],
        "intruso",
    );
    esperar_linea(&log_c, "queda afuera", 60, "coordinador (intruso)");
    let aviso = log_c
        .lock()
        .unwrap()
        .iter()
        .find(|l| l.contains("queda afuera"))
        .cloned()
        .unwrap();
    assert!(
        aviso.contains("desafio de membresia") || aviso.contains("no inicio"),
        "{aviso}"
    );
    assert!(
        !log_i
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("presentado al coordinador")),
        "el intruso se presento"
    );
    // El miembro sigue andando.
    let r2 = pedir("Nombra la capital de Francia en una palabra.");
    assert!(!r2.trim().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
