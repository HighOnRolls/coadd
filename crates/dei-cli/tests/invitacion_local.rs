// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.4: relay con clave en un puerto libre (no 4001) y `dei unirme` con una invitacion hecha
//! para ese relay: la reserva sale bien; con una invitacion de otra clave falla con el mensaje
//! claro; con un relay que no existe, tambien.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::path::Path;
use std::process::{Command, Output};

use comun::texto_ruta;
use dei_red::transporte::{cargar_o_crear_clave, guardar_clave_red};
use dei_red::{ConfigRelay, Multiaddr, PeerId, Red, multiaddr};

const DEI: &str = env!("CARGO_BIN_EXE_dei");

fn invitacion(dir: &Path, nombre: &str, relay: &str, clave: [u8; 32]) -> String {
    let manifiesto = dir.join("manifiesto.toml");
    std::fs::write(
        &manifiesto,
        format!(
            "[modelo]\nnombre = \"m.gguf\"\nsha256 = \"{0}\"\nbytes = 1000\n\n[[bloques]]\narchivo = \"b.gguf\"\ndesde = 0\nhasta = 3\nsin_cabeza = false\nbytes = 500\nsha256 = \"{0}\"\n",
            "ab".repeat(32)
        ),
    )
    .unwrap();
    let psk = dir.join(format!("{nombre}.psk"));
    guardar_clave_red(&psk, clave).unwrap();
    let o = Command::new(DEI)
        .args(["invitacion", "crear", "--red", "prueba", "--relay", relay])
        .args(["--coordinador", &PeerId::random().to_string()])
        .args([
            "--url-modelo",
            "https://huggingface.co/x/y/resolve/main/m.gguf",
        ])
        .args(["--manifiesto", &texto_ruta(&manifiesto)])
        .args(["--clave-red", &texto_ruta(&psk)])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no publicarlo"));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

fn unirme(codigo: &str, carpeta: &Path) -> Output {
    Command::new(DEI)
        .args([
            "unirme",
            codigo,
            "--solo-reservar",
            "--carpeta",
            &texto_ruta(carpeta),
        ])
        .args(["--tope-ram-gb", "8"])
        .output()
        .unwrap()
}

#[test]
fn unirme_reserva_con_la_clave_y_falla_con_otra() {
    let d = tempfile::tempdir().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let clave_ok = [3u8; 32];
    let (_relay, dir_relay) = rt.block_on(async {
        let k = cargar_o_crear_clave(&d.path().join("relay.key")).unwrap();
        let psk = dei_red::transporte::ClaveRed::new(clave_ok);
        let red =
            Red::iniciar_con(k, false, Some(ConfigRelay::default()), false, Some(psk)).unwrap();
        let real = red
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        let dir = real.with(multiaddr::Protocol::P2p(red.peer_id));
        (red, dir)
    });
    let relay = dir_relay.to_string();
    assert!(!relay.contains("/4001/"));

    let ok = invitacion(d.path(), "ok", &relay, clave_ok);
    let carpeta = d.path().join("datos");
    let o = unirme(&ok, &carpeta);
    let salida = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{salida}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(salida.contains("PeerId: "), "{salida}");
    assert!(salida.contains("listo: esperando un bloque"), "{salida}");
    for f in ["red.psk", "identidad.key", "invitacion.json"] {
        assert!(carpeta.join(f).is_file(), "falta {f}");
    }
    // Segunda vez: reutiliza la identidad (mismo PeerId).
    let o2 = unirme(&ok, &carpeta);
    assert_eq!(
        salida.lines().find(|l| l.starts_with("PeerId")),
        String::from_utf8_lossy(&o2.stdout)
            .lines()
            .find(|l| l.starts_with("PeerId")),
    );

    let otra = invitacion(d.path(), "otra", &relay, [4u8; 32]);
    let o = unirme(&otra, &d.path().join("datos2"));
    assert!(!o.status.success());
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(e.contains("clave rechazada"), "{e}");

    // Relay que no existe: puerto cerrado en localhost.
    let cerrado: Multiaddr = format!("/ip4/127.0.0.1/tcp/1/p2p/{}", PeerId::random())
        .parse()
        .unwrap();
    let sin = invitacion(d.path(), "sin", &cerrado.to_string(), clave_ok);
    let o = unirme(&sin, &d.path().join("datos3"));
    assert!(!o.status.success());
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(e.contains("relay inalcanzable"), "{e}");

    let o = unirme("dei1.AAAA.00000000", &d.path().join("datos4"));
    assert!(String::from_utf8_lossy(&o.stderr).contains("mal copiado"));
}
