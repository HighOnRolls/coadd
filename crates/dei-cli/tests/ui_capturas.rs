// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K5: capturas de las cinco vistas de la UI nueva contra la app real. Relay + coordinador
//! `--automatico` (con la carpeta de una red del anfitrion, como `dei red crear`) + un nodo
//! externo + una app de miembro que se une por `/api/unirme`, con Qwen3-0.6B. Puertos 4185-4187 /
//! 8166-8168; sin MELINA ni el 4001. Las capturas las saca Edge headless (no hay Playwright).
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test ui_capturas
//! -- --ignored --nocapture` (debug; sin --release). Salida: `docs/reportes/K5-crudos/`.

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
const PUERTO_DIRECTO: u16 = 4187;
const PUERTO_API: u16 = 8166;
const PUERTO_APP_ANFITRION: u16 = 8167;
const PUERTO_APP_MIEMBRO: u16 = 8168;
const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
/// RAM libre declarada de cada equipo: Qwen3-0.6B (0,47 GB) no entra en uno solo.
const RAM_LIBRE_BYTES: u64 = 200_000_000;

type Log = Arc<Mutex<Vec<String>>>;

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

fn lanzar(
    args: &[&str],
    etiqueta: &'static str,
    entorno: &[(&str, &Path)],
    salida_a: Option<&Path>,
) -> (Proceso, Log) {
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
    let mut archivo = salida_a.map(|p| std::fs::File::create(p).unwrap());
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {l}");
            if let Some(f) = archivo.as_mut() {
                let _ = writeln!(f, "{l}");
            }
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

/// GET (o POST si hay cuerpo) JSON a una app: `(codigo, cuerpo)`.
fn http(puerto: u16, ruta: &str, cuerpo: Option<&Value>) -> (u16, Value) {
    let ag: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let url = format!("http://127.0.0.1:{puerto}{ruta}");
    let mut r = match cuerpo {
        Some(c) => ag
            .post(url)
            .header("X-Coadd-Token", comun::token_app(puerto))
            .header("Content-Type", "application/json")
            .send(c.to_string())
            .unwrap(),
        None => ag.get(url).call().unwrap(),
    };
    let t = r.body_mut().read_to_string().unwrap();
    (
        r.status().as_u16(),
        serde_json::from_str(&t).unwrap_or(Value::String(t)),
    )
}

fn esperar_json(puerto: u16, ruta: &str, segundos: u64, ok: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..segundos * 2 {
        let (_, j) = http(puerto, ruta, None);
        if ok(&j) {
            return j;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("{ruta} en el puerto {puerto}: no se dio la condicion en {segundos} s");
}

/// Captura `url` con Edge headless (perfil nuevo: sin cookies ni localStorage).
fn capturar(url: &str, destino: &Path, perfil: &Path) {
    let navegador = std::env::var("DEI_NAVEGADOR").unwrap_or_else(|_| EDGE.into());
    let _ = std::fs::remove_file(destino);
    // N1: `DEI_CAPTURAS_TAM=1920,1080` para las capturas de la Store.
    let tam = std::env::var("DEI_CAPTURAS_TAM").unwrap_or_else(|_| "1280,1500".into());
    let o = Command::new(&navegador)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--hide-scrollbars",
            &format!("--window-size={tam}"),
            "--virtual-time-budget=8000",
        ])
        .arg(format!("--user-data-dir={}", perfil.display()))
        .arg(format!("--screenshot={}", destino.display()))
        .arg(url)
        .output()
        .unwrap();
    assert!(
        destino.is_file(),
        "Edge no dejo {}: {}",
        destino.display(),
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA y Edge"]
fn capturas_de_las_cinco_vistas() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-k5-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    // N1: `DEI_CAPTURAS_SALIDA` redirige las capturas (por ejemplo a `docs/publico/capturas`).
    let crudos = std::env::var_os("DEI_CAPTURAS_SALIDA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes/K5-crudos"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&crudos).unwrap();
    let t = texto_ruta;
    servidor_rango(modelo.clone());

    // Relay con clave de red.
    let psk = base.join("red.psk");
    guardar_clave_red(&psk, [9u8; 32]).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_relay, dir_relay) = rt.block_on(async {
        let k = cargar_o_crear_clave(&base.join("relay.key")).unwrap();
        let clave = dei_red::transporte::ClaveRed::new([9u8; 32]);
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

    // Tres equipos iguales con poca RAM libre: el modelo se reparte en tres bloques.
    let equipo = base.join("equipo.json");
    let mut datos: Value = serde_json::from_str(&salida(&["equipo", "medir"])).unwrap();
    datos["ram_total_bytes"] = Value::Null;
    datos["ram_libre_bytes"] = json!(RAM_LIBRE_BYTES);
    std::fs::write(&equipo, datos.to_string()).unwrap();
    let anfitrion = base.join("anfitrion");
    let red_dir = anfitrion.join("redes").join("prueba-k5");
    let miembro = base.join("miembro");
    let nodo_b = base.join("nodo-b");
    for d in [&red_dir, &miembro, &nodo_b] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::copy(&equipo, d.join("equipo.json")).unwrap();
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
        // La app lanza el nodo con el tope por defecto: el reparto puede pedir otros cortes.
        "--por-tensor",
        "--salida",
        &t(&manifiesto),
    ]);
    std::fs::copy(&manifiesto, red_dir.join("manifiesto.toml")).unwrap();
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
        "prueba-k5",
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
    // Lo que deja `dei red crear` en la carpeta de la red (aca lo arma la prueba).
    std::fs::write(red_dir.join("invitacion.txt"), format!("{codigo}\n")).unwrap();
    std::fs::write(red_dir.join("puerto-api.txt"), PUERTO_API.to_string()).unwrap();

    // Coordinador con la carpeta de la red del anfitrion: su `estado-red.log` lo lee la app.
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
            &t(&red_dir),
            "--nodos",
            "2",
            "--espera-nodos-s",
            "300",
            "--escuchar",
            &format!("127.0.0.1:{PUERTO_API}"),
            "--puerto-directo",
            &PUERTO_DIRECTO.to_string(),
            "--calentar",
            "0",
            "--hilos",
            "4",
            "--tope-tokens",
            "64",
        ],
        "coord",
        &[],
        None,
    );
    esperar_linea(&log_c, "coordinador escuchando", 60, "coordinador");

    // Dos apps: la del anfitrion (Crear red / Red) y la de un miembro (Inicio / Tu parte / Chat).
    let app = |carpeta: &Path, puerto: u16, etiqueta: &'static str| {
        let conv = carpeta.join("conversaciones");
        let (p, log) = lanzar(
            &[
                "app",
                "--puerto",
                &puerto.to_string(),
                "--carpeta",
                &t(carpeta),
                "--sin-navegador",
            ],
            etiqueta,
            &[
                ("DEI_RECEPCIONISTA_RUTA", &modelo),
                ("DEI_CONVERSACIONES", &conv),
            ],
            None,
        );
        esperar_linea(&log, "pagina local en", 30, etiqueta);
        p
    };
    let _app_anfitrion = app(&anfitrion, PUERTO_APP_ANFITRION, "app-anfitrion");
    let _app_miembro = app(&miembro, PUERTO_APP_MIEMBRO, "app-miembro");
    let perfil = base.join("edge");
    let foto = |puerto: u16, vista: &str, nombre: &str| {
        capturar(
            &format!("http://127.0.0.1:{puerto}/#{vista}"),
            &crudos.join(nombre),
            &perfil,
        );
        eprintln!("captura {nombre}");
    };

    // 1-3: antes de que nadie se una.
    esperar_json(PUERTO_APP_MIEMBRO, "/api/recepcionista", 60, |j| {
        j["fase"] == "lista"
    });
    foto(PUERTO_APP_MIEMBRO, "inicio", "01-inicio.png");
    foto(PUERTO_APP_ANFITRION, "crear", "02-crear-red.png");
    let (_, j) = http(PUERTO_APP_ANFITRION, "/api/red", None);
    assert_eq!(j["estado"], "esperando", "{j}");
    foto(PUERTO_APP_ANFITRION, "red", "03-red-esperando.png");

    // 4: el miembro se une (el coordinador espera a un segundo nodo: no hay parte asignada todavia).
    let (c, j) = http(
        PUERTO_APP_MIEMBRO,
        "/api/unirme",
        Some(&json!({ "codigo": codigo })),
    );
    assert_eq!(c, 200, "{j}");
    foto(PUERTO_APP_MIEMBRO, "parte", "04-parte-esperando.png");

    // K7: con `DEI_K7=1` se juega Freedoom en la app del miembro mientras la red se arma; el
    // segundo nodo no entra hasta que el juego corre, y la pagina tiene que pausarlo sola cuando
    // la parte queda lista (`scripts/k7-verificar-freedoom.mjs pausa`).
    let k7 = std::env::var_os("DEI_K7").map(|_| {
        let salida = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes/K7-crudos");
        std::fs::create_dir_all(&salida).unwrap();
        let _ = std::fs::remove_file(salida.join("jugando.flag"));
        let guion =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/k7-verificar-freedoom.mjs");
        let navegador = std::env::var("DEI_NAVEGADOR").unwrap_or_else(|_| EDGE.into());
        let mut hijo = Command::new("node")
            .arg(&guion)
            .arg("pausa")
            .arg(format!("http://127.0.0.1:{PUERTO_APP_MIEMBRO}/"))
            .arg(&salida)
            .arg(&navegador)
            .stdout(Stdio::from(
                std::fs::File::create(salida.join("pausa-log.txt")).unwrap(),
            ))
            .spawn()
            .unwrap();
        for _ in 0..240 {
            if salida.join("jugando.flag").is_file() {
                return hijo;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let _ = hijo.kill();
        let _ = hijo.wait();
        panic!("K7: el juego no arranco en 120 s");
    });

    // El segundo nodo entra y la red se arma.
    let (_nodo_b, _) = lanzar(
        &["unirme", &codigo, "--carpeta", &t(&nodo_b)],
        "nodo-b",
        &[],
        None,
    );
    esperar_linea(&log_c, "listo para pedidos", 600, "coordinador");
    let j = esperar_json(PUERTO_APP_ANFITRION, "/api/red", 60, |j| {
        j["estado"] == "lista"
    });
    assert!(j["miembros"].as_array().unwrap().len() >= 2, "{j}");
    esperar_json(PUERTO_APP_MIEMBRO, "/api/estado", 120, |j| j["paso"] == 4);
    if let Some(mut hijo) = k7 {
        let estado = hijo.wait().unwrap();
        assert!(
            estado.success(),
            "k7-verificar-freedoom.mjs pausa fallo (ver pausa-log.txt)"
        );
    }

    // Una charla con la red desde la app del miembro, guardada como conversacion.
    let (c, r) = http(
        PUERTO_APP_MIEMBRO,
        "/v1/chat/completions",
        Some(&json!({
            "messages": [{"role": "user", "content": "Nombra tres colores."}],
            "max_tokens": 32, "temperature": 0,
            "chat_template_kwargs": {"enable_thinking": false}
        })),
    );
    assert_eq!(c, 200, "{r}");
    let texto = r["choices"][0]["message"]["content"].as_str().unwrap();
    if let Some(v) = r["timings"]["tok_s"].as_f64() {
        http(PUERTO_APP_MIEMBRO, "/api/tok", Some(&json!({ "tok_s": v })));
    }
    let (_, g) = http(
        PUERTO_APP_MIEMBRO,
        "/api/conversaciones/turno",
        Some(&json!({ "id": null, "usuario": "Nombra tres colores.", "asistente": texto })),
    );
    let id = g["id"].as_str().unwrap().to_string();
    http(
        PUERTO_APP_ANFITRION,
        "/api/tok",
        Some(&json!({ "tok_s": r["timings"]["tok_s"].as_f64().unwrap_or(5.0) })),
    );

    // 5-7: red lista, parte lista y chat.
    foto(PUERTO_APP_ANFITRION, "red", "05-red-lista.png");
    foto(PUERTO_APP_MIEMBRO, "parte", "06-parte-lista.png");
    foto(PUERTO_APP_MIEMBRO, &format!("chat/{id}"), "07-chat.png");
    // Crear sin el GGUF grande: error claro (lo que ve quien aprieta "Crear la red" sin el archivo).
    let (c, j) = http(
        PUERTO_APP_ANFITRION,
        "/api/red/crear",
        Some(&json!({ "modelo": "qwen3-30b-a3b" })),
    );
    eprintln!("crear sin GGUF: {c} {j}");
    assert_eq!(c, 409);
    std::fs::write(
        crudos.join("api-red-lista.json"),
        serde_json::to_string_pretty(&http(PUERTO_APP_ANFITRION, "/api/red", None).1).unwrap(),
    )
    .unwrap();
    // K6: el anfitrion chatea con su propia red desde su app, sin unirse como miembro (su carpeta
    // no tiene `invitacion.json`): `/v1` de la app va al coordinador local. Primero por la API...
    let (_, e) = http(PUERTO_APP_ANFITRION, "/api/estado", None);
    assert_eq!(e["anfitrion_chat"], true, "{e}");
    assert_eq!(e["unido"], false, "el anfitrion no se une: {e}");
    let (c, r) = http(
        PUERTO_APP_ANFITRION,
        "/v1/chat/completions",
        Some(&json!({
            "messages": [{"role": "user", "content": "Nombra tres colores."}],
            "max_tokens": 24, "temperature": 0,
            "chat_template_kwargs": {"enable_thinking": false}
        })),
    );
    assert_eq!(c, 200, "{r}");
    let propio = r["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(!propio.trim().is_empty(), "{r}");
    eprintln!("chat del anfitrion (sin stream): {propio:?}");
    // ... el mismo pedido en streaming (SSE trozo a trozo) ...
    let (c, sse) = http(
        PUERTO_APP_ANFITRION,
        "/v1/chat/completions",
        Some(&json!({
            "messages": [{"role": "user", "content": "Nombra tres colores."}],
            "stream": true, "max_tokens": 24, "temperature": 0,
            "chat_template_kwargs": {"enable_thinking": false}
        })),
    );
    let sse = sse.as_str().unwrap_or_default();
    assert!(
        c == 200 && sse.contains("\"content\"") && sse.contains("[DONE]"),
        "{c} {sse}"
    );
    // ... y por la pagina real (Edge por DevTools): chat, tema claro/oscuro/personalizado con
    // imagen, contraste, exportar e importar Markdown. El script sale con error si algo falla.
    let k6 = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes/K6-crudos");
    std::fs::create_dir_all(&k6).unwrap();
    let guion = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/k6-verificar-ui.mjs");
    let navegador = std::env::var("DEI_NAVEGADOR").unwrap_or_else(|_| EDGE.into());
    let o = Command::new("node")
        .arg(&guion)
        .arg(format!("http://127.0.0.1:{PUERTO_APP_ANFITRION}/"))
        .arg(&k6)
        .arg(&navegador)
        .arg("--chat")
        .output()
        .unwrap();
    std::fs::write(k6.join("verificacion-ui-k6-log.txt"), &o.stderr).unwrap();
    assert!(
        o.status.success(),
        "k6-verificar-ui.mjs: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    // `Drop` mata la app pero no a su nodo hijo: se cierra por la API (mata al hijo y termina).
    for puerto in [PUERTO_APP_MIEMBRO, PUERTO_APP_ANFITRION] {
        http(puerto, "/api/salir", Some(&json!({})));
    }
    std::thread::sleep(Duration::from_secs(1));
    let _ = std::fs::remove_dir_all(&base);
}
