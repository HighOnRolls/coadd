// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ayudas compartidas de las pruebas de integracion que lanzan procesos `dei`.

#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// S1: token de sesion de una app (`dei app`): lo lleva la pagina servida en `GET /`.
pub fn token_app(puerto: u16) -> String {
    let mut r = ureq::get(format!("http://127.0.0.1:{puerto}/"))
        .call()
        .unwrap();
    let t = r.body_mut().read_to_string().unwrap();
    let ini = t.find("window.__TOKEN = \"").unwrap() + "window.__TOKEN = \"".len();
    t[ini..ini + t[ini..].find('"').unwrap()].to_string()
}

const DEI: &str = env!("CARGO_BIN_EXE_dei");

pub struct Proceso(Child);

impl Proceso {
    pub fn desde(hijo: Child) -> Proceso {
        Proceso(hijo)
    }

    /// `true` si el proceso todavia no termino.
    pub fn vivo(&mut self) -> bool {
        self.0.try_wait().is_ok_and(|e| e.is_none())
    }

    pub fn matar(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        self.matar();
    }
}

pub fn texto_ruta(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Lanza un proceso y espera la linea de stderr que empieza con `marca`; devuelve el resto.
pub fn lanzar(args: &[&str], marca: &'static str, etiqueta: &'static str) -> (Proceso, String) {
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
