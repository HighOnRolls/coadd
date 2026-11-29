// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.14: `dei red servir` + un `dei nodo` local con Qwen3-0.6B (dos bloques).
//! Comprueba el pensamiento apagado por defecto, `--sistema`, `--max-tokens-defecto` y mide
//! `prompt_ms` en un chat de 5 turnos (hoy cada turno reprocesa todo el historial; es la base del
//! diseno del cache de prefijo en docs/diseno/cache-prefijo.md):
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --release --test
//! servir_prefijo -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

mod comun;
use comun::{lanzar, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO: u16 = 18_088;

fn pedir(cuerpo: &Value) -> Value {
    let cuerpo = cuerpo.to_string();
    let mut s = TcpStream::connect(("127.0.0.1", PUERTO)).unwrap();
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{cuerpo}",
        cuerpo.len()
    )
    .unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    assert_eq!(&t[9..12], "200", "{t}");
    serde_json::from_str(t.split_once("\r\n\r\n").unwrap().1).unwrap()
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

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn pensamiento_sistema_largo_y_chat_de_cinco_turnos() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let carpeta = std::env::temp_dir().join(format!("dei-t114-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let (primero, segundo) = (carpeta.join("b-0-13-sc.gguf"), carpeta.join("b-14-27.gguf"));
    cortar(&modelo, 0, 13, &primero, true);
    cortar(&modelo, 14, 27, &segundo, false);
    let sha = dei_carga::sha256_archivo(&segundo).unwrap();
    let (_nodo, dir) = lanzar(
        &[
            "nodo",
            "--escuchar",
            "/ip4/127.0.0.1/tcp/0",
            "--hilos",
            "4",
            "--clave",
            &texto_ruta(&carpeta.join("nodo.key")),
        ],
        "escuchando en ",
        "nodo",
    );
    let plan = carpeta.join("plan.toml");
    std::fs::write(
        &plan,
        format!(
            "modelo = '{}'\ncontexto_max = 2048\n[primer_bloque]\nruta = '{}'\nhasta = 13\n[[nodos]]\nmultiaddr = '{dir}'\nruta = '{}'\ndesde = 14\nhasta = 27\nsha256 = '{sha}'\n",
            texto_ruta(&modelo),
            texto_ruta(&primero),
            texto_ruta(&segundo),
        ),
    )
    .unwrap();
    let sistema = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sistema-breve.md");
    let (_servir, _) = lanzar(
        &[
            "red",
            "servir",
            "--plan",
            &texto_ruta(&plan),
            "--escuchar",
            &format!("127.0.0.1:{PUERTO}"),
            "--hilos",
            "4",
            "--clave",
            &texto_ruta(&carpeta.join("servir.key")),
            "--sistema",
            &texto_ruta(&sistema),
            "--max-tokens-defecto",
            "5",
        ],
        "sirviendo ",
        "servir",
    );
    let tokens = |v: &Value, campo: &str| v["usage"][campo].as_u64().unwrap();

    // Pensamiento: apagado por defecto (el bloque vacio suma tokens al prompt) y encendido con
    // chat_template_kwargs.enable_thinking.
    let base = json!({"messages":[{"role":"system","content":"a"},{"role":"user","content":"hola"}],"temperature":0,"max_tokens":4});
    let apagado = pedir(&base);
    let mut encendido = base.clone();
    encendido["chat_template_kwargs"] = json!({"enable_thinking": true});
    let encendido = pedir(&encendido);
    let (a, e) = (
        tokens(&apagado, "prompt_tokens"),
        tokens(&encendido, "prompt_tokens"),
    );
    eprintln!("[prueba] prompt_tokens pensar=false {a}, pensar=true {e}");
    assert!(
        a > e,
        "el bloque <think> vacio tiene que sumar tokens: {a} vs {e}"
    );

    // --sistema: sin mensaje de sistema se antepone el del archivo; con uno propio, no.
    let sin_sistema = pedir(
        &json!({"messages":[{"role":"user","content":"hola"}],"temperature":0,"max_tokens":4}),
    );
    let s = tokens(&sin_sistema, "prompt_tokens");
    eprintln!("[prueba] prompt_tokens con sistema del archivo {s}, con sistema propio corto {a}");
    assert!(s > a, "{s} vs {a}");

    // --max-tokens-defecto 5 (sin max_tokens en el pedido).
    let corto = pedir(
        &json!({"messages":[{"role":"user","content":"Cuenta un cuento largo sobre un dragon."}],"temperature":0}),
    );
    assert_eq!(tokens(&corto, "completion_tokens"), 5, "{corto}");
    assert_eq!(corto["choices"][0]["finish_reason"], "length");

    // Chat de 5 turnos: cada pedido repite todo el historial; se mide prompt_ms por turno.
    let preguntas = [
        "Dime tres colores primarios.",
        "Ahora dime tres animales de granja.",
        "Nombra dos paises de Sudamerica.",
        "Dame un numero primo mayor que 20.",
        "Resume en una palabra lo que hablamos.",
    ];
    let mut mensajes: Vec<Value> = vec![];
    println!("TURNO,prompt_tokens,prompt_ms");
    let mut filas = vec![];
    for (i, q) in preguntas.iter().enumerate() {
        mensajes.push(json!({"role":"user","content":q}));
        let r = pedir(&json!({"messages":mensajes,"temperature":0,"max_tokens":16}));
        let (n, ms) = (
            tokens(&r, "prompt_tokens"),
            r["timings"]["prompt_ms"].as_f64().unwrap(),
        );
        println!("{},{n},{ms:.1}", i + 1);
        filas.push((n, ms));
        let texto = r["choices"][0]["message"]["content"].as_str().unwrap();
        mensajes.push(json!({"role":"assistant","content":texto}));
    }
    // Sin cache el costo crece con el historial: el ultimo turno no puede ser mas barato que el primero.
    assert!(filas[4].1 > filas[0].1, "{filas:?}");
    let _ = std::fs::remove_dir_all(&carpeta);
}
