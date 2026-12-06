// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.6: coordinador `--automatico` + dos `dei unirme <codigo>` en carpetas distintas, con
//! Qwen3-0.6B servido por un servidor HTTP con `Range` y un relay con clave (puertos >= 4130).
//! Los dos nodos reciben su bloque, lo bajan, y el coordinador responde tres pedidos. Segunda
//! corrida con los bloques ya en disco: no se baja nada y las respuestas son las mismas.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test asignacion_automatica
//! -- --ignored --nocapture` (debug; sin --release). T3.10: con `DEI_MANIFIESTO_V2=1` el manifiesto
//! es v2 con cortes que no son los del reparto.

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
const PUERTO_RELAY: u16 = 4130;
const PUERTO_HTTP: u16 = 4131;
const PUERTO_API: u16 = 4132;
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

struct Escenario {
    base: PathBuf,
    codigo: String,
    manifiesto: PathBuf,
    modelo: PathBuf,
    relay: String,
}

/// Una corrida completa: coordinador + dos nodos; devuelve (respuestas, logs del coordinador y de los nodos).
fn corrida(e: &Escenario) -> (Vec<String>, Vec<String>, Vec<Vec<String>>) {
    let t = texto_ruta;
    let coord_datos = e.base.join("coord");
    let (_coord, log_c) = lanzar(
        &[
            "red",
            "servir",
            "--automatico",
            "--modelo",
            &t(&e.modelo),
            "--manifiesto",
            &t(&e.manifiesto),
            "--url-modelo",
            &format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
            "--relay",
            &e.relay,
            "--clave",
            &t(&e.base.join("coord.key")),
            "--clave-red",
            &t(&e.base.join("red.psk")),
            "--carpeta",
            &t(&coord_datos),
            "--nodos",
            "2",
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
    let mut nodos = Vec::new();
    let mut logs = Vec::new();
    for n in ["a", "b"] {
        let (p, log) = lanzar(
            &[
                "unirme",
                &e.codigo,
                "--carpeta",
                &t(&e.base.join(format!("nodo-{n}"))),
            ],
            if n == "a" { "nodo-a" } else { "nodo-b" },
        );
        // Orden de llegada fijo: el reparto depende de el, y la segunda corrida debe pedir los mismos bloques.
        esperar_linea(&log, "presentado al coordinador", 60, "nodo");
        nodos.push(p);
        logs.push(log);
    }
    esperar_linea(&log_c, "listo para pedidos", 600, "coordinador");
    let respuestas = [
        "Cuanto es 2 mas 3? Responde solo el numero.",
        "Nombra la capital de Francia en una palabra.",
        "Escribe una frase corta sobre el mar.",
    ]
    .iter()
    .map(|p| pedir(p))
    .collect();
    let lc = log_c.lock().unwrap().clone();
    let ln = logs.iter().map(|l| l.lock().unwrap().clone()).collect();
    (respuestas, lc, ln)
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn dos_nodos_reciben_asignacion_y_el_coordinador_responde() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-t36-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let t = texto_ruta;
    let pedidos = Arc::new(Mutex::new(0u32));
    servidor_rango(modelo.clone(), pedidos.clone());

    // Relay con clave de red (no 4001).
    let psk = base.join("red.psk");
    guardar_clave_red(&psk, [7u8; 32]).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_relay, dir_relay) = rt.block_on(async {
        let k = cargar_o_crear_clave(&base.join("relay.key")).unwrap();
        let clave = dei_red::transporte::ClaveRed::new([7u8; 32]);
        let red =
            Red::iniciar_con(k, false, Some(ConfigRelay::default()), false, Some(clave)).unwrap();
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

    // Reparto que van a dar las reglas con tres equipos iguales y 0,2 GB libres cada uno.
    let equipo = base.join("equipo.json");
    // Poca RAM libre y sin RAM total (el planificador usa la libre); el tope real no sirve con un
    // modelo tan chico: el runtime pide BASE_PRIVADA_BYTES (640 MiB) y con menos ni carga (T3.14).
    let mut datos: Value = serde_json::from_str(&salida(&["equipo", "medir"])).unwrap();
    datos["ram_total_bytes"] = Value::Null;
    datos["ram_libre_bytes"] = json!(RAM_LIBRE_BYTES);
    std::fs::write(&equipo, datos.to_string()).unwrap();
    for d in ["coord", "nodo-a", "nodo-b"] {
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
    assert_eq!(rangos.len(), 3, "se esperaban 3 bloques:\n{plan}");
    let cortes: Vec<String> = rangos
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if i + 1 < rangos.len() {
                format!("{r}s")
            } else {
                r.clone()
            }
        })
        .collect();
    let manifiesto = base.join("manifiesto.toml");
    // T3.10: con DEI_MANIFIESTO_V2=1 el manifiesto es v2 y sus cortes (0-13s,14-27) no son los del
    // reparto: cada nodo baja su rango verificando tensor por tensor.
    let v2 = std::env::var("DEI_MANIFIESTO_V2").is_ok();
    let cortes_manifiesto = if v2 {
        assert!(
            !cortes.contains(&"0-13s".to_string()),
            "el reparto cae en los cortes del manifiesto"
        );
        "0-13s,14-27".to_string()
    } else {
        cortes.join(",")
    };
    let (modelo_t, manifiesto_t) = (t(&modelo), t(&manifiesto));
    let mut args = vec![
        "bloque",
        "manifiesto",
        "--modelo",
        &modelo_t,
        "--cortes",
        &cortes_manifiesto,
        "--salida",
        &manifiesto_t,
    ];
    if v2 {
        args.push("--por-tensor");
    }
    salida(&args);

    // Invitacion: el coordinador es la identidad de coord.key.
    let coord_peer = cargar_o_crear_clave(&base.join("coord.key"))
        .unwrap()
        .public()
        .to_peer_id()
        .to_string();
    let codigo = salida(&[
        "invitacion",
        "crear",
        "--red",
        "prueba-t36",
        "--relay",
        &relay,
        "--coordinador",
        &coord_peer,
        "--url-modelo",
        &format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf"),
        "--manifiesto",
        &t(&manifiesto),
        "--clave-red",
        &t(&psk),
    ])
    .trim()
    .to_string();
    let esc = Escenario {
        base: base.clone(),
        codigo,
        manifiesto,
        modelo,
        relay,
    };

    // Primera corrida: los nodos bajan sus bloques.
    let (r1, log_c, log_n) = corrida(&esc);
    eprintln!("respuestas 1: {r1:?}");
    assert!(r1.iter().all(|r| !r.trim().is_empty()), "{r1:?}");
    for (i, l) in log_n.iter().enumerate() {
        assert!(
            l.iter().any(|x| x.contains("asignacion: capas")),
            "nodo {i} sin asignacion: {l:?}"
        );
        assert!(l.iter().any(|x| x.contains("bajando el bloque")), "{l:?}");
    }
    assert!(log_c.iter().any(|l| l.contains("regla")), "{log_c:?}");
    let bajados = *pedidos.lock().unwrap();
    assert!(bajados > 0);
    std::thread::sleep(Duration::from_secs(2));
    // Procesos de la corrida 1 muertos (Drop de `Proceso` al salir de `corrida`).

    // Segunda corrida: todos tienen su bloque; no se baja nada y se responde lo mismo.
    let (r2, log_c2, log_n2) = corrida(&esc);
    eprintln!("respuestas 2: {r2:?}");
    assert_eq!(r1, r2, "las respuestas cambiaron");
    for l in &log_n2 {
        assert!(l.iter().any(|x| x.contains("no se baja nada")), "{l:?}");
        assert!(!l.iter().any(|x| x.contains("bajando el bloque")), "{l:?}");
    }
    assert!(
        log_c2.iter().any(|l| l.contains("no se baja nada")),
        "{log_c2:?}"
    );
    assert_eq!(
        *pedidos.lock().unwrap(),
        bajados,
        "la segunda corrida bajo algo"
    );
}
