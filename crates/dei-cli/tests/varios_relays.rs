// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.19: dos relays (`dei relay` con clave, puertos 4171 y 4172), un coordinador `--automatico` y
//! un nodo (`dei unirme`), con Qwen3-0.6B. Coordinador y nodo van con `--solo-relay`: todo viaja por
//! relay, sin conexion directa.
//!
//! Escenario a: el primer relay esta caido desde el principio y el nodo y el coordinador entran por
//! el segundo. Escenario b: con los dos arriba se mata el primero entre dos pedidos y el siguiente
//! se completa por el segundo. Escenario c: una invitacion vieja (un solo relay) sigue funcionando.
//!
//! Se corre con `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test
//! varios_relays -- --ignored --nocapture` (debug; sin `--release`).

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
use serde_json::{Value, json};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO_RELAY_1: u16 = 4171;
const PUERTO_RELAY_2: u16 = 4172;
const PUERTO_HTTP: u16 = 4173;
const PUERTO_API: u16 = 8155;
/// RAM libre declarada de cada equipo: Qwen3-0.6B (0,47 GB) no entra en uno solo, pero si en dos.
const RAM_LIBRE_BYTES: u64 = 300_000_000;
/// T3.21: con 2 nodos de cálculo hay 3 bloques de ~157 MB; cada equipo declara menos de dos.
const RAM_LIBRE_BYTES_3: u64 = 200_000_000;

type Log = Arc<Mutex<Vec<String>>>;

/// Servidor HTTP minimo con `Range` (solo GET; el unico que usa `dei bloque bajar`).
fn servidor_rango(archivo: PathBuf) {
    let l = TcpListener::bind(("127.0.0.1", PUERTO_HTTP)).unwrap();
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let archivo = archivo.clone();
            std::thread::spawn(move || {
                let _ = atender(s, &archivo);
            });
        }
    });
}

fn atender(mut s: TcpStream, archivo: &Path) -> std::io::Result<()> {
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
        "POST /v1/chat/completions HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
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
fn lanzar(args: &[&str], etiqueta: &'static str) -> (Proceso, Log) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {l}");
            log2.lock().unwrap().push(l);
        }
    });
    (Proceso::desde(hijo), log)
}

