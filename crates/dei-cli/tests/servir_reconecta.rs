// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.9: `dei red servir` + un `dei nodo` local; el nodo se mata y vuelve con la misma clave y
//! `servir` se recupera solo. Necesita un GGUF CON plantilla de chat (OLMoE base no la trae, asi
//! que todo pedido daria 400 antes de tocar la red): `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf>
//! cargo test -p dei-cli --release --test servir_reconecta -- --ignored --nocapture`.
//! Corta el modelo en dos bloques (capas 0..=13 sin cabeza y 14..=27) en una carpeta temporal.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO: u16 = 18_087;

struct Proceso(Child);

impl Proceso {
    fn matar(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        self.matar();
    }
}

fn texto_ruta(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Lanza un proceso y espera la linea de stderr que empieza con `marca`; devuelve el resto.
fn lanzar(args: &[&str], marca: &'static str, etiqueta: &'static str) -> (Proceso, String) {
    let mut hijo = Command::new(DEI)
        .args(args)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let proceso = Proceso(hijo);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for linea in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[{etiqueta}] {linea}");
            if let Some(resto) = linea.strip_prefix(marca) {
                let _ = tx.send(resto.trim().to_string());
            }
        }
    });
    let resto = rx
        .recv_timeout(Duration::from_secs(300))
        .unwrap_or_else(|_| panic!("{etiqueta} no dijo {marca:?}"));
    (proceso, resto)
}

/// HTTP/1.1 minimo (Connection: close). Devuelve (estado, cuerpo).
fn http(metodo: &str, ruta: &str, cuerpo: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", PUERTO)).unwrap();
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

const PEDIDO: &str =
    r#"{"messages":[{"role":"user","content":"hola"}],"temperature":0,"max_tokens":8}"#;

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

fn lanzar_nodo(escuchar: &str, clave: &Path) -> (Proceso, String) {
    lanzar(
        &[
            "nodo",
            "--escuchar",
            escuchar,
            "--hilos",
            "4",
            "--clave",
            &texto_ruta(clave),
        ],
        "escuchando en ",
        "nodo",
    )
}

#[test]
#[ignore = "necesita un GGUF con plantilla de chat en DEI_MODELO_PLANTILLA"]
fn servir_se_recupera_solo_cuando_el_nodo_vuelve() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let carpeta = std::env::temp_dir().join(format!("dei-t19-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let (primero, segundo) = (carpeta.join("b-0-13-sc.gguf"), carpeta.join("b-14-27.gguf"));
    cortar(&modelo, 0, 13, &primero, true);
    cortar(&modelo, 14, 27, &segundo, false);
    let sha = dei_carga::sha256_archivo(&segundo).unwrap();

    let clave_nodo = carpeta.join("nodo.key");
    let (mut nodo, dir) = lanzar_nodo("/ip4/127.0.0.1/tcp/0", &clave_nodo);
    // "/ip4/127.0.0.1/tcp/<puerto>/p2p/<id>": el puerto se repite al relanzar para conservar la multiaddr.
    let puerto = dir.split('/').nth(4).unwrap().to_string();
    let escuchar_nodo = format!("/ip4/127.0.0.1/tcp/{puerto}");
    let plan = carpeta.join("plan.toml");
    std::fs::write(
        &plan,
        format!(
            "modelo = '{}'\ncontexto_max = 512\n[primer_bloque]\nruta = '{}'\nhasta = 13\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 14\nhasta = 27\nsha256 = '{sha}'\n",
            texto_ruta(&modelo),
            texto_ruta(&primero),
            texto_ruta(&segundo),
        ),
    )
    .unwrap();
    let escuchar = format!("127.0.0.1:{PUERTO}");
    let (_servir, _) = lanzar(
        &[
            "red",
            "servir",
            "--plan",
            &texto_ruta(&plan),
            "--escuchar",
            &escuchar,
            "--hilos",
            "4",
            "--clave",
            &texto_ruta(&carpeta.join("servir.key")),
            "--reconexion-s",
            "60",
        ],
        "sirviendo ",
        "servir",
    );

    // 1. Con todo arriba: pedido bueno, con timings, y /health 200.
    let (e, c) = http("POST", "/v1/chat/completions", PEDIDO);
    assert_eq!(e, 200, "{c}");
    let v: serde_json::Value = serde_json::from_str(&c).unwrap();
    assert!(v["timings"]["tok_s"].as_f64().unwrap() > 0.0, "{c}");
    let (e, c) = http("GET", "/health", "");
    assert_eq!(e, 200, "{c}");
    let v: serde_json::Value = serde_json::from_str(&c).unwrap();
    assert!(v["nodos"][0]["rtt_ms"].as_f64().unwrap() > 0.0, "{c}");
    eprintln!("[prueba] /health con el nodo arriba: {c}");

    // 2. Nodo muerto: el pedido da 503 y nombra al nodo; /health da 503.
    nodo.matar();
    let t = Instant::now();
    let (e, c) = http("POST", "/v1/chat/completions", PEDIDO);
    eprintln!(
        "[prueba] pedido con el nodo muerto: {e} en {:.2} s: {c}",
        t.elapsed().as_secs_f64()
    );
    assert_eq!(e, 503, "{c}");
    assert!(c.contains("capas 14..=27") && c.contains(&dir), "{c}");
    assert!(c.contains("server_error"), "{c}");
    let (e, c) = http("GET", "/health", "");
    assert_eq!(e, 503, "{c}");
    assert!(c.contains("\"ok\":false"), "{c}");
    eprintln!("[prueba] /health con el nodo muerto: {c}");

    // 3. Mismo nodo, misma clave: el pedido siguiente funciona sin reiniciar `servir`.
    let (nodo, dir2) = lanzar_nodo(&escuchar_nodo, &clave_nodo);
    assert_eq!(dir2, dir, "el nodo volvio con otra multiaddr");
    let vuelve = Instant::now();
    let (e, c) = http("POST", "/v1/chat/completions", PEDIDO);
    let segundos = vuelve.elapsed().as_secs_f64();
    assert_eq!(e, 200, "{c}");
    eprintln!("RECUPERACION_S {segundos:.2}");
    let (e, c) = http("GET", "/health", "");
    assert_eq!(e, 200, "{c}");
    let (e, c) = http("POST", "/v1/chat/completions", PEDIDO);
    assert_eq!(e, 200, "{c}");

    // 4. Otra identidad en la misma direccion: error claro, no se acepta en silencio.
    let mut nodo = nodo;
    nodo.matar();
    let (_otro, _) = lanzar_nodo(&escuchar_nodo, &carpeta.join("otro.key"));
    let (e, c) = http("POST", "/v1/chat/completions", PEDIDO);
    eprintln!("[prueba] pedido con otra identidad: {e}: {c}");
    assert_eq!(e, 503, "{c}");
    assert!(
        c.to_lowercase().contains("peer id") || c.contains("otra identidad"),
        "{c}"
    );
    let _ = std::fs::remove_dir_all(&carpeta);
}
