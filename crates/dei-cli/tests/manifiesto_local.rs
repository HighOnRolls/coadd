// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T1.11: manifiesto y transferencia de bloques con OLMoE real. Un nodo con carpeta vacia recibe
//! su bloque del coordinador, lo verifica y genera los tokens del golden; un parcial se reanuda;
//! un sha256 alterado se rechaza; un bloque ajeno con otro sha256 pasa a `.viejo`.
//! `DEI_MODELO_PRUEBA=<OLMoE.gguf> cargo test -p dei-cli --release --test manifiesto_local --
//! --ignored --nocapture` (con `TEMP` en un disco con ~15 GB libres).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use comun::{Proceso, texto_ruta};

const DEI: &str = env!("CARGO_BIN_EXE_dei");

fn manifiesto(modelo: &Path, carpeta: &Path, salida: &Path) -> toml::Table {
    let s = Command::new(DEI)
        .args(["bloque", "manifiesto", "--modelo"])
        .arg(modelo)
        .args(["--cortes", "0-7s,8-15", "--salida"])
        .arg(salida)
        .arg("--carpeta")
        .arg(carpeta)
        .output()
        .unwrap();
    eprintln!("{}", String::from_utf8_lossy(&s.stderr));
    assert!(s.status.success());
    std::fs::read_to_string(salida).unwrap().parse().unwrap()
}

/// Nodo con `--bloques`; devuelve el proceso, su direccion y todo lo que escribe en stderr.
fn lanzar_nodo(base: &Path, bloques: &Path) -> (Proceso, String, Arc<Mutex<Vec<String>>>) {
    let mut hijo = Command::new(DEI)
        .args(["nodo", "--escuchar", "/ip4/127.0.0.1/tcp/0", "--hilos", "4"])
        .arg("--clave")
        .arg(base.join("nodo.key"))
        .arg("--bloques")
        .arg(bloques)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = hijo.stderr.take().unwrap();
    let proceso = Proceso::desde(hijo);
    let log = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel();
    let l = log.clone();
    std::thread::spawn(move || {
        for linea in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("[nodo] {linea}");
            if let Some(d) = linea.strip_prefix("escuchando en ") {
                let _ = tx.send(d.trim().to_string());
            }
            l.lock().unwrap().push(linea);
        }
    });
    let dir = rx.recv_timeout(Duration::from_secs(60)).unwrap();
    (proceso, dir, log)
}

fn plan(
    carpeta: &Path,
    modelo: &Path,
    primero: &Path,
    origen: &Path,
    dir: &str,
    sha: &str,
) -> PathBuf {
    let p = carpeta.join("plan.toml");
    std::fs::write(
        &p,
        format!(
            "modelo = '{}'\n[primer_bloque]\nruta = '{}'\nhasta = 7\n[[nodos]]\nmultiaddr = '{dir}'\norigen = '{}'\ndesde = 8\nhasta = 15\nsha256 = '{sha}'\n",
            texto_ruta(modelo),
            texto_ruta(primero),
            texto_ruta(origen),
        ),
    )
    .unwrap();
    p
}