fn esperar_linea(log: &Log, texto: &str, segundos: u64, que: &str) {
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

fn tiene(log: &Log, texto: &str) -> bool {
    log.lock().unwrap().iter().any(|l| l.contains(texto))
}

struct Base {
    dir: PathBuf,
    psk: PathBuf,
    manifiesto: PathBuf,
    modelo: PathBuf,
    coord_peer: String,
    /// Nodos de cálculo además del coordinador (T3.21: 1 o 2).
    nodos: usize,
    /// Direccion (con /p2p) de cada relay; las identidades salen de las claves, con o sin proceso.
    relay: [String; 2],
}

impl Base {
    fn lanzar_relay(&self, n: usize) -> Proceso {
        let (puerto, etiqueta) = if n == 0 {
            (PUERTO_RELAY_1, "relay-1")
        } else {
            (PUERTO_RELAY_2, "relay-2")
        };
        let (p, _) = comun::lanzar(
            &[
                "relay",
                "--escuchar",
                &format!("/ip4/127.0.0.1/tcp/{puerto}"),
                "--clave",
                &texto_ruta(&self.dir.join(format!("relay{}.key", n + 1))),
                "--clave-red",
                &texto_ruta(&self.psk),
            ],
            "escuchando en ",
            etiqueta,
        );
        p
    }

    fn invitacion(&self, relays: &[&String]) -> String {
        let t = texto_ruta;
        let mut args = vec![
            "invitacion".to_string(),
            "crear".into(),
            "--red".into(),
            "prueba-t319".into(),
            "--relay".into(),
            relays[0].clone(),
        ];
        for r in &relays[1..] {
            args.extend(["--relay-alternativo".to_string(), (*r).clone()]);
        }
        args.extend([
            "--coordinador".into(),
            self.coord_peer.clone(),
            "--url-modelo".into(),
            format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
            "--manifiesto".into(),
            t(&self.manifiesto),
            "--clave-red".into(),
            t(&self.psk),
        ]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        salida(&args).trim().to_string()
    }

    /// Coordinador `--automatico` con 1 nodo; `relays` son los `--relay` del coordinador.
    fn coordinador(&self, relays: &[&String]) -> (Proceso, Log) {
        let t = texto_ruta;
        let mut args: Vec<String> = vec![
            "red".into(),
            "servir".into(),
            "--automatico".into(),
            "--solo-relay".into(),
            "--modelo".into(),
            t(&self.modelo),
            "--manifiesto".into(),
            t(&self.manifiesto),
            "--url-modelo".into(),
            format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
            "--clave".into(),
            t(&self.dir.join("coord.key")),
            "--clave-red".into(),
            t(&self.psk),
            "--carpeta".into(),
            t(&self.dir.join("coord")),
            "--nodos".into(),
            self.nodos.to_string(),
            "--espera-nodos-s".into(),
            "120".into(),
            "--escuchar".into(),
            format!("127.0.0.1:{PUERTO_API}"),
            "--calentar".into(),
            "0".into(),
            "--hilos".into(),
            "4".into(),
        ];
        for r in relays {
            args.extend(["--relay".to_string(), (*r).clone()]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        lanzar(&args, "coord")
    }

    fn nodo(&self, codigo: &str, i: usize) -> (Proceso, Log) {
        lanzar(
            &[
                "unirme",
                codigo,
                "--carpeta",
                &texto_ruta(&self.dir.join(format!("nodo{i}"))),
                "--solo-relay",
                "--espera-conexion-relay-s",
                "3",
            ],
            if i == 1 { "nodo" } else { "nodo2" },
        )
    }
}

const PROMPT: &str = "Cuanto es 2 mas 3? Responde solo el numero.";

fn preparar(modelo: PathBuf, nodos: usize) -> Base {
    let dir = std::env::temp_dir().join(format!("dei-t319-{nodos}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let t = texto_ruta;
    servidor_rango(modelo.clone());
    let psk = dir.join("red.psk");
    guardar_clave_red(&psk, [9u8; 32]).unwrap();
    let peer = |f: &str| {
        cargar_o_crear_clave(&dir.join(f))
            .unwrap()
            .public()
            .to_peer_id()
            .to_string()
    };
    let relay = [
        format!(
            "/ip4/127.0.0.1/tcp/{PUERTO_RELAY_1}/p2p/{}",
            peer("relay1.key")
        ),
        format!(
            "/ip4/127.0.0.1/tcp/{PUERTO_RELAY_2}/p2p/{}",
            peer("relay2.key")
        ),
    ];
    let coord_peer = peer("coord.key");

    // Poca RAM libre: el coordinador solo no alcanza y hace falta el nodo (dos equipos iguales).
    let equipo = dir.join("equipo.json");
    let mut datos: Value = serde_json::from_str(&salida(&["equipo", "medir"])).unwrap();
    datos["ram_total_bytes"] = Value::Null;
    datos["ram_libre_bytes"] = json!(if nodos == 1 {
        RAM_LIBRE_BYTES
    } else {
        RAM_LIBRE_BYTES_3
    });
    std::fs::write(&equipo, datos.to_string()).unwrap();
    let carpetas: Vec<String> = ["coord".to_string()]
        .into_iter()
        .chain((1..=nodos).map(|i| format!("nodo{i}")))
        .collect();
    for d in &carpetas {
        std::fs::create_dir_all(dir.join(d)).unwrap();
        std::fs::copy(&equipo, dir.join(d).join("equipo.json")).unwrap();
    }
    let e = t(&equipo);
    let modelo_t = t(&modelo);
    let mut args_plan = vec!["planificar", "--modelo", &modelo_t];
    for _ in 0..=nodos {
        args_plan.extend(["--equipo", &e]);
    }
    let plan = salida(&args_plan);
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
    assert_eq!(
        rangos.len(),
        nodos + 1,
        "se esperaban {} bloques:\n{plan}",
        nodos + 1
    );
    // Todos menos el ultimo van sin cabeza de salida.
    let cortes = rangos
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if i < nodos {
                format!("{r}s")
            } else {
                r.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let manifiesto = dir.join("manifiesto.toml");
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
    Base {
        dir,
        psk,
        manifiesto,
        modelo,
        coord_peer,
        nodos,
        relay,
    }
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn varios_relays_entra_por_el_segundo_sobrevive_a_la_caida_y_acepta_la_invitacion_vieja() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let b = preparar(modelo, 1);

    // (a) El primer relay nunca se levanta: se entra por el segundo.
    {
        let _r2 = b.lanzar_relay(1);
        let codigo = b.invitacion(&[&b.relay[0], &b.relay[1]]);
        let (_c, log_c) = b.coordinador(&[&b.relay[0], &b.relay[1]]);
        esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
        let (_n, log_n) = b.nodo(&codigo, 1);
        esperar_linea(&log_n, "presentado al coordinador", 90, "nodo");
        assert!(
            tiene(&log_n, "relay inalcanzable") || tiene(&log_n, "sigo con el siguiente"),
            "el nodo no anoto el relay caido: {:?}",
            log_n.lock().unwrap()
        );
        esperar_linea(&log_c, "listo para pedidos", 240, "coordinador");
        let r = pedir(PROMPT);
        eprintln!("(a) respuesta: {r:?}");
        assert!(!r.trim().is_empty());
    }
    std::thread::sleep(Duration::from_secs(2));

    // (b) Los dos arriba: se mata el primero entre dos pedidos.
    {
        let mut r1 = b.lanzar_relay(0);
        let _r2 = b.lanzar_relay(1);
        let codigo = b.invitacion(&[&b.relay[0], &b.relay[1]]);
        let (_c, log_c) = b.coordinador(&[&b.relay[0], &b.relay[1]]);
        esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
        let (_n, log_n) = b.nodo(&codigo, 1);
        esperar_linea(&log_n, "presentado al coordinador", 90, "nodo");
        esperar_linea(&log_c, "listo para pedidos", 240, "coordinador");
        let antes = pedir(PROMPT);
        assert!(!antes.trim().is_empty());
        r1.matar();
        let despues = pedir(PROMPT);
        eprintln!("(b) antes: {antes:?} despues: {despues:?}");
        assert_eq!(antes, despues, "la respuesta cambio al caerse el relay");
        // El primer relay esta muerto (`matar` espera la salida) y no hay conexion directa
        // (`--solo-relay`): el segundo pedido solo pudo viajar por el segundo relay.
        assert!(
            tiene(&log_c, "bytes directa=0 relay="),
            "el coordinador no conto bytes por relay: {:?}",
            log_c.lock().unwrap()
        );
    }
    std::thread::sleep(Duration::from_secs(2));

    // (c) Invitacion vieja: un solo relay, sin el campo nuevo.
    {
        let _r1 = b.lanzar_relay(0);
        let codigo = b.invitacion(&[&b.relay[0]]);
        let (_c, log_c) = b.coordinador(&[&b.relay[0]]);
        esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
        let (_n, log_n) = b.nodo(&codigo, 1);
        esperar_linea(&log_n, "presentado al coordinador", 90, "nodo");
        esperar_linea(&log_c, "listo para pedidos", 240, "coordinador");
        let r = pedir(PROMPT);
        eprintln!("(c) respuesta: {r:?}");
        assert!(!r.trim().is_empty());
    }
}

/// T3.21 (B): coordinador + 2 nodos de cálculo + 2 relays, todo por relay (`--solo-relay`). El
/// salto nodo→nodo viaja por el primer relay; se lo mata entre dos pedidos y el segundo se completa
/// porque el nodo rearma el circuito por el segundo relay.
#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn salto_entre_nodos_sobrevive_a_la_caida_del_primer_relay() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let b = preparar(modelo, 2);
    let mut r1 = b.lanzar_relay(0);
    let _r2 = b.lanzar_relay(1);
    let codigo = b.invitacion(&[&b.relay[0], &b.relay[1]]);
    let (_c, log_c) = b.coordinador(&[&b.relay[0], &b.relay[1]]);
    esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
    let (_n1, log_n1) = b.nodo(&codigo, 1);
    let (_n2, log_n2) = b.nodo(&codigo, 2);
    esperar_linea(&log_n1, "presentado al coordinador", 90, "nodo 1");
    esperar_linea(&log_n2, "presentado al coordinador", 90, "nodo 2");
    esperar_linea(&log_c, "listo para pedidos", 240, "coordinador");
    let antes = pedir(PROMPT);
    assert!(!antes.trim().is_empty());
    r1.matar();
    let despues = pedir(PROMPT);
    eprintln!("(B) antes: {antes:?} despues: {despues:?}");
    assert_eq!(antes, despues, "la respuesta cambio al caerse el relay");
    assert!(
        tiene(&log_n1, "salto por") || tiene(&log_n2, "salto por"),
        "ningun nodo uso el relay alternativo del salto"
    );
}
