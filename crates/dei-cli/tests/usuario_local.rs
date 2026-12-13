// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.17: un miembro usa el modelo desde su `dei app` (API local `/v1/*`, la misma que usa la
//! pestana). Relay + coordinador `--automatico` + dos nodos (`dei unirme`) + dos apps, con
//! Qwen3-0.6B y puertos 4185+ / 8166+.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test usuario_local
//! -- --ignored --nocapture` (debug; sin --release).
//!
//! Cubre: (a) respuesta completa en streaming desde la app de un nodo; (b) dos apps a la vez,
//! atendidas en orden de llegada; (c) dos pedidos seguidos de la misma app: el segundo recibe
//! "ya tenes un pedido en curso"; (d) `max_tokens` sobre el tope: rechazado con mensaje claro;
//! (e) la API del anfitrion sigue igual.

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
const PUERTO_RELAY: u16 = 4185;
const PUERTO_HTTP: u16 = 4186;
const PUERTO_API: u16 = 8166;
const PUERTO_APP_A: u16 = 8167;
const PUERTO_APP_B: u16 = 8168;
const TOPE_TOKENS: u32 = 64;
/// RAM libre declarada de cada equipo: Qwen3-0.6B (0,47 GB) no entra en uno solo.
const RAM_LIBRE_BYTES: u64 = 200_000_000;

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

/// Lanza `dei` y junta stderr en un log compartido (y lo repite con la etiqueta).
fn lanzar(args: &[&str], etiqueta: &'static str) -> (Proceso, Log) {
    lanzar_con(args, etiqueta, &[])
}