/// `dei red generar`: (exito, tokens, stderr).
fn generar(base: &Path, plan: &Path, prompt: &str) -> (bool, Vec<u64>, String) {
    let s = Command::new(DEI)
        .args(["red", "generar", "--plan"])
        .arg(plan)
        .args(["--prompt", prompt, "--tokens", "32", "--hilos", "4"])
        .arg("--clave")
        .arg(base.join("coord.key"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&s.stderr).into_owned();
    eprintln!("{err}");
    let tokens = String::from_utf8(s.stdout)
        .unwrap()
        .lines()
        .last()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .and_then(|j| {
            j["tokens"]
                .as_array()
                .map(|a| a.iter().map(|t| t.as_u64().unwrap()).collect())
        })
        .unwrap_or_default();
    (s.status.success(), tokens, err)
}

fn dar_tiempo_al_log(log: &Arc<Mutex<Vec<String>>>, texto: &str) -> bool {
    for _ in 0..50 {
        if log.lock().unwrap().iter().any(|l| l.contains(texto)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Un nodo nuevo con la carpeta de bloques `preparar`da y una corrida de `generar` contra el.
/// Devuelve (exito, tokens, stderr del coordinador, log del nodo, carpeta de bloques del nodo).
fn escenario(
    base: &Path,
    nombre: &str,
    prompt: &str,
    casos: (&Path, &Path, &Path, &str),
    preparar: impl FnOnce(&Path),
) -> (bool, Vec<u64>, String, Vec<String>, PathBuf) {
    let (modelo, primero, origen, sha) = casos;
    let carpeta = base.join(nombre);
    let bloques = carpeta.join("bloques");
    std::fs::create_dir_all(&bloques).unwrap();
    preparar(&bloques);
    let (_nodo, dir, log) = lanzar_nodo(&carpeta, &bloques);
    let p = plan(&carpeta, modelo, primero, origen, &dir, sha);
    let (ok, tokens, err) = generar(&carpeta, &p, prompt);
    dar_tiempo_al_log(&log, "bloque recibido");
    let log = log.lock().unwrap().clone();
    (ok, tokens, err, log, bloques)
}

#[test]
#[ignore = "necesita el modelo real en DEI_MODELO_PRUEBA"]
fn nodo_vacio_baja_su_bloque_y_da_el_golden() {
    let modelo = PathBuf::from(std::env::var("DEI_MODELO_PRUEBA").unwrap());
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

    let base = std::env::temp_dir().join(format!("dei-t111-{}", std::process::id()));
    let (a, b) = (base.join("corte-a"), base.join("corte-b"));

    // 1. Manifiesto y determinismo: dos cortes del mismo GGUF dan los mismos sha256.
    let m1 = manifiesto(&modelo, &a, &base.join("m1.toml"));
    let m2 = manifiesto(&modelo, &b, &base.join("m2.toml"));
    assert_eq!(m1, m2, "cortar dos veces tiene que dar el mismo manifiesto");
    let _ = std::fs::remove_dir_all(&b);
    let bloques = m1["bloques"].as_array().unwrap();
    let nombre2 = bloques[1]["archivo"].as_str().unwrap().to_string();
    let sha2 = bloques[1]["sha256"].as_str().unwrap().to_string();
    let primero = a.join(bloques[0]["archivo"].as_str().unwrap());
    let origen = a.join(&nombre2);
    let total = bloques[1]["bytes"].as_integer().unwrap() as u64;
    assert_eq!(std::fs::metadata(&origen).unwrap().len(), total);
    assert_eq!(dei_carga::sha256_archivo(&origen).unwrap(), sha2);
    let casos = |sha: &'static str| (modelo.as_path(), primero.as_path(), origen.as_path(), sha);
    let sha_ok: &'static str = Box::leak(sha2.clone().into_boxed_str());

    // 2. Carpeta vacia: baja, verifica y da el golden.
    let (ok, tokens, _, log, carpeta) = escenario(&base, "vacio", prompt, casos(sha_ok), |_| {});
    assert!(ok);
    assert_eq!(
        tokens, esperado,
        "con el bloque bajado tiene que dar el golden"
    );
    assert_eq!(
        dei_carga::sha256_archivo(&carpeta.join(&nombre2)).unwrap(),
        sha2
    );
    assert!(!carpeta.join(format!("{nombre2}.parcial")).exists());
    let linea = log
        .iter()
        .find(|l| l.starts_with("bloque recibido"))
        .unwrap();
    eprintln!("MEDIDA TRANSFERENCIA LOCAL: {linea}");

    // 3. Corte a mitad: un parcial con la mitad de los bytes se reanuda desde ahi.
    let mitad = total / 2;
    let (ok, tokens, _, log, carpeta) = escenario(&base, "reanuda", prompt, casos(sha_ok), |c| {
        let mut f = std::fs::File::open(&origen).unwrap();
        let mut datos = vec![0u8; mitad as usize];
        f.read_exact(&mut datos).unwrap();
        std::fs::File::create(c.join(format!("{nombre2}.parcial")))
            .unwrap()
            .write_all(&datos)
            .unwrap();
    });
    assert!(ok);
    assert_eq!(tokens, esperado);
    assert!(
        log.iter()
            .any(|l| l.contains(&format!("desde el byte {mitad}"))),
        "el nodo tenia que reanudar desde {mitad}: {log:?}"
    );
    assert_eq!(
        dei_carga::sha256_archivo(&carpeta.join(&nombre2)).unwrap(),
        sha2
    );

    // 4. sha256 alterado: se rechaza y no queda ni el bloque ni el parcial.
    let mut malo = sha2.clone().into_bytes();
    malo[0] = if malo[0] == b'0' { b'1' } else { b'0' };
    let malo: &'static str = Box::leak(String::from_utf8(malo).unwrap().into_boxed_str());
    let (ok, _, err, _, carpeta) = escenario(&base, "alterado", prompt, casos(malo), |_| {});
    assert!(!ok, "con un sha256 alterado no tiene que andar");
    assert!(err.contains("hash_distinto"), "{err}");
    assert!(!carpeta.join(&nombre2).exists());
    assert!(!carpeta.join(format!("{nombre2}.parcial")).exists());

    // 5. Un bloque ajeno con el mismo nombre pasa a `.viejo` (nunca se borra).
    let (ok, tokens, _, _, carpeta) = escenario(&base, "viejo", prompt, casos(sha_ok), |c| {
        std::fs::write(c.join(&nombre2), b"bloque del usuario").unwrap();
    });
    assert!(ok);
    assert_eq!(tokens, esperado);
    assert_eq!(
        std::fs::read(carpeta.join(format!("{nombre2}.viejo"))).unwrap(),
        b"bloque del usuario"
    );
    assert_eq!(
        dei_carga::sha256_archivo(&carpeta.join(&nombre2)).unwrap(),
        sha2
    );

    let _ = std::fs::remove_dir_all(&base);
}
