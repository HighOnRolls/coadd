// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.28: relay con `--solo-relay` (sin DCUtR) llevando 256 tokens, y relay con limite chico de
//! bytes que corta el circuito. Necesitan el modelo y los bloques:
//! `DEI_MODELO_PRUEBA=<OLMoE.gguf> DEI_BLOQUES_PRUEBA=<carpeta con olmoe-0-7-sc.gguf y
//! olmoe-8-15.gguf> cargo test -p dei-cli --release --test relay_datos -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

mod comun;
use comun::{Proceso, lanzar, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");

struct Corrida {
    exito: bool,
    json: Option<serde_json::Value>,
    err: String,
    /// Segundos desde que el nodo carga el bloque hasta que termina el coordinador.
    seg_desde_conexion: f64,
}

fn generar(carpeta: &Path, plan: &Path, tokens: u32, solo_relay: bool) -> Corrida {
    let mut cmd = Command::new(DEI);
    cmd.args(["red", "generar", "--plan"])
        .arg(plan)
        .args([
            "--prompt",
            "Escribi un cuento largo sobre un viaje en tren.",
        ])
        .args(["--tokens", &tokens.to_string(), "--hilos", "4"])
        .arg("--clave")
        .arg(carpeta.join("coord.key"));
    if solo_relay {
        cmd.arg("--solo-relay");
    }
    let mut hijo = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let lector = std::thread::spawn(move || {
        let (mut texto, mut t_cargado) = (String::new(), None);
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[coord] {l}");
            if l.contains("cargadas") {
                t_cargado = Some(Instant::now());
            }
            texto.push_str(&l);
            texto.push('\n');
        }
        (texto, t_cargado)
    });
    let salida = hijo.wait_with_output().unwrap();
    let fin = Instant::now();
    let (err, t_cargado) = lector.join().unwrap();
    let out = String::from_utf8_lossy(&salida.stdout).into_owned();
    let json = out
        .lines()
        .last()
        .and_then(|l| serde_json::from_str(l).ok());
    Corrida {
        exito: salida.status.success(),
        json,
        err,
        seg_desde_conexion: t_cargado.map_or(f64::MAX, |t| (fin - t).as_secs_f64()),
    }
}

fn plan(modelo: &Path, primero: &Path, segundo: &Path, sha: &str, dir: &str) -> String {
    format!(
        "modelo = '{}'\n[primer_bloque]\nruta = '{}'\nhasta = 7\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 8\nhasta = 15\nsha256 = '{sha}'\n",
        texto_ruta(modelo),
        texto_ruta(primero),
        texto_ruta(segundo),
    )
}

struct Entorno {
    modelo: PathBuf,
    primero: PathBuf,
    segundo: PathBuf,
    sha: String,
    carpeta: PathBuf,
}

impl Entorno {
    fn nuevo(etiqueta: &str) -> Self {
        let modelo =
            PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
        let bloques =
            PathBuf::from(std::env::var("DEI_BLOQUES_PRUEBA").expect("falta DEI_BLOQUES_PRUEBA"));
        let (primero, segundo) = (
            bloques.join("olmoe-0-7-sc.gguf"),
            bloques.join("olmoe-8-15.gguf"),
        );
        let carpeta =
            std::env::temp_dir().join(format!("dei-t128-{etiqueta}-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let sha = dei_carga::sha256_archivo(&segundo).unwrap();
        Self {
            modelo,
            primero,
            segundo,
            sha,
            carpeta,
        }
    }

    fn k(&self, n: &str) -> String {
        texto_ruta(&self.carpeta.join(n))
    }

    fn plan(&self, dir: &str) -> PathBuf {
        let p = self.carpeta.join("plan.toml");
        std::fs::write(
            &p,
            plan(&self.modelo, &self.primero, &self.segundo, &self.sha, dir),
        )
        .unwrap();
        p
    }

    /// Relay con los argumentos extra y nodo `--solo-relay` detras de el. Devuelve la direccion de circuito.
    fn relay_y_nodo(&self, extra: &[&str]) -> (Proceso, Proceso, String) {
        let (clave_r, escuchar) = (self.k("relay.key"), "/ip4/127.0.0.1/tcp/0");
        let mut args = vec!["relay", "--escuchar", escuchar, "--clave", &clave_r];
        args.extend_from_slice(extra);
        let (relay, dir_relay) = lanzar(&args, "escuchando en ", "relay");
        let (nodo, dir) = lanzar(
            &[
                "nodo",
                "--relay",
                &dir_relay,
                "--clave",
                &self.k("nodo.key"),
                "--hilos",
                "4",
                "--solo-relay",
            ],
            "escuchando en ",
            "nodo",
        );
        assert!(dir.contains("/p2p-circuit"), "{dir}");
        (relay, nodo, dir)
    }
}

fn tokens(j: &serde_json::Value) -> Vec<u64> {
    j["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_u64().unwrap())
        .collect()
}

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn relay_lleva_256_tokens_igual_que_directo() {
    let e = Entorno::nuevo("a");
    let (_relay, _nodo, dir) = e.relay_y_nodo(&[]);
    let por_relay = generar(&e.carpeta, &e.plan(&dir), 256, true);
    assert!(por_relay.exito, "{}", por_relay.err);
    assert!(
        por_relay.err.contains("conexion por relay"),
        "{}",
        por_relay.err
    );
    assert!(
        !por_relay.err.contains("dcutr"),
        "--solo-relay no debe usar DCUtR"
    );

    let (_directo, dir_d) = lanzar(
        &[
            "nodo",
            "--escuchar",
            "/ip4/127.0.0.1/tcp/0",
            "--clave",
            &e.k("nodo2.key"),
            "--hilos",
            "4",
        ],
        "escuchando en ",
        "nodo-directo",
    );
    let directo = generar(&e.carpeta, &e.plan(&dir_d), 256, false);
    assert!(directo.exito, "{}", directo.err);
    assert!(directo.err.contains("conexion directa"), "{}", directo.err);

    let (jr, jd) = (por_relay.json.unwrap(), directo.json.unwrap());
    assert_eq!(tokens(&jr).len(), 256);
    assert_eq!(
        tokens(&jr),
        tokens(&jd),
        "mismo texto por relay que directo"
    );
    let (tr, td) = (
        jr["tps_generacion"].as_f64().unwrap(),
        jd["tps_generacion"].as_f64().unwrap(),
    );
    eprintln!(
        "TOKS relay={tr:.2} directo={td:.2} relay/directo={:.3}",
        tr / td
    );
    let _ = std::fs::remove_dir_all(&e.carpeta);
}

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn relay_con_limite_chico_falla_claro_y_rapido() {
    let e = Entorno::nuevo("b");
    let (_relay, _nodo, dir) = e.relay_y_nodo(&["--max-circuito-bytes", "100000"]);
    let c = generar(&e.carpeta, &e.plan(&dir), 256, true);
    assert!(!c.exito, "tenia que fallar");
    assert!(
        c.err
            .contains("circuito por relay cerrado por limite de bytes/tiempo"),
        "{}",
        c.err
    );
    assert!(
        c.seg_desde_conexion < 5.0,
        "tardo {:.1} s",
        c.seg_desde_conexion
    );
    let _ = std::fs::remove_dir_all(&e.carpeta);
}
