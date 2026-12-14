// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! R3: paridad del reparto. Mismo prompt (plantilla de chat de Qwen3-0.6B, sin pensar), greedy,
//! mismo contexto (2048): un solo proceso (`Modelo::generar_chat`) contra un reparto en 2 procesos
//! por un relay local (capas 0..=13 sin cabeza en el coordinador y 14..=27 en un `dei nodo`).
//! Compara los ids de token uno por uno. Modelo nulo: "igual que un solo proceso" (0 diferencias).
//!
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test paridad_reparto --
//! --ignored --nocapture` (debug; sin --release). Puertos: el relay usa el 4188.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::path::{Path, PathBuf};
use std::process::Command;

use comun::{Proceso, lanzar, texto_ruta};
use dei_ggml::{OpcionesGeneracion, PoliticaFlash};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const TOKENS: u32 = 64;
const HILOS: u32 = 4;

fn dei_ok(args: &[&str]) {
    let s = Command::new(DEI).args(args).output().unwrap();
    assert!(
        s.status.success(),
        "dei {args:?}: {}",
        String::from_utf8_lossy(&s.stderr)
    );
}

fn repartido(carpeta: &Path, plan: &Path, prompt: &str) -> Vec<i64> {
    let salida = Command::new(DEI)
        .args(["red", "generar", "--plan"])
        .arg(plan)
        .args(["--prompt", prompt, "--especiales"])
        .args([
            "--tokens",
            &TOKENS.to_string(),
            "--hilos",
            &HILOS.to_string(),
        ])
        .arg("--clave")
        .arg(carpeta.join("coord.key"))
        .output()
        .unwrap();
    assert!(
        salida.status.success(),
        "dei red generar: {}",
        String::from_utf8_lossy(&salida.stderr)
    );
    let out = String::from_utf8(salida.stdout).unwrap();
    let json: serde_json::Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    json["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_i64().unwrap())
        .collect()
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn reparto_en_dos_procesos_da_los_mismos_ids_que_uno_solo() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let carpeta = std::env::temp_dir().join(format!("dei-r3-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let k = |n: &str| texto_ruta(&carpeta.join(n));

    // Un solo proceso: ids de referencia.
    let motor = dei_cli::iniciar_motor_repack(false, false, PoliticaFlash::Auto).unwrap();
    let m = dei_cli::cargar(&motor, &modelo).unwrap();
    let preguntas = [
        "Cuanto es 2+3? Responde solo con el numero.",
        "Nombra la capital de Francia en una palabra.",
    ];
    let prompts: Vec<String> = preguntas
        .iter()
        .map(|p| {
            m.plantilla_chat_pensando(&[("user".into(), (*p).into())], false)
                .unwrap()
        })
        .collect();
    let opc = OpcionesGeneracion {
        max_tokens: TOKENS,
        contexto: 2048,
        hilos: HILOS,
    };
    let solos: Vec<Vec<i64>> = prompts
        .iter()
        .map(|p| {
            m.generar_chat(&motor, p, &opc)
                .unwrap()
                .tokens
                .into_iter()
                .map(i64::from)
                .collect()
        })
        .collect();

    // Reparto: 0..=13 sin cabeza (coordinador) y 14..=27 (nodo detras del relay local).
    let (b1, b2) = (carpeta.join("b-0-13-sc.gguf"), carpeta.join("b-14-27.gguf"));
    let mo = texto_ruta(&modelo);
    dei_ok(&[
        "bloque",
        "cortar",
        "--modelo",
        &mo,
        "--desde",
        "0",
        "--hasta",
        "13",
        "--sin-cabeza",
        "--salida",
        &texto_ruta(&b1),
    ]);
    dei_ok(&[
        "bloque",
        "cortar",
        "--modelo",
        &mo,
        "--desde",
        "14",
        "--hasta",
        "27",
        "--salida",
        &texto_ruta(&b2),
    ]);
    let sha = dei_carga::sha256_archivo(&b2).unwrap();
    let (_relay, dir_relay): (Proceso, String) = lanzar(
        &[
            "relay",
            "--escuchar",
            "/ip4/127.0.0.1/tcp/4188",
            "--clave",
            &k("relay.key"),
        ],
        "escuchando en ",
        "relay",
    );
    let (_nodo, dir) = lanzar(
        &[
            "nodo",
            "--relay",
            &dir_relay,
            "--clave",
            &k("nodo.key"),
            "--hilos",
            &HILOS.to_string(),
        ],
        "escuchando en ",
        "nodo",
    );
    assert!(dir.contains("/p2p-circuit"), "{dir}");
    let plan = carpeta.join("plan.toml");
    std::fs::write(
        &plan,
        format!(
            "modelo = '{mo}'\ncontexto_max = 2048\n[primer_bloque]\nruta = '{}'\nhasta = 13\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 14\nhasta = 27\nsha256 = '{sha}'\n",
            texto_ruta(&b1),
            texto_ruta(&b2),
        ),
    )
    .unwrap();

    let mut distintos = 0;
    for ((p, pr), solo) in preguntas.iter().zip(&prompts).zip(&solos) {
        let rep = repartido(&carpeta, &plan, pr);
        // `generar_chat` corta en el token de fin (sin emitirlo); `red generar` sigue hasta
        // `--tokens`: se compara hasta donde llega el solo y el siguiente repartido tiene que ser de fin.
        let n = solo.len();
        let dif = (0..n).filter(|&i| rep[i] != solo[i]).count();
        let primera = (0..n).find(|&i| rep[i] != solo[i]);
        let fin = n < TOKENS as usize && m.es_fin_de_generacion(i32::try_from(rep[n]).unwrap());
        eprintln!(
            "PARIDAD |   token {n} repartido = {} (fin de generacion: {fin})",
            rep[n.min(rep.len() - 1)]
        );
        let dif = dif + usize::from(n < TOKENS as usize && !fin);
        let texto = |ids: &[i64]| -> String {
            ids.iter()
                .map(|&t| m.texto_de_token(i32::try_from(t).unwrap()))
                .collect()
        };
        eprintln!("PARIDAD | {p}");
        eprintln!(
            "PARIDAD |   solo:     {} ids, {:?}",
            solo.len(),
            texto(solo)
        );
        eprintln!(
            "PARIDAD |   repartido: {} ids, {:?}",
            rep.len(),
            texto(&rep)
        );
        eprintln!(
            "PARIDAD |   diferencias: {dif} (nulo \"igual que solo\": 0); primera en {primera:?}"
        );
        if dif > 0 {
            distintos += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&carpeta);
    assert_eq!(distintos, 0, "el reparto difiere de un solo proceso");
}
