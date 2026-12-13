// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K4: la app con la recepcionista real (Qwen3-0.6B), sin red: chat local, conversacion guardada
//! y recuperada tras reiniciar la app, resumen en segundo plano y armado resumen + ultimos turnos.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test recepcionista_local
//! -- --ignored --nocapture` (debug). Puerto 8169. `DEI_K4_CRUDO=<archivo>` agrega las medidas.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use comun::Proceso;
use serde_json::{Value, json};

const DEI_APP: &str = env!("CARGO_BIN_EXE_dei-app");
const PUERTO: u16 = 8169;

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

fn get(ruta: &str) -> Value {
    let mut r = agente()
        .get(format!("http://127.0.0.1:{PUERTO}{ruta}"))
        .call()
        .unwrap();
    serde_json::from_str(&r.body_mut().read_to_string().unwrap()).unwrap()
}

fn post(ruta: &str, cuerpo: &Value) -> Value {
    let mut r = agente()
        .post(format!("http://127.0.0.1:{PUERTO}{ruta}"))
        .header("X-Coadd-Token", comun::token_app(PUERTO))
        .header("Content-Type", "application/json")
        .send(cuerpo.to_string())
        .unwrap();
    let t = r.body_mut().read_to_string().unwrap();
    serde_json::from_str(&t).unwrap_or_else(|_| panic!("{ruta}: {t}"))
}

fn crudo(j: Value) {
    eprintln!("[medida] {j}");
    if let Some(p) = std::env::var_os("DEI_K4_CRUDO") {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        writeln!(f, "{j}").unwrap();
    }
}

/// Milisegundos de CPU acumulados del proceso `pid` (PowerShell; solo para medir).
fn cpu_ms(pid: u32) -> f64 {
    let o = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {pid}).TotalProcessorTime.TotalMilliseconds"),
        ])
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout)
        .trim()
        .replace(',', ".")
        .parse()
        .unwrap_or(0.0)
}

