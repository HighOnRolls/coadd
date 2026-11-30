// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.10: relay + nodo que solo escucha detras del relay (`/p2p-circuit`) + coordinador dan los
//! 32 tokens del golden de OLMoE. Necesita el modelo y los bloques:
//! `DEI_MODELO_PRUEBA=<OLMoE.gguf> DEI_BLOQUES_PRUEBA=<carpeta con olmoe-0-7-sc.gguf y
//! olmoe-8-15.gguf> cargo test -p dei-cli --release --test relay_local -- --ignored --nocapture`.
//! Si `DEI_RELAY_MEDIR=<carpeta>` esta puesta, ademas guarda el JSON crudo de cada corrida
//! (3 por relay y 3 directas) en esa carpeta (medicion b).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

mod comun;
use comun::{Proceso, lanzar, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");

fn generar(carpeta: &Path, plan: &Path, prompt: &str) -> (Vec<u64>, String, String) {
    let salida = Command::new(DEI)
        .args(["red", "generar", "--plan"])
        .arg(plan)
        .args(["--prompt", prompt, "--tokens", "32", "--hilos", "4"])
        .arg("--clave")
        .arg(carpeta.join("coord.key"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&salida.stderr).into_owned();
    eprintln!("{err}");
    assert!(salida.status.success(), "dei red generar fallo");
    let out = String::from_utf8(salida.stdout).unwrap();
    let ultima = out.lines().last().unwrap().to_string();
    let json: serde_json::Value = serde_json::from_str(&ultima).unwrap();
    let tokens = json["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_u64().unwrap())
        .collect();
    (tokens, ultima, err)
}

fn plan(modelo: &Path, primero: &Path, segundo: &Path, sha: &str, dir: &str) -> String {
    format!(
        "modelo = '{}'\n[primer_bloque]\nruta = '{}'\nhasta = 7\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 8\nhasta = 15\nsha256 = '{sha}'\n",
        texto_ruta(modelo),
        texto_ruta(primero),
        texto_ruta(segundo),
    )
}

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn por_relay_da_los_tokens_del_golden() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../dei-ggml/tests/golden/olmoe.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let prompt = golden["prompt"].as_str().unwrap();
    let esperado: Vec<u64> = golden["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_u64().unwrap())
        .collect();
    let bloques =
        PathBuf::from(std::env::var("DEI_BLOQUES_PRUEBA").expect("falta DEI_BLOQUES_PRUEBA"));
    let (primero, segundo) = (
        bloques.join("olmoe-0-7-sc.gguf"),
        bloques.join("olmoe-8-15.gguf"),
    );
    let carpeta = std::env::temp_dir().join(format!("dei-t110-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let sha = dei_carga::sha256_archivo(&segundo).unwrap();
    let k = |n: &str| texto_ruta(&carpeta.join(n));

    let (_relay, dir_relay): (Proceso, String) = lanzar(
        &[
            "relay",
            "--escuchar",
            "/ip4/127.0.0.1/tcp/0",
            "--clave",
            &k("relay.key"),
        ],
        "escuchando en ",
        "relay",
    );
    // El nodo escucha SOLO detras del relay (sin --escuchar).
    let (_nodo_circuito, dir_circuito) = lanzar(
        &[
            "nodo",
            "--relay",
            &dir_relay,
            "--clave",
            &k("nodo.key"),
            "--hilos",
            "4",
        ],
        "escuchando en ",
        "nodo",
    );
    assert!(dir_circuito.contains("/p2p-circuit"), "{dir_circuito}");

    let plan_relay = carpeta.join("plan-relay.toml");
    std::fs::write(
        &plan_relay,
        plan(&modelo, &primero, &segundo, &sha, &dir_circuito),
    )
    .unwrap();
    let medir = std::env::var("DEI_RELAY_MEDIR").ok().map(PathBuf::from);
    let n = if medir.is_some() { 3 } else { 1 };
    for i in 0..n {
        let (tokens, crudo, err) = generar(&carpeta, &plan_relay, prompt);
        assert_eq!(tokens, esperado, "por relay tiene que dar el golden");
        assert!(err.contains("conectado"), "falta el log de conexion: {err}");
        if let Some(m) = &medir {
            std::fs::create_dir_all(m).unwrap();
            std::fs::write(m.join(format!("relay-{i}.json")), crudo).unwrap();
            std::fs::write(m.join(format!("relay-{i}.stderr.txt")), err).unwrap();
        }
    }

    if let Some(m) = medir {
        // Linea de base: el mismo nodo, directo por TCP (otra identidad y otro proceso).
        let (_nodo_directo, dir) = lanzar(
            &[
                "nodo",
                "--escuchar",
                "/ip4/127.0.0.1/tcp/0",
                "--clave",
                &k("nodo2.key"),
                "--hilos",
                "4",
            ],
            "escuchando en ",
            "nodo-directo",
        );
        let plan_directo = carpeta.join("plan-directo.toml");
        std::fs::write(&plan_directo, plan(&modelo, &primero, &segundo, &sha, &dir)).unwrap();
        for i in 0..3 {
            let (tokens, crudo, err) = generar(&carpeta, &plan_directo, prompt);
            assert_eq!(tokens, esperado);
            std::fs::write(m.join(format!("directo-{i}.json")), crudo).unwrap();
            std::fs::write(m.join(format!("directo-{i}.stderr.txt")), err).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&carpeta);
}
