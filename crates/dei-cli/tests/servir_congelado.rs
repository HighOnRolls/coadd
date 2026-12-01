// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T2.5b: igual que T2.5 pero el nodo 1 no se mata: un proxy TCP delante suyo se queda mudo
//! (sin cerrar el socket) y despues reanuda. El pedido en curso termina en el respaldo, otro
//! durante el silencio tambien, y al reanudar el latido el nodo vuelve a contar como vivo sobre la
//! misma conexion: el pedido siguiente usa los 3 nodos. Textos (greedy) iguales a una corrida sin falla.
//! `DEI_MODELO_PRUEBA=D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf cargo test -p dei-cli --release
//! --test servir_congelado -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

mod comun;
use comun::{Proceso, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
/// Se mata al nodo 1 cuando termina de calcular este paso (el 0 es el prefill).
const PASO_DE_CORTE: u32 = 24;
/// Cuanto dura el silencio del nodo, contado desde que se congela.
const AUSENCIA: Duration = Duration::from_secs(60);
/// `--espera-caida` del coordinador.
const ESPERA_CAIDA: &str = "10";
const PEDIDO: &str = r#"{"messages":[{"role":"user","content":"Escribi un cuento largo sobre un viaje en tren por el campo."}],"temperature":0,"max_tokens":64}"#;

/// Proxy TCP que reenvia hasta que `mudo` se activa: entonces deja de leer y de reenviar sin
/// cerrar nada, y al desactivarse reanuda (lo retenido se entrega).
fn proxy(destino: u16, mudo: Arc<AtomicBool>) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for a in l.incoming().map_while(Result::ok) {
            let b = TcpStream::connect(("127.0.0.1", destino)).unwrap();
            for (mut de, mut a) in [(a.try_clone().unwrap(), b.try_clone().unwrap()), (b, a)] {
                let mudo = mudo.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    loop {
                        while mudo.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        match de.read(&mut buf) {
                            Ok(n) if n > 0 => {
                                while mudo.load(Ordering::SeqCst) {
                                    std::thread::sleep(Duration::from_millis(20));
                                }
                                if a.write_all(&buf[..n]).is_err() {
                                    return;
                                }
                            }
                            _ => return,
                        }
                    }
                });
            }
        }
    });
    puerto
}

fn puerto_libre() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn cortar(modelo: &Path, desde: u32, hasta: u32, salida: &Path, sin_cabeza: bool) {
    let mut c = Command::new(DEI);
    c.args(["bloque", "cortar", "--modelo", &texto_ruta(modelo)])
        .args(["--desde", &desde.to_string(), "--hasta", &hasta.to_string()])
        .args(["--salida", &texto_ruta(salida)]);
    if sin_cabeza {
        c.arg("--sin-cabeza");
    }
    assert!(c.status().unwrap().success(), "dei bloque cortar fallo");
}

/// Lanza un proceso `dei` y junta su stderr en `lineas`; espera la linea que empieza con `marca`.
fn lanzar(
    args: &[&str],
    marca: &str,
    etiqueta: &'static str,
    gatillo: Option<String>,
) -> (Proceso, String, Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let proceso = Proceso::desde(hijo);
    let lineas = Arc::new(Mutex::new(Vec::new()));
    let bandera = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (l, b, marca_s) = (lineas.clone(), bandera.clone(), marca.to_string());
    std::thread::spawn(move || {
        for linea in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {linea}");
            if let Some(resto) = linea.strip_prefix(&marca_s) {
                let _ = tx.send(resto.trim().to_string());
            }
            if gatillo.as_ref().is_some_and(|g| linea.starts_with(g)) {
                b.store(true, Ordering::SeqCst);
            }
            l.lock().unwrap().push(linea);
        }
    });
    let resto = rx
        .recv_timeout(Duration::from_secs(300))
        .unwrap_or_else(|_| panic!("{etiqueta} no dijo {marca:?}"));
    (proceso, resto, lineas, bandera)
}

fn lanzar_nodo(
    clave: &Path,
    escuchar: &str,
    etiqueta: &'static str,
) -> (Proceso, String, Arc<AtomicBool>) {
    let (p, dir, _, b) = lanzar(
        &[
            "nodo",
            "--escuchar",
            escuchar,
            "--hilos",
            "2",
            "--clave",
            &texto_ruta(clave),
        ],
        "escuchando en ",
        etiqueta,
        Some(format!("calculo paso {PASO_DE_CORTE} ")),
    );
    (p, dir, b)
}

