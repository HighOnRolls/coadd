// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T2.4: coordinador (`dei red generar`) + 2 `dei nodo` en 127.0.0.1, plan de 3 tramos con dos
//! respaldos de 2. A mitad de una generacion greedy de 64 tokens se mata al ultimo nodo: la
//! generacion tiene que terminar con 64 tokens y el CSV de caidas tiene una fila. Compara el
//! texto contra una corrida sin falla en los mismos nodos. Se repite 3 veces.
//! `DEI_MODELO_PRUEBA=D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf cargo test -p dei-cli --release
//! --test respaldo_local -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod comun;
use comun::{Proceso, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const TOKENS: usize = 64;
/// Se mata al ultimo nodo cuando termina de calcular este paso (el 0 es el prefill).
const PASO_DE_CORTE: u32 = 24;
const PROMPT: &str = "Escribi un cuento largo sobre un viaje en tren por el campo.";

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

/// Lanza `dei nodo`; devuelve su multiaddr y una bandera que se enciende cuando el nodo
/// termina de calcular el paso `gatillo`.
fn lanzar_nodo(clave: &Path, gatillo: u32) -> (Proceso, String, Arc<AtomicBool>) {
    let mut hijo = Command::new(DEI)
        .args(["nodo", "--escuchar", "/ip4/127.0.0.1/tcp/0", "--hilos", "2"])
        .args(["--clave", &texto_ruta(clave)])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let proceso = Proceso::desde(hijo);
    let (tx, rx) = std::sync::mpsc::channel();
    let bandera = Arc::new(AtomicBool::new(false));
    let b = bandera.clone();
    let marca = format!("calculo paso {gatillo} ");
    std::thread::spawn(move || {
        for linea in BufReader::new(err).lines().map_while(Result::ok) {
            if let Some(resto) = linea.strip_prefix("escuchando en ") {
                let _ = tx.send(resto.trim().to_string());
            }
            if linea.starts_with(&marca) {
                b.store(true, Ordering::SeqCst);
            }
        }
    });
    let dir = rx
        .recv_timeout(Duration::from_secs(120))
        .expect("el nodo no escucha");
    (proceso, dir, bandera)
}

fn tokens_de(salida: &str) -> Vec<u64> {
    let ultima = salida.lines().rev().find(|l| l.starts_with('{')).unwrap();
    let v: serde_json::Value = serde_json::from_str(ultima).unwrap();
    v["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_u64().unwrap())
        .collect()
}

fn nodo_toml(dir: &str, ruta: &Path, desde: u32, hasta: u32, sha: &str) -> String {
    format!(
        "multiaddr = '{dir}'\nruta = '{}'\ndesde = {desde}\nhasta = {hasta}\nsha256 = '{sha}'\n",
        texto_ruta(ruta)
    )
}

fn generar(carpeta: &Path, plan: &Path, csv: &Path) -> std::process::Child {
    Command::new(DEI)
        .args(["red", "generar", "--plan", &texto_ruta(plan)])
        .args([
            "--prompt",
            PROMPT,
            "--tokens",
            &TOKENS.to_string(),
            "--hilos",
            "2",
        ])
        .args(["--clave", &texto_ruta(&carpeta.join("coord.key"))])
        .args(["--registro-caidas", &texto_ruta(csv)])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap()
}

#[test]
#[ignore = "necesita DEI_MODELO_PRUEBA (Qwen3-0.6B)"]
fn cae_el_ultimo_nodo_y_la_generacion_termina_en_el_respaldo() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
    let carpeta = std::env::temp_dir().join(format!("dei-t24-{}", std::process::id()));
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

    let mut filas = Vec::new();
    for vuelta in 0..3 {
        let (_n0, dir0, _) = lanzar_nodo(&c("n0.key"), 0);
        let (mut n1, dir1, corte) = lanzar_nodo(&c("n1.key"), PASO_DE_CORTE);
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

        // Sin falla (el CSV queda vacio).
        let csv_base = c("base.csv");
        let _ = std::fs::remove_file(&csv_base);
        let base = generar(&carpeta, &plan, &csv_base)
            .wait_with_output()
            .unwrap();
        assert!(base.status.success(), "la corrida sin falla fallo");
        let base = tokens_de(&String::from_utf8_lossy(&base.stdout));
        assert_eq!(base.len(), TOKENS);
        assert!(!csv_base.exists(), "sin falla no se escribe CSV");

        // Con falla: se mata al ultimo nodo a mitad.
        let csv = c(&format!("caidas-{vuelta}.csv"));
        let _ = std::fs::remove_file(&csv);
        // La bandera ya se encendio en la corrida sin falla: se apaga para que cuente solo esta.
        corte.store(false, Ordering::SeqCst);
        let hijo = generar(&carpeta, &plan, &csv);
        let t = Instant::now();
        while !corte.load(Ordering::SeqCst) {
            assert!(
                t.elapsed() < Duration::from_secs(300),
                "el nodo no llego al paso de corte"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        n1.matar();
        let sal = hijo.wait_with_output().unwrap();
        assert!(
            sal.status.success(),
            "la generacion con falla no termino bien"
        );
        let con_falla = tokens_de(&String::from_utf8_lossy(&sal.stdout));
        assert_eq!(con_falla.len(), TOKENS);
        let coinciden = base
            .iter()
            .zip(&con_falla)
            .take_while(|(a, b)| a == b)
            .count();
        eprintln!("[vuelta {vuelta}] tokens iguales a la corrida sin falla: {coinciden}/{TOKENS}");
        let texto = std::fs::read_to_string(&csv).unwrap();
        let lineas: Vec<&str> = texto.lines().collect();
        assert_eq!(lineas.len(), 2, "{texto}");
        filas.push(lineas[1].to_string());
        eprintln!("[vuelta {vuelta}] CSV: {}", lineas[1]);
    }
    eprintln!("FILAS_CSV\n{}", filas.join("\n"));
    let _ = std::fs::remove_dir_all(&carpeta);
}
