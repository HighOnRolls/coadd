// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.6: `dei nodo` + `dei red servir` en esta PC: `/v1/models` y el error claro cuando el GGUF no
//! trae plantilla de chat (OLMoE base). Necesita el modelo real: `DEI_MODELO_PRUEBA=<OLMoE.gguf>
//! DEI_BLOQUES_PRUEBA=<carpeta con olmoe-0-7-sc.gguf y olmoe-8-15.gguf> cargo test -p dei-cli
//! --release --test api_local -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;

mod comun;
use comun::{lanzar, texto_ruta};
const PUERTO: u16 = 18_086;

/// HTTP/1.1 minimo (Connection: close). Devuelve (estado, cuerpo sin decodificar el chunked).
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

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn servir_responde_modelos_y_error_claro_sin_plantilla() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").expect("falta DEI_MODELO_PRUEBA"));
    let bloques =
        PathBuf::from(std::env::var("DEI_BLOQUES_PRUEBA").expect("falta DEI_BLOQUES_PRUEBA"));
    let (primero, segundo) = (
        bloques.join("olmoe-0-7-sc.gguf"),
        bloques.join("olmoe-8-15.gguf"),
    );
    let carpeta = std::env::temp_dir().join(format!("dei-t16-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let sha = dei_carga::sha256_archivo(&segundo).unwrap();
    let clave_nodo = texto_ruta(&carpeta.join("nodo.key"));
    let (_nodo, dir) = lanzar(
        &[
            "nodo",
            "--escuchar",
            "/ip4/127.0.0.1/tcp/0",
            "--hilos",
            "4",
            "--clave",
            &clave_nodo,
        ],
        "escuchando en ",
        "nodo",
    );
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
    let plan_s = texto_ruta(&plan);
    let clave_srv = texto_ruta(&carpeta.join("servir.key"));
    let escuchar = format!("127.0.0.1:{PUERTO}");
    let (_servir, _) = lanzar(
        &[
            "red",
            "servir",
            "--plan",
            &plan_s,
            "--escuchar",
            &escuchar,
            "--hilos",
            "4",
            "--clave",
            &clave_srv,
        ],
        "sirviendo ",
        "servir",
    );

    let (e, c) = http("GET", "/v1/models", "");
    assert_eq!(e, 200, "{c}");
    let v: serde_json::Value = serde_json::from_str(&c).unwrap();
    assert_eq!(v["data"][0]["id"], "OLMoE-1B-7B-0924-Q4_K_M");

    // OLMoE-1B-7B-0924 es un modelo base: su GGUF no trae `tokenizer.chat_template`, asi que el
    // pedido tiene que dar un error claro (400) y el servidor seguir vivo. La comparacion con
    // `dei red generar` necesita un modelo con plantilla (ver docs/reportes/T1.6.md).
    for extra in ["", ",\"stream\":true"] {
        let cuerpo = format!(
            r#"{{"messages":[{{"role":"user","content":"hola"}}],"temperature":0{extra}}}"#
        );
        let (e, c) = http("POST", "/v1/chat/completions", &cuerpo);
        assert_eq!(e, 400, "{c}");
        assert!(c.contains("plantilla de chat"), "{c}");
        assert!(c.contains("invalid_request_error"), "{c}");
    }
    let (e, _) = http("GET", "/v1/models", "");
    assert_eq!(e, 200);
    let _ = std::fs::remove_dir_all(&carpeta);
}