/// HTTP/1.1 minimo (Connection: close). Devuelve (estado, cuerpo).
fn http(puerto: u16, metodo: &str, ruta: &str, cuerpo: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    write!(
        s,
        "{metodo} {ruta} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
        cuerpo.len()
    )
    .unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    let estado = t[9..12].parse().unwrap();
    (estado, t.split_once("\r\n\r\n").unwrap().1.to_string())
}

/// Pide la generacion y devuelve el texto; falla si no es un 200.
fn pedir(puerto: u16) -> String {
    let (e, c) = http(puerto, "POST", "/v1/chat/completions", PEDIDO);
    assert_eq!(e, 200, "el pedido no dio 200: {c}");
    let v: serde_json::Value = serde_json::from_str(&c).unwrap();
    v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .to_string()
}

fn nodo_toml(dir: &str, ruta: &Path, desde: u32, hasta: u32, sha: &str) -> String {
    format!(
        "multiaddr = '{dir}'\nruta = '{}'\ndesde = {desde}\nhasta = {hasta}\nsha256 = '{sha}'\n",
        texto_ruta(ruta)
    )
}

fn tiene(lineas: &Mutex<Vec<String>>, texto: &str) -> usize {
    lineas
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains(texto))
        .count()
}

#[test]
#[ignore = "necesita DEI_MODELO_PRUEBA (Qwen3-0.6B, con plantilla de chat)"]
fn el_nodo_congelado_vuelve_y_el_pedido_siguiente_usa_los_tres() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
    let carpeta = std::env::temp_dir().join(format!("dei-t25b-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let c = |n: &str| carpeta.join(n);
    // Qwen3-0.6B: 28 capas. Principal: 0..=9 | 10..=18 | 19..=27. Respaldos: 0..=13 | 14..=27.
    cortar(&modelo, 0, 9, &c("p-0-9-sc.gguf"), true);
    cortar(&modelo, 0, 13, &c("p-0-13-sc.gguf"), true);
    cortar(&modelo, 10, 18, &c("b-10-18.gguf"), false);
    cortar(&modelo, 19, 27, &c("b-19-27.gguf"), false);
    cortar(&modelo, 14, 27, &c("b-14-27.gguf"), false);
    let sha = |n: &str| dei_carga::sha256_archivo(&c(n)).unwrap();
    let (s0, s1, sr) = (
        sha("b-10-18.gguf"),
        sha("b-19-27.gguf"),
        sha("b-14-27.gguf"),
    );

    let (_n0, dir0, _) = lanzar_nodo(&c("n0.key"), "/ip4/127.0.0.1/tcp/0", "nodo0");
    let (_n1, dir_real, usado_n1) = lanzar_nodo(&c("n1.key"), "/ip4/127.0.0.1/tcp/0", "nodo1");
    // El coordinador y los planes ven al nodo 1 a traves del proxy.
    let mudo = Arc::new(AtomicBool::new(false));
    let (antes, resto) = dir_real.split_once("/tcp/").unwrap();
    let (puerto_real, cola) = resto.split_once('/').unwrap();
    let puerto_proxy = proxy(puerto_real.parse().unwrap(), mudo.clone());
    let dir1 = format!("{antes}/tcp/{puerto_proxy}/{cola}");
    let plan = c("plan.toml");
    std::fs::write(
        &plan,
        format!(
            "modelo = '{m}'\ncontexto_max = 512\n[primer_bloque]\nruta = '{p}'\nhasta = 9\n\
             [[nodos]]\n{a}[[nodos]]\n{b}\
             [[respaldos]]\nnombre = 'sin-n1'\n[respaldos.primer_bloque]\nruta = '{r}'\nhasta = 13\n[[respaldos.nodos]]\n{ra}\
             [[respaldos]]\nnombre = 'sin-n0'\n[respaldos.primer_bloque]\nruta = '{r}'\nhasta = 13\n[[respaldos.nodos]]\n{rb}",
            m = texto_ruta(&modelo),
            p = texto_ruta(&c("p-0-9-sc.gguf")),
            r = texto_ruta(&c("p-0-13-sc.gguf")),
            a = nodo_toml(&dir0, &c("b-10-18.gguf"), 10, 18, &s0),
            b = nodo_toml(&dir1, &c("b-19-27.gguf"), 19, 27, &s1),
            ra = nodo_toml(&dir0, &c("b-14-27.gguf"), 14, 27, &sr),
            rb = nodo_toml(&dir1, &c("b-14-27.gguf"), 14, 27, &sr),
        ),
    )
    .unwrap();

    let puerto = puerto_libre();
    let csv = c("caidas.csv");
    let escuchar = format!("127.0.0.1:{puerto}");
    let (plan_t, clave_t, csv_t) = (
        texto_ruta(&plan),
        texto_ruta(&c("servir.key")),
        texto_ruta(&csv),
    );
    let (_servir, _, log, _) = lanzar(
        &[
            "red",
            "servir",
            "--plan",
            &plan_t,
            "--escuchar",
            &escuchar,
            "--hilos",
            "2",
            "--clave",
            &clave_t,
            "--registro-caidas",
            &csv_t,
            "--calentar",
            "8",
            "--espera-caida",
            ESPERA_CAIDA,
        ],
        "listo para pedidos",
        "servir",
        None,
    );

    // 1. Sin falla: la referencia.
    let base = pedir(puerto);
    assert!(base.len() > 100, "referencia demasiado corta: {base:?}");

    // 2. El nodo 1 se congela a mitad de un pedido: tiene que terminar igual en el respaldo.
    usado_n1.store(false, Ordering::SeqCst);
    let hilo = std::thread::spawn(move || pedir(puerto));
    let t = Instant::now();
    while !usado_n1.load(Ordering::SeqCst) {
        assert!(t.elapsed() < Duration::from_secs(300), "no llego al corte");
        std::thread::sleep(Duration::from_millis(5));
    }
    mudo.store(true, Ordering::SeqCst);
    let congelado = Instant::now();
    let con_falla = hilo.join().unwrap();
    assert_eq!(
        con_falla, base,
        "el pedido con falla difiere de la referencia"
    );
    assert_eq!(tiene(&log, "paso al respaldo"), 1);

    // 3. Durante el silencio: se atiende con el respaldo, sin 503.
    let ausente = pedir(puerto);
    assert_eq!(ausente, base, "el pedido en ausencia difiere");
    assert!(tiene(&log, "sigo en respaldo sin-n1: falta nodo 1") >= 1);
    assert_eq!(tiene(&log, "vuelta al plan principal"), 0);
    if let Some(resto) = AUSENCIA.checked_sub(congelado.elapsed()) {
        std::thread::sleep(resto);
    }

    // 4. El silencio termina (misma conexion, mismo proceso): el latido lo revive y el pedido
    // siguiente usa los 3.
    mudo.store(false, Ordering::SeqCst);
    let t = Instant::now();
    while tiene(&log, "volvio (latido)") == 0 {
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "no volvio por latido"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    usado_n1.store(false, Ordering::SeqCst);
    let vuelto = pedir(puerto);
    assert_eq!(vuelto, base, "el pedido tras la vuelta difiere");
    assert_eq!(tiene(&log, "vuelta al plan principal"), 1);
    assert!(tiene(&log, "recalentando nodo") >= 1, "no recalento");
    assert!(
        usado_n1.load(Ordering::SeqCst),
        "el nodo 1 no calculo el pedido tras la vuelta"
    );

    // 5. Un pedido mas, ya sin respaldo, y el CSV: caida + vuelta.
    assert_eq!(pedir(puerto), base);
    assert_eq!(tiene(&log, "vuelta al plan principal"), 1);
    let texto = std::fs::read_to_string(&csv).unwrap();
    eprintln!("CSV\n{texto}");
    let filas: Vec<&str> = texto.lines().collect();
    assert_eq!(filas.len(), 3, "{texto}");
    let col: Vec<&str> = filas[2].split(',').collect();
    assert_eq!(col[2], "vuelta");
    assert!(col[8].parse::<f64>().unwrap() > 0.0, "{texto}");
    let _ = std::fs::remove_dir_all(&carpeta);
}