fn lanzar_con(args: &[&str], etiqueta: &'static str, entorno: &[(&str, &Path)]) -> (Proceso, Log) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .envs(entorno.iter().copied())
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

/// POST a `/v1/chat/completions` del puerto: (codigo HTTP, cuerpo entero).
fn chat(puerto: u16, cuerpo: &Value) -> (u16, String) {
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut r = ag
        .post(format!("http://127.0.0.1:{puerto}/v1/chat/completions"))
        .header("Content-Type", "application/json")
        .send(cuerpo.to_string())
        .unwrap();
    (r.status().as_u16(), r.body_mut().read_to_string().unwrap())
}

fn pedido(prompt: &str, max_tokens: u32, stream: bool) -> Value {
    json!({
        "model": "x",
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": max_tokens,
        "temperature": 0,
        "stream": stream,
        "chat_template_kwargs": {"enable_thinking": false}
    })
}

/// Texto de una respuesta SSE: junta los `delta.content` y exige el `[DONE]` final.
fn texto_sse(cuerpo: &str) -> (String, usize) {
    assert!(cuerpo.contains("data: [DONE]"), "sin [DONE]: {cuerpo}");
    let (mut t, mut trozos) = (String::new(), 0);
    for l in cuerpo.lines().filter_map(|l| l.strip_prefix("data: ")) {
        if l == "[DONE]" {
            continue;
        }
        let v: Value = serde_json::from_str(l).unwrap();
        assert!(v.get("error").is_none(), "error en el stream: {l}");
        if let Some(c) = v["choices"][0]["delta"]["content"].as_str()
            && !c.is_empty()
        {
            t.push_str(c);
            trozos += 1;
        }
    }
    (t, trozos)
}

fn mensaje_de_error(cuerpo: &str) -> String {
    let v: Value = serde_json::from_str(cuerpo).unwrap_or_else(|_| panic!("no es JSON: {cuerpo}"));
    v["error"]["message"].as_str().unwrap().to_string()
}

/// Arranca `dei app` con una carpeta vacia (asi no lanza ningun nodo) y despues le copia la
/// invitacion y la clave de la red de `origen`: la app los lee recien al primer pedido.
fn app_de(
    base: &Path,
    nombre: &str,
    puerto: u16,
    origen: &Path,
    etiqueta: &'static str,
) -> (Proceso, Log) {
    let carpeta = base.join(nombre);
    std::fs::create_dir_all(&carpeta).unwrap();
    // K4: la recepcionista sale del GGUF de prueba (no se baja) y las conversaciones van a la
    // carpeta de la prueba (no a Documentos).
    let modelo = PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").unwrap());
    let conv = carpeta.join("conversaciones");
    let (p, log) = lanzar_con(
        &[
            "app",
            "--puerto",
            &puerto.to_string(),
            "--carpeta",
            &texto_ruta(&carpeta),
            "--sin-navegador",
        ],
        etiqueta,
        &[
            ("DEI_RECEPCIONISTA_RUTA", &modelo),
            ("DEI_CONVERSACIONES", &conv),
        ],
    );
    esperar_linea(&log, "pagina local en", 30, nombre);
    for f in ["invitacion.json", "red.psk"] {
        std::fs::copy(origen.join(f), carpeta.join(f)).unwrap();
    }
    (p, log)
}

fn peers_de(log: &Log, que: &str) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|l| l.starts_with("usuario ") && l.contains(que))
        .map(|l| {
            l.split(' ')
                .nth(1)
                .unwrap()
                .trim_end_matches(':')
                .to_string()
        })
        .collect()
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn un_miembro_usa_el_modelo_desde_su_app() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-t317-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let t = texto_ruta;
    servidor_rango(modelo.clone());

    // Relay con clave de red (no 4001).
    let psk = base.join("red.psk");
    guardar_clave_red(&psk, [8u8; 32]).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_relay, dir_relay) = rt.block_on(async {
        let k = cargar_o_crear_clave(&base.join("relay.key")).unwrap();
        let clave = dei_red::transporte::ClaveRed::new([8u8; 32]);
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

    // Reparto de tres equipos iguales con poca RAM libre (igual que T3.6).
    let equipo = base.join("equipo.json");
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
    salida(&[
        "bloque",
        "manifiesto",
        "--modelo",
        &t(&modelo),
        "--cortes",
        &cortes.join(","),
        "--salida",
        &t(&manifiesto),
    ]);
    let coord_peer = cargar_o_crear_clave(&base.join("coord.key"))
        .unwrap()
        .public()
        .to_peer_id()
        .to_string();
    let url = format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf");
    let codigo = salida(&[
        "invitacion",
        "crear",
        "--red",
        "prueba-t317",
        "--relay",
        &relay,
        "--coordinador",
        &coord_peer,
        "--url-modelo",
        &url,
        "--manifiesto",
        &t(&manifiesto),
        "--clave-red",
        &t(&psk),
    ])
    .trim()
    .to_string();

    // Coordinador y dos nodos.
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
            &url,
            "--relay",
            &relay,
            "--clave",
            &t(&base.join("coord.key")),
            "--clave-red",
            &t(&psk),
            "--carpeta",
            &t(&base.join("coord")),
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
            "--tope-tokens",
            &TOPE_TOKENS.to_string(),
        ],
        "coord",
    );
    esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");
    let mut nodos = Vec::new();
    for n in ["a", "b"] {
        let (p, log) = lanzar(
            &[
                "unirme",
                &codigo,
                "--carpeta",
                &t(&base.join(format!("nodo-{n}"))),
            ],
            if n == "a" { "nodo-a" } else { "nodo-b" },
        );
        esperar_linea(&log, "presentado al coordinador", 60, "nodo");
        nodos.push(p);
    }
    esperar_linea(&log_c, "listo para pedidos", 600, "coordinador");

    // Una app por miembro (puertos 8167 y 8168).
    let (_app_a, _) = app_de(&base, "app-a", PUERTO_APP_A, &base.join("nodo-a"), "app-a");
    let (_app_b, _) = app_de(&base, "app-b", PUERTO_APP_B, &base.join("nodo-b"), "app-b");

    // (e) la API del anfitrion sigue igual (se prueba primero: deja la red caliente).
    let (est, cuerpo) = chat(
        PUERTO_API,
        &pedido("Cuanto es 2 mas 3? Responde solo el numero.", 24, false),
    );
    assert_eq!(est, 200, "{cuerpo}");
    let v: Value = serde_json::from_str(&cuerpo).unwrap();
    assert!(
        !v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .trim()
            .is_empty()
    );
    eprintln!("(e) anfitrion: {}", v["choices"][0]["message"]["content"]);

    // (a) un nodo pide por su app y recibe la respuesta completa en streaming.
    let (est, cuerpo) = chat(
        PUERTO_APP_A,
        &pedido("Escribe una frase corta sobre el mar.", 32, true),
    );
    assert_eq!(est, 200, "{cuerpo}");
    let (texto, trozos) = texto_sse(&cuerpo);
    eprintln!("(a) {trozos} trozos: {texto:?}");
    assert!(!texto.trim().is_empty());
    assert!(trozos > 1, "no llego en streaming: {trozos} trozo");
    // Sin stream tambien (mismo mensaje por el cable).
    let (est, cuerpo) = chat(
        PUERTO_APP_B,
        &pedido("Nombra la capital de Francia.", 16, false),
    );
    assert_eq!(est, 200, "{cuerpo}");
    let v: Value = serde_json::from_str(&cuerpo).unwrap();
    assert!(
        !v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .trim()
            .is_empty()
    );
    let (est, cuerpo) = {
        let ag: ureq::Agent = ureq::Agent::config_builder().build().into();
        let mut r = ag
            .get(format!("http://127.0.0.1:{PUERTO_APP_A}/v1/models"))
            .call()
            .unwrap();
        (r.status().as_u16(), r.body_mut().read_to_string().unwrap())
    };
    assert_eq!(est, 200);
    assert!(cuerpo.contains("\"object\":\"list\""), "{cuerpo}");

    // (b) dos nodos piden a la vez: los dos terminan, en orden de llegada.
    let antes = log_c.lock().unwrap().len();
    let h1 = std::thread::spawn(|| {
        chat(
            PUERTO_APP_A,
            &pedido("Cuenta del uno al diez en palabras.", 48, true),
        )
    });
    std::thread::sleep(Duration::from_millis(700));
    let h2 = std::thread::spawn(|| chat(PUERTO_APP_B, &pedido("Nombra tres colores.", 24, true)));
    for h in [h1, h2] {
        let (est, cuerpo) = h.join().unwrap();
        assert_eq!(est, 200, "{cuerpo}");
        assert!(!texto_sse(&cuerpo).0.trim().is_empty());
    }
    let nuevo = Arc::new(Mutex::new(log_c.lock().unwrap()[antes..].to_vec()));
    let en_cola = peers_de(&nuevo, "en cola");
    let atendidos = peers_de(&nuevo, "pedido atendido");
    eprintln!("(b) en cola: {en_cola:?}; atendidos: {atendidos:?}");
    assert_eq!(en_cola.len(), 2, "{en_cola:?}");
    assert_ne!(en_cola[0], en_cola[1]);
    assert_eq!(en_cola, atendidos, "no se atendieron en orden de llegada");

    // (c) la misma app manda dos pedidos seguidos: el segundo recibe el error.
    let largo = std::thread::spawn(|| {
        chat(
            PUERTO_APP_A,
            &pedido("Escribe un cuento corto sobre un tren.", 60, true),
        )
    });
    std::thread::sleep(Duration::from_millis(1200));
    let (est, cuerpo) = chat(PUERTO_APP_A, &pedido("Hola", 8, false));
    eprintln!("(c) segundo pedido: {est} {cuerpo}");
    assert_eq!(est, 429, "{cuerpo}");
    assert!(
        mensaje_de_error(&cuerpo).contains("ya tenés un pedido en curso"),
        "{cuerpo}"
    );
    let (est, cuerpo) = largo.join().unwrap();
    assert_eq!(est, 200, "el primero se tiene que completar: {cuerpo}");
    assert!(!texto_sse(&cuerpo).0.trim().is_empty());
    // Terminado el primero, la app puede volver a pedir.
    let (est, cuerpo) = chat(PUERTO_APP_A, &pedido("Hola", 8, false));
    assert_eq!(est, 200, "{cuerpo}");

    // (d) K3a: max_tokens sobre el tope no se rechaza: se acota y el fin dice cual se aplico.
    let (est, cuerpo) = chat(PUERTO_APP_A, &pedido("Hola", TOPE_TOKENS + 1, false));
    eprintln!("(d) {est} {cuerpo}");
    assert_eq!(est, 200, "{cuerpo}");
    let v: serde_json::Value = serde_json::from_str(&cuerpo).unwrap();
    assert_eq!(v["dei"]["max_tokens"], TOPE_TOKENS, "{cuerpo}");
    // En el tope exacto pasa.
    let (est, cuerpo) = chat(PUERTO_APP_A, &pedido("Hola", TOPE_TOKENS, false));
    assert_eq!(est, 200, "{cuerpo}");

    // (f) K3a: la conversacion entera viaja en cada pedido y el modelo recuerda un dato del turno 1.
    let turno = |hist: &[(&str, &str)], max: u32, ctx: u32| {
        let mensajes: Vec<Value> = hist
            .iter()
            .map(|(r, c)| json!({"role": r, "content": c}))
            .collect();
        let (est, cuerpo) = chat(
            PUERTO_APP_A,
            &json!({"messages": mensajes, "max_tokens": max, "contexto_max": ctx,
                "temperature": 0, "stream": false,
                "chat_template_kwargs": {"enable_thinking": false}}),
        );
        assert_eq!(est, 200, "{cuerpo}");
        serde_json::from_str::<Value>(&cuerpo).unwrap()
    };
    let texto_de = |v: &Value| {
        v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let p1 = "Mi nombre es Zoilo. Recordalo. Respondé solo: ok";
    let v1 = turno(&[("user", p1)], 16, 4096);
    let r1 = texto_de(&v1);
    let p2 = "Cuánto es 2 más 2? Respondé solo el número.";
    let v2 = turno(&[("user", p1), ("assistant", &r1), ("user", p2)], 16, 4096);
    let r2 = texto_de(&v2);
    let v3 = turno(
        &[
            ("user", p1),
            ("assistant", &r1),
            ("user", p2),
            ("assistant", &r2),
            ("user", "Cómo me llamo? Respondé solo el nombre."),
        ],
        24,
        4096,
    );
    let r3 = texto_de(&v3);
    eprintln!("(f) turno 3: {r3:?} dei={}", v3["dei"]);
    assert!(
        r3.contains("Zoilo"),
        "no recordo el dato del primer turno: {r3:?}"
    );
    assert_eq!(v3["dei"]["descartados"], 0);

    // (g) respuesta cortada por el limite: finish_reason length y `dei.max_tokens` = lo aplicado.
    let pc = "Escribí un cuento largo sobre un dragon.";
    let vc = turno(&[("user", pc)], 8, 4096);
    assert_eq!(vc["choices"][0]["finish_reason"], "length");
    assert_eq!(vc["dei"]["max_tokens"], 8);
    // "Continuar": el pedido siguiente lleva la parte cortada como respuesta del asistente.
    let parcial = texto_de(&vc);
    let vk = turno(
        &[
            ("user", pc),
            ("assistant", &parcial),
            ("user", "Continuá desde donde quedaste."),
        ],
        16,
        4096,
    );
    assert!(!texto_de(&vk).trim().is_empty());

    // (h) historial mas largo que el contexto pedido: se descartan los viejos, el ultimo queda.
    let largo = "palabra ".repeat(120);
    let vr = turno(
        &[
            ("user", &largo),
            ("assistant", &largo),
            ("user", &largo),
            ("assistant", &largo),
            ("user", "Decime hola."),
        ],
        16,
        256,
    );
    eprintln!("(h) dei={}", vr["dei"]);
    assert!(vr["dei"]["descartados"].as_u64().unwrap() > 0);
    assert!(vr["dei"]["contexto_max"].as_u64().unwrap() <= 256);
    assert!(!texto_de(&vr).trim().is_empty());

    // (i) ajustes de la app: de fabrica y editables.
    let ag: ureq::Agent = ureq::Agent::config_builder().build().into();
    let url = format!("http://127.0.0.1:{PUERTO_APP_A}/api/ajustes");
    let j: Value = serde_json::from_str(
        &ag.get(&url)
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            j["contexto_max"].as_u64(),
            j["max_tokens"].as_u64(),
            j["pensar"].as_bool()
        ),
        (Some(8192), Some(2048), Some(false))
    );

    // (j) K4: conversacion guardada por la app; la recepcionista la resume en segundo plano y,
    // con un contexto maximo bajo, el pedido a la red lleva resumen + ultimos turnos.
    let api_app = |ruta: &str, cuerpo: &Value| -> Value {
        let mut r = ag
            .post(format!("http://127.0.0.1:{PUERTO_APP_A}{ruta}"))
            .header("X-Coadd-Token", comun::token_app(PUERTO_APP_A))
            .header("Content-Type", "application/json")
            .send(cuerpo.to_string())
            .unwrap();
        serde_json::from_str(&r.body_mut().read_to_string().unwrap()).unwrap()
    };
    let relleno = "palabra ".repeat(60);
    let mut conv_id: Option<String> = None;
    let preguntas = [
        "Mi nombre es Zoilo Peralta y mi perro se llama Mostaza. Respondé solo: ok".to_string(),
        format!("Repetí la palabra hola. {relleno}"),
        format!("Decime un color. {relleno}"),
    ];
    for p in &preguntas {
        let prep = api_app(
            "/api/conversaciones/preparar",
            &json!({"id": conv_id, "texto": p, "contexto_max": 4096}),
        );
        let (est, cuerpo) = chat(
            PUERTO_APP_A,
            &json!({"messages": prep["mensajes"], "max_tokens": 16, "contexto_max": 4096,
                "temperature": 0, "stream": false,
                "chat_template_kwargs": {"enable_thinking": false}}),
        );
        assert_eq!(est, 200, "{cuerpo}");
        let r = texto_de(&serde_json::from_str::<Value>(&cuerpo).unwrap());
        let t = api_app(
            "/api/conversaciones/turno",
            &json!({"id": conv_id, "usuario": p, "asistente": r}),
        );
        conv_id = Some(t["id"].as_str().unwrap().to_string());
    }
    let conv_id = conv_id.unwrap();
    let url_conv = format!("http://127.0.0.1:{PUERTO_APP_A}/api/conversaciones/{conv_id}");
    let leer_conv = || -> Value {
        serde_json::from_str(
            &ag.get(&url_conv)
                .call()
                .unwrap()
                .body_mut()
                .read_to_string()
                .unwrap(),
        )
        .unwrap()
    };
    let t0 = std::time::Instant::now();
    while leer_conv()["resumen_hasta"].as_u64().unwrap() < 6 {
        assert!(t0.elapsed() < Duration::from_secs(300), "no hubo resumen");
        std::thread::sleep(Duration::from_millis(300));
    }
    let resumen = leer_conv()["resumen"].as_str().unwrap().to_string();
    eprintln!(
        "(j) resumen ({:.1} s): {resumen}",
        t0.elapsed().as_secs_f64()
    );
    assert!(
        resumen.contains("Zoilo"),
        "el resumen perdio el dato: {resumen}"
    );
    let pregunta = "Cómo se llama mi perro? Respondé solo el nombre.";
    let prep = api_app(
        "/api/conversaciones/preparar",
        &json!({"id": conv_id, "texto": pregunta, "contexto_max": 256}),
    );
    assert_eq!(prep["usando_resumen"], true, "{prep}");
    let (est, cuerpo) = chat(
        PUERTO_APP_A,
        &json!({"messages": prep["mensajes"], "max_tokens": 16, "contexto_max": 256,
            "temperature": 0, "stream": false,
            "chat_template_kwargs": {"enable_thinking": false}}),
    );
    assert_eq!(est, 200, "{cuerpo}");
    let v: Value = serde_json::from_str(&cuerpo).unwrap();
    let r = texto_de(&v);
    eprintln!("(j) con resumen y contexto 256: {r:?} dei={}", v["dei"]);
    // Nulo: sin resumen el coordinador recortaria a ciegas y descartaria turnos.
    assert_eq!(v["dei"]["descartados"], 0, "{v}");
    assert!(r.contains("Mostaza"), "no uso el resumen: {r:?}");

    drop(nodos);
}
