// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.3: dos procesos en esta PC (`dei nodo` con las capas 8-15 y `dei red generar` con 0-7 sin
//! cabeza) dan los mismos 32 tokens que el modelo entero (`crates/dei-ggml/tests/golden/olmoe.json`).
//! Necesita el modelo real: `DEI_MODELO_PRUEBA=<OLMoE.gguf> DEI_BLOQUES_PRUEBA=<carpeta con olmoe-0-7-sc.gguf y olmoe-8-15.gguf> cargo test -p dei-cli --release
//! --test red_local -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

const DEI: &str = env!("CARGO_BIN_EXE_dei");

struct Nodo(Child);

impl Drop for Nodo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn texto_ruta(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Lanza `dei nodo` y espera a que diga en que direccion escucha.
fn lanzar_nodo(carpeta: &Path) -> (Nodo, String) {
    let mut hijo = Command::new(DEI)
        .args(["nodo", "--escuchar", "/ip4/127.0.0.1/tcp/0", "--hilos", "4"])
        .arg("--clave")
        .arg(carpeta.join("nodo.key"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let nodo = Nodo(hijo);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for linea in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[nodo] {linea}");
            if let Some(dir) = linea.strip_prefix("escuchando en ") {
                let _ = tx.send(dir.trim().to_string());
            }
        }
    });
    let dir = rx
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("el nodo no dijo donde escucha");
    (nodo, dir)
}

fn generar(carpeta: &Path, plan: &Path, prompt: &str, formato: &str, reps: u32) -> Vec<Vec<u64>> {
    let salida = Command::new(DEI)
        .args(["red", "generar", "--plan"])
        .arg(plan)
        .args(["--prompt", prompt, "--tokens", "32", "--hilos", "4"])
        .args(["--formato", formato])
        .args(["--repeticiones", &reps.to_string()])
        .arg("--clave")
        .arg(carpeta.join("coord.key"))
        .output()
        .unwrap();
    eprintln!("{}", String::from_utf8_lossy(&salida.stderr));
    assert!(salida.status.success(), "dei red generar fallo ({formato})");
    let out = String::from_utf8(salida.stdout).unwrap();
    // Una linea JSON por repeticion (las demas lineas son el texto).
    out.lines()
        .filter(|l| l.starts_with('{'))
        .map(|l| {
            let json: serde_json::Value = serde_json::from_str(l).unwrap();
            json["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_u64().unwrap())
                .collect()
        })
        .collect()
}

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn dos_procesos_dan_los_tokens_del_golden() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
    let golden_ruta =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../dei-ggml/tests/golden/olmoe.json");
    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(golden_ruta).unwrap()).unwrap();
    let prompt = golden["prompt"].as_str().unwrap();
    let esperado: Vec<u64> = golden["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_u64().unwrap())
        .collect();

    // Bloques cortados antes con `dei bloque cortar` (0-7 con --sin-cabeza, 8-15 normal): cortar
    // en cada corrida llena el disco temporal.
    let bloques =
        PathBuf::from(std::env::var("DEI_BLOQUES_PRUEBA").expect("falta DEI_BLOQUES_PRUEBA"));
    let (primero, segundo) = (
        bloques.join("olmoe-0-7-sc.gguf"),
        bloques.join("olmoe-8-15.gguf"),
    );
    let carpeta = std::env::temp_dir().join(format!("dei-t13-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let sha = dei_carga::sha256_archivo(&segundo).unwrap();

    let (_nodo, dir) = lanzar_nodo(&carpeta);
    let plan = carpeta.join("plan.toml");
    std::fs::write(
        &plan,
        format!(
            "modelo = '{}'\n[primer_bloque]\nruta = '{}'\nhasta = 7\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 8\nhasta = 15\nsha256 = '{sha}'\n",
            texto_ruta(&modelo),
            texto_ruta(&primero),
            texto_ruta(&segundo),
        ),
    )
    .unwrap();

    // T1.18: dos repeticiones en el mismo proceso, ambas con los tokens del golden.
    let f32_ = generar(&carpeta, &plan, prompt, "f32", 2);
    assert_eq!(
        f32_,
        vec![esperado.clone(), esperado.clone()],
        "f32 por la red tiene que dar el golden"
    );

    // f16: puede diferir; se informa en que token (no es un criterio).
    let f16_ = generar(&carpeta, &plan, prompt, "f16", 1).remove(0);
    match f16_.iter().zip(&esperado).position(|(a, b)| a != b) {
        None => eprintln!("f16: los 32 tokens coinciden con el golden"),
        Some(i) => eprintln!(
            "f16: difiere desde el token {i} ({} de 32 coinciden en su lugar)",
            f16_.iter().zip(&esperado).filter(|(a, b)| a == b).count()
        ),
    }
    let _ = std::fs::remove_dir_all(&carpeta);
}