fn lanzar_app(carpeta: &Path, modelo: &Path, conv: &Path) -> Proceso {
    let mut hijo = Command::new(DEI_APP)
        .args(["--puerto", &PUERTO.to_string(), "--carpeta"])
        .arg(carpeta)
        .arg("--sin-navegador")
        .env("DEI_RECEPCIONISTA_RUTA", modelo)
        .env("DEI_CONVERSACIONES", conv)
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..300 {
        if ureq::get(format!("http://127.0.0.1:{PUERTO}/api/recepcionista"))
            .call()
            .is_ok()
        {
            return Proceso::desde(hijo);
        }
        if let Ok(Some(_)) = hijo.try_wait() {
            panic!("la app se cerró al arrancar");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("la app no arrancó");
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn la_recepcionista_chatea_guarda_y_resume() {
    let modelo =
        PathBuf::from(std::env::var("DEI_MODELO_PLANTILLA").expect("falta DEI_MODELO_PLANTILLA"));
    let base = std::env::temp_dir().join(format!("dei-k4-{}", std::process::id()));
    let (carpeta, conv) = (base.join("datos"), base.join("conversaciones"));
    std::fs::create_dir_all(&carpeta).unwrap();

    let app = lanzar_app(&carpeta, &modelo, &conv);
    let pid = {
        // El pid de la app lo da el estado del sistema: se mide sobre el hijo lanzado.
        let o = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-NetTCPConnection -LocalPort {PUERTO} -State Listen).OwningProcess"),
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse::<u32>()
            .unwrap()
    };

    // 1. Lista sin red, con presentacion; no se baja nada.
    let e = get("/api/recepcionista");
    assert_eq!(e["fase"], "lista", "{e}");
    assert!(e["presentacion"].as_str().unwrap().contains("Coadd"));
    let ram_antes = e["memoria_app_mb"].as_u64().unwrap();

    // 2. "¿Qué es Coadd?" en el chat local.
    let c0 = cpu_ms(pid);
    let t0 = Instant::now();
    let j = post(
        "/api/recepcionista/chat",
        &json!({"texto": "¿Qué es Coadd?"}),
    );
    let seg = t0.elapsed().as_secs_f64();
    let c1 = cpu_ms(pid);
    let respuesta = j["respuesta"].as_str().unwrap().to_string();
    eprintln!("respuesta: {respuesta}");
    assert!(!respuesta.trim().is_empty(), "{j}");
    let bajo = respuesta.to_lowercase();
    assert!(
        ["computadora", "pc", "red", "modelo", "equipo", "ordenador"]
            .iter()
            .any(|p| bajo.contains(p)),
        "no explica qué es Coadd: {respuesta}"
    );
    let ram_despues = get("/api/recepcionista")["memoria_app_mb"]
        .as_u64()
        .unwrap();
    crudo(
        json!({"evento": "chat_local", "segundos": seg, "tok_s": j["tok_s"],
        "ms_prompt": j["ms_prompt"], "cpu_ms": c1 - c0, "ram_antes_mb": ram_antes,
        "ram_despues_mb": ram_despues, "respuesta": respuesta}),
    );
    let id = j["id"].as_str().unwrap().to_string();
    // Segundo turno en la misma conversacion.
    let j2 = post(
        "/api/recepcionista/chat",
        &json!({"id": id, "texto": "¿Mis conversaciones quedan en internet?"}),
    );
    eprintln!("respuesta 2: {}", j2["respuesta"]);
    assert_eq!(j2["id"], id);

    // 3. Reiniciar la app: la conversacion sigue ahi (presentacion + 2 pares).
    drop(app);
    let app = lanzar_app(&carpeta, &modelo, &conv);
    let lista = get("/api/conversaciones");
    assert_eq!(lista.as_array().unwrap().len(), 1, "{lista}");
    let c = get(&format!("/api/conversaciones/{id}"));
    assert_eq!(c["turnos"].as_array().unwrap().len(), 5, "{c}");
    assert_eq!(c["origen"], "recepcionista");
    assert_eq!(c["turnos"][1]["contenido"], "¿Qué es Coadd?");

    // 4. Resumen: un dato del primer turno tiene que sobrevivir y usarse con contexto bajo.
    let dato = "Me llamo Zoilo Peralta y mi perro se llama Mostaza.";
    let respuestas = [
        "Mucho gusto, Zoilo. ¿En qué te ayudo?",
        "Para un guiso de lentejas hace falta cebolla, zanahoria y chorizo colorado.",
        "Se cocina unos cuarenta minutos a fuego bajo.",
    ];
    let preguntas = [
        dato,
        "Dame una receta corta de lentejas.",
        "¿Cuánto tarda en cocinarse?",
    ];
    let mut red_id: Option<String> = None;
    for (p, r) in preguntas.iter().zip(respuestas) {
        let j = post(
            "/api/conversaciones/turno",
            &json!({"id": red_id, "usuario": p, "asistente": r}),
        );
        red_id = Some(j["id"].as_str().unwrap().to_string());
    }
    let red_id = red_id.unwrap();
    let t0 = Instant::now();
    let resumen = loop {
        let c = get(&format!("/api/conversaciones/{red_id}"));
        if c["resumen_hasta"].as_u64().unwrap() >= 6 {
            break c["resumen"].as_str().unwrap().to_string();
        }
        assert!(t0.elapsed() < Duration::from_secs(300), "no hubo resumen");
        std::thread::sleep(Duration::from_millis(300));
    };
    let seg_resumen = t0.elapsed().as_secs_f64();
    eprintln!("resumen ({seg_resumen:.1} s): {resumen}");
    let medidas = get("/api/recepcionista")["medidas"].clone();
    crudo(
        json!({"evento": "resumen", "segundos_desde_el_turno": seg_resumen,
        "medidas_modelo": medidas, "resumen": resumen,
        "sobrevive_zoilo": resumen.contains("Zoilo"), "sobrevive_mostaza": resumen.contains("Mostaza")}),
    );
    assert!(
        resumen.contains("Zoilo"),
        "el resumen perdió el dato clave del primer turno: {resumen}"
    );

    // Contexto grande: va todo. Contexto bajo: resumen + ultimos turnos.
    let grande = post(
        "/api/conversaciones/preparar",
        &json!({"id": red_id, "texto": "Gracias", "contexto_max": 8192}),
    );
    assert_eq!(grande["usando_resumen"], false);
    assert_eq!(grande["mensajes"].as_array().unwrap().len(), 7);
    let bajo = post(
        "/api/conversaciones/preparar",
        &json!({"id": red_id, "texto": "Gracias", "contexto_max": 160}),
    );
    assert_eq!(bajo["usando_resumen"], true, "{bajo}");
    let m = bajo["mensajes"].as_array().unwrap();
    assert_eq!(m[0]["role"], "system");
    assert!(m[0]["content"].as_str().unwrap().contains("Zoilo"));
    assert_eq!(m.last().unwrap()["content"], "Gracias");
    assert!(m.len() < 7);

    // 5. Borrar todas.
    let b = post("/api/conversaciones/borrar-todas", &json!({}));
    assert_eq!(b["borradas"], 2, "{b}");
    assert!(get("/api/conversaciones").as_array().unwrap().is_empty());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
